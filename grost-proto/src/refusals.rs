//! What must not compile. Each item has two examples: a twin that compiles, and the case that does
//! not. rustdoc compares the error's code on a nightly compiler only.

/// An `Option` in an `Option`. The format has one null, so it could not tell the two apart.
///
/// ```
/// fn selected<T: grost_proto::shape::Selectable>() {}
/// selected::<Option<u32>>();
/// ```
///
/// ```compile_fail,E0271
/// fn selected<T: grost_proto::shape::Selectable>() {}
/// selected::<Option<Option<u32>>>();
/// ```
pub enum AnOptionInAnOption {}

/// A null behind a reference, inside an `Option`. The reference hides nothing.
///
/// ```
/// fn selected<T: grost_proto::shape::Selectable>() {}
/// selected::<Option<&u32>>();
/// ```
///
/// ```compile_fail,E0271
/// fn selected<T: grost_proto::shape::Selectable>() {}
/// selected::<Option<&Option<u32>>>();
/// ```
pub enum ANullBehindAReference {}

/// The partial form of a borrow. It has one form, its own.
///
/// ```
/// use grost_proto::shape::OwnedShape;
/// fn part(_: <u32 as OwnedShape>::Partial) {}
/// ```
///
/// ```compile_fail,E0277
/// use grost_proto::shape::OwnedShape;
/// fn part(_: <&'static u32 as OwnedShape>::Partial) {}
/// ```
pub enum APartOfABorrow {}

/// Every shape of a borrow.
///
/// ```
/// use grost_proto::{groto::Groto, shape::Shape};
/// fn every_shape<T: Shape<Groto>>() {}
/// every_shape::<String>();
/// ```
///
/// ```compile_fail,E0277
/// use grost_proto::{groto::Groto, shape::Shape};
/// fn every_shape<T: Shape<Groto>>() {}
/// every_shape::<&str>();
/// ```
#[cfg(any(feature = "std", feature = "alloc"))]
pub enum EveryShapeOfABorrow {}

/// A reference, where a function reads by borrowing. The input holds no `u32` to point to.
///
/// ```
/// use grost_proto::{codec::Decode, groto::Groto, shape::Encodable};
/// fn read<'de, T: Encodable<Groto> + Decode<'de, Groto, <T as Encodable<Groto>>::Single>>() {}
/// read::<&str>();
/// ```
///
/// ```compile_fail,E0277
/// use grost_proto::{codec::Decode, groto::Groto, shape::Encodable};
/// fn read<'de, T: Encodable<Groto> + Decode<'de, Groto, <T as Encodable<Groto>>::Single>>() {}
/// read::<&u32>();
/// ```
pub enum ReadingAReference {}

/// An input that is gone before what was borrowed from it.
///
/// ```
/// use grost_proto::{codec::Decode, context::DecodeCx, groto::{Context, Groto, Reader}, marker::StringMarker};
/// let context = Context::default();
/// let input = [1, b'a'];
/// let text = <&str as Decode<'_, Groto, StringMarker>>::decode(
///   &mut Reader::new(&input),
///   &mut DecodeCx::new(&context),
/// );
/// assert_eq!(text, Ok("a"));
/// ```
///
/// ```compile_fail,E0597
/// use grost_proto::{codec::Decode, context::DecodeCx, groto::{Context, Groto, Reader}, marker::StringMarker};
/// let context = Context::default();
/// let text;
/// {
///   let input = [1, b'a'];
///   text = <&str as Decode<'_, Groto, StringMarker>>::decode(
///     &mut Reader::new(&input),
///     &mut DecodeCx::new(&context),
///   );
/// }
/// assert_eq!(text, Ok("a"));
/// ```
pub enum AnInputThatIsGone {}

/// A marker of a user's own. A user names markers and never writes one.
///
/// ```
/// use grost_proto::marker::{Marker, StringMarker};
/// type Mine = StringMarker;
/// fn marker<M: Marker>() {}
/// marker::<Mine>();
/// ```
///
/// ```compile_fail,E0277
/// use grost_proto::marker::Marker;
/// struct Mine;
/// impl Marker for Mine {
///   type Selector = ();
///   const MERGES: bool = false;
/// }
/// ```
pub enum AMarkerOfAUsersOwn {}

/// A type that says of itself that every bit pattern is a value. The trait is sealed.
///
/// ```
/// use grost_proto::numbers::Number;
/// #[derive(Clone, Copy)]
/// struct Mine(u32);
/// impl Number for Mine {
///   type Raw = u32;
///   fn from_raw(raw: u32) -> Option<Self> {
///     Some(Self(raw))
///   }
/// }
/// ```
///
/// ```compile_fail,E0277
/// use grost_proto::numbers::{Number, Plain};
/// #[derive(Clone, Copy)]
/// struct Mine(u32);
/// impl Number for Mine {
///   type Raw = u32;
///   fn from_raw(raw: u32) -> Option<Self> {
///     Some(Self(raw))
///   }
/// }
/// impl Plain for Mine {}
/// ```
pub enum APlainNumberOfAUsersOwn {}

/// A view of a number whose raw value is wider than its encoding, where it is read.
///
/// ```
/// use grost_proto::{
///   codec::{Decode, Encode},
///   context::{DecodeCx, SizeCx, WriteCx},
///   error::{DecodeError, EncodeError},
///   groto::{Context, Groto, Out, Reader, encoding::Fixed32},
///   marker::{ListMarker, ScalarMarker},
///   numbers::{Number, Numbers},
/// };
/// type Element = ScalarMarker<u32, Fixed32>;
/// #[derive(Clone, Copy)]
/// struct Mine(u32);
/// impl Number for Mine {
///   type Raw = u32;
///   fn from_raw(raw: u32) -> Option<Self> {
///     Some(Self(raw))
///   }
/// }
/// impl<'de> Decode<'de, Groto, Element> for Mine {
///   fn decode(r: &mut Reader<'de>, _: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
///     r.array().map(|bytes| Self(u32::from_le_bytes(bytes)))
///   }
/// }
/// let context = Context::default();
/// let list = <Numbers<'_, Mine> as Decode<'_, Groto, ListMarker<Element>>>::decode(
///   &mut Reader::new(&[5, 1, 7, 0, 0, 0]),
///   &mut DecodeCx::new(&context),
/// );
/// assert_eq!(list.unwrap().get(0).unwrap().0, 7);
/// ```
///
/// ```compile_fail,E0080
/// use grost_proto::{
///   codec::{Decode, Encode},
///   context::{DecodeCx, SizeCx, WriteCx},
///   error::{DecodeError, EncodeError},
///   groto::{Context, Groto, Out, Reader, encoding::Fixed32},
///   marker::{ListMarker, ScalarMarker},
///   numbers::{Number, Numbers},
/// };
/// type Element = ScalarMarker<u32, Fixed32>;
/// #[derive(Clone, Copy)]
/// struct Mine(u32);
/// impl Number for Mine {
///   type Raw = u64;
///   fn from_raw(raw: u64) -> Option<Self> {
///     u32::try_from(raw).ok().map(Self)
///   }
/// }
/// impl<'de> Decode<'de, Groto, Element> for Mine {
///   fn decode(r: &mut Reader<'de>, _: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
///     r.array().map(|bytes| Self(u32::from_le_bytes(bytes)))
///   }
/// }
/// let context = Context::default();
/// let list = <Numbers<'_, Mine> as Decode<'_, Groto, ListMarker<Element>>>::decode(
///   &mut Reader::new(&[5, 1, 7, 0, 0, 0]),
///   &mut DecodeCx::new(&context),
/// );
/// assert_eq!(list.unwrap().get(0).unwrap().0, 7);
/// ```
pub enum AViewThatIsReadInAnotherWidth {}

