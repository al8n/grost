//! What a Rust type is: how it is written, and which other shapes it has.
//!
//! Four traits say it. Two of them name no flavor, and two do. Each pair is cut where a borrow stops:
//!
//! | A type | is written: [`Selectable`], [`Encodable`] | is read | has other shapes: [`OwnedShape`], [`Shape`] |
//! |---|---|---|---|
//! | that owns its data, and `Cow<'_, str>` | yes | yes | yes |
//! | with a lifetime parameter | yes | by borrowing from the input | no |
//! | `&str`; `&[u8]` under the label `bytes` | yes | the same | no |
//! | any other `&T`; `&mut T`; `str`, `[T]` | yes | no: an input holds bytes, and no `T` to point to | no |

use core::{fmt::Debug, hash::Hash};
#[cfg(any(feature = "std", feature = "alloc"))]
use std::vec::Vec;

#[cfg(any(feature = "std", feature = "alloc"))]
use crate::alloc::Allocator;
use crate::{
  alloc::Global,
  codec::{Decode, EachRef, Grow, PartialDecode, PartialEncode, ReadList},
  context::DecodeCx,
  error::{CompleteError, DecodeError, Edited},
  flavor::Flavor,
  limits::Budget,
  marker::{ListMarker, NullMarker, SetMarker, Wire},
  selector::Selector,
};

mod argument;
mod array;
#[cfg(feature = "arrayvec_0_7")]
mod arrayvec;
#[cfg(feature = "std")]
mod hash;
#[cfg(feature = "indexmap_2")]
mod indexmap;
pub(crate) mod leaf;
pub(crate) mod list;
#[cfg(any(feature = "std", feature = "alloc"))]
mod map;
mod option;
mod packed;
pub(crate) mod pointer;
mod presence;
#[cfg(any(feature = "std", feature = "alloc"))]
mod set;
#[cfg(any(feature = "std", feature = "alloc"))]
pub(crate) mod slice_ptr;
#[cfg(feature = "smallvec_1")]
mod smallvec;
#[cfg(any(
  feature = "std",
  all(feature = "indexmap_2", any(feature = "std", feature = "alloc"))
))]
pub(crate) mod table;
#[cfg(all(test, any(feature = "std", feature = "alloc")))]
mod tests;
#[cfg(any(feature = "std", feature = "alloc"))]
pub(crate) mod tree;
#[cfg(all(feature = "triomphe_0_1", target_has_atomic = "ptr"))]
mod triomphe;

pub use argument::{Arg, CompleteArg, EncodeParam, OwnedArg, Param};

/// A type that has a null. It has no values.
#[derive(Debug, Clone, Copy)]
pub enum Maybe {}

/// A type that has no null. It has no values.
#[derive(Debug, Clone, Copy)]
pub enum Never {}

/// What every type says of itself, a borrow too.
pub trait Selectable {
  /// What can be wanted of a value.
  type Selector: Selector;
  /// [`Maybe`] for `Option<T>`, and for a pointer or a reference to one. [`Never`] for every other
  /// type.
  type Null;
}

/// A message: what is known of its fields, whatever the flavor.
pub trait Message: Selectable {
  /// One of its fields, by its place: the rank of its tag among all the tags of the message, from 0.
  /// The tag of a field that is gone counts too.
  type Index: Copy + Ord + Hash + Debug + Into<u32>;

  /// Its name in the schema.
  const NAME: &'static str;

  /// The tag at each place, the reserved ones too. Empty where the type declares none. A null element is
  /// looked up here, so they ascend.
  const TAGS: &'static [u32];

  /// Whether anything of this field is wanted.
  fn selects(sel: &Self::Selector, field: Self::Index) -> bool;
}

