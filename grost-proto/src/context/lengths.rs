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

  /// How many lengths need no allocation.
  const INLINE: usize = 16;

  /// The lengths that the first pass measured, in the order in which the second one asks for them.
  ///
  /// A codec holds the context by `&mut`, and can put another one in its place at any time. So no
  /// place is sure to be there.
  #[derive(Debug)]
  pub(crate) struct Lengths {
    first: [u32; INLINE],
    rest: Vec<u32>,
    kept: usize,
    used: usize,
    too_long: bool,
  }

  impl Lengths {
    #[inline]
    pub(crate) const fn new() -> Self {
      Self {
        first: [0; INLINE],
        rest: Vec::new(),
        kept: 0,
        used: 0,
        too_long: false,
      }
    }

    /// Keeps a place for a length that is not known yet.
    #[inline]
    pub(crate) fn hold(&mut self) -> usize {
      let place = self.kept;
      if place >= INLINE {
        self.rest.push(0);
      }
      self.kept += 1;
      place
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
      if place >= self.kept {
        return Err(EncodeError::SizeMismatch);
      }
      let length = match place.checked_sub(INLINE) {
        None => self.first.get(place),
        Some(place) => self.rest.get(place),
      };
      self.used += 1;
      length.copied().map(Some).ok_or(EncodeError::SizeMismatch)
    }

    #[inline]
    pub(crate) const fn is_used_up(&self) -> bool {
      self.used == self.kept
    }
  }
}

#[cfg(not(any(feature = "std", feature = "alloc")))]
mod nothing {
  use super::{EncodeError, narrow};

  /// Without a heap no length is kept, and the second pass turns each one to the front.
  #[derive(Debug)]
  pub(crate) struct Lengths {
    too_long: bool,
  }

  impl Lengths {
    #[inline]
    pub(crate) const fn new() -> Self {
      Self { too_long: false }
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
