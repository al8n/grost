//! Why a value could not be written, and why an input was refused.

use core::alloc::AllocError;

mod decode;
mod encode;

pub use decode::{DecodeError, DecodeErrorKind, Rejected};
pub use encode::{EncodeError, NoRoom};

/// A partial value that lacks a field which may not be null.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, thiserror::Error)]
#[error("the field `{field}` is missing, and it may not be null")]
pub struct Incomplete {
  field: &'static str,
}

impl Incomplete {
  /// The error for this field.
  #[inline]
  pub const fn new(field: &'static str) -> Self {
    Self { field }
  }

  /// The name of the field.
  #[inline]
  pub const fn field(&self) -> &'static str {
    self.field
  }
}

/// Why a value could not go to a part of itself, or back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, thiserror::Error)]
#[non_exhaustive]
pub enum CompleteError {
  /// It lacks a field that may not be null.
  #[error(transparent)]
  Incomplete(#[from] Incomplete),
  /// The new value takes more memory than the old one did, by more than the budget has left.
  #[error("the new value takes more memory than the limit allows")]
  MemoryLimit,
  /// The allocator gave no memory. The limit had allowed it.
  #[error("the allocator gave no memory")]
  OutOfMemory,
}

impl From<AllocError> for CompleteError {
  #[inline]
  fn from(_: AllocError) -> Self {
    Self::OutOfMemory
  }
}

/// A borrowed message was changed after it was decoded, so nothing can be let go of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, thiserror::Error)]
#[error("a borrowed message was changed after it was decoded")]
pub struct Edited;

/// Why nothing was let go of a partial shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, thiserror::Error)]
#[non_exhaustive]
pub enum NotNarrowedKind {
  /// More is wanted than the shape was read through.
  #[error("more is wanted than the shape was read through")]
  MoreWanted,
  /// The shape was changed after it was read.
  #[error(transparent)]
  Edited(#[from] Edited),
}

/// A partial shape that was not [narrowed](crate::narrow::narrow). It gives the shape back, and says
/// why.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{kind}")]
pub struct NotNarrowed<T> {
  shape: T,
  kind: NotNarrowedKind,
}

impl<T> NotNarrowed<T> {
  #[inline]
  pub(crate) const fn new(shape: T, kind: NotNarrowedKind) -> Self {
    Self { shape, kind }
  }

  /// Why it was not narrowed.
  #[inline]
  pub const fn kind(&self) -> NotNarrowedKind {
    self.kind
  }

  /// The shape. For [`MoreWanted`](NotNarrowedKind::MoreWanted) it is as it was. For
  /// [`Edited`](NotNarrowedKind::Edited) a list may have let go of something in the elements before the
  /// one that was changed.
  #[inline]
  pub fn into_shape(self) -> T {
    self.shape
  }
}

/// A slice has another length than the list that was to be copied to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, thiserror::Error)]
#[error("a slice of length {found} for a list of length {expected}")]
pub struct WrongLength {
  expected: usize,
  found: usize,
}

impl WrongLength {
  #[inline]
  pub(crate) const fn new(expected: usize, found: usize) -> Self {
    Self { expected, found }
  }

  /// The length of the list.
  #[inline]
  pub const fn expected(&self) -> usize {
    self.expected
  }

  /// The length of the slice.
  #[inline]
  pub const fn found(&self) -> usize {
    self.found
  }
}
