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
  fn decode_ref<'a, A>(
    r: &mut Reader<'a>,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<&'a [u8], DecodeError>
  where
    Self: 'a,
  {
    <&'a [u8] as Decode<'a, Groto, Self, A>>::decode(r, cx)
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

impl<'de: 'a, 'a, A> Decode<'de, Groto, BytesMarker, A> for &'a [u8] {
  #[inline]
  fn decode(r: &mut Reader<'de>, _: &mut DecodeCx<'_, Groto, A>) -> Result<Self, DecodeError> {
    r.delimited().map(|bytes| bytes.rest())
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
mod owned {
  use std::{borrow::Cow, vec::Vec};

  use super::*;
  use crate::{
    alloc::{Allocator, Global},
    codec::PartialEncode,
    shape::leaf::leaf_partial_decode,
  };

  /// A string of bytes that owns them: written as a slice is, and read from any input as a copy, in
  /// memory from `$by`. The parameters stand in brackets, for who writes it and for who reads it.
  macro_rules! owned_bytes {
    ($([$($written:tt)*] [$($read:tt)*] $ty:ty, $by:ty: |$bytes:ident| $from:expr;)*) => {$(
      impl<$($written)*> Encode<Groto, BytesMarker> for $ty {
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

      impl<$($written)*> PartialEncode<Groto, BytesMarker> for $ty {
        #[inline]
        fn partial_encoded_len(&self, _: &(), cx: &mut SizeCx<'_, Groto>) -> usize {
          <[u8] as Encode<Groto, BytesMarker>>::encoded_len(self, cx)
        }

        #[inline]
        fn partial_encode(
          &self,
          _: &(),
          out: &mut Out<'_>,
          cx: &mut WriteCx<'_, Groto>,
        ) -> Result<(), EncodeError> {
          <[u8] as Encode<Groto, BytesMarker>>::encode(self, out, cx)
        }
      }

      impl<'de, $($read)*> Decode<'de, Groto, BytesMarker, $by> for $ty {
        fn decode(
          r: &mut Reader<'de>,
          cx: &mut DecodeCx<'_, Groto, $by>,
        ) -> Result<Self, DecodeError> {
          let at = r.offset();
          let bytes = <&'de [u8] as Decode<'de, Groto, BytesMarker, $by>>::decode(r, cx)?;
          let mut $bytes = cx.budget().list();
          cx.budget().make_exact_room(&mut $bytes, bytes.len(), at)?;
          $bytes.extend_from_slice(bytes);
          Ok($from)
        }
      }

      leaf_partial_decode!([, $($read)*] Groto, BytesMarker, $ty, $by);
    )*};
  }
  owned_bytes! {
    [A: Allocator] [A: Allocator + Clone] Vec<u8, A>, A: |bytes| bytes;
    [] [] Cow<'_, [u8]>, Global: |bytes| Cow::Owned(bytes);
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
