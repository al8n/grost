//! What a leaf is under every flavor. No flavor is named here.
use crate::grost::*;

/// A leaf is there or it is not, so its partial shapes are itself.
#[macro_export]
macro_rules! whole_leaf {
  ($ty:ty) => {
    impl $crate::grost::Selectable for $ty {
      type Selector = bool;
      type Null = $crate::grost::Never;
    }
    impl $crate::grost::OwnedShape for $ty {
      type Partial = Self;
      type PartialValue = Self;
      fn absent() -> Option<Self> {
        None
      }
      fn into_partial(self) -> Self {
        self
      }
      fn into_partial_value(self) -> Option<Self> {
        Some(self)
      }
      fn complete(partial: Self) -> Result<Self, $crate::grost::Incomplete> {
        Ok(partial)
      }
      fn complete_value(partial: Self) -> Result<Self, $crate::grost::Incomplete> {
        Ok(partial)
      }
    }
    impl $crate::grost::Keep<bool> for $ty {
      fn keep(&mut self, _: &bool) -> Result<(), $crate::grost::Edited> {
        Ok(())
      }
    }
  };
}
/// A leaf that borrows as itself.
#[macro_export]
macro_rules! copied_leaf {
  ($ty:ty) => {
    impl<F: $crate::grost::Flavor> $crate::grost::IntoOwnedShape<F, $ty> for $ty {
      fn to_owned_shape(
        &self,
        _: &mut $crate::grost::DecodeCx<'_, F>,
      ) -> Result<$ty, $crate::grost::DecodeError> {
        Ok(*self)
      }
    }
  };
}

// Whether a leaf may be a key is a fact of the scalar and not of its encoding, so an encoding that
// another crate brings needs nothing more. A float has no `KeyMarker`.
macro_rules! numbers { ($($ty:ty),*) => {$(
  whole_leaf!($ty);
  copied_leaf!($ty);
)*} }
macro_rules! keys { ($($ty:ty),*) => {$( impl<W> KeyMarker for ScalarMarker<$ty, W> {} )*} }
numbers!(u32, u64, i64, f32);
keys!(u32, u64, i64);

whole_leaf!(String);
impl Selectable for str {
  type Selector = bool;
  type Null = Never;
}
impl KeyMarker for StringMarker {}
impl Keep<bool> for &str {
  fn keep(&mut self, _: &bool) -> Result<(), Edited> {
    Ok(())
  }
}
