//! One field of a message: what stands in front of its value, and what a record under its tag is.

use super::{
  Groto, Key, NULL_ELEMENT, Out, Reader, Record, WireType, identifier, stream::StreamIds,
};
use crate::{
  codec::{Decode, Grow, ItemWriter, PartialDecode, PartialEncode, Select, Whole},
  context::{DecodeCx, DuplicateFieldPolicy, SizeCx, WriteCx},
  error::{DecodeError, DecodeErrorKind, EncodeError},
  marker::Wire,
  selector::Want,
  shape::Encodable,
};

/// What stands in front of a value, as bytes: the identifier, and for an
/// [`Extended`](WireType::Extended) record its code and the length 0.
///
/// Make it in a constant, so that nothing is left to do when a field is written.
#[derive(Debug, Clone, Copy)]
pub struct Head {
  // An identifier has five bytes at most, and the code and the length of a null element one each.
  bytes: [u8; 8],
  len: u8,
}

impl Head {
  /// Of a field with one value, and of a container that is written as one value. `M` is the marker of
  /// that value behind an identifier.
  ///
  /// # Panics
  ///
  /// For a tag that is out of range, and for an encoding that lives only inside a packed list. In a
  /// constant both are compile errors.
  pub const fn field<M: Wire<Groto>>(tag: u32) -> Self {
    match M::WIRE_TYPE {
      Some(wire_type) => Self::record(tag, wire_type),
      None => panic!("an encoding that lives only inside a packed list has no wire type"),
    }
  }

  pub(super) const fn record(tag: u32, wire_type: WireType) -> Self {
    let empty = Self {
      bytes: [0; 8],
      len: 0,
    };
    empty.varint(identifier(tag, wire_type))
  }

  /// The whole record of a null element.
  pub(super) const fn null_element(tag: u32) -> Self {
    Self::record(tag, WireType::Extended)
      .varint(NULL_ELEMENT)
      .varint(0)
  }

  const fn varint(mut self, mut n: u32) -> Self {
    while n > 0x7f {
      self = self.byte(n as u8 | 0x80);
      n >>= 7;
    }
    self.byte(n as u8)
  }

  const fn byte(mut self, byte: u8) -> Self {
    self.bytes[self.len as usize] = byte;
    self.len += 1;
    self
  }

  /// All of it.
  #[inline]
  pub const fn as_bytes(&self) -> &[u8] {
    self.bytes.split_at(self.len as usize).0
  }

  /// The number that a reader compares: `tag × 8 + wire type`.
  #[inline]
  pub const fn identifier(&self) -> u32 {
    let mut n = 0;
    let mut i = 0;
    loop {
      let byte = self.bytes[i];
      n |= ((byte & 0x7f) as u32) << (7 * i);
      if byte & 0x80 == 0 {
        return n;
      }
      i += 1;
    }
  }
}

