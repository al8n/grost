//! A crate of a user's that has a leaf and no schema. It names both flavors.
//!
//! A probe: nothing in it ships.
use text::Json;
use traits::{
  foreign::{Proxy, Rejected},
  groto::Groto,
};

/// A number of its own kind. Zero is none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UserId(pub u64);
impl Proxy for UserId {
  type For = Self;
  type Repr = u64;
  fn to_repr(value: &Self) -> u64 {
    value.0
  }
  fn from_repr(repr: u64) -> Result<Self, Rejected> {
    if repr == 0 {
      Err("user id 0")
    } else {
      Ok(Self(repr))
    }
  }
}
traits::leaf!(UserId: Groto, Json);
