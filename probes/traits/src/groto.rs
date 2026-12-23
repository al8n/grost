//! The binary flavor: identifiers, minimal varints, the nullable packed list and the columnar map.
use crate::grost::*;
use numbers::{NumberItem, Numbers};

#[derive(Clone, Copy, Default, Debug)]
pub struct Groto;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum WireType {
  Varint = 0,
  Fixed64 = 1,
  Len = 2,
  Packed = 3,
  Fixed128 = 4,
  Fixed32 = 5,
  Fixed256 = 6,
  Extended = 7,
}
pub struct Varint;
pub struct Fixed8;
pub struct Fixed32;
pub struct Fixed64;
#[derive(Clone, Debug, Default)]
pub struct Context {
  pub pass_unvalidated: bool,
  /// `DuplicateFieldPolicy::ProtobufMerge`, for lists. Without it the policy is `Refuse`.
  pub merge: bool,
}

/// What a record's head says: `(tag, wire type)`, and the extension code of an `Extended` record.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Key {
  pub tag: u32,
  pub wire: WireType,
  pub ext: u32,
}
/// An extension code: the field is cleared. No field here can be, so its record is an unknown
/// field.
pub const NULL: u32 = 1;
/// An extension code: an element of a stream that is null.
pub const NULL_ELEMENT: u32 = 2;
/// How a record writes its field: what the classifier says beside the field.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Form {
  Value,
  Packed,
  Element,
  NullElement,
}
/// The classifier's part that every list field shares. `M` is the marker of one element of a
/// stream. A null element is one under every tag: whoever reads the field takes it, or refuses it.
pub fn list_form<M: Wire<Groto>>(key: Key) -> Option<Form> {
  match key.wire {
    WireType::Packed => Some(Form::Packed),
    WireType::Extended if key.ext == NULL_ELEMENT => Some(Form::NullElement),
    w if Some(w) == stream_wire(M::WIRE_TYPE) => Some(Form::Element),
    _ => None,
  }
}
/// The part of a field whose marker a label names, so that nothing is asked of its type.
pub fn leaf_form<M: Wire<Groto>>(key: Key) -> Option<Form> {
  match key.wire {
    w if Some(w) == M::WIRE_TYPE => Some(Form::Value),
    WireType::Extended if key.ext == NULL_ELEMENT => Some(Form::NullElement),
    _ => None,
  }
}
/// The part of a field that holds one value. A container that fills the field has one packed
/// record, and a record of one of its elements is told apart, so that it can be refused.
pub fn value_form<T: Encodable<Groto>>(key: Key) -> Option<Form> {
  leaf_form::<<T as Encodable<Groto>>::Value>(key).or_else(|| {
    let element = stream_wire(<T as Encodable<Groto>>::STREAM_ELEMENT);
    (Some(key.wire) == element).then_some(Form::Element)
  })
}
/// What a field that holds one value says to the form of its record.
pub fn one_value(form: Form) -> Result<(), DecodeError> {
  match form {
    Form::Value | Form::Packed => Ok(()),
    Form::Element => Err("stream element"),
    Form::NullElement => Err("null element"),
  }
}
/// The wire type of one element of a stream. A container is written under `Len` there, so `Packed`
/// is always the whole field.
pub fn stream_wire(element: Option<WireType>) -> Option<WireType> {
  element.map(|w| {
    if w == WireType::Packed {
      WireType::Len
    } else {
      w
    }
  })
}

/// Where records stand: the body of their message, the stretch in it, and the field's tag.
#[derive(Clone, Copy, Debug)]
pub struct Record<'de> {
  pub body: &'de [u8],
  pub start: usize,
  pub end: usize,
  pub tag: u32,
}

