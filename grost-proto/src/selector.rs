//! What is wanted of a value.
//!
//! The selector of a message has one bit for each field, at the field's place, and beside a field that
//! holds a message the selector of that message. A place is the rank of the field's tag among all the
//! tags that the message has, or once had.

#[cfg(not(any(feature = "std", feature = "alloc")))]
use core::marker::PhantomData;
use core::{
  fmt::{self, Debug},
  hash::{Hash, Hasher},
};
#[cfg(any(feature = "std", feature = "alloc"))]
use std::boxed::Box;

#[cfg(any(feature = "std", feature = "alloc"))]
use crate::alloc::boxed;
use crate::{
  alloc::{AllocError, Allocator, Global},
  error::DecodeError,
  limits::Budget,
};

#[doc(hidden)]
pub use places::Places;

mod macros;
mod places;
#[cfg(test)]
mod tests;

/// What is wanted of a value.
///
/// `()` is the selector of a leaf. A leaf has no parts to choose from, and whether it is wanted at
/// all is a bit in the selector of the message around it.
pub trait Selector: Clone + Eq + Hash + Debug {
  /// Everything, what a later version of the type adds included.
  const ALL: Self;

  /// How the selector of a message holds this one, for one of its fields: `()` for a leaf,
  /// [`InPlace<Self>`](InPlace) for a type that owns no memory, or [`Part<Self, A>`](Part) behind
  /// a pointer of `A`.
  type Held<A: Allocator + Clone>: Hold<Self, A>;

  /// Whether everything is wanted.
  fn is_all(&self) -> bool;

  /// Whether nothing is wanted. The selector of a leaf cannot say so.
  fn is_none(&self) -> bool;

  /// Adds what `other` wants. Its parts move, and nothing is allocated.
  fn merge(&mut self, other: Self);

  /// Wants what it left out of this version of the type, and lets go of what it wanted.
  ///
  /// The law: of each leaf of this version, exactly one of a selection and its flip wants it, and no
  /// flip is [`ALL`](Self::ALL), because it does not speak of later versions. *Nothing* becomes every
  /// field by its name, and so does a part of a field that is nothing.
  ///
  /// It is not its own inverse. *Everything* becomes nothing, and that every field by its name. The
  /// selector of a leaf has no fields, and stays as it is.
  fn flip(&mut self);

  /// Whether everything this selector wants is also wanted by `wider`. Walks both, and allocates
  /// nothing.
  fn is_subset_of(&self, wider: &Self) -> bool;
}

mod sealed {
  pub trait Sealed {}
}

/// What stands beside the bit of a field. `()`, [`InPlace<S>`](InPlace) and [`Part<S, A>`](Part)
/// implement it, and nothing else does: it is sealed.
///
/// One selection is one value. So a part stands only beside the bit of a field that is wanted in part,
/// and [`WHOLE`](Self::WHOLE) beside every other.
pub trait Held<S>: sealed::Sealed + Clone + Eq + Hash + Debug {
  /// It stands beside the bit of a field that is wanted whole, and beside a bit that is not set.
  const WHOLE: Self;

  /// The part that is wanted. `None` for [`WHOLE`](Self::WHOLE).
  fn part(&self) -> Option<&S>;

  /// The same, to be changed. It must not become everything.
  fn part_mut(&mut self) -> Option<&mut S>;

  /// The part that is wanted, by value. `None` for [`WHOLE`](Self::WHOLE).
  fn into_part(self) -> Option<S>;
}

/// Maps a held field's storage allocator and the reader's allocator `A` to the allocator under
/// which the child selector is read: `A` for `()` and [`InPlace`], and `B` for [`Part`].
// Kept separate from `Hold` so a `Hold<S, A>` bound never shadows normalization of
// `<Part<S, Global> as ReadAlloc>::Target<A>` to `Global`.
#[doc(hidden)]
pub trait ReadAlloc: sealed::Sealed {
  /// The allocator under which the child selector is read.
  type Target<A: Allocator + Clone>: Allocator + Clone;
}

impl ReadAlloc for () {
  type Target<A: Allocator + Clone> = A;
}

impl<S, B: Allocator + Clone> ReadAlloc for Part<S, B> {
  type Target<A: Allocator + Clone> = B;
}

