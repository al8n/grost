//! The binary flavor's leaves.
use crate::{grost::*, groto::*, lazy_values, number_shape, vec_lists};

impl Wire<Groto> for StringMarker {
  const WIRE_TYPE: Option<WireType> = Some(WireType::Len);
}
impl<T: Message> Wire<Groto> for ObjectMarker<T> {
  const WIRE_TYPE: Option<WireType> = Some(WireType::Len);
}

/// A leaf is selected whole or not at all, so its partial codec is its codec.
#[macro_export]
macro_rules! leaf_partial_encode {
  ($f:ty, $m:ty, $ty:ty) => {
    impl $crate::grost::PartialEncode<$f, $m> for $ty {
      fn partial_encoded_len(&self, _: &bool, cx: &mut $crate::grost::SizeCx<'_, $f>) -> usize {
        <Self as $crate::grost::Encode<$f, $m>>::encoded_len(self, cx)
      }
      fn partial_encode(
        &self,
        _: &bool,
        out: &mut <$f as $crate::grost::Flavor>::Writer<'_>,
        cx: &mut $crate::grost::WriteCx<'_, $f>,
      ) -> Result<(), $crate::grost::EncodeError> {
        <Self as $crate::grost::Encode<$f, $m>>::encode(self, out, cx)
      }
    }
  };
}
#[macro_export]
macro_rules! leaf_partial_decode {
  ($f:ty, $m:ty, $ty:ty) => {
    impl<'de> $crate::grost::PartialDecode<'de, $f, $m> for $ty {
      fn partial_decode(
        r: &mut <$f as $crate::grost::Flavor>::Reader<'de>,
        _: &bool,
        cx: &mut $crate::grost::DecodeCx<'_, $f>,
      ) -> Result<Self, $crate::grost::DecodeError> {
        <Self as $crate::grost::Decode<'de, $f, $m>>::decode(r, cx)
      }
    }
  };
}

// --- numbers
/// A number as a varint.
macro_rules! varint_codec {
  ($ty:ty, |$v:ident| $to:expr, |$n:ident| $from:expr) => {
    impl Wire<Groto> for ScalarMarker<$ty, Varint> {
      const WIRE_TYPE: Option<WireType> = Some(WireType::Varint);
    }
    impl Encode<Groto, ScalarMarker<$ty, Varint>> for $ty {
      fn encoded_len(&self, _: &mut SizeCx<'_, Groto>) -> usize {
        let $v = *self;
        varint_len($to)
      }
      fn encode(&self, out: &mut Out<'_>, _: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
        let $v = *self;
        put_varint(out.buf, $to);
        Ok(())
      }
    }
    impl<'de> Decode<'de, Groto, ScalarMarker<$ty, Varint>> for $ty {
      fn decode(r: &mut Reader<'de>, _: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
        let $n = r.varint()?;
        $from
      }
    }
    leaf_partial_encode!(Groto, ScalarMarker<$ty, Varint>, $ty);
    leaf_partial_decode!(Groto, ScalarMarker<$ty, Varint>, $ty);
    impl Forward<Groto, ScalarMarker<$ty, Varint>> for $ty {}
  };
}
/// A number in its own width, little-endian. `$w` names the marker of the encoding and its wire
/// type.
macro_rules! fixed_codec {
  ($ty:ty, $w:ident, $width:literal) => {
    impl Wire<Groto> for ScalarMarker<$ty, $w> {
      const WIRE_TYPE: Option<WireType> = Some(WireType::$w);
      const FIXED: Option<usize> = Some($width);
      const MIN_LEN: usize = $width;
    }
    impl Encode<Groto, ScalarMarker<$ty, $w>> for $ty {
      fn encoded_len(&self, _: &mut SizeCx<'_, Groto>) -> usize {
        $width
      }
      fn encode(&self, out: &mut Out<'_>, _: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
        out.buf.extend_from_slice(&self.to_le_bytes());
        Ok(())
      }
    }
    impl<'de> Decode<'de, Groto, ScalarMarker<$ty, $w>> for $ty {
      fn decode(r: &mut Reader<'de>, _: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
        let bytes: [u8; $width] = r.take($width)?.try_into().map_err(|_| "end of input")?;
        Ok(<$ty>::from_le_bytes(bytes))
      }
    }
    leaf_partial_encode!(Groto, ScalarMarker<$ty, $w>, $ty);
    leaf_partial_decode!(Groto, ScalarMarker<$ty, $w>, $ty);
    impl Forward<Groto, ScalarMarker<$ty, $w>> for $ty {}
  };
}
varint_codec!(u32, |v| u64::from(v), |n| u32::try_from(n)
  .map_err(|_| "varint overflow"));