pub struct Reader<'de> {
  buf: &'de [u8],
  pos: usize,
}
impl<'de> Reader<'de> {
  pub fn new(buf: &'de [u8]) -> Self {
    Self { buf, pos: 0 }
  }
  pub fn pos(&self) -> usize {
    self.pos
  }
  pub fn left(&self) -> usize {
    self.buf.len() - self.pos
  }
  /// The next byte, which stays where it is.
  pub fn peek(&self) -> Option<u8> {
    self.buf.get(self.pos).copied()
  }
  pub fn since(&self, start: usize) -> &'de [u8] {
    &self.buf[start..self.pos]
  }
  pub fn record(&self, start: usize, tag: u32) -> Record<'de> {
    Record {
      body: self.buf,
      start,
      end: self.pos,
      tag,
    }
  }
  pub fn end(&self) -> Result<(), DecodeError> {
    if self.left() == 0 {
      Ok(())
    } else {
      Err("bytes after the value")
    }
  }
  pub fn rest(&mut self) -> &'de [u8] {
    let s = &self.buf[self.pos..];
    self.pos = self.buf.len();
    s
  }
  pub fn take(&mut self, n: usize) -> Result<&'de [u8], DecodeError> {
    if n > self.left() {
      return Err("end of input");
    }
    let s = &self.buf[self.pos..self.pos + n];
    self.pos += n;
    Ok(s)
  }
  pub fn varint(&mut self) -> Result<u64, DecodeError> {
    let (mut v, mut shift) = (0u64, 0u32);
    for i in 0..10 {
      let b = self.take(1)?[0];
      if i > 0 && b == 0 {
        return Err("overlong varint");
      }
      if i == 9 && b > 1 {
        return Err("varint overflow");
      }
      v |= u64::from(b & 0x7f) << shift;
      if b & 0x80 == 0 {
        return Ok(v);
      }
      shift += 7;
    }
    Err("varint overflow")
  }
  pub fn varint32(&mut self) -> Result<u32, DecodeError> {
    u32::try_from(self.varint()?).map_err(|_| "varint overflow")
  }
  /// The payload of a value with a length prefix.
  pub fn sub(&mut self) -> Result<Reader<'de>, DecodeError> {
    let n = self.varint32()? as usize;
    Ok(Reader::new(self.take(n)?))
  }
  pub fn key(&mut self) -> Result<Option<Key>, DecodeError> {
    if self.left() == 0 {
      return Ok(None);
    }
    let id = self.varint32()?;
    let wire = match id & 7 {
      0 => WireType::Varint,
      1 => WireType::Fixed64,
      2 => WireType::Len,
      3 => WireType::Packed,
      4 => WireType::Fixed128,
      5 => WireType::Fixed32,
      6 => WireType::Fixed256,
      _ => WireType::Extended,
    };
    if id >> 3 == 0 {
      return Err("tag 0");
    }
    let ext = if wire == WireType::Extended {
      self.varint32()?
    } else {
      0
    };
    Ok(Some(Key {
      tag: id >> 3,
      wire,
      ext,
    }))
  }
  pub fn skip(&mut self, key: Key) -> Result<(), DecodeError> {
    match key.wire {
      WireType::Varint => self.varint().map(|_| ()),
      WireType::Fixed32 => self.take(4).map(|_| ()),
      WireType::Fixed64 => self.take(8).map(|_| ()),
      WireType::Fixed128 => self.take(16).map(|_| ()),
      WireType::Fixed256 => self.take(32).map(|_| ()),
      WireType::Len | WireType::Packed | WireType::Extended => self.sub().map(|_| ()),
    }
  }
}
pub fn put_varint(out: &mut Vec<u8>, mut v: u64) {
  while v >= 0x80 {
    out.push(v as u8 | 0x80);
    v >>= 7
  }
  out.push(v as u8)
}
pub fn varint_len(v: u64) -> usize {
  (64 - (v | 1).leading_zeros() as usize).div_ceil(7)
}

/// Small numbers of either sign stay short.
pub fn zigzag(v: i64) -> u64 {
  ((v << 1) ^ (v >> 63)) as u64
}
pub fn unzigzag(n: u64) -> i64 {
  (n >> 1) as i64 ^ -((n & 1) as i64)
}

