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

/// An opaque value without its label. Without one an array of bytes is a list of numbers.
///
/// ```
/// use grost_proto::{groto::Groto, shape::Encodable};
/// fn encodable<T: Encodable<Groto>>() {}
/// encodable::<u128>();
/// ```
///
/// ```compile_fail,E0277
/// use grost_proto::{groto::Groto, shape::Encodable};
/// fn encodable<T: Encodable<Groto>>() {}
/// encodable::<[u8; 16]>();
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
