/// The largest tag, 536,870,911.
pub const MAX_TAG: u32 = u32::MAX >> 3;

/// The code of an [`Extended`](WireType::Extended) record that clears its field.
pub const NULL: u32 = 1;

/// The code of an [`Extended`](WireType::Extended) record that is a null element of a list.
pub const NULL_ELEMENT: u32 = 2;

/// What stands behind an identifier, and so how long it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum WireType {
  /// A varint of at most 10 bytes.
  Varint = 0,
  /// 8 bytes.
  Fixed64 = 1,
  /// A length, a 32-bit varint, and then as many bytes.
  LengthDelimited = 2,
  /// The elements of a container in one value: a length, a 32-bit varint, and then as many bytes.
  Packed = 3,
  /// 16 bytes.
  Fixed128 = 4,
  /// 4 bytes.
  Fixed32 = 5,
  /// 32 bytes.
  Fixed256 = 6,
  /// A code and a length, two 32-bit varints, and then as many bytes as the length says.
  ///
  /// The code 0 is refused. [`NULL`] and [`NULL_ELEMENT`] have a length of 0. Every other code is
  /// unknown.
  Extended = 7,
}

impl WireType {
  /// The wire type in the low three bits of an identifier. All eight values are assigned.
  #[inline]
  pub const fn of(identifier: u32) -> Self {
    match identifier & 7 {
      0 => Self::Varint,
      1 => Self::Fixed64,
      2 => Self::LengthDelimited,
      3 => Self::Packed,
      4 => Self::Fixed128,
      5 => Self::Fixed32,
      6 => Self::Fixed256,
      _ => Self::Extended,
    }
  }
}

/// The number in front of a field's value: `tag × 8 + wire type`.
///
/// It is a constant function, so that a decoder can `match` on its results.
///
/// # Panics
///
/// For a tag of 0 or above [`MAX_TAG`]. In a constant that is a compile error.
#[inline]
pub const fn identifier(tag: u32, wire_type: WireType) -> u32 {
  assert!(
    tag != 0 && tag <= MAX_TAG,
    "a tag is a number from 1 to 536870911"
  );
  (tag << 3) | wire_type as u32
}

/// What stands in front of a value: the identifier, and the code of an
/// [`Extended`](WireType::Extended) record.
///
/// Only a [`Reader`](super::Reader) makes one, so its tag is never 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Key {
  identifier: u32,
  code: u32,
}

impl Key {
  #[inline]
  pub(super) const fn new(identifier: u32, code: u32) -> Self {
    Self { identifier, code }
  }

  /// The number as it was read, `tag × 8 + wire type`. Compare it with those of [`identifier`].
  #[inline]
  pub const fn identifier(self) -> u32 {
    self.identifier
  }

  /// The tag, from 1 to [`MAX_TAG`].
  #[inline]
  pub const fn tag(self) -> u32 {
    self.identifier >> 3
  }

  /// The wire type.
  #[inline]
  pub const fn wire_type(self) -> WireType {
    WireType::of(self.identifier)
  }

  /// The code of an [`Extended`](WireType::Extended) record, 1 or above. It is 0 for every other
  /// record.
  #[inline]
  pub const fn code(self) -> u32 {
    self.code
  }
}

#[cfg(test)]
mod tests;
