//! What one input may cost.

#[cfg(any(feature = "std", feature = "alloc"))]
use std::vec::Vec;

use crate::error::{CompleteError, DecodeError, DecodeErrorKind};

/// What one input may cost. Each limit is checked before the cost is paid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Limits {
  depth: u32,
  element_memory: usize,
  unknown_fields: u32,
}

impl Limits {
  /// 100 messages inside each other, 32 MiB for containers, and 1,000,000 unknown fields.
  pub const DEFAULT: Self = Self {
    depth: 100,
    element_memory: 32 << 20,
    unknown_fields: 1_000_000,
  };

  /// How many messages may stand inside each other. See [`with_depth`](Self::with_depth) for what
  /// counts, and for how much.
  #[inline]
  pub const fn depth(&self) -> u32 {
    self.depth
  }

  /// How many bytes containers may take in memory.
  #[inline]
  pub const fn element_memory(&self) -> usize {
    self.element_memory
  }

  /// How many unknown fields may be kept.
  #[inline]
  pub const fn unknown_fields(&self) -> u32 {
    self.unknown_fields
  }

  /// Sets how many messages may stand inside each other, below the one that the reader was given.
  ///
  /// That outermost message does not count. So with a limit of 100 a chain of 101 messages is read,
  /// and one of 102 is refused. A union or an interface around a message counts as one with it.
  /// Selectors that stand inside each other are counted in the same way.
  ///
  /// A message lies on the stack while it is read. So it counts as one level for each 2 KiB that its type
  /// takes, rounded up, and most types take less than that. With the default a release build then needs
  /// at most 1 MiB of stack for what stands inside the outermost message, whatever the types are. A debug
  /// build needs several times as much.
  #[inline]
  #[must_use]
  pub const fn with_depth(self, depth: u32) -> Self {
    Self { depth, ..self }
  }

  /// Sets how many bytes all containers together may take in memory, and the texts and bytes that
  /// are copied. An element of one byte in the input can take many more than that here. A partial
  /// value that is completed is counted too, by how much it grows, and so is a selector: each one that
  /// stands inside another, and the report of what is not known.
  ///
  /// Each room is counted before it is made, so a message can be refused though its elements alone
  /// would fit. A list whose length nobody knew ahead makes a room twice as large when one is full.
  /// A `BTreeMap` and a `BTreeSet` allocate whole nodes, and are counted by the most that so many
  /// entries can fill, which can be a little more than twice what they take. While a list moves into
  /// a new room the old one is there too, and is not counted.
  #[inline]
  #[must_use]
  pub const fn with_element_memory(self, bytes: usize) -> Self {
    Self {
      element_memory: bytes,
      ..self
    }
  }

  /// Sets how many unknown fields may be kept.
  #[inline]
  #[must_use]
  pub const fn with_unknown_fields(self, count: u32) -> Self {
    Self {
      unknown_fields: count,
      ..self
    }
  }
}

impl Default for Limits {
  #[inline]
  fn default() -> Self {
    Self::DEFAULT
  }
}

/// What is left of the [`Limits`] while one input is read, or while partial values are completed.
///
/// A refused charge takes nothing. The `offset` of each charge is the place in the input that the
/// error names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Budget {
  depth: u32,
  element_memory: usize,
  unknown_fields: u32,
}

impl Budget {
  /// All of the `limits`.
  #[inline]
  pub const fn new(limits: Limits) -> Self {
    Self {
      depth: limits.depth,
      element_memory: limits.element_memory,
      unknown_fields: limits.unknown_fields,
    }
  }

  /// Takes the memory of `count` elements of `size` bytes each. Call it before you make room for
  /// them.
  ///
  /// # Errors
  ///
  /// [`MemoryLimit`](DecodeErrorKind::MemoryLimit) when less is left, or when the product does not
  /// fit a `usize`.
  #[inline]
  pub fn charge_elements(
    &mut self,
    count: usize,
    size: usize,
    offset: usize,
  ) -> Result<(), DecodeError> {
    let left = count
      .checked_mul(size)
      .and_then(|bytes| self.element_memory.checked_sub(bytes));
    self.element_memory = left.ok_or(DecodeError::new(DecodeErrorKind::MemoryLimit, offset))?;
    Ok(())
  }

