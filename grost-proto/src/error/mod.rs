//! Why a value could not be written, and why an input was refused.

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
