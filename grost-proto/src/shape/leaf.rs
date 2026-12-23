//! What a leaf is under every flavor, and what the impls for one flavor are made of.

use crate::{
  error::Edited,
  shape::{Keep, Never, Selectable},
};

/// A leaf is there or it is not, so its partial shapes are itself.
macro_rules! whole_leaf {
  ($ty:ty) => {
    impl $crate::shape::Selectable for $ty {
      type Selector = ();
      type Null = $crate::shape::Never;
    }

    owned_leaf!($ty);
  };
}

/// The same without `Selectable`, for a pointer to a `str`: every pointer says already what its
/// pointee says.
macro_rules! owned_leaf {
  ($ty:ty) => {
    impl $crate::shape::OwnedShape for $ty {
      type Partial = Self;
      type PartialValue = Self;

      #[inline]
      fn into_partial(self) -> Self {
        self
      }

      #[inline]
      fn into_partial_value(self) -> Option<Self> {
        Some(self)
      }

      #[inline]
      fn complete(
        partial: Self,
        _: &mut $crate::limits::Budget,
      ) -> Result<Self, $crate::error::CompleteError> {
        Ok(partial)
      }

      #[inline]
      fn complete_value(
        partial: Self,
        _: &mut $crate::limits::Budget,
      ) -> Result<Self, $crate::error::CompleteError> {
        Ok(partial)
      }
    }

    impl $crate::shape::Keep<()> for $ty {
      #[inline]
      fn keep(&mut self, _: &()) -> Result<(), $crate::error::Edited> {
        Ok(())
      }
    }
  };
}

/// A leaf that borrows as itself.
macro_rules! copied_leaf {
  ($ty:ty) => {
    impl<F: $crate::flavor::Flavor> $crate::shape::IntoOwnedShape<F, $ty> for $ty {
      #[inline]
      fn to_owned_shape(
        &self,
        _: &mut $crate::context::DecodeCx<'_, F>,
      ) -> Result<$ty, $crate::error::DecodeError> {
        Ok(*self)
      }
    }
  };
}

/// A leaf is selected whole or not at all, so its partial codec is its codec.
macro_rules! leaf_partial_encode {
  ($f:ty, $m:ty, $ty:ty) => {
    impl $crate::codec::PartialEncode<$f, $m> for $ty {
      #[inline]
      fn partial_encoded_len(&self, _: &(), cx: &mut $crate::context::SizeCx<'_, $f>) -> usize {
        <Self as $crate::codec::Encode<$f, $m>>::encoded_len(self, cx)
      }

      #[inline]
      fn partial_encode(
        &self,
        _: &(),
        out: &mut <$f as $crate::flavor::Flavor>::Writer<'_>,
        cx: &mut $crate::context::WriteCx<'_, $f>,
      ) -> Result<(), $crate::error::EncodeError> {
        <Self as $crate::codec::Encode<$f, $m>>::encode(self, out, cx)
      }
    }
  };
}
pub(crate) use leaf_partial_encode;

/// The same for reading.
macro_rules! leaf_partial_decode {
  ($f:ty, $m:ty, $ty:ty) => {
    impl<'de> $crate::codec::PartialDecode<'de, $f, $m> for $ty {
      #[inline]
      fn partial_decode(
        r: &mut <$f as $crate::flavor::Flavor>::Reader<'de>,
        _: &(),
        cx: &mut $crate::context::DecodeCx<'_, $f>,
      ) -> Result<Self, $crate::error::DecodeError> {
        <Self as $crate::codec::Decode<'de, $f, $m>>::decode(r, cx)
      }
    }
  };
}
pub(crate) use leaf_partial_decode;

