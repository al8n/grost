//! One field of a message: what stands in front of its value, and what a record under its tag is.
//!
//! The derive calls it, and the two are released in one step. So it can change in any release.

use core::fmt;

use vitrina::Presence;

use super::{
  Groto, Key, NULL, NULL_ELEMENT, Out, Reader, Record, SingleOf, ValueOf, WireType, identifier,
  read_entry, stream::StreamIds,
};
use crate::{
  alloc::Global,
  codec::{Decode, Grow, ItemWriter, PartialDecode, PartialEncode, Select, Whole},
  context::{DecodeCx, DuplicateFieldPolicy, SizeCx, WriteCx},
  error::{DecodeError, DecodeErrorKind, EncodeError},
  marker::{Marker, Wire},
  selector::{Place, Want},
  shape::{Encodable, Never, Selectable, Shape},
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

  /// The whole record that clears a field (`Extended` with code [`NULL`] and length 0).
  ///
  /// # Panics
  ///
  /// For a tag that is out of range. In a constant that is a compile error.
  pub const fn null(tag: u32) -> Self {
    Self::record(tag, WireType::Extended).varint(NULL).varint(0)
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
pub(super) fn len_through<M, T>(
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
    Want::None => 0,
    Want::All => len::<M, T, _>(head, value, &Whole, cx),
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
pub(super) fn put_through<M, T>(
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
    Want::None => Ok(()),
    Want::All => put::<M, T, _>(head, value, &Whole, out, cx),
    Want::Part(part) => put::<M, T, _>(head, value, &Select(part), out, cx),
  }
}

/// How many bytes [`put_presence`] writes.
pub fn len_presence<M, T, W>(
  head: &Head,
  null: &Head,
  value: Presence<&T>,
  how: &W,
  cx: &mut SizeCx<'_, Groto>,
) -> usize
where
  M: Wire<Groto>,
  T: ?Sized,
  W: ItemWriter<Groto, M, T>,
{
  const {
    assert!(
      !M::NULLABLE,
      "a presence field's inner marker may not be null"
    )
  }
  match value {
    Presence::Absent => 0,
    Presence::Null => null.as_bytes().len(),
    Presence::Value(value) => len::<M, T, W>(head, Some(value), how, cx),
  }
}

/// Writes a field with three states: nothing for [`Absent`](Presence::Absent), `null` for
/// [`Null`](Presence::Null), and the value's record for [`Value`](Presence::Value).
///
/// # Errors
///
/// Those of the writer and of `how`.
pub fn put_presence<M, T, W>(
  head: &Head,
  null: &Head,
  value: Presence<&T>,
  how: &W,
  out: &mut Out<'_>,
  cx: &mut WriteCx<'_, Groto>,
) -> Result<(), EncodeError>
where
  M: Wire<Groto>,
  T: ?Sized,
  W: ItemWriter<Groto, M, T>,
{
  const {
    assert!(
      !M::NULLABLE,
      "a presence field's inner marker may not be null"
    )
  }
  match value {
    Presence::Absent => Ok(()),
    Presence::Null => out.put(null.as_bytes()),
    Presence::Value(value) => put::<M, T, W>(head, Some(value), how, out, cx),
  }
}

/// How many bytes [`put_presence_through`] writes.
pub(super) fn len_presence_through<M, T>(
  head: &Head,
  null: &Head,
  value: Presence<&T>,
  want: Want<'_, M::Selector>,
  cx: &mut SizeCx<'_, Groto>,
) -> usize
where
  M: Wire<Groto>,
  T: PartialEncode<Groto, M> + ?Sized,
{
  match want {
    Want::None => 0,
    Want::All => len_presence::<M, T, _>(head, null, value, &Whole, cx),
    Want::Part(part) => len_presence::<M, T, _>(head, null, value, &Select(part), cx),
  }
}

/// Writes what is wanted of a three-state field. Where `want` is nothing, nothing is written,
/// even for [`Presence::Null`].
///
/// # Errors
///
/// Those of the writer and of the codec of `T`.
pub(super) fn put_presence_through<M, T>(
  head: &Head,
  null: &Head,
  value: Presence<&T>,
  want: Want<'_, M::Selector>,
  out: &mut Out<'_>,
  cx: &mut WriteCx<'_, Groto>,
) -> Result<(), EncodeError>
where
  M: Wire<Groto>,
  T: PartialEncode<Groto, M> + ?Sized,
{
  match want {
    Want::None => Ok(()),
    Want::All => put_presence::<M, T, _>(head, null, value, &Whole, out, cx),
    Want::Part(part) => put_presence::<M, T, _>(head, null, value, &Select(part), out, cx),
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
  /// Clears a field that may be cleared, or marks an explicit null where a field has a default.
  Null,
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
/// Where a container fills the parameter, an element of it is no unknown record: a field with one
/// value refuses it. If it were skipped, the container would be gone without an error.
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

/// Adds [`Form::Null`] to a field's forms when `key` is an [`Extended`](WireType::Extended)
/// record with code [`NULL`].
#[inline]
pub fn with_null(key: Key, form: Option<Form>) -> Option<Form> {
  if key.wire_type() == WireType::Extended && key.code() == NULL {
    return Some(Form::Null);
  }
  form
}

/// Whether a record of this form may stand under a field with one value: [`Form::Value`] alone may.
/// `at` is where the record begins.
///
/// # Errors
///
/// [`UnexpectedNull`](DecodeErrorKind::UnexpectedNull) for a `Null` record,
/// [`UnexpectedNullElement`](DecodeErrorKind::UnexpectedNullElement) for a null element, and
/// [`UnexpectedElement`](DecodeErrorKind::UnexpectedElement) for each other form.
#[inline]
const fn one_value(form: Form, at: usize) -> Result<(), DecodeError> {
  let kind = match form {
    Form::Value => return Ok(()),
    Form::Null => DecodeErrorKind::UnexpectedNull,
    Form::NullElement => DecodeErrorKind::UnexpectedNullElement,
    Form::Packed | Form::Element => DecodeErrorKind::UnexpectedElement,
  };
  Err(DecodeError::new(kind, at))
}

/// What a null element is to a message without a type parameter. `tags` are those of all its places, the
/// reserved ones too, and `at` gives the field at a place. `None` for every other record, and where no
/// field has the tag.
///
/// A null element is one under every tag, and then the function that reads the field takes it or refuses
/// it.
#[inline]
pub fn null_element<I>(
  key: Key,
  tags: &[u32],
  at: impl FnOnce(u32) -> Option<I>,
) -> Option<(I, Form)> {
  if key.wire_type() != WireType::Extended || key.code() != NULL_ELEMENT {
    return None;
  }
  let place = tags.binary_search(&key.tag()).ok()?;
  Some((at(u32::try_from(place).ok()?)?, Form::NullElement))
}

/// Reads all records of a message.
///
/// `field_of` says which field a record belongs to, and in which form. Where it says `None` the record is
/// skipped, so a shape that does not want a field lets it say so. `read` gets each record of a field, and
/// hands it to one of the functions of [`Incoming`], each of which reads it to its end.
///
/// `WORDS` is the number of places in the message, divided by 64 and rounded up. With fewer it does not
/// compile.
///
/// # Errors
///
/// Those of the reader, and of `read`.
#[inline]
pub fn read_fields<'de, const WORDS: usize, I: Place, A>(
  r: &mut Reader<'de>,
  cx: &mut DecodeCx<'_, Groto, A>,
  field_of: impl Fn(Key) -> Option<(I, Form)>,
  mut read: impl FnMut(I, Incoming<'_, 'de, '_, A>) -> Result<Taken, DecodeError>,
) -> Result<(), DecodeError> {
  const {
    assert!(
      I::PLACES.div_ceil(64) as usize <= WORDS,
      "a place of the message has no bit in so many words"
    )
  }
  let start = r.clone();
  let mut elements = [0; WORDS];
  loop {
    let before = r.clone();
    let Some(key) = r.key()? else {
      return Ok(());
    };
    match field_of(key) {
      Some((field, form)) => {
        let record = Incoming {
          key,
          form,
          place: field.into(),
          elements: &mut elements,
          start: &start,
          before: &before,
          r: &mut *r,
          cx: &mut *cx,
        };
        let Taken(()) = read(field, record)?;
      }
      None => r.skip(key)?,
    }
  }
}

/// That a record was read to its end, or passed over. Only the functions of [`Incoming`] give one.
///
/// So nobody answers for a record that he left where it stands, whose value would then be read as the
/// records behind it.
#[derive(Debug)]
pub struct Taken(());

/// One record of a field that is wanted. Its identifier is read already.
///
/// Each function puts what it reads into the field's `slot`, which is empty until a record came. So the
/// slot says whether this is a second one, and nothing is noted beside it. What an earlier body of the
/// same message gave stands in the slot too, and is asked about in the same way.
///
/// Each asks in this order: may such a record stand here, may the field come again, is its frame right,
/// and is there memory. So a record that the [policy](DuplicateFieldPolicy) refuses is not read. The first
/// two are named where the record begins.
///
/// What becomes of a second record is a matter of the policy. For one value:
///
/// | `Refuse` | `LastWins` | `ProtobufMerge` |
/// |---|---|---|
/// | [`DuplicateField`](DecodeErrorKind::DuplicateField) | it takes the place | it is read into the first one by [`Decode::merge`]. A borrowed shape refuses it, as `Refuse` does, unless it [takes the place](Marker::MERGES) anyway |
///
/// A message has a container either as one packed record or as any number of elements:
///
/// | There is | A packed record comes | An element comes |
/// |---|---|---|
/// | nothing | it is taken | it is taken |
/// | a packed record | `Refuse`: `DuplicateField`. `LastWins`: it takes the place. `ProtobufMerge`: it is added | `Refuse`: `MixedDelivery`. `LastWins`: the container starts again with it. `ProtobufMerge`: it is added |
/// | elements | `Refuse`: `MixedDelivery`. `LastWins`: it takes the place. `ProtobufMerge`: it is added | it is added |
pub struct Incoming<'r, 'de, 'c, A = Global> {
  key: Key,
  form: Form,
  place: u32,
  /// One bit for each place: whether the last record of that field was one element of a container.
  elements: &'r mut [u64],
  /// The reader where the message begins, and where this record does.
  start: &'r Reader<'de>,
  before: &'r Reader<'de>,
  r: &'r mut Reader<'de>,
  cx: &'r mut DecodeCx<'c, Groto, A>,
}

/// Which record it is, and of which field.
impl<A> fmt::Debug for Incoming<'_, '_, '_, A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Incoming")
      .field("key", &self.key)
      .field("form", &self.form)
      .field("place", &self.place)
      .finish_non_exhaustive()
  }
}

impl<'de, A> Incoming<'_, 'de, '_, A> {
  /// One value, written as `M`.
  ///
  /// # Errors
  ///
  /// [`UnexpectedElement`](DecodeErrorKind::UnexpectedElement) and
  /// [`UnexpectedNullElement`](DecodeErrorKind::UnexpectedNullElement) for another form,
  /// [`DuplicateField`](DecodeErrorKind::DuplicateField), and those of the codec.
  pub fn value<M, T>(mut self, slot: &mut Option<T>) -> Result<Taken, DecodeError>
  where
    M: Wire<Groto>,
    T: Decode<'de, Groto, M, A>,
  {
    self.one(slot, M::MERGES, T::decode, T::merge)
  }

  /// What `want` wants of one value. Where that is nothing, the record is passed over.
  ///
  /// # Errors
  ///
  /// As for [`value`](Self::value).
  pub fn value_through<M, T>(
    mut self,
    slot: &mut Option<T>,
    want: Want<'_, M::Selector>,
  ) -> Result<Taken, DecodeError>
  where
    M: Wire<Groto>,
    T: PartialDecode<'de, Groto, M, A>,
  {
    let read = want.through(|part| {
      self.one(
        slot,
        M::MERGES,
        |r, cx| T::partial_decode(r, part, cx),
        |old, r, cx| old.partial_merge(r, part, cx),
      )
    });
    read.unwrap_or_else(|| self.skip())
  }

  /// One value of a borrowed shape. None of these can read a second value into the first. So where the
  /// policy asks for that, the record is refused, unless a second value takes the place of the first
  /// anyway.
  ///
  /// # Errors
  ///
  /// As for [`value`](Self::value).
  pub fn value_ref<T>(mut self, slot: &mut Option<T::Ref<'de>>) -> Result<Taken, DecodeError>
  where
    T: Shape<Groto, A> + 'de,
  {
    self.one_lent(slot, <SingleOf<T>>::MERGES, T::decode_ref)
  }

  /// What `want` wants of one value of a borrowed shape. Where that is nothing, the record is passed
  /// over.
  ///
  /// # Errors
  ///
  /// As for [`value`](Self::value).
  pub fn value_ref_through<T>(
    mut self,
    slot: &mut Option<T::PartialRefValue<'de>>,
    want: Want<'_, T::Selector>,
  ) -> Result<Taken, DecodeError>
  where
    T: Shape<Groto, A> + 'de,
  {
    let read = want.through(|part| {
      self.one_lent(slot, <ValueOf<T>>::MERGES, |r, cx| {
        T::decode_partial_ref(r, part, cx)
      })
    });
    read.unwrap_or_else(|| self.skip())
  }

  /// What `want` wants of one value of a borrowed shape, under the marker `M`. For a field whose
  /// selector lies in another allocator than the value.
  ///
  /// # Errors
  ///
  /// As for [`value`](Self::value).
  pub fn value_ref_as<M, T>(
    mut self,
    slot: &mut Option<T>,
    want: Want<'_, M::Selector>,
  ) -> Result<Taken, DecodeError>
  where
    M: Wire<Groto>,
    T: PartialDecode<'de, Groto, M, A>,
  {
    let read =
      want.through(|part| self.one_lent(slot, M::MERGES, |r, cx| T::partial_decode(r, part, cx)));
    read.unwrap_or_else(|| self.skip())
  }

  /// A list or a set. A packed record of it is written as `MC`, and an element behind an identifier of
  /// its own as `M`.
  ///
  /// # Errors
  ///
  /// [`UnexpectedNullElement`](DecodeErrorKind::UnexpectedNullElement) where the elements have no null,
  /// [`DuplicateField`](DecodeErrorKind::DuplicateField) and
  /// [`MixedDelivery`](DecodeErrorKind::MixedDelivery), and those of the codecs and of [`Grow`].
  pub fn list<MC, M, C, E>(
    mut self,
    ids: &StreamIds,
    slot: &mut Option<C>,
  ) -> Result<Taken, DecodeError>
  where
    MC: Wire<Groto>,
    M: Wire<Groto>,
    C: Decode<'de, Groto, MC, A> + Grow<'de, Groto, E, A>,
    E: Decode<'de, Groto, M, A>,
  {
    self.container(ids, slot, C::decode, E::decode, E::null)
  }

  /// What `want` wants of each element of a list. Where that is nothing, the record is passed over.
  ///
  /// # Errors
  ///
  /// As for [`list`](Self::list).
  pub fn list_through<MC, M, C, E>(
    mut self,
    ids: &StreamIds,
    slot: &mut Option<C>,
    want: Want<'_, M::Selector>,
  ) -> Result<Taken, DecodeError>
  where
    MC: Wire<Groto, Selector = M::Selector>,
    M: Wire<Groto>,
    C: PartialDecode<'de, Groto, MC, A> + Grow<'de, Groto, E, A>,
    E: PartialDecode<'de, Groto, M, A>,
  {
    let read = want.through(|part| {
      self.container(
        ids,
        slot,
        |r, cx| C::partial_decode(r, part, cx),
        |r, cx| E::partial_decode(r, part, cx),
        E::null,
      )
    });
    read.unwrap_or_else(|| self.skip())
  }

  /// A list or a set of a borrowed shape. `C` is the container that owns, and `E` its element.
  ///
  /// # Errors
  ///
  /// As for [`list`](Self::list).
  pub fn list_ref<C, E>(
    mut self,
    ids: &StreamIds,
    slot: &mut Option<C::Ref<'de>>,
  ) -> Result<Taken, DecodeError>
  where
    C: Shape<Groto, A> + 'de,
    E: Shape<Groto, A> + 'de,
    C::Ref<'de>: Grow<'de, Groto, E::Ref<'de>, A>,
  {
    self.container(ids, slot, C::decode_ref, E::decode_ref, E::null_ref)
  }

  /// What `want` wants of each element of a list of a borrowed shape. Where that is nothing, the record is
  /// passed over.
  ///
  /// # Errors
  ///
  /// As for [`list`](Self::list).
  pub fn list_ref_through<C, E>(
    mut self,
    ids: &StreamIds,
    slot: &mut Option<C::PartialRefValue<'de>>,
    want: Want<'_, E::Selector>,
  ) -> Result<Taken, DecodeError>
  where
    C: Shape<Groto, A> + Selectable<Selector = <E as Selectable>::Selector> + 'de,
    E: Shape<Groto, A> + 'de,
    C::PartialRefValue<'de>: Grow<'de, Groto, E::PartialRef<'de>, A>,
  {
    let read = want.through(|part| {
      self.container(
        ids,
        slot,
        |r, cx| C::decode_partial_ref(r, part, cx),
        |r, cx| E::decode_partial_ref_single(r, part, cx),
        E::null_partial_ref,
      )
    });
    read.unwrap_or_else(|| self.skip())
  }

  /// A map. A packed record of it is written as `MC`, and in an entry of its own the key as `KM` and the
  /// value as `VM`.
  ///
  /// # Errors
  ///
  /// As for [`list`](Self::list), and those of [`read_entry`].
  pub fn map<MC, KM, VM, C, K, V>(
    mut self,
    ids: &StreamIds,
    slot: &mut Option<C>,
  ) -> Result<Taken, DecodeError>
  where
    MC: Wire<Groto>,
    KM: Wire<Groto>,
    VM: Wire<Groto>,
    C: Decode<'de, Groto, MC, A> + Grow<'de, Groto, (K, V), A>,
    K: Decode<'de, Groto, KM, A>,
    V: Decode<'de, Groto, VM, A>,
  {
    let entry = |r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto, A>| {
      read_entry::<KM, VM, K, V, _>(r, cx, K::decode, V::decode, V::null)
    };
    self.container(ids, slot, C::decode, entry, no_entry_is_null)
  }

  /// What `want` wants of each value of a map. Where that is nothing, the record is passed over. A key is
  /// read whole.
  ///
  /// # Errors
  ///
  /// As for [`map`](Self::map).
  pub fn map_through<MC, KM, VM, C, K, V>(
    mut self,
    ids: &StreamIds,
    slot: &mut Option<C>,
    want: Want<'_, VM::Selector>,
  ) -> Result<Taken, DecodeError>
  where
    MC: Wire<Groto, Selector = VM::Selector>,
    KM: Wire<Groto>,
    VM: Wire<Groto>,
    C: PartialDecode<'de, Groto, MC, A> + Grow<'de, Groto, (K, V), A>,
    K: Decode<'de, Groto, KM, A>,
    V: PartialDecode<'de, Groto, VM, A>,
  {
    let read = want.through(|part| {
      let entry = |r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto, A>| {
        let value =
          |r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto, A>| V::partial_decode(r, part, cx);
        read_entry::<KM, VM, K, V, _>(r, cx, K::decode, value, V::null)
      };
      let whole =
        |r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto, A>| C::partial_decode(r, part, cx);
      self.container(ids, slot, whole, entry, no_entry_is_null)
    });
    read.unwrap_or_else(|| self.skip())
  }

  /// A map of a borrowed shape. `C` is the map that owns, and `K` and `V` are its key and its value.
  ///
  /// # Errors
  ///
  /// As for [`map`](Self::map).
  pub fn map_ref<C, K, V>(
    mut self,
    ids: &StreamIds,
    slot: &mut Option<C::Ref<'de>>,
  ) -> Result<Taken, DecodeError>
  where
    C: Shape<Groto, A> + 'de,
    K: Shape<Groto, A> + 'de,
    V: Shape<Groto, A> + 'de,
    C::Ref<'de>: Grow<'de, Groto, (K::Ref<'de>, V::Ref<'de>), A>,
  {
    let entry = |r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto, A>| {
      read_entry::<SingleOf<K>, SingleOf<V>, _, _, _>(
        r,
        cx,
        K::decode_ref,
        V::decode_ref,
        V::null_ref,
      )
    };
    self.container(ids, slot, C::decode_ref, entry, no_entry_is_null)
  }

  /// What `want` wants of each value of a map of a borrowed shape. Where that is nothing, the record is
  /// passed over. A key is read whole.
  ///
  /// # Errors
  ///
  /// As for [`map`](Self::map).
  pub fn map_ref_through<C, K, V>(
    mut self,
    ids: &StreamIds,
    slot: &mut Option<C::PartialRefValue<'de>>,
    want: Want<'_, V::Selector>,
  ) -> Result<Taken, DecodeError>
  where
    C: Shape<Groto, A> + Selectable<Selector = <V as Selectable>::Selector> + 'de,
    K: Shape<Groto, A> + 'de,
    V: Shape<Groto, A> + 'de,
    C::PartialRefValue<'de>: Grow<'de, Groto, (K::Ref<'de>, V::PartialRef<'de>), A>,
  {
    let read = want.through(|part| {
      let entry = |r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto, A>| {
        read_entry::<SingleOf<K>, SingleOf<V>, _, _, _>(
          r,
          cx,
          K::decode_ref,
          |r, cx| V::decode_partial_ref_single(r, part, cx),
          V::null_partial_ref,
        )
      };
      let whole =
        |r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto, A>| C::decode_partial_ref(r, part, cx);
      self.container(ids, slot, whole, entry, no_entry_is_null)
    });
    read.unwrap_or_else(|| self.skip())
  }

  /// One value of a three-state field, written as `M`. A [`Form::Null`] record clears the slot to
  /// [`Presence::Null`].
  ///
  /// # Errors
  ///
  /// [`InvalidExtension`](DecodeErrorKind::InvalidExtension) for a `Null` record with a non-zero
  /// length, [`DuplicateField`](DecodeErrorKind::DuplicateField), and as for [`value`](Self::value).
  pub fn presence_value<M, T>(mut self, slot: &mut Presence<T>) -> Result<Taken, DecodeError>
  where
    M: Wire<Groto>,
    T: Decode<'de, Groto, M, A>,
  {
    const {
      assert!(
        !M::NULLABLE,
        "a presence field's inner marker may not be null"
      )
    }
    self.presence_one(slot, M::MERGES, T::decode, T::merge)
  }

  /// What `want` wants of one value of a three-state field. Where that is nothing, the record is
  /// passed over.
  ///
  /// # Errors
  ///
  /// As for [`presence_value`](Self::presence_value).
  pub fn presence_value_through<M, T>(
    mut self,
    slot: &mut Presence<T>,
    want: Want<'_, M::Selector>,
  ) -> Result<Taken, DecodeError>
  where
    M: Wire<Groto>,
    T: PartialDecode<'de, Groto, M, A>,
  {
    const {
      assert!(
        !M::NULLABLE,
        "a presence field's inner marker may not be null"
      )
    }
    let read = want.through(|part| {
      self.presence_one(
        slot,
        M::MERGES,
        |r, cx| T::partial_decode(r, part, cx),
        |old, r, cx| old.partial_merge(r, part, cx),
      )
    });
    read.unwrap_or_else(|| self.skip())
  }

  /// One value of a three-state field of a borrowed shape.
  ///
  /// # Errors
  ///
  /// As for [`presence_value`](Self::presence_value).
  pub fn presence_value_ref<T>(
    mut self,
    slot: &mut Presence<T::Ref<'de>>,
  ) -> Result<Taken, DecodeError>
  where
    T: Shape<Groto, A> + Selectable<Null = Never> + 'de,
  {
    self.presence_one_lent(slot, <SingleOf<T>>::MERGES, T::decode_ref)
  }

  /// What `want` wants of one value of a three-state field of a borrowed shape. Where that is
  /// nothing, the record is passed over.
  ///
  /// # Errors
  ///
  /// As for [`presence_value`](Self::presence_value).
  pub fn presence_value_ref_through<T>(
    mut self,
    slot: &mut Presence<T::PartialRefValue<'de>>,
    want: Want<'_, T::Selector>,
  ) -> Result<Taken, DecodeError>
  where
    T: Shape<Groto, A> + Selectable<Null = Never> + 'de,
  {
    let read = want.through(|part| {
      self.presence_one_lent(slot, <ValueOf<T>>::MERGES, |r, cx| {
        T::decode_partial_ref(r, part, cx)
      })
    });
    read.unwrap_or_else(|| self.skip())
  }

  /// What `want` wants of one value of a three-state field of a borrowed shape, under the marker
  /// `M`.
  ///
  /// # Errors
  ///
  /// As for [`presence_value`](Self::presence_value).
  pub fn presence_value_ref_as<M, T>(
    mut self,
    slot: &mut Presence<T>,
    want: Want<'_, M::Selector>,
  ) -> Result<Taken, DecodeError>
  where
    M: Wire<Groto>,
    T: PartialDecode<'de, Groto, M, A>,
  {
    const {
      assert!(
        !M::NULLABLE,
        "a presence field's inner marker may not be null"
      )
    }
    let read = want.through(|part| {
      self.presence_one_lent(slot, M::MERGES, |r, cx| T::partial_decode(r, part, cx))
    });
    read.unwrap_or_else(|| self.skip())
  }

  /// A three-state list or set. A [`Form::Null`] record clears the field, while a
  /// [`Form::NullElement`] record appends a null element when `ids` allows one.
  ///
  /// # Errors
  ///
  /// As for [`list`](Self::list) and [`presence_value`](Self::presence_value).
  pub fn presence_list<MC, M, C, E>(
    mut self,
    ids: &StreamIds,
    slot: &mut Presence<C>,
  ) -> Result<Taken, DecodeError>
  where
    MC: Wire<Groto>,
    M: Wire<Groto>,
    C: Decode<'de, Groto, MC, A> + Grow<'de, Groto, E, A>,
    E: Decode<'de, Groto, M, A>,
  {
    const {
      assert!(
        !MC::NULLABLE,
        "a presence field's inner marker may not be null"
      )
    }
    self.presence_container(ids, slot, C::decode, E::decode, E::null)
  }

  /// What `want` wants of each element of a three-state list. Where that is nothing, the record is
  /// passed over.
  ///
  /// # Errors
  ///
  /// As for [`presence_list`](Self::presence_list).
  pub fn presence_list_through<MC, M, C, E>(
    mut self,
    ids: &StreamIds,
    slot: &mut Presence<C>,
    want: Want<'_, M::Selector>,
  ) -> Result<Taken, DecodeError>
  where
    MC: Wire<Groto, Selector = M::Selector>,
    M: Wire<Groto>,
    C: PartialDecode<'de, Groto, MC, A> + Grow<'de, Groto, E, A>,
    E: PartialDecode<'de, Groto, M, A>,
  {
    const {
      assert!(
        !MC::NULLABLE,
        "a presence field's inner marker may not be null"
      )
    }
    let read = want.through(|part| {
      self.presence_container(
        ids,
        slot,
        |r, cx| C::partial_decode(r, part, cx),
        |r, cx| E::partial_decode(r, part, cx),
        E::null,
      )
    });
    read.unwrap_or_else(|| self.skip())
  }

  /// A three-state list or set of a borrowed shape.
  ///
  /// # Errors
  ///
  /// As for [`presence_list`](Self::presence_list).
  pub fn presence_list_ref<C, E>(
    mut self,
    ids: &StreamIds,
    slot: &mut Presence<C::Ref<'de>>,
  ) -> Result<Taken, DecodeError>
  where
    C: Shape<Groto, A> + Selectable<Null = Never> + 'de,
    E: Shape<Groto, A> + 'de,
    C::Ref<'de>: Grow<'de, Groto, E::Ref<'de>, A>,
  {
    self.presence_container(ids, slot, C::decode_ref, E::decode_ref, E::null_ref)
  }

  /// What `want` wants of each element of a three-state list of a borrowed shape.
  ///
  /// # Errors
  ///
  /// As for [`presence_list`](Self::presence_list).
  pub fn presence_list_ref_through<C, E>(
    mut self,
    ids: &StreamIds,
    slot: &mut Presence<C::PartialRefValue<'de>>,
    want: Want<'_, E::Selector>,
  ) -> Result<Taken, DecodeError>
  where
    C: Shape<Groto, A>
      + Selectable<Null = Never>
      + Selectable<Selector = <E as Selectable>::Selector>
      + 'de,
    E: Shape<Groto, A> + 'de,
    C::PartialRefValue<'de>: Grow<'de, Groto, E::PartialRef<'de>, A>,
  {
    let read = want.through(|part| {
      self.presence_container(
        ids,
        slot,
        |r, cx| C::decode_partial_ref(r, part, cx),
        |r, cx| E::decode_partial_ref_single(r, part, cx),
        E::null_partial_ref,
      )
    });
    read.unwrap_or_else(|| self.skip())
  }

  /// A three-state map.
  ///
  /// # Errors
  ///
  /// As for [`map`](Self::map) and [`presence_value`](Self::presence_value).
  pub fn presence_map<MC, KM, VM, C, K, V>(
    mut self,
    ids: &StreamIds,
    slot: &mut Presence<C>,
  ) -> Result<Taken, DecodeError>
  where
    MC: Wire<Groto>,
    KM: Wire<Groto>,
    VM: Wire<Groto>,
    C: Decode<'de, Groto, MC, A> + Grow<'de, Groto, (K, V), A>,
    K: Decode<'de, Groto, KM, A>,
    V: Decode<'de, Groto, VM, A>,
  {
    const {
      assert!(
        !MC::NULLABLE,
        "a presence field's inner marker may not be null"
      )
    }
    let entry = |r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto, A>| {
      read_entry::<KM, VM, K, V, _>(r, cx, K::decode, V::decode, V::null)
    };
    self.presence_container(ids, slot, C::decode, entry, no_entry_is_null)
  }

  /// What `want` wants of each value of a three-state map.
  ///
  /// # Errors
  ///
  /// As for [`presence_map`](Self::presence_map).
  pub fn presence_map_through<MC, KM, VM, C, K, V>(
    mut self,
    ids: &StreamIds,
    slot: &mut Presence<C>,
    want: Want<'_, VM::Selector>,
  ) -> Result<Taken, DecodeError>
  where
    MC: Wire<Groto, Selector = VM::Selector>,
    KM: Wire<Groto>,
    VM: Wire<Groto>,
    C: PartialDecode<'de, Groto, MC, A> + Grow<'de, Groto, (K, V), A>,
    K: Decode<'de, Groto, KM, A>,
    V: PartialDecode<'de, Groto, VM, A>,
  {
    const {
      assert!(
        !MC::NULLABLE,
        "a presence field's inner marker may not be null"
      )
    }
    let read = want.through(|part| {
      let entry = |r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto, A>| {
        let value =
          |r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto, A>| V::partial_decode(r, part, cx);
        read_entry::<KM, VM, K, V, _>(r, cx, K::decode, value, V::null)
      };
      let whole =
        |r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto, A>| C::partial_decode(r, part, cx);
      self.presence_container(ids, slot, whole, entry, no_entry_is_null)
    });
    read.unwrap_or_else(|| self.skip())
  }

  /// A three-state map of a borrowed shape.
  ///
  /// # Errors
  ///
  /// As for [`presence_map`](Self::presence_map).
  pub fn presence_map_ref<C, K, V>(
    mut self,
    ids: &StreamIds,
    slot: &mut Presence<C::Ref<'de>>,
  ) -> Result<Taken, DecodeError>
  where
    C: Shape<Groto, A> + Selectable<Null = Never> + 'de,
    K: Shape<Groto, A> + 'de,
    V: Shape<Groto, A> + 'de,
    C::Ref<'de>: Grow<'de, Groto, (K::Ref<'de>, V::Ref<'de>), A>,
  {
    let entry = |r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto, A>| {
      read_entry::<SingleOf<K>, SingleOf<V>, _, _, _>(
        r,
        cx,
        K::decode_ref,
        V::decode_ref,
        V::null_ref,
      )
    };
    self.presence_container(ids, slot, C::decode_ref, entry, no_entry_is_null)
  }

  /// What `want` wants of each value of a three-state map of a borrowed shape.
  ///
  /// # Errors
  ///
  /// As for [`presence_map`](Self::presence_map).
  pub fn presence_map_ref_through<C, K, V>(
    mut self,
    ids: &StreamIds,
    slot: &mut Presence<C::PartialRefValue<'de>>,
    want: Want<'_, V::Selector>,
  ) -> Result<Taken, DecodeError>
  where
    C: Shape<Groto, A>
      + Selectable<Null = Never>
      + Selectable<Selector = <V as Selectable>::Selector>
      + 'de,
    K: Shape<Groto, A> + 'de,
    V: Shape<Groto, A> + 'de,
    C::PartialRefValue<'de>: Grow<'de, Groto, (K::Ref<'de>, V::PartialRef<'de>), A>,
  {
    let read = want.through(|part| {
      let entry = |r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto, A>| {
        read_entry::<SingleOf<K>, SingleOf<V>, _, _, _>(
          r,
          cx,
          K::decode_ref,
          |r, cx| V::decode_partial_ref_single(r, part, cx),
          V::null_partial_ref,
        )
      };
      let whole =
        |r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto, A>| C::decode_partial_ref(r, part, cx);
      self.presence_container(ids, slot, whole, entry, no_entry_is_null)
    });
    read.unwrap_or_else(|| self.skip())
  }

  /// Passes over the record: nobody wants it after all.
  ///
  /// # Errors
  ///
  /// As for [`Reader::skip`].
  #[inline]
  pub fn skip(self) -> Result<Taken, DecodeError> {
    self.r.skip(self.key)?;
    Ok(Taken(()))
  }

  /// One value. `merge` reads a second one into the first, where the policy asks for that and the value
  /// `merges`.
  fn one<T>(
    &mut self,
    slot: &mut Option<T>,
    merges: bool,
    decode: impl FnOnce(&mut Reader<'de>, &mut DecodeCx<'_, Groto, A>) -> Result<T, DecodeError>,
    merge: impl FnOnce(T, &mut Reader<'de>, &mut DecodeCx<'_, Groto, A>) -> Result<T, DecodeError>,
  ) -> Result<Taken, DecodeError> {
    let at = self.before.offset();
    one_value(self.form, at)?;
    let old = match (slot.take(), policy(self.cx)) {
      (Some(_), DuplicateFieldPolicy::Refuse) => {
        return Err(DecodeError::new(DecodeErrorKind::DuplicateField, at));
      }
      (Some(old), DuplicateFieldPolicy::ProtobufMerge) if merges => Some(old),
      _ => None,
    };
    *slot = Some(match old {
      Some(old) => merge(old, self.r, self.cx)?,
      None => decode(self.r, self.cx)?,
    });
    Ok(Taken(()))
  }

  /// One value of a borrowed shape. `merges` says that it would have to add a second one to the first.
  fn one_lent<T>(
    &mut self,
    slot: &mut Option<T>,
    merges: bool,
    decode: impl FnOnce(&mut Reader<'de>, &mut DecodeCx<'_, Groto, A>) -> Result<T, DecodeError>,
  ) -> Result<Taken, DecodeError> {
    let at = self.before.offset();
    one_value(self.form, at)?;
    let refused = match policy(self.cx) {
      DuplicateFieldPolicy::Refuse => true,
      DuplicateFieldPolicy::LastWins => false,
      DuplicateFieldPolicy::ProtobufMerge => merges,
    };
    if slot.is_some() && refused {
      return Err(DecodeError::new(DecodeErrorKind::DuplicateField, at));
    }
    *slot = Some(decode(self.r, self.cx)?);
    Ok(Taken(()))
  }

  /// One value of a three-state field.
  fn presence_one<T>(
    &mut self,
    slot: &mut Presence<T>,
    merges: bool,
    decode: impl FnOnce(&mut Reader<'de>, &mut DecodeCx<'_, Groto, A>) -> Result<T, DecodeError>,
    merge: impl FnOnce(T, &mut Reader<'de>, &mut DecodeCx<'_, Groto, A>) -> Result<T, DecodeError>,
  ) -> Result<Taken, DecodeError> {
    let at = self.before.offset();
    if self.form == Form::Null {
      if !slot.is_absent() && policy(self.cx) == DuplicateFieldPolicy::Refuse {
        return Err(DecodeError::new(DecodeErrorKind::DuplicateField, at));
      }
      self.r.skip(self.key)?;
      *slot = Presence::Null;
      return Ok(Taken(()));
    }
    one_value(self.form, at)?;
    let old = match (core::mem::take(slot), policy(self.cx)) {
      (Presence::Null | Presence::Value(_), DuplicateFieldPolicy::Refuse) => {
        return Err(DecodeError::new(DecodeErrorKind::DuplicateField, at));
      }
      (Presence::Value(old), DuplicateFieldPolicy::ProtobufMerge) if merges => Some(old),
      _ => None,
    };
    *slot = Presence::Value(match old {
      Some(old) => merge(old, self.r, self.cx)?,
      None => decode(self.r, self.cx)?,
    });
    Ok(Taken(()))
  }

  /// One value of a three-state field of a borrowed shape.
  fn presence_one_lent<T>(
    &mut self,
    slot: &mut Presence<T>,
    merges: bool,
    decode: impl FnOnce(&mut Reader<'de>, &mut DecodeCx<'_, Groto, A>) -> Result<T, DecodeError>,
  ) -> Result<Taken, DecodeError> {
    let at = self.before.offset();
    if self.form == Form::Null {
      if !slot.is_absent() && policy(self.cx) == DuplicateFieldPolicy::Refuse {
        return Err(DecodeError::new(DecodeErrorKind::DuplicateField, at));
      }
      self.r.skip(self.key)?;
      *slot = Presence::Null;
      return Ok(Taken(()));
    }
    one_value(self.form, at)?;
    let refused = match (&*slot, policy(self.cx)) {
      (Presence::Absent, _) => false,
      (Presence::Null, DuplicateFieldPolicy::Refuse) => true,
      (Presence::Null, DuplicateFieldPolicy::LastWins | DuplicateFieldPolicy::ProtobufMerge) => {
        false
      }
      (Presence::Value(_), DuplicateFieldPolicy::Refuse) => true,
      (Presence::Value(_), DuplicateFieldPolicy::LastWins) => false,
      (Presence::Value(_), DuplicateFieldPolicy::ProtobufMerge) => merges,
    };
    if refused {
      return Err(DecodeError::new(DecodeErrorKind::DuplicateField, at));
    }
    *slot = Presence::Value(decode(self.r, self.cx)?);
    Ok(Taken(()))
  }

  /// One record of a three-state container.
  fn presence_container<C, E>(
    &mut self,
    ids: &StreamIds,
    slot: &mut Presence<C>,
    whole: impl FnOnce(&mut Reader<'de>, &mut DecodeCx<'_, Groto, A>) -> Result<C, DecodeError>,
    one: impl FnOnce(&mut Reader<'de>, &mut DecodeCx<'_, Groto, A>) -> Result<E, DecodeError>,
    null: impl FnOnce(usize, &mut DecodeCx<'_, Groto, A>) -> Result<Option<E>, DecodeError>,
  ) -> Result<Taken, DecodeError>
  where
    C: Grow<'de, Groto, E, A>,
  {
    let at = self.before.offset();
    if self.form == Form::Null {
      if !slot.is_absent() && policy(self.cx) == DuplicateFieldPolicy::Refuse {
        return Err(DecodeError::new(DecodeErrorKind::DuplicateField, at));
      }
      self.r.skip(self.key)?;
      let last = &mut self.elements[self.place as usize / 64];
      let bit = 1_u64 << (self.place % 64);
      *last &= !bit;
      *slot = Presence::Null;
      return Ok(Taken(()));
    }
    if self.form == Form::NullElement && !ids.nullable() {
      return Err(DecodeError::new(DecodeErrorKind::UnexpectedNullElement, at));
    }
    if slot.is_null() && policy(self.cx) == DuplicateFieldPolicy::Refuse {
      return Err(DecodeError::new(DecodeErrorKind::DuplicateField, at));
    }
    let mut inner = match core::mem::take(slot) {
      Presence::Value(value) => Some(value),
      Presence::Absent | Presence::Null => None,
    };
    let taken = self.container(ids, &mut inner, whole, one, null)?;
    if let Some(value) = inner {
      *slot = Presence::Value(value);
    }
    Ok(taken)
  }

  /// One record of a container. `whole` reads a packed one, `one` an element, and `null` makes a null
  /// one, as [`Decode::null`] does.
  pub(super) fn container<C, E>(
    &mut self,
    ids: &StreamIds,
    slot: &mut Option<C>,
    whole: impl FnOnce(&mut Reader<'de>, &mut DecodeCx<'_, Groto, A>) -> Result<C, DecodeError>,
    one: impl FnOnce(&mut Reader<'de>, &mut DecodeCx<'_, Groto, A>) -> Result<E, DecodeError>,
    null: impl FnOnce(usize, &mut DecodeCx<'_, Groto, A>) -> Result<Option<E>, DecodeError>,
  ) -> Result<Taken, DecodeError>
  where
    C: Grow<'de, Groto, E, A>,
  {
    let at = self.before.offset();
    let refused = |kind| DecodeError::new(kind, at);
    if self.form == Form::Null {
      return Err(refused(DecodeErrorKind::UnexpectedNull));
    }
    let null_element = self.form == Form::NullElement;
    if null_element && !ids.nullable() {
      return Err(refused(DecodeErrorKind::UnexpectedNullElement));
    }

    let element = null_element || self.form == Form::Element;
    let last = &mut self.elements[self.place as usize / 64];
    let bit = 1_u64 << (self.place % 64);
    let was_element = *last & bit != 0;
    // Two elements of one container are no repeat.
    if slot.is_some() && !(element && was_element) {
      match policy(self.cx) {
        DuplicateFieldPolicy::Refuse if element == was_element => {
          return Err(refused(DecodeErrorKind::DuplicateField));
        }
        DuplicateFieldPolicy::Refuse => return Err(refused(DecodeErrorKind::MixedDelivery)),
        DuplicateFieldPolicy::LastWins => *slot = None,
        DuplicateFieldPolicy::ProtobufMerge => {}
      }
    }
    *last = if element { *last | bit } else { *last & !bit };

    if !element {
      let more = whole(self.r, self.cx)?;
      *slot = Some(match slot.take() {
        Some(first) => first.join(more, at, self.record(ids), self.cx)?,
        None => more,
      });
      return Ok(Taken(()));
    }
    let item = if null_element {
      // Its frame first, and then what it takes in memory.
      self.r.skip(self.key)?;
      null(at, self.cx)?.ok_or(refused(DecodeErrorKind::UnexpectedNullElement))?
    } else {
      one(self.r, self.cx)?
    };
    let record = self.record(ids);
    C::grow(slot, item, at, record, self.cx)?;
    Ok(Taken(()))
  }

  /// This record, and the message in front of it.
  fn record(&self, ids: &StreamIds) -> Record<'de> {
    let begins = self.before.offset() - self.start.offset();
    let element = ids.element().identifier();
    Record::new(self.r.since(self.start), begins, element, ids.zigzag())
  }
}

/// The ids of a map know no null, so nobody asks for one.
fn no_entry_is_null<E, A>(
  _: usize,
  _: &mut DecodeCx<'_, Groto, A>,
) -> Result<Option<E>, DecodeError> {
  Ok(None)
}

/// A field of a whole message: what `came`, and otherwise what a missing one stands for, as
/// [`Decode::null`] says it. `at` is where the message begins.
///
/// # Errors
///
/// [`MissingField`](DecodeErrorKind::MissingField) with `name` at `at`, and those of [`Decode::null`].
#[allow(single_use_lifetimes, reason = "a bound cannot say `Decode<'_, ..>`")]
#[inline]
pub fn finish_field<'de, M, T, A>(
  came: Option<T>,
  name: &'static str,
  at: usize,
  cx: &mut DecodeCx<'_, Groto, A>,
) -> Result<T, DecodeError>
where
  M: Wire<Groto>,
  T: Decode<'de, Groto, M, A>,
{
  let value = match came {
    Some(value) => Some(value),
    None => T::null(at, cx)?,
  };
  value.ok_or(missing(name, at))
}

/// The same for a field of a borrowed message. `T` is the type that owns.
///
/// # Errors
///
/// As for [`finish_field`].
#[inline]
pub fn finish_field_ref<'a, T: Shape<Groto, A> + 'a, A>(
  came: Option<T::Ref<'a>>,
  name: &'static str,
  at: usize,
  cx: &mut DecodeCx<'_, Groto, A>,
) -> Result<T::Ref<'a>, DecodeError> {
  let value = match came {
    Some(value) => Some(value),
    None => T::null_ref(at, cx)?,
  };
  value.ok_or(missing(name, at))
}

const fn missing(name: &'static str, at: usize) -> DecodeError {
  DecodeError::new(DecodeErrorKind::MissingField(name), at)
}

#[inline]
fn policy<A>(cx: &DecodeCx<'_, Groto, A>) -> DuplicateFieldPolicy {
  cx.context().common().duplicates()
}

/// For a test that needs no message: a field at the place `N`.
#[cfg(test)]
#[derive(Clone, Copy)]
pub(crate) struct At<const N: u32>;

#[cfg(test)]
impl<const N: u32> From<At<N>> for u32 {
  fn from(_: At<N>) -> Self {
    N
  }
}

#[cfg(test)]
impl<const N: u32> Place for At<N> {
  const PLACES: u32 = N + 1;
}

#[cfg(test)]
mod tests;
