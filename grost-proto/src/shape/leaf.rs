//! What a leaf is under every flavor, and what the impls for one flavor are made of.
//!
//! The macros are exported, and hidden, because [`enum_leaf!`](crate::enum_leaf) is expanded in
//! crates of users and calls them. A leaf that takes no memory is read under every allocator. The
//! parameter for it has a name that no type of a user has, for it would stand before that one.

use crate::{
  error::Edited,
  shape::{Keep, Never, Selectable},
};

/// A leaf is there or it is not, so its partial shapes are itself.
#[doc(hidden)]
#[macro_export]
macro_rules! __whole_leaf {
  ($ty:ty) => {
    impl $crate::shape::Selectable for $ty {
      type Selector = ();
      type Null = $crate::shape::Never;
    }

    $crate::__owned_leaf!($ty);
  };
}

/// The same without `Selectable`, for a pointer to a `str`: every pointer says already what its
/// pointee says.
#[doc(hidden)]
#[macro_export]
macro_rules! __owned_leaf {
  ($ty:ty) => {
    impl $crate::shape::OwnedShape for $ty {
      type Partial = Self;
      type PartialValue = Self;
    }

    impl<__A> $crate::shape::Complete<__A> for $ty {
      #[inline]
      fn into_partial(
        self,
        _: &mut $crate::limits::Budget<__A>,
      ) -> ::core::result::Result<Self, $crate::error::CompleteError> {
        ::core::result::Result::Ok(self)
      }

      #[inline]
      fn into_partial_value(
        self,
        _: &mut $crate::limits::Budget<__A>,
      ) -> ::core::result::Result<::core::option::Option<Self>, $crate::error::CompleteError> {
        ::core::result::Result::Ok(::core::option::Option::Some(self))
      }

      #[inline]
      fn complete(
        partial: Self,
        _: &mut $crate::limits::Budget<__A>,
      ) -> ::core::result::Result<Self, $crate::error::CompleteError> {
        ::core::result::Result::Ok(partial)
      }

      #[inline]
      fn complete_value(
        partial: Self,
        _: &mut $crate::limits::Budget<__A>,
      ) -> ::core::result::Result<Self, $crate::error::CompleteError> {
        ::core::result::Result::Ok(partial)
      }

      $crate::__leaf_lists!(__A);
    }

    impl $crate::shape::Keep<()> for $ty {
      #[inline]
      fn keep(&mut self, _: &()) -> ::core::result::Result<(), $crate::error::Edited> {
        ::core::result::Result::Ok(())
      }
    }
  };
}

/// The lists of what is its own part, under `$alloc`: each is there already.
///
/// Without a heap there is no list. Which of the two macros there is depends on the features of
/// this crate, and not on those of the one that expands it.
#[cfg(any(feature = "std", feature = "alloc"))]
#[doc(hidden)]
#[macro_export]
macro_rules! __leaf_lists {
  ($alloc:ident) => {
    #[inline]
    fn list_into_partial(
      list: $crate::groto::__private::Vec<Self, $alloc>,
      _: &mut $crate::limits::Budget<$alloc>,
    ) -> ::core::result::Result<
      $crate::groto::__private::Vec<Self, $alloc>,
      $crate::error::CompleteError,
    >
    where
      $alloc: $crate::alloc::Allocator + ::core::clone::Clone,
    {
      ::core::result::Result::Ok(list)
    }

    #[inline]
    fn complete_list(
      list: $crate::groto::__private::Vec<Self, $alloc>,
      _: &mut $crate::limits::Budget<$alloc>,
    ) -> ::core::result::Result<
      $crate::groto::__private::Vec<Self, $alloc>,
      $crate::error::CompleteError,
    >
    where
      $alloc: $crate::alloc::Allocator + ::core::clone::Clone,
    {
      ::core::result::Result::Ok(list)
    }
  };
}

#[cfg(not(any(feature = "std", feature = "alloc")))]
#[doc(hidden)]
#[macro_export]
macro_rules! __leaf_lists {
  ($alloc:ident) => {};
}

/// A leaf that borrows as itself.
#[doc(hidden)]
#[macro_export]
macro_rules! __copied_leaf {
  ($ty:ty) => {
    impl<__F: $crate::flavor::Flavor, __A> $crate::shape::IntoOwnedShape<__F, $ty, __A> for $ty {
      #[inline]
      fn to_owned_shape(
        &self,
        _: &mut $crate::context::DecodeCx<'_, __F, __A>,
      ) -> ::core::result::Result<$ty, $crate::error::DecodeError> {
        ::core::result::Result::Ok(*self)
      }
    }
  };
}

/// A leaf is selected whole or not at all, so its partial codec is its codec.
#[doc(hidden)]
#[macro_export]
macro_rules! __leaf_partial_encode {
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
      ) -> ::core::result::Result<(), $crate::error::EncodeError> {
        <Self as $crate::codec::Encode<$f, $m>>::encode(self, out, cx)
      }
    }
  };
}
pub(crate) use __leaf_partial_encode as leaf_partial_encode;