/// The tags of a message, which have to ascend.
///
/// # Panics
///
/// When they do not. In [`Message::TAGS`] that is a compile error.
#[doc(hidden)]
pub const fn ascending(tags: &'static [u32]) -> &'static [u32] {
  let mut i = 1;
  while i < tags.len() {
    assert!(tags[i - 1] < tags[i], "the tags of a message do not ascend");
    i += 1;
  }
  tags
}

/// A type that owns what it holds, and its partial form. The same under every flavor. [`Complete`] has
/// the ways there and back.
///
/// A borrow has none of it, because nothing can be turned back into a borrow. So a function asks for
/// as little as it needs:
///
/// - One that only writes asks for `T: Encodable<F> + ?Sized`, and takes every type, `str` and `&T`
///   too.
/// - One that reads by borrowing adds `Decode<'de, F, <T as Encodable<F>>::Single>`.
/// - One that needs another shape asks for `T: Shape<F>`. The other shapes come from the type with
///   owned fields, and a borrowed one that reads without a copy is among them: [`Shape::Ref`].
#[diagnostic::on_unimplemented(
  message = "`{Self}` has no partial form",
  note = "a reference, or a type with a lifetime parameter, has one form, its own. It is written, whole or in part, and read where the input can lend what it holds",
  note = "derive the type with owned fields, and it has a partial form, a borrowed one that reads without a copy, and a lazy one",
  note = "a `Presence<T>` stands at a field with the label `presence(..)` and nowhere else"
)]
pub trait OwnedShape: Selectable + Sized {
  /// The partial shape as an element: `Option<T::Partial>` for `Option<T>`, so a list keeps its nulls.
  type Partial: Keep<Self::Selector>;
  /// The partial shape at a field, never an `Option`: a field is `Option<T::PartialValue>`.
  type PartialValue: Keep<Self::Selector>;
}

/// The ways from a value to a part of it, and back.
///
/// A part can be larger than its whole, and a whole larger than its part. So each way is given a
/// `budget`, which pays for what the new value takes more than the old one did, and says no where too
/// little is left.
///
/// What takes the place of a list or a box takes its memory from the same allocator, whatever that
/// of the budget is. The budget's own gives what is made out of nothing, such as the box of a
/// missing null.
#[diagnostic::on_unimplemented(
  message = "`{Self}` has no partial form",
  note = "a reference, or a type with a lifetime parameter, has one form, its own. It is written, whole or in part, and read where the input can lend what it holds",
  note = "derive the type with owned fields, and it has a partial form, a borrowed one that reads without a copy, and a lazy one"
)]
pub trait Complete<A = Global>: OwnedShape {
  /// The value as an element of a partial list.
  ///
  /// # Errors
  ///
  /// [`MemoryLimit`](CompleteError::MemoryLimit) when the budget has too little left, and
  /// [`OutOfMemory`](CompleteError::OutOfMemory) when the allocator has.
  fn into_partial(self, budget: &mut Budget<A>) -> Result<Self::Partial, CompleteError>;

  /// The value at a field of a partial message. `None` for a null.
  ///
  /// # Errors
  ///
  /// As for [`into_partial`](Self::into_partial).
  fn into_partial_value(
    self,
    budget: &mut Budget<A>,
  ) -> Result<Option<Self::PartialValue>, CompleteError>;

  /// The way back from [`into_partial`](Self::into_partial). `budget` pays for what the whole value
  /// takes more than the partial one did.
  ///
  /// The whole can be far larger. A missing null takes memory in a `Box`, and a field that has no
  /// place in the format stands in the whole type alone. So a budget serves as many values as came
  /// from one input: a list is completed in one call, `<Vec<T> as Complete>::complete(list, budget)`.
  ///
  /// # Errors
  ///
  /// [`Incomplete`](CompleteError::Incomplete) when a field is missing that may not be null,
  /// [`MemoryLimit`](CompleteError::MemoryLimit) when the budget has too little left, and
  /// [`OutOfMemory`](CompleteError::OutOfMemory) when the allocator has.
  fn complete(partial: Self::Partial, budget: &mut Budget<A>) -> Result<Self, CompleteError>;

  /// The way back from [`into_partial_value`](Self::into_partial_value).
  ///
  /// # Errors
  ///
  /// As for [`complete`](Self::complete).
  fn complete_value(
    partial: Self::PartialValue,
    budget: &mut Budget<A>,
  ) -> Result<Self, CompleteError>;

  /// What a field stands for that a partial value lacks: `Some(None)` for `Option<T>`. `None`: the type
  /// has no null, so the value is incomplete.
  ///
  /// [`complete`](Self::complete) alone asks this. A decoder asks [`Decode::null`] for a field that did
  /// not come.
  ///
  /// # Errors
  ///
  /// [`MemoryLimit`](CompleteError::MemoryLimit) when a pointer needs more memory for the null than is
  /// left, and [`OutOfMemory`](CompleteError::OutOfMemory) when the allocator has none.
  #[inline]
  fn absent(budget: &mut Budget<A>) -> Result<Option<Self>, CompleteError> {
    let _ = budget;
    Ok(None)
  }

  /// A whole list, each value as an element of a partial one. Where a value is its own part, as
  /// each leaf is, this is the list itself.
  ///
  /// # Errors
  ///
  /// As for [`into_partial`](Self::into_partial).
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[doc(hidden)]
  fn list_into_partial(
    list: Vec<Self, A>,
    budget: &mut Budget<A>,
  ) -> Result<Vec<Self::Partial, A>, CompleteError>
  where
    A: Allocator + Clone,
  {
    budget.charge_growth::<Self, Self::Partial>(list.len())?;
    list::mapped(list, |item| item.into_partial(budget))
  }