/// The writer here: a buffer that grows.
pub struct Out<'b> {
  pub buf: &'b mut Vec<u8>,
}
pub fn put_key(b: &mut Vec<u8>, tag: u32, wire: WireType) {
  put_varint(b, u64::from(tag << 3 | wire as u32))
}
/// One field behind its identifier. A null has no record, so `present` is asked first.
pub fn put_field<M: Wire<Groto>, V: ?Sized>(
  b: &mut Vec<u8>,
  tag: u32,
  v: Option<&V>,
  how: &impl ItemWriter<Groto, M, V>,
  cx: &mut WriteCx<'_, Groto>,
) -> Result<(), EncodeError> {
  let Some(v) = v.filter(|v| how.present(v)) else {
    return Ok(());
  };
  put_key(
    b,
    tag,
    M::WIRE_TYPE.ok_or("element-only encoding at a field")?,
  );
  how.write(v, &mut Out { buf: &mut *b }, cx)
}
/// A stream: one record per element. An empty list is one packed record with count 0.
pub fn put_stream<M: Wire<Groto>, E: ?Sized, L: EachRef<E> + ?Sized>(
  b: &mut Vec<u8>,
  tag: u32,
  list: Option<&L>,
  how: &impl ItemWriter<Groto, M, E>,
  cx: &mut WriteCx<'_, Groto>,
) -> Result<(), EncodeError> {
  let Some(list) = list else { return Ok(()) };
  let wire = stream_wire(M::WIRE_TYPE).ok_or("element-only encoding in a stream")?;
  let mut empty = true;
  list.each(|e: &E| -> Result<(), EncodeError> {
    empty = false;
    if !how.present(e) {
      put_key(b, tag, WireType::Extended);
      b.extend_from_slice(&[NULL_ELEMENT as u8, 0]);
      return Ok(());
    }
    put_key(b, tag, wire);
    how.write(e, &mut Out { buf: &mut *b }, cx)
  })?;
  if empty {
    put_key(b, tag, WireType::Packed);
    b.extend_from_slice(&[1, 0])
  }
  Ok(())
}
/// One list field while its message is decoded. Under `Refuse` it is one packed record, or any
/// number of elements; under `ProtobufMerge` every record adds. It fills whatever the shape holds:
/// a container, a `Vec` of borrows, or a view.
pub struct Fill<L> {
  pub list: Option<L>,
  packed: bool,
  start: usize,
}
impl<L> Default for Fill<L> {
  fn default() -> Self {
    Self {
      list: None,
      packed: false,
      start: 0,
    }
  }
}
impl<L> Fill<L> {
  /// `whole` reads the packed form, `one` an element behind its identifier, `null` makes a null
  /// one.
  pub fn record<'de, M, R>(
    &mut self,
    (form, start, tag): (Form, usize, u32),
    r: &mut Reader<'de>,
    cx: &mut DecodeCx<'_, Groto>,
    whole: impl FnOnce(&mut Reader<'de>, &mut DecodeCx<'_, Groto>) -> Result<L, DecodeError>,
    one: impl FnOnce(&mut Reader<'de>, &mut DecodeCx<'_, Groto>) -> Result<R, DecodeError>,
    null: impl FnOnce() -> Option<R>,
  ) -> Result<(), DecodeError>
  where
    M: Wire<Groto>,
    L: ReadList<'de, Groto, M, R>,
  {
    if self.list.is_none() {
      self.start = start
    }
    if form == Form::Packed {
      let more = whole(r, cx)?;
      self.list = Some(match self.list.take() {
        None => more,
        Some(list) if cx.ctx.merge => {
          <L as ReadList<'de, Groto, M, R>>::merge(list, more, r.record(self.start, tag), cx)?
        }
        Some(_) => {
          return Err(if self.packed {
            "a second packed record"
          } else {
            "a mix of packed and stream"
          });
        }
      });
      self.packed = true;
      return Ok(());
    }
    if self.packed && !cx.ctx.merge {
      return Err("a mix of packed and stream");
    }
    let item = if form == Form::NullElement {
      r.sub()?.end()?;
      null().ok_or("null element")?
    } else {
      one(r, cx)?
    };
    <L as ReadList<'de, Groto, M, R>>::push(&mut self.list, r.record(self.start, tag), item, cx)
  }
}

