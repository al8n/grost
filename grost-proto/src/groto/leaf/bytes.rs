//! Strings of bytes, and the opaque values of 16 and 32 bytes.

use crate::{
  codec::{Decode, Encode},
  context::{DecodeCx, SizeCx, WriteCx},
  error::{DecodeError, EncodeError},
  groto::{
    Groto, Out, Reader, WireType,
    encoding::{Fixed128, Fixed256},
    flavor::delimited_len,
  },
  marker::{BytesMarker, Leaf, Wire},
  shape::leaf::leaf_partial_encode,
};

impl Wire<Groto> for BytesMarker {
  const WIRE_TYPE: Option<WireType> = Some(WireType::LengthDelimited);
}

impl Leaf<Groto> for BytesMarker {
  type Ref<'a>
    = &'a [u8]
  where
    Self: 'a;

  #[inline]
  fn decode_ref<'a>(
    r: &mut Reader<'a>,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<&'a [u8], DecodeError>
  where
    Self: 'a,
  {
    <&'a [u8] as Decode<'a, Groto, Self>>::decode(r, cx)
  }
}

impl Encode<Groto, BytesMarker> for [u8] {
  #[inline]
  fn encoded_len(&self, _: &mut SizeCx<'_, Groto>) -> usize {
    delimited_len(self.len())
  }

  #[inline]
  fn encode(&self, out: &mut Out<'_>, _: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
    out.varint32(u32::try_from(self.len()).map_err(|_| EncodeError::TooLong)?)?;
    out.put(self)
  }
}

leaf_partial_encode!(Groto, BytesMarker, [u8]);

impl<'de: 'a, 'a> Decode<'de, Groto, BytesMarker> for &'a [u8] {
  #[inline]
  fn decode(r: &mut Reader<'de>, _: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    r.delimited().map(|bytes| bytes.rest())
  }

  #[inline]
  fn merge(self, r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    <Self as Decode<'de, Groto, BytesMarker>>::decode(r, cx)
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
mod owned {
  use std::{borrow::Cow, vec::Vec};

  use super::*;
  use crate::shape::leaf::leaf_partial_decode;

  /// A string of bytes that owns them: written as a slice is, and read from any input as a copy.
  macro_rules! owned_bytes {
    ($($ty:ty: |$bytes:ident| $from:expr;)*) => {$(
      impl Encode<Groto, BytesMarker> for $ty {
        #[inline]
        fn encoded_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize {
          <[u8] as Encode<Groto, BytesMarker>>::encoded_len(self, cx)
        }

        #[inline]
        fn encode(
          &self,
          out: &mut Out<'_>,
          cx: &mut WriteCx<'_, Groto>,
        ) -> Result<(), EncodeError> {
          <[u8] as Encode<Groto, BytesMarker>>::encode(self, out, cx)
        }
      }

      leaf_partial_encode!(Groto, BytesMarker, $ty);

      impl<'de> Decode<'de, Groto, BytesMarker> for $ty {
        fn decode(r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
          let at = r.offset();
          let $bytes = <&'de [u8] as Decode<'de, Groto, BytesMarker>>::decode(r, cx)?;
          cx.budget().charge_elements($bytes.len(), 1, at)?;
          Ok($from)
        }

        #[inline]
        fn merge(self, r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
          <Self as Decode<'de, Groto, BytesMarker>>::decode(r, cx)
        }
      }

      leaf_partial_decode!(Groto, BytesMarker, $ty);
    )*};
  }
  owned_bytes! {
    Vec<u8>: |bytes| Vec::from(bytes);
    Cow<'_, [u8]>: |bytes| Cow::Owned(Vec::from(bytes));
  }
}

/// An opaque value of `$width` bytes. It has codecs under the marker that names it, and no more:
/// without that label such an array is a list of numbers.
macro_rules! opaque {
  ($width:literal, $encoding:ident) => {
    fixed_wire!([u8; $width], $encoding, $width, Some(WireType::$encoding));
    fixed_codec!(
      [u8; $width] as [u8; $width],
      $encoding,
      $width,
      |value| value,
      |bytes| { Ok(bytes) }
    );
  };
}

opaque!(16, Fixed128);
opaque!(32, Fixed256);