  /// The way back from [`list_into_partial`](Self::list_into_partial).
  ///
  /// # Errors
  ///
  /// As for [`complete`](Self::complete).
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[doc(hidden)]
  fn complete_list(
    list: Vec<Self::Partial, A>,
    budget: &mut Budget<A>,
  ) -> Result<Vec<Self, A>, CompleteError>
  where
    A: Allocator + Clone,
  {
    budget.charge_growth::<Self::Partial, Self>(list.len())?;
    list::mapped(list, |item| Self::complete(item, budget))
  }
}

/// Lets go of what a selector does not want.
pub trait Keep<S> {
  /// Keeps what `sel` wants. Whether a field is wanted at all is for whoever holds it.
  ///
  /// # Errors
  ///
  /// [`Edited`] for a borrowed message that was changed after it was decoded. A list may have let go
  /// of something in the elements before it.
  fn keep(&mut self, sel: &S) -> Result<(), Edited>;
}

/// How a flavor writes a type that stands without a label. A function that only writes asks for this.
///
/// One schema type can stand in three places, so there are three markers. For `u32` under groto they
/// are a varint, a varint, and four bytes. For `Option<u32>` they are a varint, and then
/// [`NullMarker`] of each of the other two.
#[diagnostic::on_unimplemented(
  message = "`{Self}` has no encoding of its own under `{F}`",
  note = "a type of another crate is written through a label at its field, such as `as = ..`, or through a newtype",
  note = "a `Presence<T>` stands at a field with the label `presence(..)` and nowhere else"
)]
pub trait Encodable<F: Flavor>:
  Selectable
  + PartialEncode<F, <Self as Encodable<F>>::Element>
  + PartialEncode<F, <Self as Encodable<F>>::Single>
{
  /// The schema type without its null.
  type Value: Wire<F, Selector = <Self as Selectable>::Selector>;
  /// Behind an identifier of its own.
  type Single: Wire<F, Selector = <Self as Selectable>::Selector>;
  /// Inside a packed container.
  type Element: Wire<F, Selector = <Self as Selectable>::Selector>;

  /// `Some` for a container alone, and for what points to one: the wire type of its elements behind an
  /// identifier of their own.
  ///
  /// Where a container fills a type parameter, a reader refuses such an element by it. So it has no
  /// default: a container that forgot it would lose a list without an error.
  const STREAM_ELEMENT: Option<F::WireType>;
}

