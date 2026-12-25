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
