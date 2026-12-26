//! Floats, in their own width. Their bits are kept as they are, those of a NaN too.

use crate::{
  groto::{
    Groto, WireType,
    encoding::{Fixed32, Fixed64},
  },
  marker::ScalarMarker,
  shape::leaf::number_shape,
};

/// The float `$ty`, which has one encoding.
macro_rules! float {
  ($ty:ident, $encoding:ident, $width:literal) => {
    fixed_wire!($ty, $encoding, $width, Some(WireType::$encoding));
    fixed_codec!(
      $ty as $ty,
      $encoding,
      $width,
      |value| value.to_le_bytes(),
      |bytes| { Ok($ty::from_le_bytes(bytes)) }
    );
    number_shape!(
      Groto,
      $ty,
      ScalarMarker<$ty, $encoding>,
      ScalarMarker<$ty, $encoding>,
      ScalarMarker<$ty, $encoding>
    );
  };
}

float!(f32, Fixed32, 4);
float!(f64, Fixed64, 8);