/// The same, where it is written.
///
/// ```
/// use grost_proto::{
///   codec::{Decode, Encode},
///   context::{DecodeCx, SizeCx, WriteCx},
///   error::{DecodeError, EncodeError},
///   groto::{Context, Groto, Out, Reader, encoding::Fixed32},
///   marker::{ListMarker, ScalarMarker},
///   numbers::{Number, Numbers},
/// };
/// type Element = ScalarMarker<u32, Fixed32>;
/// #[derive(Clone, Copy)]
/// struct Mine(u32);
/// impl Number for Mine {
///   type Raw = u32;
///   fn from_raw(raw: u32) -> Option<Self> {
///     Some(Self(raw))
///   }
/// }
/// impl Encode<Groto, Element> for Mine {
///   fn encoded_len(&self, _: &mut SizeCx<'_, Groto>) -> usize {
///     4
///   }
///   fn encode(&self, out: &mut Out<'_>, _: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
///     out.put(&self.0.to_le_bytes())
///   }
/// }
/// let context = Context::default();
/// let list = Numbers::from_slice(&[Mine(7)]);
/// let len = <Numbers<'_, Mine> as Encode<Groto, ListMarker<Element>>>::encoded_len(
///   &list,
///   &mut SizeCx::new(&context),
/// );
/// assert_eq!(len, 6);
/// ```
///
/// ```compile_fail,E0080
/// use grost_proto::{
///   codec::{Decode, Encode},
///   context::{DecodeCx, SizeCx, WriteCx},
///   error::{DecodeError, EncodeError},
///   groto::{Context, Groto, Out, Reader, encoding::Fixed32},
///   marker::{ListMarker, ScalarMarker},
///   numbers::{Number, Numbers},
/// };
/// type Element = ScalarMarker<u32, Fixed32>;
/// #[derive(Clone, Copy)]
/// struct Mine(u32);
/// impl Number for Mine {
///   type Raw = u64;
///   fn from_raw(raw: u64) -> Option<Self> {
///     u32::try_from(raw).ok().map(Self)
///   }
/// }
/// impl Encode<Groto, Element> for Mine {
///   fn encoded_len(&self, _: &mut SizeCx<'_, Groto>) -> usize {
///     4
///   }
///   fn encode(&self, out: &mut Out<'_>, _: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
///     out.put(&self.0.to_le_bytes())
///   }
/// }
/// let context = Context::default();
/// let list = Numbers::from_slice(&[Mine(7)]);
/// let len = <Numbers<'_, Mine> as Encode<Groto, ListMarker<Element>>>::encoded_len(
///   &list,
///   &mut SizeCx::new(&context),
/// );
/// assert_eq!(len, 6);
/// ```
pub enum AViewThatIsWrittenInAnotherWidth {}

/// An integer under an encoding that another one has. `u8` is one byte in a list.
///
/// ```
/// use grost_proto::{codec::Encode, groto::{Groto, encoding::Fixed8}, marker::ScalarMarker};
/// fn written<T: Encode<Groto, ScalarMarker<u8, Fixed8>>>() {}
/// written::<u8>();
/// ```
///
/// ```compile_fail,E0277
/// use grost_proto::{codec::Encode, groto::{Groto, encoding::Fixed32}, marker::ScalarMarker};
/// fn written<T: Encode<Groto, ScalarMarker<u8, Fixed32>>>() {}
/// written::<u8>();
/// ```
pub enum AByteInFourBytes {}

/// The parts of a view. A zero stands for a null there, and a `NonZeroU32` has no zero.
///
/// ```
/// use grost_proto::numbers::Numbers;
/// fn parts(view: &Numbers<'_, Option<u32>>) {
///   let _ = view.parts();
/// }
/// ```
///
/// ```compile_fail,E0599
/// use core::num::NonZeroU32;
/// use grost_proto::numbers::Numbers;
/// fn parts(view: &Numbers<'_, Option<NonZeroU32>>) {
///   let _ = view.parts();
/// }
/// ```
pub enum ThePartsOfAViewWithoutAZero {}

/// An opaque value without its label. Without one an array of bytes is a list of numbers, and a
/// list cannot stand as a map's key or a set's element.
///
/// ```
/// use grost_proto::{groto::encoding::Fixed128, marker::{ScalarMarker, key}};
/// const _: () = key::<ScalarMarker<[u8; 16], Fixed128>>();
/// ```
///
/// ```compile_fail,E0277
/// use grost_proto::{groto::Groto, marker::key, shape::Encodable};
/// const _: () = key::<<[u8; 16] as Encodable<Groto>>::Element>();
/// ```
pub enum AnArrayWithoutItsLabel {}

/// An enum whose numbers have 64 bits. A number of an enum has 32 at most.
///
/// ```
/// use grost_proto::enumeration::Enum;
/// #[derive(Clone, Copy)]
/// struct Mine(u32);
/// impl Enum for Mine {
///   type Repr = u32;
///   const NAME: &'static str = "Mine";
///   fn number(self) -> u32 {
///     self.0
///   }
///   fn from_number(number: u32) -> Option<Self> {
///     Some(Self(number))
///   }
/// }
/// ```
///
/// ```compile_fail,E0277
/// use grost_proto::enumeration::Enum;
/// #[derive(Clone, Copy)]
/// struct Mine(u64);
/// impl Enum for Mine {
///   type Repr = u64;
///   const NAME: &'static str = "Mine";
///   fn number(self) -> u64 {
///     self.0
///   }
///   fn from_number(number: u64) -> Option<Self> {
///     Some(Self(number))
///   }
/// }
/// ```
pub enum AnEnumOfSixtyFourBits {}

/// A float in a set, behind a type of a user's own that has an order. The schema says what may be an
/// element, and it says so of the marker.
///
/// ```
/// use grost_proto::{
///   codec::{Encode, PartialEncode},
///   context::{SizeCx, WriteCx},
///   error::EncodeError,
///   groto::{Groto, Out, encoding::Fixed32},
///   marker::ScalarMarker,
///   shape::{Encodable, Never, Selectable},
/// };
/// use std::collections::BTreeSet;
/// type Float = ScalarMarker<f32, Fixed32>;
/// #[derive(PartialEq, Eq, PartialOrd, Ord)]
/// struct Ordered(u32);
/// impl Selectable for Ordered {
///   type Selector = ();
///   type Null = Never;
/// }
/// impl Encode<Groto, Float> for Ordered {
///   fn encoded_len(&self, _: &mut SizeCx<'_, Groto>) -> usize {
///     4
///   }
///   fn encode(&self, out: &mut Out<'_>, _: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
///     out.put(&self.0.to_le_bytes())
///   }
/// }
/// impl PartialEncode<Groto, Float> for Ordered {
///   fn partial_encoded_len(&self, _: &(), cx: &mut SizeCx<'_, Groto>) -> usize {
///     self.encoded_len(cx)
///   }
///   fn partial_encode(
///     &self,
///     _: &(),
///     out: &mut Out<'_>,
///     cx: &mut WriteCx<'_, Groto>,
///   ) -> Result<(), EncodeError> {
///     self.encode(out, cx)
///   }
/// }
/// impl Encodable<Groto> for Ordered {
///   type Value = Float;
///   type Single = Float;
///   type Element = Float;
///   const STREAM_ELEMENT: Option<grost_proto::groto::WireType> = None;
/// }
/// fn encodable<T: Encodable<Groto>>() {}
/// encodable::<Vec<Ordered>>();
/// encodable::<BTreeSet<u32>>();
/// ```
///
/// ```compile_fail,E0277
/// use grost_proto::{
///   codec::{Encode, PartialEncode},
///   context::{SizeCx, WriteCx},
///   error::EncodeError,
///   groto::{Groto, Out, encoding::Fixed32},
///   marker::ScalarMarker,
///   shape::{Encodable, Never, Selectable},
/// };
/// use std::collections::BTreeSet;
/// type Float = ScalarMarker<f32, Fixed32>;
/// #[derive(PartialEq, Eq, PartialOrd, Ord)]
/// struct Ordered(u32);
/// impl Selectable for Ordered {
///   type Selector = ();
///   type Null = Never;
/// }
/// impl Encode<Groto, Float> for Ordered {
///   fn encoded_len(&self, _: &mut SizeCx<'_, Groto>) -> usize {
///     4
///   }
///   fn encode(&self, out: &mut Out<'_>, _: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
///     out.put(&self.0.to_le_bytes())
///   }
/// }
/// impl PartialEncode<Groto, Float> for Ordered {
///   fn partial_encoded_len(&self, _: &(), cx: &mut SizeCx<'_, Groto>) -> usize {
///     self.encoded_len(cx)
///   }
///   fn partial_encode(
///     &self,
///     _: &(),
///     out: &mut Out<'_>,
///     cx: &mut WriteCx<'_, Groto>,
///   ) -> Result<(), EncodeError> {
///     self.encode(out, cx)
///   }
/// }
/// impl Encodable<Groto> for Ordered {
///   type Value = Float;
///   type Single = Float;
///   type Element = Float;
///   const STREAM_ELEMENT: Option<grost_proto::groto::WireType> = None;
/// }
/// fn encodable<T: Encodable<Groto>>() {}
/// encodable::<BTreeSet<Ordered>>();
/// ```
#[cfg(any(feature = "std", feature = "alloc"))]
pub enum AFloatInASet {}