impl<S> ReadAlloc for InPlace<S> {
  type Target<A: Allocator + Clone> = A;
}

/// How a part of a field gets its place, from `A` where it takes memory. Sealed through [`Held`].
pub trait Hold<S, A = Global>: Held<S> {
  /// Holds a part, which is not everything, taking memory from `alloc` where it needs any.
  ///
  /// # Errors
  ///
  /// [`AllocError`] when `alloc` gives no memory.
  #[doc(hidden)]
  fn hold(part: S, alloc: A) -> Result<Self, AllocError>;

  /// Holds everything, and lends it, so that a part can be read into its place. It must not stay
  /// everything.
  ///
  /// Where this allocates a box, `budget` is charged first and then asked for memory.
  ///
  /// # Errors
  ///
  /// [`MemoryLimit`](crate::error::DecodeErrorKind::MemoryLimit) and
  /// [`OutOfMemory`](crate::error::DecodeErrorKind::OutOfMemory) at `at`.
  #[doc(hidden)]
  fn hold_all(&mut self, at: usize, budget: &mut Budget<A>) -> Result<&mut S, DecodeError>;
}

impl sealed::Sealed for () {}

/// A leaf is never wanted in part, so its bit says all.
impl Held<()> for () {
  const WHOLE: Self = ();

  #[inline]
  fn part(&self) -> Option<&()> {
    None
  }

  #[inline]
  fn part_mut(&mut self) -> Option<&mut ()> {
    None
  }

  #[inline]
  fn into_part(self) -> Option<()> {
    None
  }
}

impl<A> Hold<(), A> for () {
  #[inline]
  fn hold(_: (), _: A) -> Result<Self, AllocError> {
    Ok(())
  }

  #[inline]
  fn hold_all(&mut self, _: usize, _: &mut Budget<A>) -> Result<&mut (), DecodeError> {
    Ok(self)
  }
}

impl Selector for () {
  const ALL: Self = ();

  type Held<A: Allocator + Clone> = ();

  #[inline]
  fn is_all(&self) -> bool {
    true
  }

  #[inline]
  fn is_none(&self) -> bool {
    false
  }

  #[inline]
  fn merge(&mut self, _: Self) {}

  #[inline]
  fn flip(&mut self) {}

  #[inline]
  fn is_subset_of(&self, _: &Self) -> bool {
    true
  }
}

/// The selector of a message inside another one. It is there only where the field is wanted in part.
///
/// With `std` or `alloc` it stands behind a pointer of `A`, so a message can contain itself.
/// Without a heap it stands in place, and such a message has no selector (E0072).
#[cfg(any(feature = "std", feature = "alloc"))]
#[derive(Clone)]
pub struct Part<S, A: Allocator = Global>(Option<Box<S, A>>);

/// The selector of a message inside another one. It is there only where the field is wanted in part.
///
/// With `std` or `alloc` it stands behind a pointer of `A`, so a message can contain itself.
/// Without a heap it stands in place, and such a message has no selector (E0072).
// In place it is everything where no part is wanted.
#[cfg(not(any(feature = "std", feature = "alloc")))]
pub struct Part<S, A: Allocator = Global>(S, PhantomData<A>);

#[cfg(not(any(feature = "std", feature = "alloc")))]
impl<S: Clone, A: Allocator + Clone> Clone for Part<S, A> {
  #[inline]
  fn clone(&self) -> Self {
    Self(self.0.clone(), PhantomData)
  }
}

impl<S: PartialEq, A: Allocator> PartialEq for Part<S, A> {
  #[inline]
  fn eq(&self, other: &Self) -> bool {
    self.0 == other.0
  }
}

impl<S: Eq, A: Allocator> Eq for Part<S, A> {}

impl<S: Hash, A: Allocator> Hash for Part<S, A> {
  #[inline]
  fn hash<H: Hasher>(&self, state: &mut H) {
    self.0.hash(state);
  }
}

impl<S: Debug, A: Allocator> Debug for Part<S, A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    self.0.fmt(f)
  }
}

impl<S, A: Allocator> sealed::Sealed for Part<S, A> {}

#[cfg(any(feature = "std", feature = "alloc"))]
impl<S: Selector, A: Allocator + Clone> Held<S> for Part<S, A> {
  const WHOLE: Self = Self(None);