/// How many bytes [`put`] writes.
pub fn len<M, T, W>(head: &Head, value: Option<&T>, how: &W, cx: &mut SizeCx<'_, Groto>) -> usize
where
  M: Wire<Groto>,
  T: ?Sized,
  W: ItemWriter<Groto, M, T>,
{
  match value.filter(|value| how.present(value)) {
    Some(value) => head.as_bytes().len().saturating_add(how.len(value, cx)),
    None => 0,
  }
}

/// Writes a field with one value: its record, or nothing when there is no value, or a null.
///
/// A container that is written as one value is such a field too, with the marker of the container.
///
/// # Errors
///
/// Those of the writer and of `how`.
pub fn put<M, T, W>(
  head: &Head,
  value: Option<&T>,
  how: &W,
  out: &mut Out<'_>,
  cx: &mut WriteCx<'_, Groto>,
) -> Result<(), EncodeError>
where
  M: Wire<Groto>,
  T: ?Sized,
  W: ItemWriter<Groto, M, T>,
{
  match value.filter(|value| how.present(value)) {
    Some(value) => {
      out.put(head.as_bytes())?;
      how.write(value, out, cx)
    }
    None => Ok(()),
  }
}

/// How many bytes [`put_through`] writes.
pub fn len_through<M, T>(
  head: &Head,
  value: Option<&T>,
  want: Want<'_, M::Selector>,
  cx: &mut SizeCx<'_, Groto>,
) -> usize
where
  M: Wire<Groto>,
  T: PartialEncode<Groto, M> + ?Sized,
{
  match want {
    Want::Nothing => 0,
    Want::Everything => len::<M, T, _>(head, value, &Whole, cx),
    Want::Part(part) => len::<M, T, _>(head, value, &Select(part), cx),
  }
}

/// Writes what is wanted of a field with one value. What is wanted whole goes through the whole
/// encoder, and what is not wanted writes nothing. A part that is nothing writes the field with nothing
/// inside: a program knows the field then, and nothing of what was wanted inside.
///
/// # Errors
///
/// Those of the writer and of the codec of `T`.
pub fn put_through<M, T>(
  head: &Head,
  value: Option<&T>,
  want: Want<'_, M::Selector>,
  out: &mut Out<'_>,
  cx: &mut WriteCx<'_, Groto>,
) -> Result<(), EncodeError>
where
  M: Wire<Groto>,
  T: PartialEncode<Groto, M> + ?Sized,
{
  match want {
    Want::Nothing => Ok(()),
    Want::Everything => put::<M, T, _>(head, value, &Whole, out, cx),
    Want::Part(part) => put::<M, T, _>(head, value, &Select(part), out, cx),
  }
}

/// How a record writes its field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Form {
  /// The one value of a field. For a container it is the whole of it, in one packed record.
  Value,
  /// A whole container, in a field that can also come by single elements.
  Packed,
  /// One element of a container, or one entry of a map.
  Element,
  /// One element of a container, which is null.
  NullElement,
}

/// The wire type of one element of a stream. A container is written as `LengthDelimited` there, so
/// that `Packed` under a container's tag is always the whole field.
#[inline]
pub(super) const fn stream_wire(element: Option<WireType>) -> Option<WireType> {
  match element {
    Some(WireType::Packed) => Some(WireType::LengthDelimited),
    other => other,
  }
}

/// What the record behind `key` is under a tag whose value is written as `value`, and one element of
/// it, if it has any, as `element`.
///
/// A null element is one under every tag. Whoever reads the field takes it or refuses it.
#[inline]
fn form(
  key: Key,
  (value, form): (Option<WireType>, Form),
  element: Option<WireType>,
) -> Option<Form> {
  let wire_type = key.wire_type();
  if wire_type == WireType::Extended {
    return (key.code() == NULL_ELEMENT).then_some(Form::NullElement);
  }
  if Some(wire_type) == value {
    return Some(form);
  }
  (Some(wire_type) == element).then_some(Form::Element)
}

/// What a record is to a list or a set, whose element has the marker `M` behind an identifier of its
/// own. `None`: unknown.
#[inline]
pub fn list_form<M: Wire<Groto>>(key: Key) -> Option<Form> {
  let packed = (Some(WireType::Packed), Form::Packed);
  form(key, packed, stream_wire(M::WIRE_TYPE))
}

/// What a record is to a map. `None`: unknown.
#[inline]
pub fn map_form(key: Key) -> Option<Form> {
  let packed = (Some(WireType::Packed), Form::Packed);
  form(key, packed, Some(WireType::LengthDelimited))
}

/// What a record is to a field with one value, by the type of the field, which can be a type
/// parameter. `None`: unknown.
///
/// Where a container fills the parameter, an element of it is no unknown record, but one that
/// [`one_value`] refuses. If it were skipped, the container would be gone without an error.
#[inline]
pub fn value_form<T: Encodable<Groto> + ?Sized>(key: Key) -> Option<Form> {
  let value = <<T as Encodable<Groto>>::Value as Wire<Groto>>::WIRE_TYPE;
  form(
    key,
    (value, Form::Value),
    stream_wire(<T as Encodable<Groto>>::STREAM_ELEMENT),
  )
}