/// The marker of a float, where a label names the key of a map.
///
/// ```
/// use grost_proto::marker::{StringMarker, key};
/// const _: () = key::<StringMarker>();
/// ```
///
/// ```compile_fail,E0277
/// use grost_proto::{groto::encoding::Fixed32, marker::{ScalarMarker, key}};
/// const _: () = key::<ScalarMarker<f32, Fixed32>>();
/// ```
pub enum AFloatAsAKey {}

/// A key that may be null.
///
/// ```
/// use grost_proto::{groto::Groto, shape::Shape};
/// use std::collections::BTreeMap;
/// fn every_shape<T: Shape<Groto>>() {}
/// every_shape::<BTreeMap<u32, Option<u32>>>();
/// ```
///
/// ```compile_fail,E0271
/// use grost_proto::{groto::Groto, shape::Shape};
/// use std::collections::BTreeMap;
/// fn every_shape<T: Shape<Groto>>() {}
/// every_shape::<BTreeMap<Option<u32>, u32>>();
/// ```
#[cfg(any(feature = "std", feature = "alloc"))]
pub enum AKeyThatMayBeNull {}

/// An encoding that has no wire type, in front of a field. `u8` is one byte in a list, and a varint
/// behind an identifier.
///
/// ```
/// use grost_proto::{groto::{encoding::Varint, field::Head}, marker::ScalarMarker};
/// const HEAD: Head = Head::field::<ScalarMarker<u8, Varint>>(1);
/// assert_eq!(HEAD.as_bytes().len(), 1);
/// ```
///
/// ```compile_fail,E0080
/// use grost_proto::{groto::{encoding::Fixed8, field::Head}, marker::ScalarMarker};
/// const HEAD: Head = Head::field::<ScalarMarker<u8, Fixed8>>(1);
/// assert_eq!(HEAD.as_bytes().len(), 1);
/// ```
pub enum AFieldOfOneByte {}

/// The tag 0.
///
/// ```
/// use grost_proto::{groto::field::Head, marker::StringMarker};
/// const HEAD: Head = Head::field::<StringMarker>(1);
/// assert_eq!(HEAD.as_bytes().len(), 1);
/// ```
///
/// ```compile_fail,E0080
/// use grost_proto::{groto::field::Head, marker::StringMarker};
/// const HEAD: Head = Head::field::<StringMarker>(0);
/// assert_eq!(HEAD.as_bytes().len(), 1);
/// ```
pub enum ATagOfZero {}

/// The fields of a selector in another order than that of their places. Its bytes would hold what is
/// wanted of one field in the place of another's.
///
/// ```
/// grost_proto::message_selector! {
///   /// Of a message with two fields.
///   pub MineSelector [] MineIndex 1 {
///     a want_a set_a: () = A 0,
///     b want_b set_b: () = B 1,
///   }
/// }
/// ```
///
/// ```compile_fail,E0080
/// grost_proto::message_selector! {
///   /// Of a message with two fields.
///   pub MineSelector [] MineIndex 1 {
///     b want_b set_b: () = B 1,
///     a want_a set_a: () = A 0,
///   }
/// }
/// ```
pub enum PlacesThatDoNotAscend {}

/// A field at the place that stands for what a later version adds.
///
/// ```
/// grost_proto::message_selector! {
///   /// Of a message whose one field has the seventh place.
///   pub MineSelector [] MineIndex 1 {
///     a want_a set_a: () = A 6,
///   }
/// }
/// ```
///
/// ```compile_fail,E0080
/// grost_proto::message_selector! {
///   /// Of a message whose one field has the eighth place.
///   pub MineSelector [] MineIndex 1 {
///     a want_a set_a: () = A 7,
///   }
/// }
/// ```
pub enum NoBitBehindTheLastPlace {}

/// A set of places without a byte. It has no bit for what a later version adds.
///
/// ```
/// grost_proto::message_selector! {
///   /// Of a message without fields.
///   pub MineSelector [] MineIndex 1 {}
/// }
/// ```
///
/// ```compile_fail,E0080
/// grost_proto::message_selector! {
///   /// Of a message without fields.
///   pub MineSelector [] MineIndex 0 {}
/// }
/// ```
pub enum ASetOfNoPlaces {}

/// A field whose record is left where it stands. The loop would read its value as the records behind it.
///
/// ```
/// use grost_proto::{
///   context::DecodeCx,
///   error::DecodeError,
///   groto::{Groto, Reader, field::{Form, read_fields}},
/// };
/// grost_proto::message_selector! {
///   /// Of a message with one field.
///   MineSelector [] MineIndex 1 { a want_a set_a: () = A 0 }
/// }
/// fn read(r: &mut Reader<'_>, cx: &mut DecodeCx<'_, Groto>) -> Result<(), DecodeError> {
///   read_fields::<1, _, _>(r, cx, |_| Some((MineIndex::A, Form::Value)), |_, record| record.skip())
/// }
/// ```
///
/// ```compile_fail,E0308
/// use grost_proto::{
///   context::DecodeCx,
///   error::DecodeError,
///   groto::{Groto, Reader, field::{Form, read_fields}},
/// };
/// grost_proto::message_selector! {
///   /// Of a message with one field.
///   MineSelector [] MineIndex 1 { a want_a set_a: () = A 0 }
/// }
/// fn read(r: &mut Reader<'_>, cx: &mut DecodeCx<'_, Groto>) -> Result<(), DecodeError> {
///   read_fields::<1, _, _>(r, cx, |_| Some((MineIndex::A, Form::Value)), |_, _| Ok(()))
/// }
/// ```
pub enum ARecordThatNobodyReads {}