  #[inline]
  fn part(&self) -> Option<&S> {
    self.0.as_deref()
  }

  #[inline]
  fn part_mut(&mut self) -> Option<&mut S> {
    self.0.as_deref_mut()
  }

  #[inline]
  fn into_part(self) -> Option<S> {
    self.0.map(|part| *part)
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl<S: Selector, A: Allocator + Clone> Hold<S, A> for Part<S, A> {
  #[inline]
  fn hold(part: S, alloc: A) -> Result<Self, AllocError> {
    boxed::boxed(part, alloc).map(|part| Self(Some(part)))
  }

  // The frame of whoever reads into it must have no room for an `S`.
  #[inline(never)]
  fn hold_all(&mut self, at: usize, budget: &mut Budget<A>) -> Result<&mut S, DecodeError> {
    budget.charge_elements(1, size_of::<S>(), at)?;
    Ok(self.0.insert(budget.boxed(S::ALL, at)?))
  }
}

#[cfg(not(any(feature = "std", feature = "alloc")))]
impl<S: Selector, A: Allocator + Clone> Held<S> for Part<S, A> {
  const WHOLE: Self = Self(S::ALL, PhantomData);

  #[inline]
  fn part(&self) -> Option<&S> {
    (!self.0.is_all()).then_some(&self.0)
  }

  #[inline]
  fn part_mut(&mut self) -> Option<&mut S> {
    (!self.0.is_all()).then_some(&mut self.0)
  }

  #[inline]
  fn into_part(self) -> Option<S> {
    (!self.0.is_all()).then_some(self.0)
  }
}

#[cfg(not(any(feature = "std", feature = "alloc")))]
impl<S: Selector, A: Allocator + Clone> Hold<S, A> for Part<S, A> {
  #[inline]
  fn hold(part: S, _: A) -> Result<Self, AllocError> {
    Ok(Self(part, PhantomData))
  }

  // The frame of whoever reads into it must have no room for an `S`.
  #[inline(never)]
  fn hold_all(&mut self, at: usize, budget: &mut Budget<A>) -> Result<&mut S, DecodeError> {
    budget.charge_elements(1, size_of::<S>(), at)?;
    self.0 = S::ALL;
    Ok(&mut self.0)
  }
}

/// The selector of a message that owns no memory, held in place inside its holder. Such a message
/// cannot contain itself, and its selector asks no allocator.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct InPlace<S>(S);

impl<S> sealed::Sealed for InPlace<S> {}

impl<S: Selector> Held<S> for InPlace<S> {
  const WHOLE: Self = Self(S::ALL);

  #[inline]
  fn part(&self) -> Option<&S> {
    (!self.0.is_all()).then_some(&self.0)
  }

  #[inline]
  fn part_mut(&mut self) -> Option<&mut S> {
    (!self.0.is_all()).then_some(&mut self.0)
  }

  #[inline]
  fn into_part(self) -> Option<S> {
    (!self.0.is_all()).then_some(self.0)
  }
}

impl<S: Selector, A> Hold<S, A> for InPlace<S> {
  #[inline]
  fn hold(part: S, _: A) -> Result<Self, AllocError> {
    Ok(Self(part))
  }

  #[inline]
  fn hold_all(&mut self, _: usize, _: &mut Budget<A>) -> Result<&mut S, DecodeError> {
    self.0 = S::ALL;
    Ok(&mut self.0)
  }
}

/// What is wanted of one field.
#[derive(Debug, PartialEq, Eq)]
pub enum Want<'s, S> {
  /// Nothing of it.
  None,
  /// All of it, what a later version adds included.
  All,
  /// Not everything. It is nothing where a reader knew the field, and nothing of what was wanted
  /// inside.
  Part(&'s S),
}

impl<S> Clone for Want<'_, S> {
  #[inline]
  fn clone(&self) -> Self {
    *self
  }
}

impl<S> Copy for Want<'_, S> {}

impl<'s, S: Selector> Want<'s, S> {
  /// From the field's bit, and from what stands beside it.
  #[inline]
  pub fn of(wanted: bool, held: &'s impl Held<S>) -> Self {
    if !wanted {
      return Self::None;
    }
    match held.part() {
      Some(part) => Self::Part(part),
      None => Self::All,
    }
  }

