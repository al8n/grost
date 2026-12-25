use crate::error::EncodeError;

/// A length as the format can hold it. `usize::MAX` is what a sum becomes that does not fit, so it is
/// refused.
///
/// On a target of 32 bits that is `u32::MAX` too, a length that the format holds. The two cannot be
/// told apart there, and need not be: no value in the memory of such a target is so long.
fn narrow(length: usize) -> Option<u32> {
  if length == usize::MAX {
    return None;
  }
  u32::try_from(length).ok()
}

#[cfg(any(feature = "std", feature = "alloc"))]
pub(super) use kept::Lengths;
#[cfg(not(any(feature = "std", feature = "alloc")))]
pub(super) use nothing::Lengths;

#[cfg(any(feature = "std", feature = "alloc"))]
mod kept {
  use std::vec::Vec;

  use super::{EncodeError, narrow};
  use crate::alloc::{Allocator, Global};

  /// How many lengths need no allocation.
  const INLINE: usize = 16;

  /// The lengths that the first pass measured, in the order in which the second one asks for them.
  ///
  /// A codec holds the context by `&mut`, and can put another one in its place at any time. So no
  /// place is sure to be there.
  #[derive(Debug)]
  pub(crate) struct Lengths<'c> {
    first: [u32; INLINE],
    rest: Vec<u32, &'c dyn Allocator>,
    /// How many containers the first pass entered, and how many of their lengths are kept. Behind
    /// the first one whose room the allocator refused, no later one is kept either.
    seen: usize,
    kept: usize,
    used: usize,
    too_long: bool,
  }

  impl<'c> Lengths<'c> {
    #[inline]
    pub(crate) fn new() -> Self {
      Self::new_in(&Global)
    }

    #[inline]
    pub(crate) fn new_in(alloc: &'c dyn Allocator) -> Self {
      Self {
        first: [0; INLINE],
        rest: Vec::new_in(alloc),
        seen: 0,
        kept: 0,
        used: 0,
        too_long: false,
      }
    }

    /// Keeps no lengths, and asks no allocator. For a pass that only counts bytes.
    #[inline]
    pub(crate) fn counting() -> Self {
      Self {
        first: [0; INLINE],
        rest: Vec::new_in(&Global),
        // Starts behind `kept` and behind `INLINE`, so `hold` never grows `rest` and `fill` finds
        // no slot to write.
        seen: INLINE,
        kept: 0,
        used: 0,
        too_long: false,
      }
    }

    /// Keeps a place for a length that is not known yet.
    #[inline]
    pub(crate) fn hold(&mut self) -> usize {
      let place = self.seen;
      self.seen += 1;
      if place == self.kept {
        if place < INLINE {
          self.kept = place + 1;
        } else if self.rest.len() < self.rest.capacity() || self.grow() {
          self.rest.push(0);
          self.kept = place + 1;
        }
      }
      place
    }

    /// Makes room for one more length behind the inline ones, or ends the list.
    #[cold]
    fn grow(&mut self) -> bool {
      self.rest.try_reserve(1).is_ok()
    }

    #[inline]
    pub(crate) fn fill(&mut self, place: usize, length: usize) {
      let length = narrow(length).unwrap_or_else(|| {
        self.too_long = true;
        u32::MAX
      });
      let slot = match place.checked_sub(INLINE) {
        None => self.first.get_mut(place),
        Some(place) => self.rest.get_mut(place),
      };
      if let Some(slot) = slot {
        *slot = length;
      }
    }

    #[inline]
    pub(crate) const fn is_too_long(&self) -> bool {
      self.too_long
    }

    #[inline]
    pub(crate) fn take_next(&mut self) -> Result<Option<u32>, EncodeError> {
      let place = self.used;
      if place >= self.seen {
        return Err(EncodeError::SizeMismatch);
      }
      self.used = place + 1;
      if let Some(&length) = self.first.get(place) {
        return Ok(Some(length));
      }
      if place >= self.kept {
        return Ok(None);
      }
      self
        .rest
        .get(place - INLINE)
        .copied()
        .map(Some)
        .ok_or(EncodeError::SizeMismatch)
    }

    #[inline]
    pub(crate) const fn is_used_up(&self) -> bool {
      self.used == self.seen
    }
  }
}

#[cfg(not(any(feature = "std", feature = "alloc")))]
mod nothing {
  use core::marker::PhantomData;

  use super::{EncodeError, narrow};
  use crate::alloc::Allocator;

  /// Without a heap no length is kept, and the second pass turns each one to the front.
  #[derive(Debug)]
  pub(crate) struct Lengths<'c> {
    too_long: bool,
    _alloc: PhantomData<&'c dyn Allocator>,
  }

  impl<'c> Lengths<'c> {
    #[inline]
    pub(crate) const fn new() -> Self {
      Self {
        too_long: false,
        _alloc: PhantomData,
      }
    }

    #[inline]
    pub(crate) fn new_in(_: &'c dyn Allocator) -> Self {
      Self::new()
    }

    #[inline]
    pub(crate) const fn counting() -> Self {
      Self::new()
    }

    #[inline]
    pub(crate) const fn hold(&mut self) -> usize {
      0
    }

    #[inline]
    pub(crate) fn fill(&mut self, _: usize, length: usize) {
      self.too_long |= narrow(length).is_none();
    }

    #[inline]
    pub(crate) const fn is_too_long(&self) -> bool {
      self.too_long
    }

    #[inline]
    pub(crate) const fn take_next(&mut self) -> Result<Option<u32>, EncodeError> {
      Ok(None)
    }

    #[inline]
    pub(crate) const fn is_used_up(&self) -> bool {
      true
    }
  }
}