pub fn is_valid(bitmap: Option<&[u8]>, i: usize) -> bool {
  bitmap.is_none_or(|b| b[i / 8] >> (i % 8) & 1 == 1)
}
/// Count, and the bitmap when a null is present: refuses padding bits, and a bitmap without a null.
pub fn header(r: &mut Reader<'_>, nullable: bool) -> Result<(usize, bool), DecodeError> {
  if !nullable {
    return Ok((r.varint32()? as usize, false));
  }
  let h = r.varint()?;
  let n = u32::try_from(h >> 1).map_err(|_| "count")? as usize;
  if n == 0 && h & 1 == 1 {
    return Err("nulls in an empty list");
  }
  Ok((n, h & 1 == 1))
}
pub fn bitmap<'de>(r: &mut Reader<'de>, n: usize) -> Result<&'de [u8], DecodeError> {
  let b = r.take(n.div_ceil(8))?;
  if n % 8 != 0 && b[b.len() - 1] >> (n % 8) != 0 {
    return Err("bitmap padding");
  }
  if b.iter().map(|x| x.count_ones() as usize).sum::<usize>() == n {
    return Err("bitmap without a null");
  }
  Ok(b)
}
fn null_slot(r: &mut Reader<'_>, fixed: Option<usize>) -> Result<(), DecodeError> {
  if r.take(fixed.unwrap_or(1))?.iter().any(|b| *b != 0) {
    Err("null slot is not zero")
  } else {
    Ok(())
  }
}
/// Skips `n` elements of one column. `Wire` tells a fixed width. The other elements here have a
/// length prefix or are varints.
pub fn skip_column<M: Wire<Groto>>(r: &mut Reader<'_>, n: usize) -> Result<(), DecodeError> {
  if let Some(w) = M::FIXED {
    return r.take(n.checked_mul(w).ok_or("count")?).map(|_| ());
  }
  for _ in 0..n {
    match M::WIRE_TYPE {
      Some(WireType::Varint) => {
        r.varint()?;
      }
      _ => {
        r.sub()?;
      }
    }
  }
  Ok(())
}