  /// Runs `f` with the selector that the value is read through: the part, or
  /// [`S::ALL`](Selector::ALL). `None` where nothing is wanted, so nobody reads whole what nobody asked
  /// for.
  #[inline]
  pub(crate) fn through<R>(self, f: impl FnOnce(&S) -> R) -> Option<R> {
    match self {
      Self::None => None,
      Self::All => Some(f(&S::ALL)),
      Self::Part(part) => Some(f(part)),
    }
  }
}

/// Adds what `theirs` wants of a field to what `mine` holds of it. `wanted` and `their_bit` are
/// the field's bits. Moves `theirs` instead of cloning, so nothing is allocated.
#[doc(hidden)]
pub fn merge_field<S: Selector, H: Held<S>>(
  wanted: bool,
  mine: &mut H,
  their_bit: bool,
  theirs: H,
) {
  if !their_bit {
    return;
  }
  if !wanted {
    *mine = theirs;
    return;
  }
  match (mine.part_mut(), theirs.into_part()) {
    (None, _) => {}
    (Some(_), None) => *mine = H::WHOLE,
    (Some(mine), Some(theirs)) => mine.merge(theirs),
  }
}

/// Whether what `mine` wants of a field is also wanted by `wider`.
#[doc(hidden)]
#[inline]
pub fn within<S: Selector>(mine: Want<'_, S>, wider: Want<'_, S>) -> bool {
  match (mine, wider) {
    (Want::None, _) | (_, Want::All) => true,
    (Want::Part(a), Want::Part(b)) => a.is_subset_of(b),
    (Want::All | Want::Part(_), Want::None) | (Want::All, Want::Part(_)) => false,
  }
}

/// Flips what is wanted of a field, and gives back its new bit. `wanted` is the old one.
#[doc(hidden)]
pub fn flip_field<S: Selector, H: Held<S>>(wanted: bool, held: &mut H) -> bool {
  if !wanted {
    return true;
  }
  let Some(part) = held.part_mut() else {
    return false;
  };
  part.flip();
  if part.is_none() {
    *held = H::WHOLE;
    return false;
  }
  true
}

/// Checks what [`message_selector!`](crate::message_selector) is given, while it is compiled.
///
/// # Panics
///
/// When the set has no byte, when the places do not ascend, or when one of them has no bit below the last
/// one of the set, which stands for what a later version adds.
#[doc(hidden)]
pub const fn check_places(places: &[u32], bytes: usize) {
  assert!(bytes > 0, "a set of places has one byte at least");
  let mut i = 0;
  while i < places.len() {
    assert!(
      (places[i] as usize) < bytes * 8 - 1,
      "the set of places has no bit for a field, or none behind the last one"
    );
    assert!(
      i == 0 || places[i - 1] < places[i],
      "the fields do not stand in the order of their places"
    );
    i += 1;
  }
}

/// A field by its place. [`message_selector!`](crate::message_selector) writes it for the index of a
/// message.
#[doc(hidden)]
pub trait Place: Copy + Into<u32> {
  /// How many places there are, up to that of the last field.
  const PLACES: u32;
}

/// Where the last one of these places ends.
#[doc(hidden)]
pub const fn behind_the_last(places: &[u32]) -> u32 {
  match places {
    [.., last] => *last + 1,
    [] => 0,
  }
}

/// Prints one field of a selector, if anything of it is wanted.
#[doc(hidden)]
pub fn show_field<S: Selector>(
  fields: &mut fmt::DebugSet<'_, '_>,
  name: &'static str,
  want: Want<'_, S>,
) {
  struct Field<'s, S>(&'static str, Option<&'s S>);

  impl<S: Debug> Debug for Field<'_, S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
      f.write_str(self.0)?;
      match self.1 {
        Some(part) => {
          f.write_str(": ")?;
          part.fmt(f)
        }
        None => Ok(()),
      }
    }
  }

  // A field that has the name of a keyword.
  let name = name.strip_prefix("r#").unwrap_or(name);
  match want {
    Want::None => {}
    Want::All => {
      fields.entry(&Field::<S>(name, None));
    }
    Want::Part(part) => {
      fields.entry(&Field(name, Some(part)));
    }
  }
}
