/// Why a value could not be encoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, thiserror::Error)]
#[non_exhaustive]
pub enum EncodeError {
  /// More was written than the output has room for.
  #[error(transparent)]
  NoRoom(#[from] NoRoom),
  /// A length that a prefix of 32 bits cannot hold.
  #[error("a length of more than 4294967295 bytes")]
  TooLong,
  /// A mark that lies past what this window has written.
  #[error("a mark past the end of what was written")]
  InvalidMark,
  /// Somebody put another writer in the place of the one that they were given.
  #[error("the writer was replaced by another one")]
  WriterReplaced,
  /// A codec did not write what it had said: another number of bytes, or of elements.
  #[error("a codec wrote another number of bytes or of elements than it had said")]
  SizeMismatch,
}

/// What was asked for, and what was left.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, thiserror::Error)]
#[error("{requested} bytes do not fit in the {available} that are left")]
pub struct NoRoom {
  requested: usize,
  available: usize,
}

impl NoRoom {
  /// The error for a write of `requested` bytes where `available` were left.
  pub const fn new(requested: usize, available: usize) -> Self {
    Self {
      requested,
      available,
    }
  }

  /// How many bytes were to be written.
  pub const fn requested(&self) -> usize {
    self.requested
  }

  /// How many bytes were left.
  pub const fn available(&self) -> usize {
    self.available
  }
}