impl Flavor for Groto {
  type WireType = WireType;
  type Context = Context;
  type Reader<'de> = Reader<'de>;
  type Writer<'b> = Out<'b>;
  type Record<'de> = Record<'de>;
  type NumberList<'a, E: NumberItem + 'a> = Numbers<'a, E>;
  const NAME: &'static str = "groto";
  const LIST: WireType = WireType::Packed;
  const MAP: WireType = WireType::Packed;
  fn reader<'de>(input: &'de [u8]) -> Reader<'de> {
    Reader::new(input)
  }

  fn null_len<M: Wire<Self>>() -> usize {
    M::FIXED.unwrap_or(1)
  }
  fn write_null<M: Wire<Self>>(out: &mut Out<'_>) -> Result<(), EncodeError> {
    out
      .buf
      .extend(core::iter::repeat_n(0u8, M::FIXED.unwrap_or(1)));
    Ok(())
  }

  fn list_len<'e, M, E, W, I>(items: I, how: &W, cx: &mut SizeCx<'_, Self>) -> usize
  where
    M: Wire<Self>,
    E: ?Sized + 'e,
    W: ItemWriter<Self, M, E>,
    I: Iterator<Item = &'e E> + Clone,
  {
    let (mut n, mut nulls, mut body) = (0usize, false, 0usize);
    for e in items {
      n += 1;
      nulls |= !how.present(e);
      body += how.len(e, cx)
    }
    let head = if M::NULLABLE {
      varint_len((n as u64) << 1 | u64::from(nulls))
    } else {
      varint_len(n as u64)
    };
    let total = head + if nulls { n.div_ceil(8) } else { 0 } + body;
    varint_len(total as u64) + total
  }
  fn write_list<'e, M, E, W, I>(
    items: I,
    how: &W,
    out: &mut Out<'_>,
    cx: &mut WriteCx<'_, Self>,
  ) -> Result<(), EncodeError>
  where
    M: Wire<Self>,
    E: ?Sized + 'e,
    W: ItemWriter<Self, M, E>,
    I: Iterator<Item = &'e E> + Clone,
  {
    let (mut n, mut nulls, mut bits) = (0usize, false, Vec::new());
    for e in items.clone() {
      if n % 8 == 0 {
        bits.push(0u8)
      }
      if how.present(e) {
        bits[n / 8] |= 1 << (n % 8)
      } else {
        nulls = true
      }
      n += 1;
    }
    let mut body = Vec::new();
    put_varint(
      &mut body,
      if M::NULLABLE {
        (n as u64) << 1 | u64::from(nulls)
      } else {
        n as u64
      },
    );
    if nulls {
      body.extend_from_slice(&bits)
    }
    for e in items {
      how.write(e, &mut Out { buf: &mut body }, cx)?
    }
    put_varint(out.buf, body.len() as u64);
    out.buf.extend_from_slice(&body);
    Ok(())
  }
  fn read_list<'de, M, S>(
    r: &mut Reader<'de>,
    sink: &mut S,
    cx: &mut DecodeCx<'_, Self>,
  ) -> Result<(), DecodeError>
  where
    M: Wire<Self>,
    S: Elements<'de, Self>,
  {
    let mut b = r.sub()?;
    let (n, nulls) = header(&mut b, M::NULLABLE)?;
    let valid = if nulls {
      Some(bitmap(&mut b, n)?)
    } else {
      None
    };
    match M::FIXED {
      Some(w) if n.checked_mul(w) != Some(b.left()) => return Err("count"),
      None if n.checked_mul(M::MIN_LEN).is_none_or(|x| x > b.left()) => return Err("count"),
      _ => {}
    }
    sink.begin(Some(n), cx)?;
    for i in 0..n {
      if is_valid(valid, i) {
        sink.value(&mut b, cx)?
      } else {
        null_slot(&mut b, M::FIXED)?;
        sink.null()?
      }
    }
    if b.left() != 0 {
      return Err("count");
    }
    Ok(())
  }

  fn map_len<'e, KM, VM, K, V, W, I>(entries: I, how: &W, cx: &mut SizeCx<'_, Self>) -> usize
  where
    KM: Wire<Self>,
    VM: Wire<Self>,
    K: Encode<Self, KM> + 'e,
    V: 'e,
    W: ItemWriter<Self, VM, V>,
    I: Iterator<Item = (&'e K, &'e V)> + Clone,
  {
    let (mut n, mut nulls, mut body) = (0usize, false, 0usize);
    for (k, v) in entries {
      n += 1;
      nulls |= !how.present(v);
      body += <K as Encode<Self, KM>>::encoded_len(k, cx) + how.len(v, cx)
    }
    let head = if VM::NULLABLE {
      varint_len((n as u64) << 1 | u64::from(nulls))
    } else {
      varint_len(n as u64)
    };
    let total = head + if nulls { n.div_ceil(8) } else { 0 } + body;
    varint_len(total as u64) + total
  }
  fn write_map<'e, KM, VM, K, V, W, I>(
    entries: I,
    how: &W,
    out: &mut Out<'_>,
    cx: &mut WriteCx<'_, Self>,
  ) -> Result<(), EncodeError>
  where
    KM: Wire<Self>,
    VM: Wire<Self>,
    K: Encode<Self, KM> + 'e,
    V: 'e,
    W: ItemWriter<Self, VM, V>,
    I: Iterator<Item = (&'e K, &'e V)> + Clone,
  {
    let (mut n, mut nulls, mut bits, mut keys) = (0usize, false, Vec::new(), Vec::new());
    for (k, v) in entries.clone() {
      <K as Encode<Self, KM>>::encode(k, &mut Out { buf: &mut keys }, cx)?;
      if n % 8 == 0 {
        bits.push(0u8)
      }
      if how.present(v) {
        bits[n / 8] |= 1 << (n % 8)
      } else {
        nulls = true
      }
      n += 1;
    }
    let mut body = Vec::new();
    put_varint(
      &mut body,
      if VM::NULLABLE {
        (n as u64) << 1 | u64::from(nulls)
      } else {
        n as u64
      },
    );
    body.extend_from_slice(&keys);
    if nulls {
      body.extend_from_slice(&bits)
    }
    for (_, v) in entries {
      how.write(v, &mut Out { buf: &mut body }, cx)?
    }
    put_varint(out.buf, body.len() as u64);
    out.buf.extend_from_slice(&body);
    Ok(())
  }
  /// Other records may stand between two elements.
  #[cfg(feature = "later")]
  fn read_stream<'de, M, S>(
    first: Record<'de>,
    sink: &mut S,
    cx: &mut DecodeCx<'_, Self>,
  ) -> Result<(), DecodeError>
  where
    M: Wire<Self>,
    S: Elements<'de, Self>,
  {
    let mut r = Reader {
      buf: first.body,
      pos: first.start,
    };
    sink.begin(None, cx)?;
    while let Some(key) = r.key()? {
      match list_form::<M>(key).filter(|_| key.tag == first.tag) {
        None | Some(Form::Value) => r.skip(key)?,
        Some(Form::Element) => sink.value(&mut r, cx)?,
        Some(Form::NullElement) => {
          r.sub()?.end()?;
          sink.null()?
        }
        Some(Form::Packed) => return Err("a mix of packed and stream"),
      }
    }
    Ok(())
  }
  /// Two cursors: one skips the key column to find the bitmap, then both walk together.
  fn read_map<'de, KM, VM, S>(
    r: &mut Reader<'de>,
    sink: &mut S,
    cx: &mut DecodeCx<'_, Self>,
  ) -> Result<(), DecodeError>
  where
    KM: Wire<Self>,
    VM: Wire<Self>,
    S: Entries<'de, Self>,
  {
    let mut keys = r.sub()?;
    let (n, nulls) = header(&mut keys, VM::NULLABLE)?;
    if n
      .checked_mul(KM::MIN_LEN + VM::MIN_LEN)
      .is_none_or(|x| x > keys.left())
    {
      return Err("count");
    }
    let mut values = Reader {
      buf: keys.buf,
      pos: keys.pos,
    };
    skip_column::<KM>(&mut values, n)?;
    let keys_end = values.pos;
    let valid = if nulls {
      Some(bitmap(&mut values, n)?)
    } else {
      None
    };
    sink.begin(Some(n), cx)?;
    for i in 0..n {
      sink.key(&mut keys, cx)?;
      if is_valid(valid, i) {
        sink.value(&mut values, cx)?
      } else {
        null_slot(&mut values, VM::FIXED)?;
        sink.null()?
      }
    }
    if values.left() != 0 || keys.pos != keys_end {
      return Err("count");
    }
    Ok(())
  }
}

