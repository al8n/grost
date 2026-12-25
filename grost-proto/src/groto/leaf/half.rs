//! Half-precision floats (`half::f16`), behind feature `half_2`.
//!
//! Singular values are written as an unsigned 32-bit varint of their 16 IEEE 754 bits (values
//! above 65,535 are refused with [`DecodeErrorKind::IntegerOverflow`]); packed elements stand as
//! two little-endian bytes. All bit patterns, NaN payloads included, are preserved.

use half_2::f16;

use crate::{
  error::DecodeErrorKind,
  groto::{
    Groto,
    encoding::{Fixed16, Varint},
  },
  marker::ScalarMarker,
  shape::leaf::number_shape,
};

varint_wire!(f16, zigzag: false);
fixed_wire!(f16, Fixed16, 2, None);

varint_codec!(
  f16 as f16,
  varint32,
  |value| u32::from(value.to_bits()),
  |number| u16::try_from(number)
    .map(f16::from_bits)
    .map_err(|_| DecodeErrorKind::IntegerOverflow)
);

fixed_codec!(
  f16 as f16,
  Fixed16,
  2,
  |value| value.to_le_bytes(),
  |bytes| { Ok(f16::from_le_bytes(bytes)) }
);

number_shape!(
  Groto,
  f16,
  ScalarMarker<f16, Varint>,
  ScalarMarker<f16, Varint>,
  ScalarMarker<f16, Fixed16>
);