/// The shapes that borrow from an input, of a type that owns what it holds.
///
/// Every bound that generic code needs for reading is written here, once. A later version may add a
/// function to it, and each such function has a body.
///
/// `A` is the allocator that the lists and boxes of each shape lie in. A type has its borrowed
/// shapes under an allocator exactly where it is read under it itself.
#[diagnostic::on_unimplemented(
  message = "`{Self}` has no borrowed and no lazy form under `{F}`",
  note = "a reference, or a type with a lifetime parameter, has one form, its own. It is written, whole or in part, and read where the input can lend what it holds",
  note = "derive the type with owned fields, and it has a partial form, a borrowed one that reads without a copy, and a lazy one",
  note = "here its memory would come from `{A}`. A type is read under the allocator that its own lists and boxes have, so whatever holds it needs the same one. A `String` and a tree of std are read under `Global` alone, and a `packvec::Utf8Bytes<A>` is a text under any",
  note = "a `Presence<T>` stands at a field with the label `presence(..)` and nowhere else"
)]
// The bounds on `Partial` and `PartialValue` stand in the supertrait, because there they are implied
// wherever `Shape<F>` is used, and in a `where` clause they are not. Above the brace a marker is
// written `<Self as Encodable<F>>::Element`: `Self::Element` is a cycle to rustc.
pub trait Shape<F: Flavor, A = Global>:
  OwnedShape<
    Partial: PartialCodec<F, <Self as Encodable<F>>::Element, A>
               + PartialCodec<F, <Self as Encodable<F>>::Single, A>,
    PartialValue: PartialCodec<F, <Self as Encodable<F>>::Value, A>,
  > + Complete<A>
  + Encodable<F>
  + DecodeOwned<F, <Self as Encodable<F>>::Element, A>
  + DecodeOwned<F, <Self as Encodable<F>>::Single, A>
{
  /// The whole value, borrowed.
  type Ref<'a>: Borrowed<F, Self::Element, Self, A> + Borrowed<F, Self::Single, Self, A>
  where
    Self: 'a;
  /// A part of the value, borrowed, as an element.
  type PartialRef<'a>: Borrowed<F, Self::Element, <Self as OwnedShape>::Partial, A>
    + Borrowed<F, Self::Single, <Self as OwnedShape>::Partial, A>
    + Keep<<Self as Selectable>::Selector>
  where
    Self: 'a;
  /// A part of the value, borrowed, at a field: never an `Option`.
  type PartialRefValue<'a>: Borrowed<F, Self::Value, <Self as OwnedShape>::PartialValue, A>
    + Keep<<Self as Selectable>::Selector>
  where
    Self: 'a;

  /// How a list of `Self` borrows: a `Vec` of borrows, or a view.
  type ListRef<'a>: BorrowedList<'a, F, Self::Element, Self, Self::Ref<'a>, A>
  where
    Self: 'a;
  /// The same for a list whose elements may be null.
  type NullListRef<'a>: BorrowedList<'a, F, NullMarker<Self::Element>, Option<Self>, Option<Self::Ref<'a>>, A>
  where
    Self: 'a;
  /// How a list of `Self` borrows of which a part is wanted.
  type PartialListRef<'a>: BorrowedList<'a, F, Self::Element, <Self as OwnedShape>::Partial, Self::PartialRef<'a>, A>
    + Keep<<Self as Selectable>::Selector>
  where
    Self: 'a;
  /// The same for a list whose elements may be null.
  type NullPartialListRef<'a>: BorrowedList<
      'a,
      F,
      NullMarker<Self::Element>,
      Option<<Self as OwnedShape>::Partial>,
      Option<Self::PartialRef<'a>>,
      A,
    > + Keep<<Self as Selectable>::Selector>
  where
    Self: 'a;

  /// For a null element, and for a field that did not come, as [`Decode::null`] is. `None`: the type
  /// has no null.
  ///
  /// # Errors
  ///
  /// As for [`Decode::null`].
  #[inline]
  fn null_ref<'a>(
    at: usize,
    cx: &mut DecodeCx<'_, F, A>,
  ) -> Result<Option<Self::Ref<'a>>, DecodeError>
  where
    Self: 'a,
  {
    let _ = (at, cx);
    Ok(None)
  }

  /// As [`null_ref`](Self::null_ref), for a part of the value.
  ///
  /// # Errors
  ///
  /// As for [`Decode::null`].
  #[inline]
  fn null_partial_ref<'a>(
    at: usize,
    cx: &mut DecodeCx<'_, F, A>,
  ) -> Result<Option<Self::PartialRef<'a>>, DecodeError>
  where
    Self: 'a,
  {
    let _ = (at, cx);
    Ok(None)
  }

  /// Reads one value of [`Single`](Encodable::Single).
  ///
  /// # Errors
  ///
  /// As for [`Decode::decode`].
  fn decode_ref<'a>(
    r: &mut F::Reader<'a>,
    cx: &mut DecodeCx<'_, F, A>,
  ) -> Result<Self::Ref<'a>, DecodeError>
  where
    Self: 'a;

  /// Reads one value of [`Element`](Encodable::Element).
  ///
  /// # Errors
  ///
  /// As for [`Decode::decode`].
  fn decode_ref_element<'a>(
    r: &mut F::Reader<'a>,
    cx: &mut DecodeCx<'_, F, A>,
  ) -> Result<Self::Ref<'a>, DecodeError>
  where
    Self: 'a;

  /// Reads a part of one value of [`Value`](Encodable::Value), for a field.
  ///
  /// # Errors
  ///
  /// As for [`Decode::decode`].
  fn decode_partial_ref<'a>(
    r: &mut F::Reader<'a>,
    sel: &<Self as Selectable>::Selector,
    cx: &mut DecodeCx<'_, F, A>,
  ) -> Result<Self::PartialRefValue<'a>, DecodeError>
  where
    Self: 'a;

  /// Reads a part of one value of [`Single`](Encodable::Single).
  ///
  /// # Errors
  ///
  /// As for [`Decode::decode`].
  fn decode_partial_ref_single<'a>(
    r: &mut F::Reader<'a>,
    sel: &<Self as Selectable>::Selector,
    cx: &mut DecodeCx<'_, F, A>,
  ) -> Result<Self::PartialRef<'a>, DecodeError>
  where
    Self: 'a;

  /// Reads a part of one value of [`Element`](Encodable::Element).
  ///
  /// # Errors
  ///
  /// As for [`Decode::decode`].
  fn decode_partial_ref_element<'a>(
    r: &mut F::Reader<'a>,
    sel: &<Self as Selectable>::Selector,
    cx: &mut DecodeCx<'_, F, A>,
  ) -> Result<Self::PartialRef<'a>, DecodeError>
  where
    Self: 'a;
}