/// A container that does not say how a second record adds to it, and would let go of the first.
///
/// ```
/// use grost_proto::{
///   codec::Decode,
///   context::DecodeCx,
///   error::DecodeError,
///   groto::{Context, Groto, Reader, encoding::Fixed32},
///   marker::{ListMarker, ScalarMarker},
/// };
/// type Numbers = ListMarker<ScalarMarker<u32, Fixed32>>;
/// struct Mine(Vec<u32>);
/// impl<'de> Decode<'de, Groto, Numbers> for Mine {
///   fn decode(r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
///     <Vec<u32> as Decode<'de, Groto, Numbers>>::decode(r, cx).map(Self)
///   }
///   fn merge(self, r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
///     <Vec<u32> as Decode<'de, Groto, Numbers>>::merge(self.0, r, cx).map(Self)
///   }
/// }
/// let context = Context::default();
/// let (r, cx) = (&mut Reader::new(&[5, 1, 7, 0, 0, 0]), &mut DecodeCx::new(&context));
/// Mine(vec![1]).merge(r, cx).unwrap();
/// ```
///
/// ```compile_fail,E0080
/// use grost_proto::{
///   codec::Decode,
///   context::DecodeCx,
///   error::DecodeError,
///   groto::{Context, Groto, Reader, encoding::Fixed32},
///   marker::{ListMarker, ScalarMarker},
/// };
/// type Numbers = ListMarker<ScalarMarker<u32, Fixed32>>;
/// struct Mine(Vec<u32>);
/// impl<'de> Decode<'de, Groto, Numbers> for Mine {
///   fn decode(r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
///     <Vec<u32> as Decode<'de, Groto, Numbers>>::decode(r, cx).map(Self)
///   }
/// }
/// let context = Context::default();
/// let (r, cx) = (&mut Reader::new(&[5, 1, 7, 0, 0, 0]), &mut DecodeCx::new(&context));
/// Mine(vec![1]).merge(r, cx).unwrap();
/// ```
#[cfg(any(feature = "std", feature = "alloc"))]
pub enum AContainerThatForgetsItsFirstRecord {}

/// Too few words for the places of a message. A container at the last of them would have no bit.
///
/// ```
/// use grost_proto::{
///   context::DecodeCx,
///   error::DecodeError,
///   groto::{Context, Groto, Reader, field::{Form, read_fields}},
/// };
/// grost_proto::message_selector! {
///   /// Of a message whose one field has the place 64.
///   MineSelector [] MineIndex 9 { a want_a set_a: () = A 64 }
/// }
/// let context = Context::default();
/// let (r, cx) = (&mut Reader::new(&[]), &mut DecodeCx::<Groto>::new(&context));
/// read_fields::<2, _, _>(r, cx, |_| Some((MineIndex::A, Form::Value)), |_, record| record.skip())
///   .unwrap();
/// ```
///
/// ```compile_fail,E0080
/// use grost_proto::{
///   context::DecodeCx,
///   error::DecodeError,
///   groto::{Context, Groto, Reader, field::{Form, read_fields}},
/// };
/// grost_proto::message_selector! {
///   /// Of a message whose one field has the place 64.
///   MineSelector [] MineIndex 9 { a want_a set_a: () = A 64 }
/// }
/// let context = Context::default();
/// let (r, cx) = (&mut Reader::new(&[]), &mut DecodeCx::<Groto>::new(&context));
/// read_fields::<1, _, _>(r, cx, |_| Some((MineIndex::A, Form::Value)), |_, record| record.skip())
///   .unwrap();
/// ```
pub enum APlaceWithoutABit {}

/// Tags that do not ascend. A null element would not be found, and a list would be one shorter.
///
/// ```
/// const TAGS: &[u32] = grost_proto::shape::ascending(&[1, 2, 16]);
/// assert_eq!(TAGS.len(), 3);
/// ```
///
/// ```compile_fail,E0080
/// const TAGS: &[u32] = grost_proto::shape::ascending(&[1, 16, 2]);
/// assert_eq!(TAGS.len(), 3);
/// ```
pub enum TagsThatDoNotAscend {}

/// A `String` in somebody's allocator. std has none there, and packvec's text is one under any.
///
/// ```
/// use grost_proto::{alloc::Allocator, codec::Decode, groto::Groto, marker::StringMarker};
/// fn read<'de, T: Decode<'de, Groto, StringMarker, A>, A>() {}
/// fn under<A: Allocator + Clone>() {
///   read::<packvec::Utf8Bytes<A>, A>();
/// }
/// ```
///
/// ```compile_fail,E0277
/// use grost_proto::{alloc::Allocator, codec::Decode, groto::Groto, marker::StringMarker};
/// fn read<'de, T: Decode<'de, Groto, StringMarker, A>, A>() {}
/// fn under<A: Allocator + Clone>() {
///   read::<String, A>();
/// }
/// ```
#[cfg(any(feature = "std", feature = "alloc"))]
pub enum AStringInAnArena {}

/// A tree in somebody's allocator, in one of its shapes. A list of entries is a map under any.
///
/// ```
/// use grost_proto::{alloc::Allocator, groto::Groto, shape::Shape};
/// fn shapes<T: Shape<Groto, A>, A>() {}
/// fn under<A: Allocator + Clone>() {
///   shapes::<Vec<u32, A>, A>();
/// }
/// ```
///
/// ```compile_fail,E0277
/// use grost_proto::{alloc::Allocator, groto::Groto, shape::Shape};
/// use std::collections::BTreeSet;
/// fn shapes<T: Shape<Groto, A>, A>() {}
/// fn under<A: Allocator + Clone>() {
///   shapes::<BTreeSet<u32>, A>();
/// }
/// ```
#[cfg(any(feature = "std", feature = "alloc"))]
pub enum ATreeInAnArena {}

/// A list that names no allocator, of texts that name one. Whatever holds a type over an allocator
/// is read under the same one.
///
/// ```
/// use grost_proto::{alloc::Allocator, codec::Decode, groto::Groto, marker::{ListMarker, StringMarker}};
/// use packvec::Utf8Bytes;
/// fn read<'de, T: Decode<'de, Groto, ListMarker<StringMarker>>>() {}
/// fn under<A: Allocator + Clone>() {
///   read::<Vec<Utf8Bytes>>();
/// }
/// ```
///
/// ```compile_fail,E0277
/// use grost_proto::{alloc::Allocator, codec::Decode, groto::Groto, marker::{ListMarker, StringMarker}};
/// use packvec::Utf8Bytes;
/// fn read<'de, T: Decode<'de, Groto, ListMarker<StringMarker>>>() {}
/// fn under<A: Allocator + Clone>() {
///   read::<Vec<Utf8Bytes<A>>>();
/// }
/// ```
#[cfg(any(feature = "std", feature = "alloc"))]
pub enum AHolderThatNamesNoAllocator {}

/// What was read into an arena, when the arena is gone. A box of the default allocator stands for
/// one here.
///
/// ```
/// use grost_proto::{codec::Decode, context::DecodeCx, groto::{Context, Groto, Reader}, marker::BytesMarker};
/// use std::alloc::Global;
/// let context = Context::default();
/// let arena = Box::new(Global);
/// let read = <Vec<u8, &Box<Global>> as Decode<'_, Groto, BytesMarker, _>>::decode(
///   &mut Reader::new(&[1, 7]),
///   &mut DecodeCx::new_in(&context, &arena),
/// );
/// assert_eq!(read.unwrap(), [7]);
/// drop(arena);
/// ```
///
/// ```compile_fail,E0505
/// use grost_proto::{codec::Decode, context::DecodeCx, groto::{Context, Groto, Reader}, marker::BytesMarker};
/// use std::alloc::Global;
/// let context = Context::default();
/// let arena = Box::new(Global);
/// let read = <Vec<u8, &Box<Global>> as Decode<'_, Groto, BytesMarker, _>>::decode(
///   &mut Reader::new(&[1, 7]),
///   &mut DecodeCx::new_in(&context, &arena),
/// );
/// drop(arena);
/// assert_eq!(read.unwrap(), [7]);
/// ```
#[cfg(any(feature = "std", feature = "alloc"))]
pub enum AnArenaThatIsGone {}