/// The same for reading, under every allocator, or under the one that is named last. The parameter
/// for that one stands in brackets, with a comma in front.
#[doc(hidden)]
#[macro_export]
macro_rules! __leaf_partial_decode {
  ([$($alloc:tt)*] $f:ty, $m:ty, $ty:ty, $by:ty) => {
    impl<'de $($alloc)*> $crate::codec::PartialDecode<'de, $f, $m, $by> for $ty {
      #[inline]
      fn partial_decode(
        r: &mut <$f as $crate::flavor::Flavor>::Reader<'de>,
        _: &(),
        cx: &mut $crate::context::DecodeCx<'_, $f, $by>,
      ) -> ::core::result::Result<Self, $crate::error::DecodeError> {
        <Self as $crate::codec::Decode<'de, $f, $m, $by>>::decode(r, cx)
      }
    }
  };
  ($f:ty, $m:ty, $ty:ty) => {
    $crate::__leaf_partial_decode!([, __A] $f, $m, $ty, __A);
  };
}
pub(crate) use __leaf_partial_decode as leaf_partial_decode;

/// What a number is under `$f`: it is itself wherever it stands, and its lists are the flavor's own.
/// The three markers are those of a value, of one behind an identifier, and of one in a packed list.
#[doc(hidden)]
#[macro_export]
macro_rules! __number_shape {
  ($f:ty, $ty:ty, $value:ty, $single:ty, $element:ty) => {
    impl $crate::shape::Encodable<$f> for $ty {
      type Value = $value;
      type Single = $single;
      type Element = $element;
      const STREAM_ELEMENT: ::core::option::Option<<$f as $crate::flavor::Flavor>::WireType> =
        ::core::option::Option::None;
    }

    impl<__A> $crate::shape::Shape<$f, __A> for $ty
    where
      __A: $crate::alloc::Allocator + ::core::clone::Clone,
    {
      type Ref<'a> = $ty;
      type PartialRef<'a> = $ty;
      type PartialRefValue<'a> = $ty;
      type ListRef<'a>
        = <$f as $crate::flavor::Flavor>::NumberList<'a, $ty, __A>
      where
        Self: 'a;
      type NullListRef<'a>
        = <$f as $crate::flavor::Flavor>::NumberList<'a, ::core::option::Option<$ty>, __A>
      where
        Self: 'a;
      type PartialListRef<'a>
        = <$f as $crate::flavor::Flavor>::NumberList<'a, $ty, __A>
      where
        Self: 'a;
      type NullPartialListRef<'a>
        = <$f as $crate::flavor::Flavor>::NumberList<'a, ::core::option::Option<$ty>, __A>
      where
        Self: 'a;

      #[inline]
      fn decode_ref<'a>(
        r: &mut <$f as $crate::flavor::Flavor>::Reader<'a>,
        cx: &mut $crate::context::DecodeCx<'_, $f, __A>,
      ) -> ::core::result::Result<$ty, $crate::error::DecodeError>
      where
        Self: 'a,
      {
        <$ty as $crate::codec::Decode<'a, $f, $single, __A>>::decode(r, cx)
      }

      #[inline]
      fn decode_ref_element<'a>(
        r: &mut <$f as $crate::flavor::Flavor>::Reader<'a>,
        cx: &mut $crate::context::DecodeCx<'_, $f, __A>,
      ) -> ::core::result::Result<$ty, $crate::error::DecodeError>
      where
        Self: 'a,
      {
        <$ty as $crate::codec::Decode<'a, $f, $element, __A>>::decode(r, cx)
      }

      #[inline]
      fn decode_partial_ref<'a>(
        r: &mut <$f as $crate::flavor::Flavor>::Reader<'a>,
        _: &(),
        cx: &mut $crate::context::DecodeCx<'_, $f, __A>,
      ) -> ::core::result::Result<$ty, $crate::error::DecodeError>
      where
        Self: 'a,
      {
        <$ty as $crate::codec::Decode<'a, $f, $value, __A>>::decode(r, cx)
      }

      #[inline]
      fn decode_partial_ref_single<'a>(
        r: &mut <$f as $crate::flavor::Flavor>::Reader<'a>,
        _: &(),
        cx: &mut $crate::context::DecodeCx<'_, $f, __A>,
      ) -> ::core::result::Result<$ty, $crate::error::DecodeError>
      where
        Self: 'a,
      {
        <$ty as $crate::codec::Decode<'a, $f, $single, __A>>::decode(r, cx)
      }

      #[inline]
      fn decode_partial_ref_element<'a>(
        r: &mut <$f as $crate::flavor::Flavor>::Reader<'a>,
        _: &(),
        cx: &mut $crate::context::DecodeCx<'_, $f, __A>,
      ) -> ::core::result::Result<$ty, $crate::error::DecodeError>
      where
        Self: 'a,
      {
        <$ty as $crate::codec::Decode<'a, $f, $element, __A>>::decode(r, cx)
      }
    }
  };
}
pub(crate) use __number_shape as number_shape;

macro_rules! numbers {
  ($($ty:ty),*) => {$(
    __whole_leaf!($ty);
    __copied_leaf!($ty);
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
#[cfg(feature = "half_2")]
numbers!(half_2::f16);
#[cfg(feature = "uuid_1")]
numbers!(uuid_1::Uuid);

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

impl Keep<()> for &[u8] {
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

  __whole_leaf!(String);
  __whole_leaf!(Cow<'_, str>);
  __owned_leaf!(Box<str>);
  __owned_leaf!(Rc<str>);
  #[cfg(target_has_atomic = "ptr")]
  __owned_leaf!(Arc<str>);
}
