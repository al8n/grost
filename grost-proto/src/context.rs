//! What the two passes over a value carry, and what a decoder carries.
//!
//! A value is encoded in two passes. The first adds up its size, and the second writes into memory of
//! exactly that size. The length of a container stands in front of it, so the second pass needs it
//! before it has written the container. The first pass keeps each length, and the second asks for them
//! in the same order.

use core::fmt;

use crate::{
  alloc::{Allocator, Global},
  error::{DecodeError, EncodeError},
  flavor::Flavor,
  limits::{Budget, Limits},
};

mod lengths;
#[cfg(test)]
mod tests;

use lengths::Lengths;

/// What a reader does when a field comes twice.
///
/// It is about the fields of a message. A key that comes twice in one map, and an element that comes
/// twice in one set, are refused under each policy, unless a [flag](Flags) is off.
///
/// A container is either one packed record or any number of elements, each in a record of its own.
/// So for a container, two elements are no repeat under any policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum DuplicateFieldPolicy {
  /// It is an error.
  #[default]
  Refuse,
  /// The later record stands.
  LastWins,
  /// As protobuf does: a single value is replaced, containers add up, and a message is read into the
  /// one before it.
  ///
  /// In two things it asks for more than protobuf. The first record of a message has to be complete by
  /// itself. And a borrowed message refuses a second record, as
  /// [`DuplicateField`](crate::error::DecodeErrorKind::DuplicateField): it keeps one body, to be sent
  /// on from, and two bodies make none. In a borrowed message a container that fills a type parameter
  /// refuses one too.
  ProtobufMerge,
}

bitflags::bitflags! {
  /// Policies with two values. Each is named for what a reader does when it is set. By default all of
  /// them are.
  #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
  pub struct Flags: u32 {
    /// A set refuses an element that comes twice. Otherwise the element is in the set once.
    ///
    /// A borrowed set keeps its elements as a list, and does not look.
    const ERR_ON_DUPLICATED_KEYS = 1;
    /// A map refuses a key that comes twice. Otherwise the later value stands.
    ///
    /// A borrowed map keeps its entries as a list, and does not look.
    const ERR_ON_DUPLICATED_MAP_KEYS = 1 << 1;
  }
}

/// All of them.
impl Default for Flags {
  #[inline]
  fn default() -> Self {
    Self::all()
  }
}

/// What every flavor's context holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Common {
  limits: Limits,
  duplicates: DuplicateFieldPolicy,
  flags: Flags,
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

  /// What a reader does when a field comes twice.
  #[inline]
  pub const fn duplicates(&self) -> DuplicateFieldPolicy {
    self.duplicates
  }

  /// Sets what a reader does when a field comes twice.
  #[inline]
  #[must_use]
  pub const fn with_duplicates(mut self, duplicates: DuplicateFieldPolicy) -> Self {
    self.duplicates = duplicates;
    self
  }

  /// The policies with two values.
  #[inline]
  pub const fn flags(&self) -> Flags {
    self.flags
  }

  /// Sets this flag, or these. Every other one stays as it is.
  #[inline]
  #[must_use]
  pub const fn with_flag(mut self, flag: Flags) -> Self {
    self.flags = self.flags.union(flag);
    self
  }

  /// Turns this flag off, or these. Every other one stays as it is, and so does each that a later
  /// version adds.
  #[inline]
  #[must_use]
  pub const fn without_flag(mut self, flag: Flags) -> Self {
    self.flags = self.flags.difference(flag);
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
  lengths: Lengths<'c>,
}

impl<'c, F: Flavor> SizeCx<'c, F> {
  /// A first pass that has seen nothing, over the default allocator.
  #[inline]
  pub fn new(context: &'c F::Context) -> Self {
    Self {
      context,
      lengths: Lengths::new(),
    }
  }

  /// A first pass that has seen nothing, whose list of lengths behind the sixteenth takes its
  /// memory from `alloc`.
  ///
  /// Where `alloc` gives no memory, the list ends there with no error, and the second pass turns
  /// each length behind it to the front of its content.
  #[inline]
  pub fn new_in(context: &'c F::Context, alloc: &'c dyn Allocator) -> Self {
    Self {
      context,
      lengths: Lengths::new_in(alloc),
    }
  }

  /// A first pass that keeps no lengths, for counting bytes alone.
  #[inline]
  pub(crate) fn counting(context: &'c F::Context) -> Self {
    Self {
      context,
      lengths: Lengths::counting(),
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
  lengths: Option<Lengths<'c>>,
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

  /// The next length that the first pass measured. `None` without one, in a build without a heap,
  /// or behind a length whose room the allocator refused.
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

/// While a value is read. `A` is the allocator that the memory comes from.
pub struct DecodeCx<'c, F: Flavor, A = Global> {
  context: &'c F::Context,
  budget: Budget<A>,
}

impl<'c, F: Flavor> DecodeCx<'c, F> {
  /// With the [`Limits`] of the context, over the default allocator.
  #[inline]
  pub fn new(context: &'c F::Context) -> Self {
    let common: &Common = context.as_ref();
    Self {
      context,
      budget: Budget::new(common.limits()),
    }
  }
}

impl<F: Flavor, A> fmt::Debug for DecodeCx<'_, F, A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("DecodeCx")
      .field("context", &self.context)
      .field("budget", &self.budget)
      .finish()
  }
}

impl<'c, F: Flavor, A> DecodeCx<'c, F, A> {
  /// With the [`Limits`] of the context, over `alloc`.
  #[inline]
  pub fn new_in(context: &'c F::Context, alloc: A) -> Self {
    let common: &Common = context.as_ref();
    Self {
      context,
      budget: Budget::new_in(common.limits(), alloc),
    }
  }

  /// The settings.
  #[inline]
  pub const fn context(&self) -> &'c F::Context {
    self.context
  }

  /// What is left of the limits.
  #[inline]
  pub fn budget(&mut self) -> &mut Budget<A> {
    &mut self.budget
  }

  /// Reads what stands inside the value that is read, with `read`, and as many levels deeper as a `T`
  /// [counts](Limits::with_depth): what is read becomes one. They are given back when `read` returns.
  ///
  /// # Errors
  ///
  /// [`DepthLimit`](crate::error::DecodeErrorKind::DepthLimit) at `at` when fewer levels are left, and
  /// then nothing is read. Otherwise those of `read`.
  #[inline]
  pub fn deeper<T, R>(
    &mut self,
    at: usize,
    read: impl FnOnce(&mut Self) -> Result<R, DecodeError>,
  ) -> Result<R, DecodeError> {
    self.budget.enter::<T>(at)?;
    let read = read(self);
    self.budget.leave::<T>();
    read
  }

  /// Whether the flag is set.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[inline]
  pub(crate) fn has(&self, flag: Flags) -> bool {
    let common: &Common = self.context.as_ref();
    common.flags().contains(flag)
  }

  /// Takes the memory of the `T` that a pointer will allocate. `at` is where the value stands, or the
  /// null.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[inline]
  pub(crate) fn charge_pointee<T>(&mut self, at: usize) -> Result<(), DecodeError> {
    self.budget.charge_elements(1, size_of::<T>(), at)
  }

  /// Takes the memory of `count` values of `size` bytes that a conversion copies.
  ///
  /// A conversion reads no input, so its error has the offset 0.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[inline]
  pub(crate) fn charge_copy(&mut self, count: usize, size: usize) -> Result<(), DecodeError> {
    self.budget.charge_elements(count, size, 0)
  }
}