/// What a record is to a field with one value, by the marker that a label names. `None`: unknown.
#[inline]
pub fn leaf_form<M: Wire<Groto>>(key: Key) -> Option<Form> {
  form(key, (M::WIRE_TYPE, Form::Value), None)
}

/// Whether a record of this form may stand under a field with one value: [`Form::Value`] alone may.
/// `at` is where the record begins.
///
/// # Errors
///
/// [`UnexpectedNullElement`](DecodeErrorKind::UnexpectedNullElement) for a null element, and
/// [`UnexpectedElement`](DecodeErrorKind::UnexpectedElement) for each other form.
#[inline]
pub const fn one_value(form: Form, at: usize) -> Result<(), DecodeError> {
  let kind = match form {
    Form::Value => return Ok(()),
    Form::NullElement => DecodeErrorKind::UnexpectedNullElement,
    Form::Packed | Form::Element => DecodeErrorKind::UnexpectedElement,
  };
  Err(DecodeError::new(kind, at))
}

/// Which fields of one message were read: a bit for each, by its place among the fields, from 0 on.
#[derive(Debug, Clone, Copy)]
pub struct Seen<const WORDS: usize>([u64; WORDS]);

impl<const WORDS: usize> Seen<WORDS> {
  /// None of them.
  #[inline]
  pub const fn new() -> Self {
    Self([0; WORDS])
  }

  /// For a leaf. The second time it is an error under [`Refuse`](DuplicateFieldPolicy::Refuse), and
  /// otherwise the later value takes the place of the first. `at` is where the record begins.
  ///
  /// # Errors
  ///
  /// [`DuplicateField`](DecodeErrorKind::DuplicateField) at `at`.
  ///
  /// # Panics
  ///
  /// When there is no bit for this place: there are 64 in each word.
  #[inline]
  pub fn once(
    &mut self,
    place: usize,
    at: usize,
    cx: &DecodeCx<'_, Groto>,
  ) -> Result<(), DecodeError> {
    self.once_or_merged(place, at, true, cx)
  }

  /// For one value that is no leaf: a message, or what fills a type parameter. [`read_one`] reads it.
  ///
  /// `merges` says whether the shape can do with a second value what
  /// [`ProtobufMerge`](DuplicateFieldPolicy::ProtobufMerge) asks. One that borrows keeps one body, and
  /// cannot read a second message into the first. There that policy refuses the record, as
  /// [`Refuse`](DuplicateFieldPolicy::Refuse) does.
  ///
  /// # Errors
  ///
  /// As for [`once`](Self::once).
  ///
  /// # Panics
  ///
  /// As [`once`](Self::once) does.
  #[inline]
  pub fn once_or_merged(
    &mut self,
    place: usize,
    at: usize,
    merges: bool,
    cx: &DecodeCx<'_, Groto>,
  ) -> Result<(), DecodeError> {
    let word = &mut self.0[place / 64];
    let bit = 1_u64 << (place % 64);
    if *word & bit != 0 {
      let refused = match policy(cx) {
        DuplicateFieldPolicy::Refuse => true,
        DuplicateFieldPolicy::LastWins => false,
        DuplicateFieldPolicy::ProtobufMerge => !merges,
      };
      if refused {
        return Err(DecodeError::new(DecodeErrorKind::DuplicateField, at));
      }
    }
    *word |= bit;
    Ok(())
  }
}

