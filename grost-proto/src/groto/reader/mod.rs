use core::num::NonZeroUsize;

use varing::ConstDecodeError;

use super::{Key, NULL, NULL_ELEMENT, WireType};
use crate::error::{DecodeError, DecodeErrorKind};

/// Reads a message from front to back. It borrows its input and allocates nothing.
///
/// A message is a sequence of records, each of them an identifier and a value. [`key`](Self::key)
/// reads what stands in front of a value. Then either the value is read, or [`skip`](Self::skip)
/// passes over it.
///
/// After an error the reader stands where the item begins that was refused, at
/// [`DecodeError::offset`]. That can be inside a record whose identifier is already read, so there
/// is no going on from there.
#[derive(Debug, Clone)]
pub struct Reader<'de> {
  rest: &'de [u8],
  /// Where `rest` ends in the whole input, and so never less than its length. A reader of a nested
  /// value has it too, and reports positions in the whole input.
  end: usize,
}

impl<'de> Reader<'de> {
  /// A reader of the whole `input`.
  #[inline]
  pub const fn new(input: &'de [u8]) -> Self {
    Self {
      rest: input,
      end: input.len(),
    }
  }

  /// Whether everything is read.
  #[inline]
  pub const fn is_empty(&self) -> bool {
    self.rest.is_empty()
  }