fixed_codec!(u32, Fixed32, 4);
fixed_codec!(f32, Fixed32, 4);

// An integer is written differently by place: a varint behind an identifier, and its own width in a
// packed list. A float has one form.
number_shape!(
  Groto,
  u32,
  ScalarMarker<u32, Varint>,
  ScalarMarker<u32, Varint>,
  ScalarMarker<u32, Fixed32>
);
number_shape!(
  Groto,
  f32,
  ScalarMarker<f32, Fixed32>,
  ScalarMarker<f32, Fixed32>,
  ScalarMarker<f32, Fixed32>
);

// --- strings
impl Encode<Groto, StringMarker> for str {
  fn encoded_len(&self, _: &mut SizeCx<'_, Groto>) -> usize {
    varint_len(self.len() as u64) + self.len()
  }
  fn encode(&self, out: &mut Out<'_>, _: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
    put_varint(out.buf, self.len() as u64);
    out.buf.extend_from_slice(self.as_bytes());
    Ok(())
  }
}
impl PartialEncode<Groto, StringMarker> for str {
  fn partial_encoded_len(&self, _: &bool, cx: &mut SizeCx<'_, Groto>) -> usize {
    self.encoded_len(cx)
  }
  fn partial_encode(
    &self,
    _: &bool,
    out: &mut Out<'_>,
    cx: &mut WriteCx<'_, Groto>,
  ) -> Result<(), EncodeError> {
    self.encode(out, cx)
  }
}
impl Encode<Groto, StringMarker> for String {
  fn encoded_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize {
    self.as_str().encoded_len(cx)
  }
  fn encode(&self, out: &mut Out<'_>, cx: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
    self.as_str().encode(out, cx)
  }
}
impl<'de> Decode<'de, Groto, StringMarker> for &'de str {
  fn decode(r: &mut Reader<'de>, _: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    let mut s = r.sub()?;
    core::str::from_utf8(s.rest()).map_err(|_| "utf-8")
  }
}
impl<'de> Decode<'de, Groto, StringMarker> for String {
  fn decode(r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    <&'de str as Decode<'de, Groto, StringMarker>>::decode(r, cx).map(String::from)
  }
}
leaf_partial_encode!(Groto, StringMarker, String);
leaf_partial_decode!(Groto, StringMarker, String);
impl Forward<Groto, StringMarker> for &str {}
impl IntoOwnedShape<Groto, String> for &str {
  fn to_owned_shape(&self, _: &mut DecodeCx<'_, Groto>) -> Result<String, DecodeError> {
    Ok(String::from(*self))
  }
}
impl Shape<Groto> for String {
  type Value = StringMarker;
  type Single = StringMarker;
  type Element = StringMarker;
  const STREAM_ELEMENT: Option<WireType> = None;
  type Ref<'a> = &'a str;
  type PartialRef<'a> = &'a str;
  type PartialRefValue<'a> = &'a str;
  vec_lists!();
  lazy_values!(Groto);
  fn absent_ref<'a>() -> Option<&'a str>
  where
    Self: 'a,
  {
    None
  }
  fn absent_partial_ref<'a>() -> Option<&'a str>
  where
    Self: 'a,
  {
    None
  }
  fn decode_ref<'a>(
    r: &mut Reader<'a>,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<&'a str, DecodeError>
  where
    Self: 'a,
  {
    <&'a str as Decode<'a, Groto, StringMarker>>::decode(r, cx)
  }
  fn decode_ref_element<'a>(
    r: &mut Reader<'a>,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<&'a str, DecodeError>
  where
    Self: 'a,
  {
    <Self as Shape<Groto>>::decode_ref(r, cx)
  }
  fn decode_partial_ref<'a>(
    r: &mut Reader<'a>,
    _: &bool,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<&'a str, DecodeError>
  where
    Self: 'a,
  {
    <Self as Shape<Groto>>::decode_ref(r, cx)
  }
  fn decode_partial_ref_single<'a>(
    r: &mut Reader<'a>,
    _: &bool,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<&'a str, DecodeError>
  where
    Self: 'a,
  {
    <Self as Shape<Groto>>::decode_ref(r, cx)
  }
  fn decode_partial_ref_element<'a>(
    r: &mut Reader<'a>,
    _: &bool,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<&'a str, DecodeError>
  where
    Self: 'a,
  {
    <Self as Shape<Groto>>::decode_ref(r, cx)
  }
}