/// Reads one value that is no leaf into its `slot`. Where an earlier one stands there,
/// [`ProtobufMerge`](DuplicateFieldPolicy::ProtobufMerge) reads the record into that. Otherwise the
/// later one takes the place. [`Seen::once_or_merged`] has asked before whether it may.
///
/// # Errors
///
/// Those of [`Decode::decode`] and [`Decode::merge`].
pub fn read_one<'de, M, T>(
  slot: &mut Option<T>,
  r: &mut Reader<'de>,
  cx: &mut DecodeCx<'_, Groto>,
) -> Result<(), DecodeError>
where
  M: Wire<Groto>,
  T: Decode<'de, Groto, M>,
{
  *slot = Some(match slot.take() {
    Some(old) if policy(cx) == DuplicateFieldPolicy::ProtobufMerge => old.merge(r, cx)?,
    _ => T::decode(r, cx)?,
  });
  Ok(())
}

/// As [`read_one`], for what `sel` wants of the value.
///
/// # Errors
///
/// Those of [`PartialDecode::partial_decode`] and [`PartialDecode::partial_merge`].
pub fn read_one_through<'de, M, T>(
  slot: &mut Option<T>,
  sel: &M::Selector,
  r: &mut Reader<'de>,
  cx: &mut DecodeCx<'_, Groto>,
) -> Result<(), DecodeError>
where
  M: Wire<Groto>,
  T: PartialDecode<'de, Groto, M>,
{
  *slot = Some(match slot.take() {
    Some(old) if policy(cx) == DuplicateFieldPolicy::ProtobufMerge => {
      old.partial_merge(r, sel, cx)?
    }
    _ => T::partial_decode(r, sel, cx)?,
  });
  Ok(())
}

/// None of them.
impl<const WORDS: usize> Default for Seen<WORDS> {
  #[inline]
  fn default() -> Self {
    Self::new()
  }
}

/// One container field, while its message is read.
///
/// One message has a container either as one packed record or as any number of elements. What becomes
/// of anything else is a matter of the [policy](DuplicateFieldPolicy):
///
/// | Seen before | A packed record comes | An element comes |
/// |---|---|---|
/// | nothing | it is taken | it is taken |
/// | a packed record | `Refuse`: `DuplicateField`. `LastWins`: it takes the place. `ProtobufMerge`: it is added | `Refuse`: `MixedDelivery`. `LastWins`: the container starts again with it. `ProtobufMerge`: it is added |
/// | elements | `Refuse`: `MixedDelivery`. `LastWins`: it takes the place. `ProtobufMerge`: it is added | it is added |
#[derive(Debug)]
pub struct Fill<'de, C> {
  container: Option<C>,
  /// `Packed` or `Element`: what the last record of the field was.
  last: Option<Form>,
  /// The reader in front of the first record that `container` holds something of.
  first: Option<Reader<'de>>,
}

impl<'de, C> Fill<'de, C> {
  /// No record has come.
  #[inline]
  pub const fn new() -> Self {
    Self {
      container: None,
      last: None,
      first: None,
    }
  }

  /// Goes on with what an earlier body of the same message gave, when a second one is read into it.
  /// See [`merge_body`](super::DecodeBody::merge_body).
  ///
  /// Every record adds up there, as [`ProtobufMerge`](DuplicateFieldPolicy::ProtobufMerge) says. Without
  /// a heap a view of numbers cannot, and refuses each as
  /// [`MixedDelivery`](DecodeErrorKind::MixedDelivery).
  #[inline]
  pub fn resume(container: Option<C>) -> Self {
    Self {
      last: container.is_some().then_some(Form::Packed),
      container,
      first: None,
    }
  }

