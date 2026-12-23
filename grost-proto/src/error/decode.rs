/// Why an input was refused, and where.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, thiserror::Error)]
#[error("{kind}, at byte {offset}")]
pub struct DecodeError {
  kind: DecodeErrorKind,
  offset: usize,
}

impl DecodeError {
  /// An error of this kind, for the item that begins at `offset` in the whole input.
  #[inline]
  pub const fn new(kind: DecodeErrorKind, offset: usize) -> Self {
    Self { kind, offset }
  }

  /// The rule that the input broke.
  #[inline]
  pub const fn kind(&self) -> DecodeErrorKind {
    self.kind
  }

  /// Where the item begins that was refused, counted from the start of the whole input.
  #[inline]
  pub const fn offset(&self) -> usize {
    self.offset
  }
}

/// The rule that a refused input broke.
///
/// The names are those of the format's rules. When an input breaks two of them at once, the first
/// wrong byte decides which one is named.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, thiserror::Error)]
#[non_exhaustive]
pub enum DecodeErrorKind {
  /// A value runs past the end of its container or of the input.
  #[error("a value runs past the end")]
  UnexpectedEnd,
  /// A varint has more bytes than its number needs: the last of several is `00`.
  #[error("a varint has more bytes than its number needs")]
  OverlongVarint,
  /// A varint holds a number that does not fit its width.
  #[error("a varint does not fit its width")]
  IntegerOverflow,
  /// An identifier has the tag 0.
  #[error("a field has the tag 0")]
  InvalidTag,
  /// An `Extended` record has the code 0, or it is a `Null` or a `NullElement` with a length other
  /// than 0.
  #[error("an extended record has the code 0, or is a null with a length")]
  InvalidExtension,
  /// Messages stand inside each other more deeply than the limit allows.
  #[error("messages are nested more deeply than the limit allows")]
  DepthLimit,
  /// The elements of containers need more memory than the limit allows.
  #[error("elements need more memory than the limit allows")]
  MemoryLimit,
  /// There are more unknown fields to keep than the limit allows.
  #[error("there are more unknown fields than the limit allows")]
  UnknownFieldLimit,
}

#[cfg(test)]
mod tests;
