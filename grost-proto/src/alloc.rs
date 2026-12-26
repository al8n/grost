//! Where memory comes from.
//!
//! Whoever reads names an allocator, with [`DecodeCx::new_in`] or with one of the functions that
//! end in `_in`. Whoever names none has [`Global`]. What is read takes its memory there, and from
//! nobody else. Where the allocator has none to give, the answer is an `OutOfMemory`, and the
//! process goes on. That holds for [`Global`] too.
//!
//! | Under | is read |
//! |---|---|
//! | every allocator | what takes no memory: a number, `bool`, `char`, `half::f16`, `uuid::Uuid`, an enum, a [`leaf!`](crate::leaf) newtype, a [`Via`](crate::proxy::Via) whose proxy's `Repr` is read under every allocator, `&str`, `&[u8]`, `[T; N]`, `ArrayVec<T, N>`, an `Option` of what is read under that allocator, and a `vitrina::Presence` field whose inner value is read under that allocator (`Absent` and `Null` take no memory) |
//! | its own | `Vec<T, A>`, `Box<T, A>`, `Box<[T], A>`, a map that borrows, as `Vec<(K, V), A>`, [`Numbers<'_, E, A>`], a [`Via`](crate::proxy::Via) whose proxy's `Repr` is read under `A`, the handles of packvec (such as `Utf8Bytes<A>`, `Bytes<A>` and `packvec::Vec<T, S, A>` under `list(..)`), and `cower::Cow` under the allocator of its policy's owned type |
//! | [`Global`] alone | `String`, `Box<str>`, `Cow`, `Rc<T>`, `Rc<str>`, `Rc<[T]>`, `Arc<T>`, `Arc<str>`, `Arc<[T]>`, `BTreeMap`, `BTreeSet`, `HashMap`, `HashSet`, `bytes::Bytes`, `SmallVec`, `IndexMap`, `IndexSet`, `triomphe::Arc` (`Arc<T>`, `Arc<str>`, `Arc<[T]>`), and a [`Via`](crate::proxy::Via) whose proxy's `Repr` is read under [`Global`] alone, for which stable Rust or the crate takes no allocator |
//!
//! A borrowed shape is read under an allocator exactly where the type that owns is. So the message
//! of a `String` has none in an arena, though the text itself would be lent.
//!
//! A container gets a clone of the allocator, and gives its memory back to that one. So nothing is
//! asked of a clone, and an allocator behind an `Arc` is counted once for each container: lend it,
//! or give a handle that has no size.
//!
//! **What does not answer.** `BTreeMap`, `BTreeSet`, `std::rc::Rc` (`Rc<T>`, `Rc<str>`, `Rc<[T]>`)
//! and `std::sync::Arc` (`Arc<T>`, `Arc<str>`, `Arc<[T]>`) end the process where memory is
//! refused, because std has no stable fallible constructor for them. `HashMap`, `HashSet`,
//! `Box<[T], A>`, `SmallVec`, `IndexMap`, `IndexSet` and `triomphe::Arc` (`Arc<T>`, `Arc<str>`,
//! `Arc<[T]>`) reserve or allocate fallibly and answer `OutOfMemory`. A `Clone` ends the process on
//! refusal by its form (including `triomphe::Arc<[T]>` `merge`, `grow`, `join`, and `Complete`
//! when `T::clone` allocates). [`to_owned_shape`](crate::shape::IntoOwnedShape::to_owned_shape) is
//! the copy that answers.
//!
//! A writer takes the caller's allocator for lengths behind the sixteenth, and where that gives
//! none the list ends with no error. A selector and its report take their memory from the
//! allocator named in [`selector::decode_in`](crate::groto::selector::decode_in) or in its
//! setters, and answer where there is none.
//!
//! # For a container of another crate
//!
//! One that is filled by [`Elements`](crate::codec::Elements) or [`Grow`](crate::codec::Grow) does
//! what `Vec` does here: it asks [`Budget::list`] for an empty list and [`Budget::make_room`] for
//! room, which charges the limit first and then asks the allocator, and never pushes into a list
//! that is full. For that list would make room by itself, and end the process where there is none.
//!
//! [`DecodeCx::new`]: crate::context::DecodeCx::new
//! [`DecodeCx::new_in`]: crate::context::DecodeCx::new_in
//! [`Budget::list`]: crate::limits::Budget#method.list
//! [`Budget::make_room`]: crate::limits::Budget#method.make_room
//! [`Numbers<'_, E, A>`]: crate::numbers::Numbers

#[cfg(any(feature = "std", feature = "alloc"))]
pub(crate) mod boxed;

pub use core::alloc::{AllocError, Allocator};
#[cfg(any(feature = "std", feature = "alloc"))]
pub use std::alloc::Global;

/// The allocator of whoever names none. A build without a heap has nothing to give, so this one refuses
/// each request. It is that of packvec's handles, whose default one lies over it too.
#[cfg(not(any(feature = "std", feature = "alloc")))]
pub type Global = <packvec::Bytes as sealed::Of>::Alloc;

#[cfg(not(any(feature = "std", feature = "alloc")))]
mod sealed {
  /// The allocator of a handle.
  pub trait Of {
    type Alloc;
  }

  impl<T, S: packvec::InlineSize, A: packvec::Allocator> Of for packvec::Vec<T, S, A> {
    type Alloc = A;
  }
}

/// Marks a type with [`Default`] through a higher-ranked lifetime parameter.
///
/// Inherent constructors and decoders on a message's default allocator bound that allocator with
/// `for<'x> D: DefaultIn<'x>` so a default allocator that does not implement `Default` leaves
/// those methods unavailable instead of rejecting the impl block.
#[doc(hidden)]
pub trait DefaultIn<'x>: Default {}

impl<T: Default> DefaultIn<'_> for T {}

/// The default allocator as a value, under both heap and no-heap builds.
#[doc(hidden)]
#[inline]
pub fn global() -> Global {
  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    Global
  }
  #[cfg(not(any(feature = "std", feature = "alloc")))]
  {
    Global::default()
  }
}
