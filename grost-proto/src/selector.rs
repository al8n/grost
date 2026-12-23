//! What is wanted of a value.
//!
//! The selector of a message has one bit for each field, at the field's place, and beside a field that
//! holds a message the selector of that message. A place is the rank of the field's tag among all the
//! tags that the message has, or once had.

use core::{fmt, fmt::Debug, hash::Hash};
#[cfg(any(feature = "std", feature = "alloc"))]
use std::boxed::Box;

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

  /// How the selector of a message holds this one, for one of its fields: that of a leaf as it is, and
  /// that of a message as [`Part<Self>`](Part).
  type Held: Held<Self>;

  /// Whether everything is wanted.
  fn is_all(&self) -> bool;

  /// Whether nothing is wanted. The selector of a leaf cannot say so.
  fn is_none(&self) -> bool;

  /// Adds what `other` wants.
  fn merge(&mut self, other: &Self);

  /// Wants what it left out of this version of the type, and lets go of what it wanted.
  ///
  /// The law: of each leaf of this version, exactly one of a selection and its flip wants it, and no
  /// flip is [`ALL`](Self::ALL), because it does not speak of later versions. *Nothing* becomes every
  /// field by its name, and so does a part of a field that is nothing.
  ///
  /// It is not its own inverse. *Everything* becomes nothing, and that every field by its name. The
  /// selector of a leaf has no fields, and stays as it is.
  fn flip(&mut self);

  /// Whether `wider`, merged with this one, is `wider` still.
  fn is_subset_of(&self, wider: &Self) -> bool {
    let mut both = wider.clone();
    both.merge(self);
    both == *wider
  }
}

mod sealed {
  pub trait Sealed {}
}

/// What stands beside the bit of a field. `()` and [`Part<S>`](Part) implement it, and nothing else
/// does: it is sealed.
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

  /// Holds a part, which is not everything.
  fn hold(part: S) -> Self;

  /// Holds everything, and lends it, so that a part can be read into its place. It must not stay
  /// everything.
  fn hold_all(&mut self) -> &mut S;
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
  fn hold(_: ()) -> Self {}

  #[inline]
  fn hold_all(&mut self) -> &mut () {
    self
  }
}

impl Selector for () {
  const ALL: Self = ();

  type Held = ();

  #[inline]
  fn is_all(&self) -> bool {
    true
  }

  #[inline]
  fn is_none(&self) -> bool {
    false
  }

  #[inline]
  fn merge(&mut self, _: &Self) {}

  #[inline]
  fn flip(&mut self) {}
}

/// The selector of a message inside another one. It is there only where the field is wanted in part.
///
/// With `std` or `alloc` it stands behind a pointer, whatever the message is. So a message can contain
/// itself. Without a heap it stands in place, and such a message has no selector (E0072).
#[cfg(any(feature = "std", feature = "alloc"))]
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Part<S>(Option<Box<S>>);

/// The selector of a message inside another one. It is there only where the field is wanted in part.
///
/// With `std` or `alloc` it stands behind a pointer, whatever the message is. So a message can contain
/// itself. Without a heap it stands in place, and such a message has no selector (E0072).
// In place it is everything where no part is wanted.
#[cfg(not(any(feature = "std", feature = "alloc")))]
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Part<S>(S);

impl<S> sealed::Sealed for Part<S> {}

#[cfg(any(feature = "std", feature = "alloc"))]
impl<S: Selector> Held<S> for Part<S> {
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
  fn hold(part: S) -> Self {
    Self(Some(Box::new(part)))
  }

  // The frame of whoever reads into it must have no room for an `S`.
  #[inline(never)]
  fn hold_all(&mut self) -> &mut S {
    self.0.insert(Box::new(S::ALL))
  }
}

#[cfg(not(any(feature = "std", feature = "alloc")))]
impl<S: Selector> Held<S> for Part<S> {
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
  fn hold(part: S) -> Self {
    Self(part)
  }

  // The frame of whoever reads into it must have no room for an `S`.
  #[inline(never)]
  fn hold_all(&mut self) -> &mut S {
    self.0 = S::ALL;
    &mut self.0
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

/// Adds what `theirs` wants of a field to what `mine` holds of it. `wanted` is the field's bit.
#[doc(hidden)]
pub fn merge_field<S: Selector, H: Held<S>>(wanted: bool, mine: &mut H, theirs: Want<'_, S>) {
  match theirs {
    Want::None => {}
    Want::All => *mine = H::WHOLE,
    Want::Part(part) if !wanted => *mine = H::hold(part.clone()),
    Want::Part(part) => {
      if let Some(mine) = mine.part_mut() {
        mine.merge(part);
      }
    }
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
