//! Half-precision floats (`half::f16`), behind feature `half_2`.
//!
//! Singular values are written as an unsigned 32-bit varint of their 16 IEEE 754 bits (values
//! above 65,535 are refused with
//! [`DecodeErrorKind::IntegerOverflow`](crate::error::DecodeErrorKind::IntegerOverflow)); packed
//! elements stand as two little-endian bytes. All bit patterns, NaN payloads included, are
//! preserved.

use half_2::f16;

use crate::{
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
    .map_err(|_| crate::error::DecodeErrorKind::IntegerOverflow)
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

#[cfg(test)]
mod tests {
  use super::*;
  use crate::{
    codec::{Decode, Encode},
    context::{DecodeCx, SizeCx, WriteCx},
    groto::{Context, Out, Reader},
  };

  #[test]
  fn core_only_round_trip() {
    let context = Context::default();
    let value = f16::from_f32(1.5);
    let mut buf = [0_u8; 8];
    let mut sizes = SizeCx::new(&context);
    let len = <f16 as Encode<Groto, ScalarMarker<f16, Varint>>>::encoded_len(&value, &mut sizes);
    assert_eq!(len, 2);
    let mut wcx = WriteCx::after(sizes).unwrap();
    let mut out = Out::new(&mut buf[..len]);
    <f16 as Encode<Groto, ScalarMarker<f16, Varint>>>::encode(&value, &mut out, &mut wcx).unwrap();
    wcx.finish().unwrap();
    assert_eq!(&buf[..len], &[0x80, 0x7c]);
    let decoded = <f16 as Decode<'_, Groto, ScalarMarker<f16, Varint>>>::decode(
      &mut Reader::new(&buf[..len]),
      &mut DecodeCx::new(&context),
    )
    .unwrap();
    assert_eq!(decoded.to_bits(), value.to_bits());
  }
}