/// A selector over another allocator has no setter that asks the default one. Its constants and
/// `set_*` stand on `Global` alone, so `MineSelector::ALL` names no allocator, and `set_*_in`
/// takes the allocator of the selector.
///
/// ```
/// use grost_proto::selector::Selector;
/// use std::alloc::Global;
/// grost_proto::message_selector! {
///   /// Of a message that holds another of its kind.
///   pub MineSelector [; A] MineIndex 1 {
///     id want_id set_id set_id_in: () = Id 0,
///     next want_next set_next set_next_in: MineSelector<A> = Next 1,
///   }
/// }
/// let all = MineSelector::ALL;
/// let mut default_sel = MineSelector::NONE;
/// default_sel.set_next(MineSelector::of(&[MineIndex::Id])).unwrap();
/// assert!(default_sel.is_subset_of(&all));
///
/// let arena = Box::new(Global);
/// let mut in_arena = MineSelector::<&Box<Global>>::none();
/// let mut part = MineSelector::<&Box<Global>>::none();
/// part.insert(MineIndex::Id);
/// in_arena.set_next_in(part, &arena).unwrap();
/// ```
///
/// ```compile_fail,E0599
/// use std::alloc::Global;
/// grost_proto::message_selector! {
///   /// Of a message that holds another of its kind.
///   pub MineSelector [; A] MineIndex 1 {
///     id want_id set_id set_id_in: () = Id 0,
///     next want_next set_next set_next_in: MineSelector<A> = Next 1,
///   }
/// }
/// let arena = Box::new(Global);
/// let mut in_arena = MineSelector::<&Box<Global>>::none();
/// let part = MineSelector::<&Box<Global>>::none();
/// let _ = in_arena.set_next(part);
/// ```
#[cfg(any(feature = "std", feature = "alloc"))]
pub enum ASetterForAnotherAllocator {}

/// A shared list of messages has no partial form of its own, because a shared handle cannot be
/// edited in place. Use `Vec<Leg, A>` for a list of messages.
///
/// ```
/// use grost_proto::{
///   alloc::{Allocator, Global},
///   error::Edited,
///   shape::{Keep, Never, OwnedShape, Selectable},
/// };
/// grost_proto::message_selector! {
///   /// Selector for `Leg`.
///   pub LegSelector [] LegIndex 1 { id want_id set_id: () = Id 0 }
/// }
/// struct Leg;
/// struct PartialLeg;
/// impl Selectable for Leg {
///   type Selector = LegSelector;
///   type Null = Never;
/// }
/// impl Keep<LegSelector> for PartialLeg {
///   fn keep(&mut self, _: &LegSelector) -> Result<(), Edited> {
///     Ok(())
///   }
/// }
/// impl OwnedShape for Leg {
///   type Partial = PartialLeg;
///   type PartialValue = PartialLeg;
/// }
/// fn partial<T: OwnedShape>() {}
/// fn order<A: Allocator>() {
///   partial::<Vec<Leg, A>>();
/// }
/// order::<Global>();
/// ```
///
/// ```compile_fail,E0271
/// use grost_proto::{
///   alloc::{Allocator, Global},
///   error::Edited,
///   shape::{Keep, Never, OwnedShape, Selectable},
/// };
/// use packvec::DefaultSize;
/// grost_proto::message_selector! {
///   /// Selector for `Leg`.
///   pub LegSelector [] LegIndex 1 { id want_id set_id: () = Id 0 }
/// }
/// struct Leg;
/// struct PartialLeg;
/// impl Selectable for Leg {
///   type Selector = LegSelector;
///   type Null = Never;
/// }
/// impl Keep<LegSelector> for PartialLeg {
///   fn keep(&mut self, _: &LegSelector) -> Result<(), Edited> {
///     Ok(())
///   }
/// }
/// impl OwnedShape for Leg {
///   type Partial = PartialLeg;
///   type PartialValue = PartialLeg;
/// }
/// fn partial<T: OwnedShape>() {}
/// fn order<A: Allocator>() {
///   partial::<packvec::Vec<Leg, DefaultSize, A>>();
/// }
/// order::<Global>();
/// ```
#[cfg(any(feature = "std", feature = "alloc"))]
pub enum APackedListOfMessages {}

/// A `packvec::Vec<T, S, A>` under `list(..)` is read under its own allocator alone.
///
/// ```
/// use grost_proto::{
///   alloc::Allocator,
///   codec::Decode,
///   groto::{Groto, encoding::Fixed32},
///   marker::{ListMarker, ScalarMarker},
/// };
/// use packvec::DefaultSize;
/// type Numbers = ListMarker<ScalarMarker<u32, Fixed32>>;
/// fn read<'de, T: Decode<'de, Groto, Numbers, A>, A>() {}
/// fn under<A: Allocator + Clone>() {
///   read::<packvec::Vec<u32, DefaultSize, A>, A>();
/// }
/// ```
///
/// ```compile_fail,E0277
/// use grost_proto::{
///   alloc::Allocator,
///   codec::Decode,
///   groto::{Groto, encoding::Fixed32},
///   marker::{ListMarker, ScalarMarker},
/// };
/// use packvec::DefaultSize;
/// type Numbers = ListMarker<ScalarMarker<u32, Fixed32>>;
/// fn read<'de, T: Decode<'de, Groto, Numbers, A>, A>() {}
/// fn under<A: Allocator + Clone>() {
///   read::<packvec::Vec<u32, DefaultSize>, A>();
/// }
/// ```
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
pub enum APackedListInAnotherAllocator {}

/// Without a label, `packvec::Vec<u8, S, A>` is bytes, so `packvec::Vec<T, S, A>` has no default
/// encoding for other element types: name `list(..)` on the field.
///
/// ```
/// use grost_proto::{groto::Groto, shape::Encodable};
/// use packvec::DefaultSize;
/// fn encodable<T: Encodable<Groto>>() {}
/// encodable::<packvec::Vec<u8, DefaultSize>>();
/// ```
///
/// ```compile_fail,E0277
/// use grost_proto::{groto::Groto, shape::Encodable};
/// use packvec::DefaultSize;
/// fn encodable<T: Encodable<Groto>>() {}
/// encodable::<packvec::Vec<u32, DefaultSize>>();
/// ```
pub enum APackedListWithoutALabel {}

/// `bytes::Bytes` takes its memory from `Global` alone. `packvec::Bytes<A>` is bytes under any
/// allocator.
///
/// ```
/// use grost_proto::{alloc::{Allocator, Global}, codec::Decode, groto::Groto, marker::BytesMarker};
/// fn read<'de, T: Decode<'de, Groto, BytesMarker, A>, A>() {}
/// fn under<A: Allocator + Clone>() {
///   read::<bytes_1::Bytes, Global>();
///   read::<packvec::Bytes<A>, A>();
/// }
/// ```
///
/// ```compile_fail,E0277
/// use grost_proto::{alloc::Allocator, codec::Decode, groto::Groto, marker::BytesMarker};
/// fn read<'de, T: Decode<'de, Groto, BytesMarker, A>, A>() {}
/// fn under<A: Allocator + Clone>() {
///   read::<bytes_1::Bytes, A>();
/// }
/// ```
#[cfg(all(feature = "bytes_1", any(feature = "std", feature = "alloc")))]
pub enum ABytesInAnArena {}

/// The same under `list(..)`: `bytes::Bytes` is read under `Global` alone.
///
/// ```
/// use grost_proto::{
///   alloc::{Allocator, Global},
///   codec::Decode,
///   groto::{Groto, encoding::Fixed8},
///   marker::{ListMarker, ScalarMarker},
/// };
/// type Octets = ListMarker<ScalarMarker<u8, Fixed8>>;
/// fn read<'de, T: Decode<'de, Groto, Octets, A>, A>() {}
/// fn under<A: Allocator + Clone>() {
///   read::<bytes_1::Bytes, Global>();
///   read::<Vec<u8, A>, A>();
/// }
/// ```
///
/// ```compile_fail,E0277
/// use grost_proto::{
///   alloc::Allocator,
///   codec::Decode,
///   groto::{Groto, encoding::Fixed8},
///   marker::{ListMarker, ScalarMarker},
/// };
/// type Octets = ListMarker<ScalarMarker<u8, Fixed8>>;
/// fn read<'de, T: Decode<'de, Groto, Octets, A>, A>() {}
/// fn under<A: Allocator + Clone>() {
///   read::<bytes_1::Bytes, A>();
/// }
/// ```
#[cfg(all(feature = "bytes_1", any(feature = "std", feature = "alloc")))]
pub enum ABytesListInAnArena {}

