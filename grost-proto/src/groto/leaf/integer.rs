//! Integers, `bool` and `char`: as varints and in their own width.

use core::num::{
  NonZeroI8, NonZeroI16, NonZeroI32, NonZeroI64, NonZeroI128, NonZeroU8, NonZeroU16, NonZeroU32,
  NonZeroU64, NonZeroU128,
};

use crate::{
  error::{DecodeErrorKind, Rejected},
  groto::{
    Groto, WireType,
    encoding::{Fixed8, Fixed16, Fixed32, Fixed64, Fixed128, Varint},
  },
  marker::ScalarMarker,
  numbers::{unzigzag32, unzigzag64, zigzag32, zigzag64},
  shape::leaf::number_shape,
};

/// What a `NonZero` type says of a zero.
const ZERO: DecodeErrorKind = DecodeErrorKind::Rejected(Rejected::new("zero"));

/// The integer `$ty` and `$nonzero`, which has the same scalar of the schema: as a varint, and in
/// the `$width` bytes of `$fixed`.
///
/// `$to` makes the varint of a value, zigzag-coded where there is a sign, and `$narrow` gives the
/// value of a varint, `None` when `$ty` does not hold it.
macro_rules! integer {
  (
    $ty:ident, $nonzero:ident, zigzag: $zigzag:literal, $fixed:ident, $width:literal, $wire:expr,
    $varint:ident, |$v:ident| $to:expr, |$n:ident| $narrow:expr
  ) => {
    varint_wire!($ty, zigzag: $zigzag);
    fixed_wire!($ty, $fixed, $width, $wire);
    varint_codec!(
      $ty as $ty,
      $varint,
      |$v| $to,
      |$n| $narrow.ok_or(DecodeErrorKind::IntegerOverflow)
    );
    fixed_codec!(
      $ty as $ty,
      $fixed,
      $width,
      |value| value.to_le_bytes(),
      |bytes| { Ok($ty::from_le_bytes(bytes)) }
    );
    number_shape!(
      Groto,
      $ty,
      ScalarMarker<$ty, Varint>,
      ScalarMarker<$ty, Varint>,
      ScalarMarker<$ty, $fixed>
    );

    varint_codec!(
      $nonzero as $ty,
      $varint,
      |value| {
        let $v = value.get();
        $to
      },
      |$n| $narrow
        .ok_or(DecodeErrorKind::IntegerOverflow)
        .and_then(|number| $nonzero::new(number).ok_or(ZERO))
    );
    fixed_codec!(
      $nonzero as $ty,
      $fixed,
      $width,
      |value| value.get().to_le_bytes(),
      |bytes| { $nonzero::new($ty::from_le_bytes(bytes)).ok_or(ZERO) }
    );
    number_shape!(
      Groto,
      $nonzero,
      ScalarMarker<$ty, Varint>,
      ScalarMarker<$ty, Varint>,
      ScalarMarker<$ty, $fixed>
    );
  };
}

integer!(u8, NonZeroU8, zigzag: false, Fixed8, 1, None,
  varint32, |v| u32::from(v), |n| u8::try_from(n).ok());
integer!(u16, NonZeroU16, zigzag: false, Fixed16, 2, None,
  varint32, |v| u32::from(v), |n| u16::try_from(n).ok());
integer!(u32, NonZeroU32, zigzag: false, Fixed32, 4, Some(WireType::Fixed32),
  varint32, |v| v, |n| Some(n));
integer!(u64, NonZeroU64, zigzag: false, Fixed64, 8, Some(WireType::Fixed64),
  varint64, |v| v, |n| Some(n));
integer!(i8, NonZeroI8, zigzag: true, Fixed8, 1, None,
  varint32, |v| zigzag32(i32::from(v)), |n| i8::try_from(unzigzag32(n)).ok());
integer!(i16, NonZeroI16, zigzag: true, Fixed16, 2, None,
  varint32, |v| zigzag32(i32::from(v)), |n| i16::try_from(unzigzag32(n)).ok());
integer!(i32, NonZeroI32, zigzag: true, Fixed32, 4, Some(WireType::Fixed32),
  varint32, |v| zigzag32(v), |n| Some(unzigzag32(n)));
integer!(i64, NonZeroI64, zigzag: true, Fixed64, 8, Some(WireType::Fixed64),
  varint64, |v| zigzag64(v), |n| Some(unzigzag64(n)));

/// An integer of 128 bits, and its `NonZero`: in sixteen bytes wherever it stands.
macro_rules! wide {
  ($ty:ident, $nonzero:ident) => {
    fixed_wire!($ty, Fixed128, 16, Some(WireType::Fixed128));
    fixed_codec!(
      $ty as $ty,
      Fixed128,
      16,
      |value| value.to_le_bytes(),
      |bytes| { Ok($ty::from_le_bytes(bytes)) }
    );
    number_shape!(
      Groto,
      $ty,
      ScalarMarker<$ty, Fixed128>,
      ScalarMarker<$ty, Fixed128>,
      ScalarMarker<$ty, Fixed128>
    );
    fixed_codec!(
      $nonzero as $ty,
      Fixed128,
      16,
      |value| value.get().to_le_bytes(),
      |bytes| { $nonzero::new($ty::from_le_bytes(bytes)).ok_or(ZERO) }
    );
    number_shape!(
      Groto,
      $nonzero,
      ScalarMarker<$ty, Fixed128>,
      ScalarMarker<$ty, Fixed128>,
      ScalarMarker<$ty, Fixed128>
    );
  };
}

wide!(u128, NonZeroU128);
wide!(i128, NonZeroI128);

// A `bool` is read as a varint of 64 bits, so that a long one is refused as no `bool`.
varint_wire!(bool, zigzag: false);
fixed_wire!(bool, Fixed8, 1, None);
varint_codec!(
  bool as bool,
  varint64,
  |value| u64::from(value),
  |number| match number {
    0 => Ok(false),
    1 => Ok(true),
    _ => Err(DecodeErrorKind::InvalidBool),
  }
);
fixed_codec!(
  bool as bool,
  Fixed8,
  1,
  |value| [u8::from(value)],
  |bytes| {
    match bytes {
      [0] => Ok(false),
      [1] => Ok(true),
      _ => Err(DecodeErrorKind::InvalidBool),
    }
  }
);
number_shape!(
  Groto,
  bool,
  ScalarMarker<bool, Varint>,
  ScalarMarker<bool, Varint>,
  ScalarMarker<bool, Fixed8>
);

// A `char` is the varint of its code point wherever it stands.
varint_wire!(char, zigzag: false);
varint_codec!(char as char, varint32, |value| u32::from(value), |number| {
  char::from_u32(number).ok_or(DecodeErrorKind::InvalidChar)
});
number_shape!(
  Groto,
  char,
  ScalarMarker<char, Varint>,
  ScalarMarker<char, Varint>,
  ScalarMarker<char, Varint>
);
