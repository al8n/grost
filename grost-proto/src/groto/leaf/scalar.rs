//! The macros that write a scalar under one of its encodings.
//!
//! Their paths begin with `$crate`, so a module that uses them imports nothing for them.

/// What a borrowed shape holds for the marker of a scalar: the value itself.
macro_rules! scalar_leaf {
  ($schema:ty, $encoding:ty) => {
    impl $crate::marker::Leaf<$crate::groto::Groto>
      for $crate::marker::ScalarMarker<$schema, $encoding>
    {
      type Ref<'a>
        = $schema
      where
        Self: 'a;

      #[inline]
      fn decode_ref<'a>(
        r: &mut $crate::groto::Reader<'a>,
        cx: &mut $crate::context::DecodeCx<'_, $crate::groto::Groto>,
      ) -> Result<$schema, $crate::error::DecodeError>
      where
        Self: 'a,
      {
        <$schema as $crate::codec::Decode<'a, $crate::groto::Groto, Self>>::decode(r, cx)
      }
    }
  };
}

/// The scalar `$schema` as a varint.
macro_rules! varint_wire {
  ($schema:ty, zigzag: $zigzag:literal) => {
    impl $crate::marker::Wire<$crate::groto::Groto>
      for $crate::marker::ScalarMarker<$schema, $crate::groto::encoding::Varint>
    {
      const WIRE_TYPE: Option<$crate::groto::WireType> = Some($crate::groto::WireType::Varint);
      const ZIGZAG: bool = $zigzag;
    }

    scalar_leaf!($schema, $crate::groto::encoding::Varint);
  };
}

/// The scalar `$schema` in `$width` bytes. An encoding without a wire type of its name lives only
/// inside a packed list, and has `None` for `$wire`.
macro_rules! fixed_wire {
  ($schema:ty, $encoding:ty, $width:literal, $wire:expr) => {
    impl $crate::marker::Wire<$crate::groto::Groto>
      for $crate::marker::ScalarMarker<$schema, $encoding>
    {
      const WIRE_TYPE: Option<$crate::groto::WireType> = $wire;
      const FIXED: Option<usize> = Some($width);
    }

    scalar_leaf!($schema, $encoding);
  };
}

/// `$ty` as a varint of the scalar `$schema`. `$varint` is the function of the reader and of the
/// writer: `varint32` or `varint64`. `$from` gives a `Result<$ty, DecodeErrorKind>`.
macro_rules! varint_codec {
  ($ty:ty as $schema:ty, $varint:ident, |$value:ident| $to:expr, |$number:ident| $from:expr) => {
    impl
      $crate::codec::Encode<
        $crate::groto::Groto,
        $crate::marker::ScalarMarker<$schema, $crate::groto::encoding::Varint>,
      > for $ty
    {
      #[inline]
      fn encoded_len(&self, _: &mut $crate::context::SizeCx<'_, $crate::groto::Groto>) -> usize {
        let $value = *self;
        $crate::groto::flavor::varint_len($to)
      }

      #[inline]
      fn encode(
        &self,
        out: &mut $crate::groto::Out<'_>,
        _: &mut $crate::context::WriteCx<'_, $crate::groto::Groto>,
      ) -> Result<(), $crate::error::EncodeError> {
        let $value = *self;
        out.$varint($to)
      }
    }

    impl<'de>
      $crate::codec::Decode<
        'de,
        $crate::groto::Groto,
        $crate::marker::ScalarMarker<$schema, $crate::groto::encoding::Varint>,
      > for $ty
    {
      #[inline]
      fn decode(
        r: &mut $crate::groto::Reader<'de>,
        _: &mut $crate::context::DecodeCx<'_, $crate::groto::Groto>,
      ) -> Result<Self, $crate::error::DecodeError> {
        let at = r.offset();
        let $number = r.$varint()?;
        let value: Result<$ty, $crate::error::DecodeErrorKind> = $from;
        value.map_err(|kind| $crate::error::DecodeError::new(kind, at))
      }

      #[inline]
      fn merge(
        self,
        r: &mut $crate::groto::Reader<'de>,
        cx: &mut $crate::context::DecodeCx<'_, $crate::groto::Groto>,
      ) -> Result<Self, $crate::error::DecodeError> {
        <Self as $crate::codec::Decode<'de, $crate::groto::Groto, $crate::marker::ScalarMarker<$schema, $crate::groto::encoding::Varint>>>::decode(r, cx)
      }
    }

    $crate::shape::leaf::leaf_partial_encode!(
      $crate::groto::Groto,
      $crate::marker::ScalarMarker<$schema, $crate::groto::encoding::Varint>,
      $ty
    );
    $crate::shape::leaf::leaf_partial_decode!(
      $crate::groto::Groto,
      $crate::marker::ScalarMarker<$schema, $crate::groto::encoding::Varint>,
      $ty
    );
  };
}

/// `$ty` as the `$width` bytes of the scalar `$schema`. `$from` gives a
/// `Result<$ty, DecodeErrorKind>`.
macro_rules! fixed_codec {
  (
    $ty:ty as $schema:ty, $encoding:ty, $width:literal,
    |$value:ident| $to:expr, |$bytes:ident| $from:expr
  ) => {
    impl
      $crate::codec::Encode<
        $crate::groto::Groto,
        $crate::marker::ScalarMarker<$schema, $encoding>,
      > for $ty
    {
      #[inline]
      fn encoded_len(&self, _: &mut $crate::context::SizeCx<'_, $crate::groto::Groto>) -> usize {
        $width
      }

      #[inline]
      fn encode(
        &self,
        out: &mut $crate::groto::Out<'_>,
        _: &mut $crate::context::WriteCx<'_, $crate::groto::Groto>,
      ) -> Result<(), $crate::error::EncodeError> {
        let $value = *self;
        let bytes: [u8; $width] = $to;
        out.put(&bytes)
      }
    }

    impl<'de>
      $crate::codec::Decode<
        'de,
        $crate::groto::Groto,
        $crate::marker::ScalarMarker<$schema, $encoding>,
      > for $ty
    {
      #[inline]
      fn decode(
        r: &mut $crate::groto::Reader<'de>,
        _: &mut $crate::context::DecodeCx<'_, $crate::groto::Groto>,
      ) -> Result<Self, $crate::error::DecodeError> {
        let at = r.offset();
        let $bytes: [u8; $width] = r.array()?;
        let value: Result<$ty, $crate::error::DecodeErrorKind> = $from;
        value.map_err(|kind| $crate::error::DecodeError::new(kind, at))
      }

      #[inline]
      fn merge(
        self,
        r: &mut $crate::groto::Reader<'de>,
        cx: &mut $crate::context::DecodeCx<'_, $crate::groto::Groto>,
      ) -> Result<Self, $crate::error::DecodeError> {
        <Self as $crate::codec::Decode<'de, $crate::groto::Groto, $crate::marker::ScalarMarker<$schema, $encoding>>>::decode(r, cx)
      }
    }

    $crate::shape::leaf::leaf_partial_encode!(
      $crate::groto::Groto,
      $crate::marker::ScalarMarker<$schema, $encoding>,
      $ty
    );
    $crate::shape::leaf::leaf_partial_decode!(
      $crate::groto::Groto,
      $crate::marker::ScalarMarker<$schema, $encoding>,
      $ty
    );
  };
}