/// `cower::Cow<'_, str, DefaultPolicy>` owns a `String`, so it is read under `Global` alone. A
/// policy whose owned text takes `A` is read under `A`.
///
/// ```
/// use core::marker::PhantomData;
/// use grost_proto::{alloc::{Allocator, Global}, codec::Decode, groto::Groto, marker::StringMarker};
/// struct Packed<A>(PhantomData<A>);
/// impl<A: Allocator> cower_0_1::ToOwned<Packed<A>> for str {
///   type Owned = packvec::Utf8Bytes<A>;
///   type Storage<'a> = cower_0_1::CowRepr<'a, Self, Packed<A>>;
/// }
/// fn read<'de, T: Decode<'de, Groto, StringMarker, A>, A>() {}
/// fn under<A: Allocator + Clone>() {
///   read::<cower_0_1::Cow<'static, str>, Global>();
///   read::<cower_0_1::Cow<'static, str, Packed<A>>, A>();
/// }
/// ```
///
/// ```compile_fail,E0277
/// use grost_proto::{alloc::Allocator, codec::Decode, groto::Groto, marker::StringMarker};
/// fn read<'de, T: Decode<'de, Groto, StringMarker, A>, A>() {}
/// fn under<A: Allocator + Clone>() {
///   read::<cower_0_1::Cow<'static, str>, A>();
/// }
/// ```
#[cfg(all(feature = "cower_0_1", any(feature = "std", feature = "alloc")))]
pub enum ACowerTextInAnArena {}

/// `cower::Cow<'_, [u8], DefaultPolicy>` owns a `Vec<u8>`, so it is read under `Global` alone.
///
/// ```
/// use core::marker::PhantomData;
/// use grost_proto::{alloc::{Allocator, Global}, codec::Decode, groto::Groto, marker::BytesMarker};
/// struct Packed<A>(PhantomData<A>);
/// impl<A: Allocator> cower_0_1::ToOwned<Packed<A>> for [u8] {
///   type Owned = packvec::Bytes<A>;
///   type Storage<'a> = cower_0_1::CowRepr<'a, Self, Packed<A>>;
/// }
/// fn read<'de, T: Decode<'de, Groto, BytesMarker, A>, A>() {}
/// fn under<A: Allocator + Clone>() {
///   read::<cower_0_1::Cow<'static, [u8]>, Global>();
///   read::<cower_0_1::Cow<'static, [u8], Packed<A>>, A>();
/// }
/// ```
///
/// ```compile_fail,E0277
/// use grost_proto::{alloc::Allocator, codec::Decode, groto::Groto, marker::BytesMarker};
/// fn read<'de, T: Decode<'de, Groto, BytesMarker, A>, A>() {}
/// fn under<A: Allocator + Clone>() {
///   read::<cower_0_1::Cow<'static, [u8]>, A>();
/// }
/// ```
#[cfg(all(feature = "cower_0_1", any(feature = "std", feature = "alloc")))]
pub enum ACowerBytesInAnArena {}

/// A `cower::Cow` whose policy cannot own decoded bytes, such as `StaticPolicy`, is written and
/// not read.
///
/// ```
/// use grost_proto::{alloc::Global, codec::Decode, groto::Groto, marker::StringMarker};
/// fn read<'de, T: Decode<'de, Groto, StringMarker, Global>>() {}
/// read::<cower_0_1::Cow<'static, str>>();
/// ```
///
/// ```compile_fail
/// use grost_proto::{alloc::Global, codec::Decode, groto::Groto, marker::StringMarker};
/// fn read<'de, T: Decode<'de, Groto, StringMarker, Global>>() {}
/// read::<cower_0_1::Cow<'static, str, cower_0_1::StaticPolicy>>();
/// ```
#[cfg(all(feature = "cower_0_1", any(feature = "std", feature = "alloc")))]
pub enum ACowerWithAStaticPolicy {}

/// A `cower::Cow` with `BorrowedPolicy` has no owned storage, so it is written and not read.
///
/// ```
/// use grost_proto::{alloc::Global, codec::Decode, groto::Groto, marker::StringMarker};
/// fn read<'de, T: Decode<'de, Groto, StringMarker, Global>>() {}
/// read::<cower_0_1::Cow<'static, str>>();
/// ```
///
/// ```compile_fail,E0277
/// use grost_proto::{alloc::Global, codec::Decode, groto::Groto, marker::StringMarker};
/// fn read<'de, T: Decode<'de, Groto, StringMarker, Global>>() {}
/// read::<cower_0_1::Cow<'static, str, cower_0_1::BorrowedPolicy>>();
/// ```
#[cfg(all(feature = "cower_0_1", any(feature = "std", feature = "alloc")))]
pub enum ACowerWithABorrowedPolicy {}

/// `cower::Cow<'_, [u8], P>` has no default marker: a field that holds one names `bytes`.
///
/// ```
/// use grost_proto::{groto::Groto, shape::Encodable};
/// fn encodable<T: Encodable<Groto>>() {}
/// encodable::<cower_0_1::Cow<'static, str>>();
/// ```
///
/// ```compile_fail,E0277
/// use grost_proto::{groto::Groto, shape::Encodable};
/// fn encodable<T: Encodable<Groto>>() {}
/// encodable::<cower_0_1::Cow<'static, [u8]>>();
/// ```
#[cfg(feature = "cower_0_1")]
pub enum ACowerOfBytesWithoutALabel {}

/// `VecDeque<T>` is written as a list and not read.
///
/// ```
/// use std::collections::VecDeque;
/// use grost_proto::{groto::Groto, shape::Encodable};
/// fn encodable<T: Encodable<Groto>>() {}
/// encodable::<VecDeque<u32>>();
/// ```
///
/// ```compile_fail,E0277
/// use std::collections::VecDeque;
/// use grost_proto::{codec::Decode, groto::Groto, shape::Encodable};
/// fn read<'de, T: Encodable<Groto> + Decode<'de, Groto, <T as Encodable<Groto>>::Single>>() {}
/// read::<VecDeque<u32>>();
/// ```
#[cfg(any(feature = "std", feature = "alloc"))]
pub enum AVecDequeThatIsRead {}

/// A fixed-length array `[T; N]` cannot hold a half-filled value between streamed records, so it
/// does not implement `Grow`. Use `Vec<T, A>` or `arrayvec::ArrayVec<T, N>` where elements may
/// arrive as a stream.
///
/// ```
/// use grost_proto::{codec::Grow, groto::Groto};
/// fn grows<'a, C: Grow<'a, Groto, u32>>() {}
/// grows::<Vec<u32>>();
/// ```
///
/// ```compile_fail,E0277
/// use grost_proto::{codec::Grow, groto::Groto};
/// fn grows<'a, C: Grow<'a, Groto, u32>>() {}
/// grows::<[u32; 4]>();
/// ```
#[cfg(any(feature = "std", feature = "alloc"))]
pub enum AnArrayCannotGrow {}

/// `HashMap` takes its memory from `Global` alone.
///
/// ```
/// use std::collections::HashMap;
/// use grost_proto::{alloc::Global, codec::Decode, groto::Groto, shape::Encodable};
/// fn read<'de, T: Encodable<Groto> + Decode<'de, Groto, <T as Encodable<Groto>>::Single, A>, A>() {}
/// read::<HashMap<u32, u32>, Global>();
/// ```
///
/// ```compile_fail,E0277
/// use std::collections::HashMap;
/// use grost_proto::{alloc::Allocator, codec::Decode, groto::Groto, shape::Encodable};
/// fn read<'de, T: Encodable<Groto> + Decode<'de, Groto, <T as Encodable<Groto>>::Single, A>, A>() {}
/// fn under<A: Allocator + Clone>() {
///   read::<HashMap<u32, u32>, A>();
/// }
/// ```
#[cfg(feature = "std")]
pub enum AHashMapInAnArena {}