/// What a number is under `$f`: it is itself wherever it stands, and its lists are the flavor's own.
/// The three markers are those of a value, of one behind an identifier, and of one in a packed list.
macro_rules! number_shape {
  ($f:ty, $ty:ty, $value:ty, $single:ty, $element:ty) => {
    impl $crate::shape::Encodable<$f> for $ty {
      type Value = $value;
      type Single = $single;
      type Element = $element;
    }

    impl $crate::shape::Shape<$f> for $ty {
      type Ref<'a> = $ty;
      type PartialRef<'a> = $ty;
      type PartialRefValue<'a> = $ty;
      type ListRef<'a> = <$f as $crate::flavor::Flavor>::NumberList<'a, $ty>;
      type NullListRef<'a> = <$f as $crate::flavor::Flavor>::NumberList<'a, Option<$ty>>;
      type PartialListRef<'a> = <$f as $crate::flavor::Flavor>::NumberList<'a, $ty>;
      type NullPartialListRef<'a> = <$f as $crate::flavor::Flavor>::NumberList<'a, Option<$ty>>;

      #[inline]
      fn decode_ref<'a>(
        r: &mut <$f as $crate::flavor::Flavor>::Reader<'a>,
        cx: &mut $crate::context::DecodeCx<'_, $f>,
      ) -> Result<$ty, $crate::error::DecodeError>
      where
        Self: 'a,
      {
        <$ty as $crate::codec::Decode<'a, $f, $single>>::decode(r, cx)
      }

      #[inline]
      fn decode_ref_element<'a>(
        r: &mut <$f as $crate::flavor::Flavor>::Reader<'a>,
        cx: &mut $crate::context::DecodeCx<'_, $f>,
      ) -> Result<$ty, $crate::error::DecodeError>
      where
        Self: 'a,
      {
        <$ty as $crate::codec::Decode<'a, $f, $element>>::decode(r, cx)
      }

      #[inline]
      fn decode_partial_ref<'a>(
        r: &mut <$f as $crate::flavor::Flavor>::Reader<'a>,
        _: &(),
        cx: &mut $crate::context::DecodeCx<'_, $f>,
      ) -> Result<$ty, $crate::error::DecodeError>
      where
        Self: 'a,
      {
        <$ty as $crate::codec::Decode<'a, $f, $value>>::decode(r, cx)
      }

      #[inline]
      fn decode_partial_ref_single<'a>(
        r: &mut <$f as $crate::flavor::Flavor>::Reader<'a>,
        _: &(),
        cx: &mut $crate::context::DecodeCx<'_, $f>,
      ) -> Result<$ty, $crate::error::DecodeError>
      where
        Self: 'a,
      {
        <$ty as $crate::codec::Decode<'a, $f, $single>>::decode(r, cx)
      }

      #[inline]
      fn decode_partial_ref_element<'a>(
        r: &mut <$f as $crate::flavor::Flavor>::Reader<'a>,
        _: &(),
        cx: &mut $crate::context::DecodeCx<'_, $f>,
      ) -> Result<$ty, $crate::error::DecodeError>
      where
        Self: 'a,
      {
        <$ty as $crate::codec::Decode<'a, $f, $element>>::decode(r, cx)
      }
    }
  };
}
pub(crate) use number_shape;

macro_rules! numbers {
  ($($ty:ty),*) => {$(
    whole_leaf!($ty);
    copied_leaf!($ty);
  )*};
}
numbers!(
  bool,
  char,
  f32,
  f64,
  u8,
  u16,
  u32,
  u64,
  u128,
  i8,
  i16,
  i32,
  i64,
  i128,
  core::num::NonZeroU8,
  core::num::NonZeroU16,
  core::num::NonZeroU32,
  core::num::NonZeroU64,
  core::num::NonZeroU128,
  core::num::NonZeroI8,
  core::num::NonZeroI16,
  core::num::NonZeroI32,
  core::num::NonZeroI64,
  core::num::NonZeroI128
);

impl Selectable for str {
  type Selector = ();
  type Null = Never;
}

impl Keep<()> for &str {
  #[inline]
  fn keep(&mut self, _: &()) -> Result<(), Edited> {
    Ok(())
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
mod owned {
  #[cfg(target_has_atomic = "ptr")]
  use std::sync::Arc;
  use std::{borrow::Cow, boxed::Box, rc::Rc, string::String};

  whole_leaf!(String);
  whole_leaf!(Cow<'_, str>);
  owned_leaf!(Box<str>);
  owned_leaf!(Rc<str>);
  #[cfg(target_has_atomic = "ptr")]
  owned_leaf!(Arc<str>);
}
