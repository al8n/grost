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
  /// A count does not fit the bytes behind it, or bytes are left behind the last element.
  #[error("a count does not fit the bytes that it counts")]
  LengthMismatch,
  /// The header of a list says that there are nulls and that there are no elements.
  #[error("an empty container says that it holds nulls")]
  NullsInEmptyContainer,
  /// A bitmap says of every element that it is there. Then there is no bitmap.
  #[error("a bitmap without a null in it")]
  NoNullInBitmap,
  /// A bit behind the last element of a bitmap is 1.
  #[error("a bitmap has a bit behind the last element")]
  NonZeroBitmapPadding,
  /// The slot of a null holds something else than zeros.
  #[error("the slot of a null is not zero")]
  NonZeroNullSlot,
  /// A `Null` record under a field that may not be null.
  #[error("a null record where the field may not be null")]
  UnexpectedNull,
  /// An element is null where none may be: the Rust type of the elements has no null, or the field
  /// holds one value.
  #[error("a null element where none may be")]
  UnexpectedNullElement,
  /// An element of a container has a record of its own, where the whole container has to come in one.
  #[error("an element by itself, where a container has to come in one piece")]
  UnexpectedElement,
  /// A field came twice, or a container came twice as a whole.
  #[error("a field comes twice")]
  DuplicateField,
  /// A container came as a whole, and by single elements too.
  #[error("a container comes as a whole and by single elements")]
  MixedDelivery,
  /// A field that may not be null did not come. It carries the name of the message and of the field,
  /// as in `Sample.sizes`. It stands where the body of the message begins.
  #[error("the field `{0}` is missing, and it may not be null")]
  MissingField(&'static str),
  /// A map has a key twice.
  #[error("a map has a key twice")]
  DuplicateKey,
  /// A set has an element twice.
  #[error("a set has an element twice")]
  DuplicateElement,
  /// An entry of a map is no key and then a value, with nothing behind them.
  #[error("an entry of a map is not a key and then a value")]
  InvalidEntry,
  /// A `bool` is neither 0 nor 1.
  #[error("a bool is neither 0 nor 1")]
  InvalidBool,
  /// A `char` is a surrogate, or lies above the last code point.
  #[error("a number that is no char")]
  InvalidChar,
  /// A text is not UTF-8.
  #[error("a text is not utf-8")]
  InvalidUtf8,
  /// A closed enum does not list this number.
  #[error("a number that the enum does not list")]
  UnknownEnumValue,
  /// The Rust type of a field takes no such value, though the schema allows it.
  #[error("the type of the field refuses the value: {}", .0.reason())]
  Rejected(Rejected),
  /// A selector breaks a rule of its form that has no other name: a part that is nothing or
  /// everything, a second row that is empty or speaks of too many fields, a part of a leaf, types where
  /// a message is, or bytes behind the end.
  #[error("a selector breaks a rule of its form")]
  InvalidSelector,
  /// Messages stand inside each other more deeply than the limit allows, or selectors do.
  #[error("messages are nested more deeply than the limit allows")]
  DepthLimit,
  /// A container with a fixed capacity has no room for so many elements.
  #[error("a container with a fixed capacity has no room for so many elements")]
  CapacityExceeded,
  /// The elements of containers need more memory than the limit allows.
  #[error("elements need more memory than the limit allows")]
  MemoryLimit,
  /// The allocator gave no memory. The limit had allowed it.
  #[error("the allocator gave no memory")]
  OutOfMemory,
  /// There are more unknown fields to keep than the limit allows.
  #[error("there are more unknown fields than the limit allows")]
  UnknownFieldLimit,
}

/// Why a Rust type takes no value from what stood on the wire. `NonZeroU32` answers "zero".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rejected(&'static str);

impl Rejected {
  /// A refusal for this reason, in a word or two.
  #[inline]
  pub const fn new(reason: &'static str) -> Self {
    Self(reason)
  }

  /// The reason.
  #[inline]
  pub const fn reason(&self) -> &'static str {
    self.0
  }
}

#[cfg(test)]
mod tests;
