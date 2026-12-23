//! A set of places: one bit for each field of a message.
//!
//! The place of a field is the rank of its tag among all the tags that its message has, or once
//! had. So a new field, whose tag is above every other, moves nothing.
//!
//! A probe: nothing in it ships.
pub mod kept;
#[cfg(test)]
mod tests;

use core::fmt;

/// A set of places, eight in a byte: place `p` is bit `p % 8` of byte `p / 8`.
///
/// The set of a message with `n` places has `n / 8 + 1` bytes, so at least one bit is past its last
/// place. Those bits stand for what a later version of the message adds. They are set together, and
/// in `EVERYTHING` alone.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Places<const BYTES: usize>([u8; BYTES]);

impl<const BYTES: usize> Places<BYTES> {
  pub const NOTHING: Self = Self([0; BYTES]);
  pub const EVERYTHING: Self = Self([0xff; BYTES]);

  pub const fn of(places: &[u32]) -> Self {
    let (mut set, mut i) = (Self::NOTHING, 0);
    while i < places.len() {
      set = set.with(places[i]);
      i += 1;
    }
    set
  }
  /// Every method that takes a place panics where the set has no such bit.
  pub const fn has(self, place: u32) -> bool {
    (self.0[place as usize / 8] >> (place % 8)) & 1 == 1
  }
  pub const fn with(mut self, place: u32) -> Self {
    self.0[place as usize / 8] |= 1 << (place % 8);
    self
  }
  pub const fn without(mut self, place: u32) -> Self {
    self.0[place as usize / 8] &= !(1 << (place % 8));
    self
  }
  pub const fn or(mut self, other: Self) -> Self {
    let mut i = 0;
    while i < BYTES {
      self.0[i] |= other.0[i];
      i += 1;
    }
    self
  }
  pub const fn is_nothing(self) -> bool {
    let (mut any, mut i) = (0, 0);
    while i < BYTES {
      any |= self.0[i];
      i += 1;
    }
    any == 0
  }
  /// The highest bit is never a place.
  pub const fn is_everything(self) -> bool {
    self.0[BYTES - 1] >= 0x80
  }
  /// The places, the lowest first. *Everything* has no end, so ask `is_everything` first.
  pub fn iter(self) -> impl Iterator<Item = u32> {
    (0u32..).zip(self.0).flat_map(|(i, byte)| {
      (0u32..8)
        .filter(move |bit| (byte >> *bit) & 1 == 1)
        .map(move |bit| i * 8 + bit)
    })
  }
}
impl<const BYTES: usize> fmt::Debug for Places<BYTES> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    if self.is_everything() {
      f.write_str("everything")
    } else {
      f.debug_set().entries(self.iter()).finish()
    }
  }
}