// --- what every message shares
/// What a borrowed message keeps, so that forwarding loses nothing, and sends nothing on that
/// nobody has looked at.
///
/// A clear bit is always right. A set one may be out of date, and then it costs a look.
#[derive(Clone, Copy, Debug)]
pub struct Meta<'a> {
  /// The message's own body.
  pub source: &'a [u8],
  /// How many records of this level are of no known field.
  pub unknown: u32,
  /// Something was set, here or below.
  pub dirty: bool,
  /// A field of this level was not selected.
  pub unselected: bool,
  /// The same, somewhere in a message below this one.
  pub below: bool,
  /// What was skipped, here and below, has been checked since.
  pub checked: bool,
}
impl<'a> Meta<'a> {
  pub fn new(source: &'a [u8], unknown: u32, unselected: bool, below: bool) -> Self {
    Self {
      source,
      unknown,
      dirty: false,
      unselected,
      below,
      checked: false,
    }
  }
  pub fn skipped(&self) -> bool {
    self.unselected || self.below
  }
  /// Whether something was skipped that nobody has checked since.
  pub fn unchecked(&self) -> bool {
    self.skipped() && !self.checked
  }
  /// A leaf was set. It brings nothing in that could have been skipped.
  pub fn set_leaf(&mut self) {
    self.dirty = true
  }
  /// A message came in, or something that can hold one. `skipped` is what the new value says of
  /// itself, and `true` where nobody can say what comes in.
  pub fn set_message(&mut self, skipped: bool) {
    self.dirty = true;
    self.checked = false;
    self.below |= skipped;
  }
}