/// `HashSet` takes its memory from `Global` alone.
///
/// ```
/// use std::collections::HashSet;
/// use grost_proto::{alloc::Global, codec::Decode, groto::Groto, shape::Encodable};
/// fn read<'de, T: Encodable<Groto> + Decode<'de, Groto, <T as Encodable<Groto>>::Single, A>, A>() {}
/// read::<HashSet<u32>, Global>();
/// ```
///
/// ```compile_fail,E0277
/// use std::collections::HashSet;
/// use grost_proto::{alloc::Allocator, codec::Decode, groto::Groto, shape::Encodable};
/// fn read<'de, T: Encodable<Groto> + Decode<'de, Groto, <T as Encodable<Groto>>::Single, A>, A>() {}
/// fn under<A: Allocator + Clone>() {
///   read::<HashSet<u32>, A>();
/// }
/// ```
#[cfg(feature = "std")]
pub enum AHashSetInAnArena {}

/// `Box<[T], A>` is read under its own allocator `A` alone.
///
/// ```
/// use grost_proto::{alloc::Allocator, codec::Decode, groto::Groto, shape::Encodable};
/// fn read<'de, T: Encodable<Groto> + Decode<'de, Groto, <T as Encodable<Groto>>::Single, A>, A>() {}
/// fn under<A: Allocator + Clone>() {
///   read::<Box<[u32], A>, A>();
/// }
/// ```
///
/// ```compile_fail,E0277
/// use grost_proto::{alloc::Allocator, codec::Decode, groto::Groto, shape::Encodable};
/// fn read<'de, T: Encodable<Groto> + Decode<'de, Groto, <T as Encodable<Groto>>::Single, A>, A>() {}
/// fn under<A: Allocator + Clone, B: Allocator + Clone>() {
///   read::<Box<[u32], A>, B>();
/// }
/// ```
#[cfg(any(feature = "std", feature = "alloc"))]
pub enum ABoxedSliceInTheWrongAllocator {}

/// `Rc<[T]>` takes its memory from `Global` alone.
///
/// ```
/// use std::rc::Rc;
/// use grost_proto::{alloc::Global, codec::Decode, groto::Groto, shape::Encodable};
/// fn read<'de, T: Encodable<Groto> + Decode<'de, Groto, <T as Encodable<Groto>>::Single, A>, A>() {}
/// read::<Rc<[u32]>, Global>();
/// ```
///
/// ```compile_fail,E0277
/// use std::rc::Rc;
/// use grost_proto::{alloc::Allocator, codec::Decode, groto::Groto, shape::Encodable};
/// fn read<'de, T: Encodable<Groto> + Decode<'de, Groto, <T as Encodable<Groto>>::Single, A>, A>() {}
/// fn under<A: Allocator + Clone>() {
///   read::<Rc<[u32]>, A>();
/// }
/// ```
#[cfg(any(feature = "std", feature = "alloc"))]
pub enum ASharedSliceInAnArena {}

/// `half::f16` is a float and cannot stand as a map's key or a set's element.
///
/// ```
/// use grost_proto::{groto::encoding::Fixed16, marker::{ScalarMarker, key}};
/// const _: () = key::<ScalarMarker<u16, Fixed16>>();
/// ```
///
/// ```compile_fail,E0277
/// use grost_proto::{groto::encoding::Fixed16, marker::{ScalarMarker, key}};
/// const _: () = key::<ScalarMarker<half_2::f16, Fixed16>>();
/// ```
#[cfg(feature = "half_2")]
pub enum AHalfFloatAsAKey {}

/// `SmallVec` takes its spilled heap memory from `Global` alone.
///
/// ```
/// use grost_proto::{alloc::Global, codec::Decode, groto::Groto, shape::Encodable};
/// fn read<'de, T: Encodable<Groto> + Decode<'de, Groto, <T as Encodable<Groto>>::Single, A>, A>() {}
/// read::<smallvec_1::SmallVec<[u32; 4]>, Global>();
/// ```
///
/// ```compile_fail,E0277
/// use grost_proto::{alloc::Allocator, codec::Decode, groto::Groto, shape::Encodable};
/// fn read<'de, T: Encodable<Groto> + Decode<'de, Groto, <T as Encodable<Groto>>::Single, A>, A>() {}
/// fn under<A: Allocator + Clone>() {
///   read::<smallvec_1::SmallVec<[u32; 4]>, A>();
/// }
/// ```
#[cfg(all(feature = "smallvec_1", any(feature = "std", feature = "alloc")))]
pub enum ASmallVecInAnArena {}

/// `IndexMap` takes its memory from `Global` alone.
///
/// ```
/// use grost_proto::{alloc::Global, codec::Decode, groto::Groto, shape::Encodable};
/// fn read<'de, T: Encodable<Groto> + Decode<'de, Groto, <T as Encodable<Groto>>::Single, A>, A>() {}
/// read::<indexmap_2::IndexMap<u32, u32>, Global>();
/// ```
///
/// ```compile_fail,E0277
/// use grost_proto::{alloc::Allocator, codec::Decode, groto::Groto, shape::Encodable};
/// fn read<'de, T: Encodable<Groto> + Decode<'de, Groto, <T as Encodable<Groto>>::Single, A>, A>() {}
/// fn under<A: Allocator + Clone>() {
///   read::<indexmap_2::IndexMap<u32, u32>, A>();
/// }
/// ```
#[cfg(all(feature = "indexmap_2", feature = "std"))]
pub enum AnIndexMapInAnArena {}

/// `triomphe::Arc` takes its memory from `Global` alone.
///
/// ```
/// use grost_proto::{alloc::Global, codec::Decode, groto::Groto, shape::Encodable};
/// fn read<'de, T: Encodable<Groto> + Decode<'de, Groto, <T as Encodable<Groto>>::Single, A>, A>() {}
/// read::<triomphe_0_1::Arc<u32>, Global>();
/// ```
///
/// ```compile_fail,E0277
/// use grost_proto::{alloc::Allocator, codec::Decode, groto::Groto, shape::Encodable};
/// fn read<'de, T: Encodable<Groto> + Decode<'de, Groto, <T as Encodable<Groto>>::Single, A>, A>() {}
/// fn under<A: Allocator + Clone>() {
///   read::<triomphe_0_1::Arc<u32>, A>();
/// }
/// ```
#[cfg(all(
  feature = "triomphe_0_1",
  any(feature = "std", feature = "alloc"),
  target_has_atomic = "ptr"
))]
pub enum ATriompheArcInAnArena {}

/// `vitrina::Presence<T>` stands at an input field with the label `presence(..)` and has no
/// `Shape` of its own.
///
/// ```
/// use grost_proto::{groto::Groto, shape::Shape};
/// fn every_shape<T: Shape<Groto>>() {}
/// every_shape::<Option<u32>>();
/// ```
///
/// ```compile_fail,E0277
/// use grost_proto::{groto::Groto, shape::Shape};
/// fn every_shape<T: Shape<Groto>>() {}
/// every_shape::<vitrina::Presence<u32>>();
/// ```
#[cfg(any(feature = "std", feature = "alloc"))]
pub enum APresenceHasNoShape {}