  /// Takes the memory by which `count` values grow, each an `Old` that becomes a `New`. It is nothing
  /// where a `New` is no larger. For what was not there, `Old` is `()`. Call it before you make room.
  ///
  /// # Errors
  ///
  /// [`MemoryLimit`](CompleteError::MemoryLimit) when less is left, or when the product does not fit a
  /// `usize`.
  #[inline]
  pub fn charge_growth<Old, New>(&mut self, count: usize) -> Result<(), CompleteError> {
    let growth = size_of::<New>()
      .saturating_sub(size_of::<Old>())
      .checked_mul(count)
      .ok_or(CompleteError::MemoryLimit)?;
    self.charge_growth_of(0, growth)
  }

  /// As [`charge_growth`](Self::charge_growth), for what took `old` bytes and will take `new`.
  pub(crate) fn charge_growth_of(&mut self, old: usize, new: usize) -> Result<(), CompleteError> {
    let left = self.element_memory.checked_sub(new.saturating_sub(old));
    self.element_memory = left.ok_or(CompleteError::MemoryLimit)?;
    Ok(())
  }

  /// Makes room in `list` for `n` elements more, and takes what the room costs from the limit first.
  /// Of that room, `paid` elements cost nothing, because somebody has paid for them.
  ///
  /// The room doubles, as it does when a `Vec` grows by itself, so that one element at a time stays
  /// linear. Where the limit has less left than that, the room is as large as the limit allows.
  ///
  /// # Errors
  ///
  /// [`MemoryLimit`](DecodeErrorKind::MemoryLimit) at `offset`.
  #[cfg(any(feature = "std", feature = "alloc"))]
  pub(crate) fn make_room<T>(
    &mut self,
    list: &mut Vec<T>,
    n: usize,
    paid: usize,
    offset: usize,
  ) -> Result<(), DecodeError> {
    let free = list.capacity() - list.len();
    // A list of elements without a size is never full, so `size` is not 0 below.
    if n <= free {
      return Ok(());
    }
    let size = size_of::<T>();
    let first = if size <= 1_024 { 4 } else { 1 };
    let left = (self.element_memory / size).saturating_add(paid);
    let more = list.capacity().max(first).min(left).max(n - free);
    self.charge_elements(more.saturating_sub(paid), size, offset)?;
    list.reserve_exact(free + more);
    Ok(())
  }

  /// Takes `count` unknown fields. Call it before you keep them.
  ///
  /// # Errors
  ///
  /// [`UnknownFieldLimit`](DecodeErrorKind::UnknownFieldLimit) when fewer are left.
  #[inline]
  pub fn charge_unknown(&mut self, count: u32, offset: usize) -> Result<(), DecodeError> {
    let left = self.unknown_fields.checked_sub(count);
    self.unknown_fields =
      left.ok_or(DecodeError::new(DecodeErrorKind::UnknownFieldLimit, offset))?;
    Ok(())
  }

  /// Goes into a message inside the one that is read. It becomes a `T`. Call it before you read that
  /// message, and [`leave`](Self::leave) behind it, for the same `T`.
  ///
  /// It is one level for each 2 KiB that a `T` takes, rounded up, and one at least. See
  /// [`Limits::with_depth`].
  ///
  /// # Errors
  ///
  /// [`DepthLimit`](DecodeErrorKind::DepthLimit) when fewer levels are left. Then there is nothing to
  /// leave.
  #[inline]
  pub fn enter<T>(&mut self, offset: usize) -> Result<(), DecodeError> {
    let left = self.depth.checked_sub(const { levels::<T>() });
    self.depth = left.ok_or(DecodeError::new(DecodeErrorKind::DepthLimit, offset))?;
    Ok(())
  }

  /// Comes back from a message that [`enter`](Self::enter) let in, for the same `T`. Without one before
  /// it, it allows more levels than the limit.
  #[inline]
  pub fn leave<T>(&mut self) {
    self.depth = self.depth.saturating_add(const { levels::<T>() });
  }
}

/// How many bytes of a message in memory count as one level.
///
/// A message lies on the stack while it is read. With the default limit, a release build then needs at
/// most 1 MiB for what stands inside the outermost message. The test `the_stack_that_depth_needs` holds
/// that.
const LEVEL: usize = 2 << 10;

/// For how many levels a message counts that becomes a `T`.
const fn levels<T>() -> u32 {
  let levels = size_of::<T>().div_ceil(LEVEL);
  if levels == 0 {
    1
  } else if levels > u32::MAX as usize {
    u32::MAX
  } else {
    levels as u32
  }
}

/// All of the default limits.
impl Default for Budget {
  #[inline]
  fn default() -> Self {
    Self::new(Limits::DEFAULT)
  }
}

#[cfg(test)]
mod tests;