pub fn put_body(out: &mut Out<'_>, body: &[u8]) {
  put_varint(out.buf, body.len() as u64);
  out.buf.extend_from_slice(body)
}
/// One field, or what is wanted of it. A field that is wanted whole is written as it is in a whole
/// message, and nothing inside it asks a selector.
pub fn put_selected<M: Wire<Groto>, V: PartialEncode<Groto, M>>(
  b: &mut Vec<u8>,
  tag: u32,
  v: Option<&V>,
  want: Want<'_, M::Selector>,
  cx: &mut WriteCx<'_, Groto>,
) -> Result<(), EncodeError> {
  match want {
    Want::Nothing => Ok(()),
    Want::Everything => put_field::<M, V>(b, tag, v, &Whole, cx),
    Want::Part(part) => put_field::<M, V>(b, tag, v, &Select(part), cx),
  }
}
/// The records of one level that `pick` names, in source order. Only called where a record is known
/// to be there. A `Reader` error cannot occur: the framing was checked at decode.
pub fn undecoded<'a>(source: &'a [u8], pick: impl Fn(Key) -> bool) -> Vec<&'a [u8]> {
  let (mut r, mut out) = (Reader::new(source), Vec::new());
  loop {
    let start = r.pos();
    let Ok(Some(key)) = r.key() else { return out };
    if r.skip(key).is_err() {
      return out;
    }
    if pick(key) {
      out.push(r.since(start))
    }
  }
}
/// A record of a field that was not selected is read by its own type before it is sent on, and
/// nothing of it is kept. This one is for a field with one value.
pub fn check_value<T: Shape<Groto>>(
  form: Form,
  r: &mut Reader<'_>,
  cx: &mut DecodeCx<'_, Groto>,
) -> Result<(), DecodeError> {
  one_value(form)?;
  <T as Shape<Groto>>::check_form(r, Place::Single, cx)
}
/// The same for a list of `T`, in either delivery.
pub fn check_list<T: Shape<Groto>>(
  form: Form,
  r: &mut Reader<'_>,
  cx: &mut DecodeCx<'_, Groto>,
) -> Result<(), DecodeError> {
  match form {
    Form::Packed => <Vec<T> as Shape<Groto>>::check_form(r, Place::Single, cx),
    Form::Value | Form::Element => <T as Shape<Groto>>::check_form(r, Place::Single, cx),
    Form::NullElement => {
      r.sub()?.end()?;
      nullable::<Groto, <T as Encodable<Groto>>::Single>()
    }
  }
}
/// The entry point: check once, then write. The two passes check nothing again.
pub fn forward<S: Forward<Groto, M>, M: Wire<Groto>>(
  shape: &S,
  ctx: &Context,
) -> Result<Vec<u8>, EncodeError> {
  if !ctx.pass_unvalidated {
    shape.check(ctx)?
  }
  let mut b = Vec::new();
  shape.forward(&mut Out { buf: &mut b }, &mut WriteCx { ctx })?;
  Ok(b)
}

/// The codec of one shape of a message: its length, then the body that `$write` puts together. `$m`
/// is the marker of the message.
#[macro_export]
macro_rules! body_codec {
  ([$($g:tt)*] $ty:ty, $m:ty, |$s:ident, $sel:ident, $b:ident, $cx:ident| $write:expr) => {
    impl<$($g)*> $ty {
      pub fn body(
        &self,
        sel: Option<&<$m as $crate::grost::Marker>::Selector>,
        ctx: &$crate::groto::Context,
      ) -> Result<Vec<u8>, $crate::grost::EncodeError> {
        let mut body = Vec::new();
        let ($s, $sel, $b) = (self, sel, &mut body);
        let $cx = &mut $crate::grost::WriteCx::<$crate::groto::Groto> { ctx };
        let written: Result<(), $crate::grost::EncodeError> = $write;
        written.map(|()| body)
      }
    }
    impl<$($g)*> $crate::grost::Encode<$crate::groto::Groto, $m> for $ty {
      fn encoded_len(&self, cx: &mut $crate::grost::SizeCx<'_, $crate::groto::Groto>) -> usize {
        let n = self.body(None, cx.ctx).map_or(0, |b| b.len());
        $crate::groto::varint_len(n as u64) + n
      }
      fn encode(
        &self,
        out: &mut $crate::groto::Out<'_>,
        cx: &mut $crate::grost::WriteCx<'_, $crate::groto::Groto>,
      ) -> Result<(), $crate::grost::EncodeError> {
        $crate::groto::put_body(out, &self.body(None, cx.ctx)?);
        Ok(())
      }
    }
    impl<$($g)*> $crate::grost::PartialEncode<$crate::groto::Groto, $m> for $ty {
      fn partial_encoded_len(
        &self,
        sel: &<$m as $crate::grost::Marker>::Selector,
        cx: &mut $crate::grost::SizeCx<'_, $crate::groto::Groto>,
      ) -> usize {
        let n = self.body(Some(sel), cx.ctx).map_or(0, |b| b.len());
        $crate::groto::varint_len(n as u64) + n
      }
      fn partial_encode(
        &self,
        sel: &<$m as $crate::grost::Marker>::Selector,
        out: &mut $crate::groto::Out<'_>,
        cx: &mut $crate::grost::WriteCx<'_, $crate::groto::Groto>,
      ) -> Result<(), $crate::grost::EncodeError> {
        $crate::groto::put_body(out, &self.body(Some(sel), cx.ctx)?);
        Ok(())
      }
    }
  };
}