/// From a borrowed value to an owned one. It names its target, because `&str` becomes a
/// `packvec::Utf8Bytes`, a `String` or another text.
///
/// `A` is the allocator of the copy. The lists and boxes of the borrowed value may lie in another
/// one. So what was read into an arena can be copied into what outlives it.
pub trait IntoOwnedShape<F: Flavor, T, A = Global> {
  /// Copies what is borrowed.
  ///
  /// # Errors
  ///
  /// [`MemoryLimit`](crate::error::DecodeErrorKind::MemoryLimit) when the copy needs more memory
  /// than is left, and [`OutOfMemory`](crate::error::DecodeErrorKind::OutOfMemory) when the
  /// allocator has none. No byte of the input is at fault here, so such an error has no position.
  /// Its offset is always 0, and says nothing.
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, F, A>) -> Result<T, DecodeError>;
}

/// A borrowed list whose elements become `T`. Every owned list builds itself from it.
#[allow(
  clippy::len_without_is_empty,
  reason = "`len` is for whoever makes room, and nobody asks whether the list is empty"
)]
pub trait IntoOwnedList<F: Flavor, T, A = Global> {
  /// How many elements there are.
  fn len(&self) -> usize;

  /// Gives each element to `push`, converted.
  ///
  /// # Errors
  ///
  /// Those of the conversions, and of `push`.
  fn each_owned(
    &self,
    cx: &mut DecodeCx<'_, F, A>,
    push: impl FnMut(T) -> Result<(), DecodeError>,
  ) -> Result<(), DecodeError>;
}

/// Reads from an input of any lifetime, and so keeps nothing of it.
///
/// It only names a set of bounds, and every type that meets them has it.
pub trait DecodeOwned<F: Flavor, M: Wire<F>, A = Global>: for<'de> Decode<'de, F, M, A> {}

impl<F: Flavor, M: Wire<F>, A, T: for<'de> Decode<'de, F, M, A>> DecodeOwned<F, M, A> for T {}

/// The codec of a partial shape that owns what it holds.
///
/// It only names a set of bounds, and every type that meets them has it.
pub trait PartialCodec<F: Flavor, M: Wire<F>, A = Global>:
  PartialEncode<F, M> + for<'de> PartialDecode<'de, F, M, A>
{
}

impl<F, M, A, T> PartialCodec<F, M, A> for T
where
  F: Flavor,
  M: Wire<F>,
  T: PartialEncode<F, M> + for<'de> PartialDecode<'de, F, M, A>,
{
}

/// What a borrowed value can do. `T` is what it becomes when it is copied. It can be printed and cloned,
/// so whatever holds it can be.
///
/// It only names a set of bounds, and every type that meets them has it.
pub trait Borrowed<F: Flavor, M: Wire<F>, T, A = Global>:
  PartialEncode<F, M> + IntoOwnedShape<F, T, A> + Debug + Clone
{
}

impl<F, M, T, A, R> Borrowed<F, M, T, A> for R
where
  F: Flavor,
  M: Wire<F>,
  R: PartialEncode<F, M> + IntoOwnedShape<F, T, A> + Debug + Clone,
{
}

/// What a borrowed list can do. Its elements are `R`, and become `T` when they are copied. It can be printed
/// and cloned, as [`Borrowed`] can.
///
/// A set borrows as a list does, so it is written as either. A list that comes as one record for each
/// element grows one [at a time](Grow), and is written so from [each element](EachRef).
///
/// It only names a set of bounds, and every type that meets them has it.
pub trait BorrowedList<'a, F: Flavor, M: Wire<F>, T, R, A = Global>:
  PartialEncode<F, ListMarker<M>>
  + PartialEncode<F, SetMarker<M>>
  + IntoOwnedList<F, T, A>
  + ReadList<'a, F, M, R, A>
  + Grow<'a, F, R, A>
  + EachRef<R>
  + Debug
  + Clone
{
}

impl<'a, F, M, T, R, A, L> BorrowedList<'a, F, M, T, R, A> for L
where
  F: Flavor,
  M: Wire<F>,
  L: PartialEncode<F, ListMarker<M>>
    + PartialEncode<F, SetMarker<M>>
    + IntoOwnedList<F, T, A>
    + ReadList<'a, F, M, R, A>
    + Grow<'a, F, R, A>
    + EachRef<R>
    + Debug
    + Clone,
{
}