  /// What is left.
  #[inline]
  pub const fn rest(&self) -> &'de [u8] {
    self.rest
  }

  /// Where the reader stands in the whole input.
  #[inline]
  pub const fn offset(&self) -> usize {
    self.end - self.rest.len()
  }

  /// The next varint, of at most 32 bits.
  ///
  /// # Errors
  ///
  /// [`IntegerOverflow`](DecodeErrorKind::IntegerOverflow) above 32 bits,
  /// [`OverlongVarint`](DecodeErrorKind::OverlongVarint) for a form with more bytes than the number
  /// needs, and [`UnexpectedEnd`](DecodeErrorKind::UnexpectedEnd) when the input ends inside it.
  #[inline]
  pub fn varint32(&mut self) -> Result<u32, DecodeError> {
    match self.rest {
      [byte @ 0..=0x7f, rest @ ..] => {
        self.rest = rest;
        Ok(u32::from(*byte))
      }
      _ => self.long_varint32(),
    }
  }

  /// The next varint, of at most 64 bits.
  ///
  /// # Errors
  ///
  /// Those of [`varint32`](Self::varint32), with 64 bits for the width.
  #[inline]
  pub fn varint64(&mut self) -> Result<u64, DecodeError> {
    match self.rest {
      [byte @ 0..=0x7f, rest @ ..] => {
        self.rest = rest;
        Ok(u64::from(*byte))
      }
      _ => self.long_varint64(),
    }
  }

  /// The next `n` bytes.
  ///
  /// # Errors
  ///
  /// [`UnexpectedEnd`](DecodeErrorKind::UnexpectedEnd) when fewer are left.
  #[inline]
  pub fn take(&mut self, n: usize) -> Result<&'de [u8], DecodeError> {
    match self.rest.split_at_checked(n) {
      Some((taken, rest)) => {
        self.rest = rest;
        Ok(taken)
      }
      None => Err(self.refuse(self.rest, DecodeErrorKind::UnexpectedEnd)),
    }
  }

  /// The next `N` bytes, for a number of fixed width.
  ///
  /// # Errors
  ///
  /// [`UnexpectedEnd`](DecodeErrorKind::UnexpectedEnd) when fewer are left.
  #[inline]
  pub fn array<const N: usize>(&mut self) -> Result<[u8; N], DecodeError> {
    match self.rest.split_first_chunk() {
      Some((taken, rest)) => {
        self.rest = rest;
        Ok(*taken)
      }
      None => Err(self.refuse(self.rest, DecodeErrorKind::UnexpectedEnd)),
    }
  }

  /// A length, a 32-bit varint, and then a reader over as many bytes.
  ///
  /// # Errors
  ///
  /// Those of [`varint32`](Self::varint32) for the length, and
  /// [`UnexpectedEnd`](DecodeErrorKind::UnexpectedEnd), behind the length, when fewer bytes are
  /// left.
  #[inline]
  pub fn delimited(&mut self) -> Result<Reader<'de>, DecodeError> {
    let length = self.varint32()?;
    // Where a `usize` cannot hold the length, no slice is that long either.
    let rest = self.take(usize::try_from(length).unwrap_or(usize::MAX))?;
    Ok(Reader {
      rest,
      end: self.offset(),
    })
  }

  /// The next record's identifier, and its code if it is [`Extended`](WireType::Extended). `None`
  /// at the end.
  ///
  /// # Errors
  ///
  /// [`InvalidTag`](DecodeErrorKind::InvalidTag) for the tag 0,
  /// [`InvalidExtension`](DecodeErrorKind::InvalidExtension) for the code 0, and those of
  /// [`varint32`](Self::varint32) for either number.
  #[inline]
  pub fn key(&mut self) -> Result<Option<Key>, DecodeError> {
    if self.is_empty() {
      return Ok(None);
    }
    let item = self.rest;
    let identifier = self.varint32()?;
    if identifier >> 3 == 0 {
      return Err(self.refuse(item, DecodeErrorKind::InvalidTag));
    }
    if WireType::of(identifier) != WireType::Extended {
      return Ok(Some(Key::new(identifier, 0)));
    }
    let item = self.rest;
    let code = self.varint32()?;
    if code == 0 {
      return Err(self.refuse(item, DecodeErrorKind::InvalidExtension));
    }
    Ok(Some(Key::new(identifier, code)))
  }

  /// Skips the value behind `key`, which must be the last one that this reader gave.
  ///
  /// It checks the frame of the record and nothing inside the value. So all readers that do not
  /// know a field decide alike about its records.
  ///
  /// # Errors
  ///
  /// - [`UnexpectedEnd`](DecodeErrorKind::UnexpectedEnd) when the value runs past the end;
  /// - those of [`varint64`](Self::varint64) for a [`Varint`](WireType::Varint), and those of
  ///   [`varint32`](Self::varint32) for a length;
  /// - [`InvalidExtension`](DecodeErrorKind::InvalidExtension) for a [`NULL`] or a [`NULL_ELEMENT`]
  ///   with a length other than 0, even if the input is shorter than that length.
  pub fn skip(&mut self, key: Key) -> Result<(), DecodeError> {
    match (key.wire_type(), key.code()) {
      (WireType::Varint, _) => {
        self.varint64()?;
      }
      (WireType::Fixed32, _) => {
        self.take(4)?;
      }
      (WireType::Fixed64, _) => {
        self.take(8)?;
      }
      (WireType::Fixed128, _) => {
        self.take(16)?;
      }
      (WireType::Fixed256, _) => {
        self.take(32)?;
      }
      (WireType::Extended, NULL | NULL_ELEMENT) => {
        let item = self.rest;
        if self.varint32()? != 0 {
          return Err(self.refuse(item, DecodeErrorKind::InvalidExtension));
        }
      }
      (WireType::LengthDelimited | WireType::Packed | WireType::Extended, _) => {
        self.delimited()?;
      }
    }
    Ok(())
  }

  /// The bytes read since `earlier`, a clone of this reader from before. That is how a whole record
  /// is kept.
  ///
  /// It never panics. When `earlier` is no earlier state of this reader, the answer is some part of
  /// the input of `earlier`, or nothing, and means nothing.
  #[inline]
  pub fn since(&self, earlier: &Reader<'de>) -> &'de [u8] {
    let read = earlier.rest.len().saturating_sub(self.rest.len());
    earlier.rest.split_at(read).0
  }

  /// A reader over the same bytes as [`since`](Self::since), which then ends where this one stands.
  #[inline]
  pub(super) fn again_since(&self, earlier: &Reader<'de>) -> Reader<'de> {
    Reader {
      rest: self.since(earlier),
      end: self.offset(),
    }
  }

  #[inline(never)]
  fn long_varint32(&mut self) -> Result<u32, DecodeError> {
    let read = varing::decode_u32_varint(self.rest);
    self.accept(read)
  }

  #[inline(never)]
  fn long_varint64(&mut self) -> Result<u64, DecodeError> {
    let read = varing::decode_u64_varint(self.rest);
    self.accept(read)
  }

  /// Steps over a varint that was read at the front of what is left. The function that read it
  /// accepts an overlong form, and this does not.
  #[inline]
  fn accept<T>(
    &mut self,
    read: Result<(NonZeroUsize, T), ConstDecodeError>,
  ) -> Result<T, DecodeError> {
    let kind = match read {
      Ok((length, value)) => match self.rest.split_at_checked(length.get()) {
        Some(([_, .., 0], _)) => DecodeErrorKind::OverlongVarint,
        Some((_, rest)) => {
          self.rest = rest;
          return Ok(value);
        }
        None => DecodeErrorKind::UnexpectedEnd,
      },
      Err(ConstDecodeError::InsufficientData(_)) => DecodeErrorKind::UnexpectedEnd,
      // `Overflow`. The enum is open and has one more variant, which these functions never give.
      Err(_) => DecodeErrorKind::IntegerOverflow,
    };
    Err(self.refuse(self.rest, kind))
  }

  /// Puts the reader back to where the refused `item` begins, so that it and the error name the
  /// same place. `item` is what was left there.
  #[cold]
  fn refuse(&mut self, item: &'de [u8], kind: DecodeErrorKind) -> DecodeError {
    self.rest = item;
    DecodeError::new(kind, self.offset())
  }
}

#[cfg(test)]
mod tests;
