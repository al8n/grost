//! The encodings of a scalar, for [`ScalarMarker`](crate::marker::ScalarMarker).

/// A varint. A signed number is zigzag-coded first.
pub struct Varint;

/// One byte. It lives only inside a packed list.
pub struct Fixed8;

/// 2 bytes. It lives only inside a packed list.
pub struct Fixed16;

/// 4 bytes.
pub struct Fixed32;

/// 8 bytes.
pub struct Fixed64;

/// 16 bytes.
pub struct Fixed128;

/// 32 bytes.
pub struct Fixed256;

use crate::marker::{Repacked, ScalarMarker, WithPacked, WithWire};

// `WithWire`: singular encodings accepted for each scalar schema type.
macro_rules! with_wire {
  ($($schema:ty => [$($encoding:ty),*];)*) => {$($(
    impl<Old> WithWire<$encoding> for ScalarMarker<$schema, Old> {
      type Out = ScalarMarker<$schema, $encoding>;
    }
  )*)*};
}

with_wire! {
  bool => [Varint];
  char => [Varint];
  u8 => [Varint];
  i8 => [Varint];
  u16 => [Varint];
  i16 => [Varint];
  u32 => [Varint, Fixed32];
  i32 => [Varint, Fixed32];
  u64 => [Varint, Fixed64];
  i64 => [Varint, Fixed64];
  u128 => [Fixed128];
  i128 => [Fixed128];
  f32 => [Fixed32];
  f64 => [Fixed64];
  [u8; 16] => [Fixed128];
  [u8; 32] => [Fixed256];
}

#[cfg(feature = "half_2")]
with_wire! {
  half_2::f16 => [Varint];
}

#[cfg(feature = "uuid_1")]
with_wire! {
  uuid_1::Uuid => [Fixed128];
}

// `WithPacked`: packed encodings accepted inside containers (16-, 32-, and 64-bit integers).
macro_rules! with_packed {
  ($($schema:ty => [$($encoding:ty),*];)*) => {$($(
    impl<Old> WithPacked<$encoding> for ScalarMarker<$schema, Old> {
      type Out = ScalarMarker<$schema, $encoding>;
    }
  )*)*};
}

with_packed! {
  u16 => [Varint, Fixed16];
  i16 => [Varint, Fixed16];
  u32 => [Varint, Fixed32];
  i32 => [Varint, Fixed32];
  u64 => [Varint, Fixed64];
  i64 => [Varint, Fixed64];
}

// Sanity-check that `Repacked` is imported for docs and coherence visibility.
const _: fn() = || {
  fn assert_repacked<M: Repacked<Varint>>() {}
  let _ = assert_repacked::<crate::marker::ListMarker<ScalarMarker<u32, Fixed32>>>;
};
