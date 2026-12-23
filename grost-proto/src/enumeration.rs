//! The enums of a schema.
//!
//! What the generated code of an enum says of it is an [`Enum`]. Its codecs come from
//! [`enum_leaf!`](crate::enum_leaf).

use crate::numbers::{Number, unzigzag32, zigzag32};

mod sealed {
  pub trait Sealed {}
}

/// An enum of a schema. Each of its values has a number, and the number is what is sent.
pub trait Enum: Copy + 'static {
  /// The type that its numbers have. It belongs to the schema, and says nothing of how Rust lays the
  /// enum out.
  type Repr: EnumRepr;

  /// The name of the enum.
  const NAME: &'static str;

  /// The number of this value.
  fn number(self) -> Self::Repr;

  /// The value with this number. A closed enum answers `None` for a number that it does not list. An
  /// open one never does: it keeps the number.
  fn from_number(number: Self::Repr) -> Option<Self>;
}

/// `u8`, `u16`, `u32`, `i8`, `i16` or `i32`: what the numbers of an enum can be.
///
/// The trait is sealed.
pub trait EnumRepr: Number + sealed::Sealed {
  /// Whether the type has a sign. Then its number is zigzag-coded.
  const SIGNED: bool;

  /// The number in the 32 bits of a varint. `None` when this type does not hold it.
  #[doc(hidden)]
  fn from_varint(varint: u32) -> Option<Self>;

  /// The way back from [`from_varint`](Self::from_varint).
  #[doc(hidden)]
  fn to_varint(self) -> u32;
}

macro_rules! repr {
  ($ty:ty, signed: $signed:literal, |$varint:ident| $from:expr, |$value:ident| $to:expr) => {
    impl sealed::Sealed for $ty {}

    impl EnumRepr for $ty {
      const SIGNED: bool = $signed;

      #[inline]
      fn from_varint($varint: u32) -> Option<Self> {
        $from
      }

      #[inline]
      fn to_varint(self) -> u32 {
        fn varint($value: $ty) -> u32 {
          $to
        }
        varint(self)
      }
    }
  };
}
repr!(u8, signed: false, |n| u8::try_from(n).ok(), |v| u32::from(v));
repr!(u16, signed: false, |n| u16::try_from(n).ok(), |v| u32::from(v));
repr!(u32, signed: false, |n| Some(n), |v| v);
repr!(i8, signed: true, |n| i8::try_from(unzigzag32(n)).ok(), |v| zigzag32(i32::from(v)));
repr!(i16, signed: true, |n| i16::try_from(unzigzag32(n)).ok(), |v| zigzag32(i32::from(v)));
repr!(i32, signed: true, |n| Some(unzigzag32(n)), |v| zigzag32(v));
