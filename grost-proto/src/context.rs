//! What the two passes over a value carry, and what a decoder carries.
//!
//! A value is encoded in two passes. The first adds up its size, and the second writes into memory of
//! exactly that size. The length of a container stands in front of it, so the second pass needs it
//! before it has written the container. The first pass keeps each length, and the second asks for them
//! in the same order.

use crate::{
  error::EncodeError,
  flavor::Flavor,
  limits::{Budget, Limits},
};

mod lengths;
#[cfg(test)]
mod tests;

use lengths::Lengths;

/// What every flavor's context holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Common {
  limits: Limits,
}

impl Common {
  /// What one input may cost.
  #[inline]
  pub const fn limits(&self) -> Limits {
    self.limits
  }

  /// Sets what one input may cost.
  #[inline]
  #[must_use]
  pub const fn with_limits(mut self, limits: Limits) -> Self {
    self.limits = limits;
    self
  }
}

/// So a flavor without settings of its own can take this for its context.
impl AsRef<Common> for Common {
  #[inline]
  fn as_ref(&self) -> &Common {
    self
  }
}

/// The first pass over a value.
#[derive(Debug)]
pub struct SizeCx<'c, F: Flavor> {
  context: &'c F::Context,
  lengths: Lengths,
}

impl<'c, F: Flavor> SizeCx<'c, F> {
  /// A first pass that has seen nothing.
  #[inline]
  pub fn new(context: &'c F::Context) -> Self {
    Self {
      context,
      lengths: Lengths::new(),
    }
  }

  /// The settings.
  #[inline]
  pub const fn context(&self) -> &'c F::Context {
    self.context
  }

  /// What `content` adds up. The second pass gets it back before it writes anything of that content.
  ///
  /// Each container calls it once for itself, whether or not its size is known without a walk, and a
  /// leaf never does. Both passes have to agree on that.
  pub fn measure(&mut self, content: impl FnOnce(&mut Self) -> usize) -> usize {
    // The place is taken first, so the length of a container stands in front of those inside it.
    let place = self.lengths.hold();
    let length = content(self);
    self.lengths.fill(place, length);
    length
  }
}

/// The second pass over a value, which writes it.
#[derive(Debug)]
pub struct WriteCx<'c, F: Flavor> {
  context: &'c F::Context,
  lengths: Option<Lengths>,
}

impl<'c, F: Flavor> WriteCx<'c, F> {
  /// Without a first pass. Each length is then written behind its content and turned to the front,
  /// which moves the content once for each level of nesting.
  #[inline]
  pub fn new(context: &'c F::Context) -> Self {
    Self {
      context,
      lengths: None,
    }
  }

  /// After a first pass over the same value.
  ///
  /// # Errors
  ///
  /// [`TooLong`](EncodeError::TooLong) when a length needs more than 32 bits.
  #[inline]
  pub fn after(sizes: SizeCx<'c, F>) -> Result<Self, EncodeError> {
    let SizeCx { context, lengths } = sizes;
    if lengths.is_too_long() {
      return Err(EncodeError::TooLong);
    }
    Ok(Self {
      context,
      lengths: Some(lengths),
    })
  }

  /// The settings.
  #[inline]
  pub const fn context(&self) -> &'c F::Context {
    self.context
  }

  /// The next length that the first pass measured. `None` without one, and in a build without a heap.
  ///
  /// # Errors
  ///
  /// [`SizeMismatch`](EncodeError::SizeMismatch) when there is none left.
  #[inline]
  pub fn next_length(&mut self) -> Result<Option<u32>, EncodeError> {
    match &mut self.lengths {
      Some(lengths) => lengths.take_next(),
      None => Ok(None),
    }
  }

  /// Ends the pass. Call it when the whole value is written.
  ///
  /// # Errors
  ///
  /// [`SizeMismatch`](EncodeError::SizeMismatch) when a length is left.
  #[inline]
  pub fn finish(self) -> Result<(), EncodeError> {
    match self.lengths {
      Some(lengths) if !lengths.is_used_up() => Err(EncodeError::SizeMismatch),
      _ => Ok(()),
    }
  }
}

/// While a value is read.
#[derive(Debug)]
pub struct DecodeCx<'c, F: Flavor> {
  context: &'c F::Context,
  budget: Budget,
}

impl<'c, F: Flavor> DecodeCx<'c, F> {
  /// With the [`Limits`] of the context.
  #[inline]
  pub fn new(context: &'c F::Context) -> Self {
    let common: &Common = context.as_ref();
    Self {
      context,
      budget: Budget::new(common.limits()),
    }
  }

  /// The settings.
  #[inline]
  pub const fn context(&self) -> &'c F::Context {
    self.context
  }

  /// What is left of the limits.
  #[inline]
  pub fn budget(&mut self) -> &mut Budget {
    &mut self.budget
  }

  /// Takes the memory of one value that a pointer will hold, before it is read from `r`.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[inline]
  pub(crate) fn charge_pointee<T>(
    &mut self,
    r: &F::Reader<'_>,
  ) -> Result<(), crate::error::DecodeError> {
    self.budget.charge_elements(1, size_of::<T>(), F::offset(r))
  }

  /// Takes the memory of `count` values of `size` bytes that a conversion copies.
  ///
  /// A conversion reads no input, so its error has the offset 0.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[inline]
  pub(crate) fn charge_copy(
    &mut self,
    count: usize,
    size: usize,
  ) -> Result<(), crate::error::DecodeError> {
    self.budget.charge_elements(count, size, 0)
  }
}