  /// One record of the field, which has this `form`.
  ///
  /// `before` is the reader as it stood in front of the identifier, and `r` stands behind it. `whole`
  /// reads a packed record, `one` an element, and `null` makes a null one, as
  /// [`Decode::null`](crate::codec::Decode::null) does.
  ///
  /// First it is asked whether such a record may stand here, then whether the policy takes it, then
  /// whether its frame is right, and the memory last. So a record that the policy refuses is not read,
  /// and [`MemoryLimit`](DecodeErrorKind::MemoryLimit) is named only when nothing else is wrong yet.
  ///
  /// # Errors
  ///
  /// - [`UnexpectedNullElement`](DecodeErrorKind::UnexpectedNullElement) for a null element where
  ///   `ids` know no null, or `null` answers `None`, and [`DuplicateField`](DecodeErrorKind::DuplicateField) and
  ///   [`MixedDelivery`](DecodeErrorKind::MixedDelivery) by the policy, each at the start of the record;
  /// - [`InvalidExtension`](DecodeErrorKind::InvalidExtension) for a null element with a length;
  /// - those of `whole`, `one`, `null` and [`Grow`].
  #[allow(
    clippy::too_many_arguments,
    reason = "generated code calls it, and the three functions are what a field differs in"
  )]
  pub fn record<E>(
    &mut self,
    form: Form,
    ids: &StreamIds,
    before: &Reader<'de>,
    r: &mut Reader<'de>,
    cx: &mut DecodeCx<'_, Groto>,
    whole: impl FnOnce(&mut Reader<'de>, &mut DecodeCx<'_, Groto>) -> Result<C, DecodeError>,
    one: impl FnOnce(&mut Reader<'de>, &mut DecodeCx<'_, Groto>) -> Result<E, DecodeError>,
    null: impl FnOnce(usize, &mut DecodeCx<'_, Groto>) -> Result<Option<E>, DecodeError>,
  ) -> Result<(), DecodeError>
  where
    C: Grow<'de, Groto, E>,
  {
    let at = before.offset();
    let refused = |kind| DecodeError::new(kind, at);
    let null_element = form == Form::NullElement;
    if null_element && !ids.nullable() {
      return Err(refused(DecodeErrorKind::UnexpectedNullElement));
    }

    let form = match form {
      Form::Value | Form::Packed => Form::Packed,
      Form::Element | Form::NullElement => Form::Element,
    };
    let starts = match (self.last, policy(cx)) {
      (None, _) => true,
      (Some(Form::Element), _) if form == Form::Element => false,
      (Some(last), DuplicateFieldPolicy::Refuse) => {
        return Err(refused(if last == form {
          DecodeErrorKind::DuplicateField
        } else {
          DecodeErrorKind::MixedDelivery
        }));
      }
      (Some(_), DuplicateFieldPolicy::LastWins) => true,
      (Some(_), DuplicateFieldPolicy::ProtobufMerge) => false,
    };
    self.last = Some(form);
    if starts {
      // A container that walks its records walks from the first one, so this one has to be the first.
      self.first = Some(before.clone());
      self.container = None;
    }

    if form == Form::Packed {
      let more = whole(r, cx)?;
      let record = self.stretch(ids, r);
      self.container = Some(match self.container.take() {
        Some(container) => container.join(more, at, record, cx)?,
        None => more,
      });
      return Ok(());
    }
    let item = if null_element {
      // Its frame first, and then what it takes in memory.
      r.skip(Key::new(ids.null().identifier(), NULL_ELEMENT))?;
      null(at, cx)?.ok_or(refused(DecodeErrorKind::UnexpectedNullElement))?
    } else {
      one(r, cx)?
    };
    let record = self.stretch(ids, r);
    C::grow(&mut self.container, item, at, record, cx)
  }

  /// The records of the field up to `r`, which stands behind the last of them.
  #[inline]
  fn stretch(&self, ids: &StreamIds, r: &Reader<'de>) -> Record<'de> {
    let stretch = match &self.first {
      Some(first) => r.since(first),
      None => &[],
    };
    Record::new(stretch, ids.element().identifier(), ids.zigzag())
  }

  /// The container, or `None` when no record of it came.
  #[inline]
  pub fn finish(self) -> Option<C> {
    self.container
  }
}

/// No record has come.
impl<C> Default for Fill<'_, C> {
  #[inline]
  fn default() -> Self {
    Self::new()
  }
}

#[inline]
fn policy(cx: &DecodeCx<'_, Groto>) -> DuplicateFieldPolicy {
  cx.context().common().duplicates()
}

#[cfg(test)]
mod tests;
