//! What one input may cost.

use crate::error::{CompleteError, DecodeError, DecodeErrorKind};

/// What one input may cost. Each limit is checked before the cost is paid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Limits {
  depth: u32,
  element_memory: usize,
  unknown_fields: u32,
}

impl Limits {
  /// 100 messages inside each other, 32 MiB for the elements of containers, and 1,000,000 unknown
  /// fields.
  pub const DEFAULT: Self = Self {
    depth: 100,
    element_memory: 32 << 20,
    unknown_fields: 1_000_000,
  };

  /// How many messages may stand inside each other. See [`with_depth`](Self::with_depth) for what
  /// counts.
  #[inline]
  pub const fn depth(&self) -> u32 {
    self.depth
  }

  /// How many bytes the elements of containers may take in memory.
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
  #[inline]
  #[must_use]
  pub const fn with_depth(self, depth: u32) -> Self {
    Self { depth, ..self }
  }

  /// Sets how many bytes the elements of all containers together may take in memory. An element of
  /// one byte in the input can take many more than that here. A partial value that is completed is
  /// counted too, by how much it grows.
  ///
  /// It counts the elements, and not the room that a container keeps beside them. A container whose
  /// elements come in records of their own doubles its room as it grows, and a `BTreeMap` or a
  /// `BTreeSet` keeps free places in each of its nodes, so one of few elements takes several times
  /// what is counted.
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
    let left = size_of::<New>()
      .saturating_sub(size_of::<Old>())
      .checked_mul(count)
      .and_then(|bytes| self.element_memory.checked_sub(bytes));
    self.element_memory = left.ok_or(CompleteError::MemoryLimit)?;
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

  /// Goes one message deeper. Call it before you read a message inside this one, and
  /// [`leave`](Self::leave) behind it.
  ///
  /// # Errors
  ///
  /// [`DepthLimit`](DecodeErrorKind::DepthLimit) when the limit is reached. Then there is nothing
  /// to leave.
  #[inline]
  pub fn enter(&mut self, offset: usize) -> Result<(), DecodeError> {
    let left = self.depth.checked_sub(1);
    self.depth = left.ok_or(DecodeError::new(DecodeErrorKind::DepthLimit, offset))?;
    Ok(())
  }

  /// Comes back from a message that [`enter`](Self::enter) let in. Without one before it, it allows
  /// one level more than the limit.
  #[inline]
  pub fn leave(&mut self) {
    self.depth = self.depth.saturating_add(1);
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
