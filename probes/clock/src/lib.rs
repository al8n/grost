//! A crate that has never heard of grost. Its type is a foreign one, wherever a schema uses it.
//!
//! A probe: nothing in it ships.

/// A moment, in milliseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timestamp {
  millis: i64,
}
impl Timestamp {
  pub const fn from_millis(millis: i64) -> Self {
    Self { millis }
  }
  pub const fn as_millis(&self) -> i64 {
    self.millis
  }
}