/// A list cannot hold `vitrina::Presence<T>` elements: `Presence<T>` stands at a field and
/// nowhere else.
///
/// ```
/// use grost_proto::{groto::Groto, shape::Encodable};
/// fn encodable<T: Encodable<Groto>>() {}
/// encodable::<Vec<Option<u32>>>();
/// ```
///
/// ```compile_fail,E0277
/// use grost_proto::{groto::Groto, shape::Encodable};
/// fn encodable<T: Encodable<Groto>>() {}
/// encodable::<Vec<vitrina::Presence<u32>>>();
/// ```
#[cfg(any(feature = "std", feature = "alloc"))]
pub enum AListOfPresences {}

/// The inner type of a `Presence` field may not be nullable (`Selectable<Null = Never>`), because
/// `Presence::Value(None)` would write no record and collide with `Presence::Absent`.
///
/// ```
/// use grost_proto::{limits::Budget, narrow::complete_presence};
/// use vitrina::Presence;
/// let mut budget = Budget::default();
/// assert_eq!(complete_presence::<u32, _>(Presence::Value(7), &mut budget), Ok(Presence::Value(7)));
/// ```
///
/// ```compile_fail,E0271
/// use grost_proto::{limits::Budget, narrow::complete_presence};
/// use vitrina::Presence;
/// let mut budget = Budget::default();
/// let _ = complete_presence::<Option<u32>, _>(Presence::Null, &mut budget);
/// ```
pub enum APresenceOfAnOption {}

/// A `Presence` field's inner marker may not be a `NullMarker`.
///
/// ```
/// use grost_proto::{
///   codec::Whole,
///   context::SizeCx,
///   groto::{Context, encoding::Varint, field::{Head, len_presence}},
///   marker::ScalarMarker,
/// };
/// use vitrina::Presence;
/// type M = ScalarMarker<u32, Varint>;
/// const HEAD: Head = Head::field::<M>(3);
/// const CLEAR: Head = Head::null(3);
/// let ctx = Context::default();
/// assert_eq!(len_presence::<M, _, _>(&HEAD, &CLEAR, Presence::<&u32>::Null, &Whole, &mut SizeCx::new(&ctx)), 3);
/// ```
///
/// ```compile_fail,E0080
/// use grost_proto::{
///   codec::Whole,
///   context::SizeCx,
///   groto::{Context, encoding::Varint, field::{Head, len_presence}},
///   marker::{NullMarker, ScalarMarker},
/// };
/// use vitrina::Presence;
/// type M = NullMarker<ScalarMarker<u32, Varint>>;
/// const HEAD: Head = Head::field::<M>(3);
/// const CLEAR: Head = Head::null(3);
/// let ctx = Context::default();
/// let _ = len_presence::<M, _, _>(&HEAD, &CLEAR, Presence::<&Option<u32>>::Null, &Whole, &mut SizeCx::new(&ctx));
/// ```
pub enum APresenceWithNullMarker {}

/// A foreign type without a newtype has no `Encodable` or `Shape` of its own, so it cannot fill a
/// generic position; use `as = Proxy` at a concrete field or wrap it with `leaf!`.
///
/// ```
/// use grost_proto::{groto::Groto, shape::Encodable};
/// fn encodable<T: Encodable<Groto>>() {}
/// encodable::<u64>();
/// ```
///
/// ```compile_fail,E0277
/// use grost_proto::{groto::Groto, shape::Encodable};
/// fn encodable<T: Encodable<Groto>>() {}
/// encodable::<core::time::Duration>();
/// ```
pub enum AForeignTypeAtAGenericPosition {}

/// `WithWire` refuses an encoding that the scalar does not support (`wire = fixed32` on `u64`,
/// `wire = fixed64` on `String`).
///
/// ```
/// use grost_proto::{
///   groto::{Groto, encoding::Fixed64},
///   marker::WithWire,
///   shape::Encodable,
/// };
/// type Ok = <<u64 as Encodable<Groto>>::Single as WithWire<Fixed64>>::Out;
/// let _ = core::marker::PhantomData::<Ok>;
/// ```
///
/// ```compile_fail,E0277
/// use grost_proto::{
///   groto::{Groto, encoding::Fixed32},
///   marker::WithWire,
///   shape::Encodable,
/// };
/// type Bad = <<u64 as Encodable<Groto>>::Single as WithWire<Fixed32>>::Out;
/// let _ = core::marker::PhantomData::<Bad>;
/// ```
pub enum AnUnsupportedWireOption {}

/// `WithPacked` refuses `packed = varint` on scalars outside 16-, 32-, and 64-bit integers.
///
/// ```
/// use grost_proto::{
///   groto::{Groto, encoding::Varint},
///   marker::WithPacked,
///   shape::Encodable,
/// };
/// type Ok = <<u32 as Encodable<Groto>>::Element as WithPacked<Varint>>::Out;
/// let _ = core::marker::PhantomData::<Ok>;
/// ```
///
/// ```compile_fail,E0277
/// use grost_proto::{
///   groto::{Groto, encoding::Varint},
///   marker::WithPacked,
///   shape::Encodable,
/// };
/// type Bad = <<u8 as Encodable<Groto>>::Element as WithPacked<Varint>>::Out;
/// let _ = core::marker::PhantomData::<Bad>;
/// ```
pub enum AnUnsupportedPackedOption {}

/// `Repacked` refuses a map marker at the field level because a map has two packed elements (keys
/// and values): write `map(key(packed = varint))` or `map(value(packed = varint))`.
///
/// ```
/// use grost_proto::{
///   groto::{Groto, encoding::Varint},
///   marker::Repacked,
///   shape::Encodable,
/// };
/// type Ok = <<Vec<u32> as Encodable<Groto>>::Single as Repacked<Varint>>::Out;
/// let _ = core::marker::PhantomData::<Ok>;
/// ```
///
/// ```compile_fail,E0277
/// use std::collections::BTreeMap;
/// use grost_proto::{
///   groto::{Groto, encoding::Varint},
///   marker::Repacked,
///   shape::Encodable,
/// };
/// type Bad = <<BTreeMap<u32, u64> as Encodable<Groto>>::Single as Repacked<Varint>>::Out;
/// let _ = core::marker::PhantomData::<Bad>;
/// ```
#[cfg(any(feature = "std", feature = "alloc"))]
pub enum AMapRepackedAtFieldLevel {}

/// A `Proxy` whose `Repr` is read under `Global` alone (such as `String`) cannot decode `Via`
/// under an arena allocator.
///
/// ```
/// use grost_proto::{
///   alloc::Global,
///   codec::Decode,
///   error::Rejected,
///   groto::Groto,
///   marker::StringMarker,
///   proxy::{Proxy, Via},
/// };
/// struct Label(String);
/// struct AsText;
/// impl Proxy for AsText {
///   type For = Label;
///   type Repr = String;
///   fn to_repr(value: &Label) -> String { value.0.clone() }
///   fn from_repr(repr: String) -> Result<Label, Rejected> { Ok(Label(repr)) }
/// }
/// fn read<'de, T: Decode<'de, Groto, StringMarker, A>, A>() {}
/// read::<Via<AsText, Label>, Global>();
/// ```
///
/// ```compile_fail,E0277
/// use grost_proto::{
///   alloc::Allocator,
///   codec::Decode,
///   error::Rejected,
///   groto::Groto,
///   marker::StringMarker,
///   proxy::{Proxy, Via},
/// };
/// struct Label(String);
/// struct AsText;
/// impl Proxy for AsText {
///   type For = Label;
///   type Repr = String;
///   fn to_repr(value: &Label) -> String { value.0.clone() }
///   fn from_repr(repr: String) -> Result<Label, Rejected> { Ok(Label(repr)) }
/// }
/// fn read<'de, T: Decode<'de, Groto, StringMarker, A>, A>() {}
/// fn under<A: Allocator + Clone>() {
///   read::<Via<AsText, Label>, A>();
/// }
/// ```
#[cfg(any(feature = "std", feature = "alloc"))]
pub enum AGlobalProxyInAnArena {}
