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
