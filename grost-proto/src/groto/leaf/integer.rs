//! Numbers as varints and in their own width.

use crate::{
  codec::{Decode, Encode},
  context::{DecodeCx, SizeCx, WriteCx},
  error::{DecodeError, DecodeErrorKind, EncodeError},
  groto::{
    Groto, Out, Reader, WireType,
    encoding::{Fixed32, Varint},
    flavor::varint_len,
  },
  marker::{ScalarMarker, Wire},
  shape::leaf::{leaf_partial_decode, leaf_partial_encode, number_shape},
};

/// The scalar `$schema` as a varint.
macro_rules! varint_wire {
  ($schema:ty, zigzag: $zigzag:literal) => {
    impl Wire<Groto> for ScalarMarker<$schema, Varint> {
      const WIRE_TYPE: Option<WireType> = Some(WireType::Varint);
      const ZIGZAG: bool = $zigzag;
    }
  };
}

/// The scalar `$schema` in `$width` bytes. An encoding without a wire type of its name lives only
/// inside a packed list, and has `None` for `$wire`.
macro_rules! fixed_wire {
  ($schema:ty, $encoding:ty, $width:literal, $wire:expr) => {
    impl Wire<Groto> for ScalarMarker<$schema, $encoding> {
      const WIRE_TYPE: Option<WireType> = $wire;
      const FIXED: Option<usize> = Some($width);
    }
  };
}

/// `$ty` as a varint of the scalar `$schema`. `$varint` is the function of the reader and of the
/// writer: `varint32` or `varint64`. `$from` gives a `Result<$ty, DecodeErrorKind>`.
macro_rules! varint_codec {
  ($ty:ty as $schema:ty, $varint:ident, |$value:ident| $to:expr, |$number:ident| $from:expr) => {
    impl Encode<Groto, ScalarMarker<$schema, Varint>> for $ty {
      #[inline]
      fn encoded_len(&self, _: &mut SizeCx<'_, Groto>) -> usize {
        let $value = *self;
        varint_len($to)
      }

      #[inline]
      fn encode(&self, out: &mut Out<'_>, _: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
        let $value = *self;
        out.$varint($to)
      }
    }

    impl<'de> Decode<'de, Groto, ScalarMarker<$schema, Varint>> for $ty {
      #[inline]
      fn decode(r: &mut Reader<'de>, _: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
        let at = r.offset();
        let $number = r.$varint()?;
        let value: Result<$ty, DecodeErrorKind> = $from;
        value.map_err(|kind| DecodeError::new(kind, at))
      }
    }

    leaf_partial_encode!(Groto, ScalarMarker<$schema, Varint>, $ty);
    leaf_partial_decode!(Groto, ScalarMarker<$schema, Varint>, $ty);
  };
}

/// `$ty` as the `$width` bytes of the scalar `$schema`. `$from` gives a
/// `Result<$ty, DecodeErrorKind>`.
macro_rules! fixed_codec {
  (
    $ty:ty as $schema:ty, $encoding:ty, $width:literal,
    |$value:ident| $to:expr, |$bytes:ident| $from:expr
  ) => {
    impl Encode<Groto, ScalarMarker<$schema, $encoding>> for $ty {
      #[inline]
      fn encoded_len(&self, _: &mut SizeCx<'_, Groto>) -> usize {
        $width
      }

      #[inline]
      fn encode(&self, out: &mut Out<'_>, _: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
        let $value = *self;
        let bytes: [u8; $width] = $to;
        out.put(&bytes)
      }
    }

    impl<'de> Decode<'de, Groto, ScalarMarker<$schema, $encoding>> for $ty {
      #[inline]
      fn decode(r: &mut Reader<'de>, _: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
        let at = r.offset();
        let $bytes: [u8; $width] = r.array()?;
        let value: Result<$ty, DecodeErrorKind> = $from;
        value.map_err(|kind| DecodeError::new(kind, at))
      }
    }

    leaf_partial_encode!(Groto, ScalarMarker<$schema, $encoding>, $ty);
    leaf_partial_decode!(Groto, ScalarMarker<$schema, $encoding>, $ty);
  };
}

varint_wire!(u32, zigzag: false);
varint_codec!(u32 as u32, varint32, |value| value, |number| Ok(number));
fixed_wire!(u32, Fixed32, 4, Some(WireType::Fixed32));
fixed_codec!(
  u32 as u32,
  Fixed32,
  4,
  |value| value.to_le_bytes(),
  |bytes| { Ok(u32::from_le_bytes(bytes)) }
);
number_shape!(
  Groto,
  u32,
  ScalarMarker<u32, Varint>,
  ScalarMarker<u32, Varint>,
  ScalarMarker<u32, Fixed32>
);
