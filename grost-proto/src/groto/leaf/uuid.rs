//! UUIDs (`uuid::Uuid`), behind feature `uuid_1`.
//!
//! A UUID stands as 16 bytes in its own order under [`Fixed128`], both behind an identifier and
//! inside a packed container.

use uuid_1::Uuid;

use crate::{
  groto::{Groto, WireType, encoding::Fixed128},
  marker::ScalarMarker,
  shape::leaf::number_shape,
};

fixed_wire!(Uuid, Fixed128, 16, Some(WireType::Fixed128));

fixed_codec!(
  Uuid as Uuid,
  Fixed128,
  16,
  |value| value.into_bytes(),
  |bytes| { Ok(Uuid::from_bytes(bytes)) }
);

number_shape!(
  Groto,
  Uuid,
  ScalarMarker<Uuid, Fixed128>,
  ScalarMarker<Uuid, Fixed128>,
  ScalarMarker<Uuid, Fixed128>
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
    let raw = [
      0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee,
      0xff,
    ];
    let value = Uuid::from_bytes(raw);
    let mut buf = [0_u8; 16];
    let mut sizes = SizeCx::new(&context);
    let len =
      <Uuid as Encode<Groto, ScalarMarker<Uuid, Fixed128>>>::encoded_len(&value, &mut sizes);
    assert_eq!(len, 16);
    let mut wcx = WriteCx::after(sizes).unwrap();
    let mut out = Out::new(&mut buf);
    <Uuid as Encode<Groto, ScalarMarker<Uuid, Fixed128>>>::encode(&value, &mut out, &mut wcx)
      .unwrap();
    wcx.finish().unwrap();
    assert_eq!(buf, raw);
    let decoded = <Uuid as Decode<'_, Groto, ScalarMarker<Uuid, Fixed128>>>::decode(
      &mut Reader::new(&buf),
      &mut DecodeCx::new(&context),
    )
    .unwrap();
    assert_eq!(decoded, value);
  }
}
