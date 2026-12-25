use core::fmt;

/// A set of places: place `p` is bit `p % 8` of byte `p / 8`.
///
/// The set of a message with `n` places, the reserved ones counted, has `n / 8 + 1` bytes, so at least
/// one bit is past its last place. Those bits stand for what a later version of the message adds. They
/// are set together, and in [`ALL`](Self::ALL) alone.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Places<const BYTES: usize>([u8; BYTES]);

impl<const BYTES: usize> Places<BYTES> {
  /// No place.
  pub const NONE: Self = Self([0; BYTES]);

  /// Every place, and what a later version adds.
  pub const ALL: Self = Self([0xff; BYTES]);

  /// These places.
  ///
  /// # Panics
  ///
  /// When the set has no bit for one of them.
  pub const fn of(places: &[u32]) -> Self {
    let (mut set, mut i) = (Self::NONE, 0);
    while i < places.len() {
      set = set.with(places[i]);
      i += 1;
    }
    set
  }

  /// Whether this place is in the set.
  ///
  /// # Panics
  ///
  /// When the set has no bit for it.
  #[inline]
  pub const fn has(self, place: u32) -> bool {
    (self.0[place as usize / 8] >> (place % 8)) & 1 == 1
  }

  /// The set with this place.
  ///
  /// # Panics
  ///
  /// When it has no bit for the place.
  #[inline]
  #[must_use]
  pub const fn with(mut self, place: u32) -> Self {
    self.0[place as usize / 8] |= 1 << (place % 8);
    self
  }

  /// The set without this place.
  ///
  /// # Panics
  ///
  /// When it has no bit for the place.
  #[inline]
  #[must_use]
  pub const fn without(mut self, place: u32) -> Self {
    self.0[place as usize / 8] &= !(1 << (place % 8));
    self
  }

  /// What is in this set, or in `other`.
  #[inline]
  #[must_use]
  pub const fn or(mut self, other: Self) -> Self {
    let mut i = 0;
    while i < BYTES {
      self.0[i] |= other.0[i];
      i += 1;
    }
    self
  }

  /// Whether every place in this set is also in `wider`.
  #[inline]
  pub const fn is_subset_of(self, wider: Self) -> bool {
    let mut i = 0;
    while i < BYTES {
      if self.0[i] & !wider.0[i] != 0 {
        return false;
      }
      i += 1;
    }
    true
  }

  /// Whether no place is in the set.
  #[inline]
  pub const fn is_none(self) -> bool {
    let (mut any, mut i) = (0, 0);
    while i < BYTES {
      any |= self.0[i];
      i += 1;
    }
    any == 0
  }

  /// Whether this is [`ALL`](Self::ALL). The highest bit is never a place, so it says so
  /// alone.
  #[inline]
  pub const fn is_all(self) -> bool {
    self.0[BYTES - 1] >= 0x80
  }

  /// The places, the lowest first. *All* is no list of places, so ask
  /// [`is_all`](Self::is_all) first.
  pub fn iter(self) -> impl Iterator<Item = u32> {
    (0_u32..).zip(self.0).flat_map(|(i, byte)| {
      (0_u32..8)
        .filter(move |bit| (byte >> *bit) & 1 == 1)
        .map(move |bit| i * 8 + bit)
    })
  }
}

impl<const BYTES: usize> fmt::Debug for Places<BYTES> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    if self.is_all() {
      f.write_str("everything")
    } else {
      f.debug_set().entries(self.iter()).finish()
    }
  }
}
