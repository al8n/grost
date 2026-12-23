//! What is wanted of a value.

use core::{fmt::Debug, hash::Hash};

/// What is wanted of a value.
///
/// `()` is the selector of a leaf. A leaf has no parts to choose from, and whether it is wanted at
/// all is a bit in the selector of the message around it.
pub trait Selector: Clone + Eq + Hash + Debug {
  /// Everything, what a later version of the type adds included.
  const ALL: Self;

  /// Whether everything is wanted.
  fn is_all(&self) -> bool;

  /// Whether nothing is wanted. The selector of a leaf cannot say so.
  fn is_none(&self) -> bool;

  /// Adds what `other` wants.
  fn merge(&mut self, other: &Self);

  /// Wants what it left out of this version of the type, and lets go of what it wanted.
  ///
  /// So of each field of this version either a selection or its flip wants it, and never both. No
  /// flip is [`ALL`](Self::ALL), because it does not speak of later versions: *nothing* becomes every
  /// field by its name. The selector of a leaf has no fields, and stays as it is.
  fn flip(&mut self);

  /// Whether `wider`, merged with this one, is `wider` still.
  fn is_subset_of(&self, wider: &Self) -> bool {
    let mut both = wider.clone();
    both.merge(self);
    both == *wider
  }
}

impl Selector for () {
  const ALL: Self = ();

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
