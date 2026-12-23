//! A message: its records, and the functions that write one and read one.
//!
//! A message is written in two passes. The first says how long it is, and the second writes into
//! memory for exactly that many bytes. A message that writes another number of them is a
//! [`SizeMismatch`](EncodeError::SizeMismatch).

use core::mem::MaybeUninit;

use buffo::ChunkMut;

use super::{Context, Groto, Out, Reader, WireType};
use crate::{
  context::{DecodeCx, SizeCx, WriteCx},
  error::{DecodeError, DecodeErrorKind, EncodeError, NoRoom},
  marker::{ObjectMarker, Wire},
  shape::Message,
  window::Tail,
};

/// A message inside another one is its length, and then its records.
impl<T: Message> Wire<Groto> for ObjectMarker<T> {
  const WIRE_TYPE: Option<WireType> = Some(WireType::LengthDelimited);
}

/// A message in one of its shapes, as an entry point writes it: its records, with no length in front.
pub trait Body {
  /// How many bytes [`encode_body`](Self::encode_body) writes.
  fn body_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize;

  /// Writes the records.
  ///
  /// # Errors
  ///
  /// Those of the writer and of the codecs.
  fn encode_body(&self, out: &mut Out<'_>, cx: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError>;
}

/// A message that an entry point can read.
pub trait DecodeBody<'de>: Sized {
  /// Reads all records. The body ends where the reader does.
  ///
  /// # Errors
  ///
  /// One for each rule of the format that the input breaks, and one for each limit that it exceeds.
  fn decode_body(r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError>;

  /// Reads the records of one more body of the same message into this one, which is complete by
  /// itself. A message inside another one is read so when it comes twice under
  /// [`ProtobufMerge`](crate::context::DuplicateFieldPolicy::ProtobufMerge).
  ///
  /// A shape that keeps the body that it was read from cannot do it, for two bodies make none. That is
  /// the default.
  ///
  /// # Errors
  ///
  /// By default [`DuplicateField`](DecodeErrorKind::DuplicateField), where the body begins. Otherwise
  /// those of [`decode_body`](Self::decode_body).
  fn merge_body(
    self,
    r: &mut Reader<'de>,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    let _ = cx;
    Err(DecodeError::new(
      DecodeErrorKind::DuplicateField,
      r.offset(),
    ))
  }
}

impl DecodeCx<'_, Groto> {
  /// Reads a message that stands inside another one: its length, one level deeper, and then `body`
  /// over as many bytes. The level is given back when `body` returns.
  ///
  /// The message that an entry point was called for is no level of its own.
  ///
  /// # Errors
  ///
  /// Those of [`Reader::delimited`], [`DepthLimit`](crate::error::DecodeErrorKind::DepthLimit) at the
  /// length, and those of `body`.
  pub fn nested<'de, T>(
    &mut self,
    r: &mut Reader<'de>,
    body: impl FnOnce(&mut Reader<'de>, &mut Self) -> Result<T, DecodeError>,
  ) -> Result<T, DecodeError> {
    let at = r.offset();
    let mut inner = r.delimited()?;
    self.budget().enter(at)?;
    let read = body(&mut inner, self);
    self.budget().leave();
    read
  }
}

/// The first pass: how long the message is, and what the second pass takes over.
fn first_pass<'c, T: Body + ?Sized>(
  message: &T,
  context: &'c Context,
) -> (usize, SizeCx<'c, Groto>) {
  let mut sizes = SizeCx::new(context);
  let len = message.body_len(&mut sizes);
  (len, sizes)
}

/// Runs `write` over `out`, and checks that it writes `len` bytes. `out` is new, and has room for so
/// many, or for less where the memory of the caller does.
pub(super) fn exactly(
  len: usize,
  out: &mut Out<'_>,
  write: impl FnOnce(&mut Out<'_>) -> Result<(), EncodeError>,
) -> Result<(), EncodeError> {
  match write(out) {
    // Bytes past the promised size have no room because the promise was too small, and not because the
    // memory is.
    Err(EncodeError::NoRoom(refused))
      if out
        .mark()
        .checked_add(refused.requested())
        .is_none_or(|end| end > len) =>
    {
      Err(EncodeError::SizeMismatch)
    }
    Ok(()) if out.mark() != len => Err(EncodeError::SizeMismatch),
    written => written,
  }
}

/// The second pass, over an `out` as [`exactly`] wants it.
fn second_pass<T: Body + ?Sized>(
  message: &T,
  len: usize,
  sizes: SizeCx<'_, Groto>,
  out: &mut Out<'_>,
) -> Result<(), EncodeError> {
  let mut cx = WriteCx::after(sizes)?;
  exactly(len, out, |out| message.encode_body(out, &mut cx))?;
  cx.finish()
}

/// How many bytes the message takes.
pub fn encoded_len<T: Body + ?Sized>(message: &T, context: &Context) -> usize {
  first_pass(message, context).0
}

/// Writes the message to the front of `out`, and gives back what was written.
///
/// # Errors
///
/// [`NoRoom`](EncodeError::NoRoom) when `out` is shorter than the message, and then nothing is
/// written. Otherwise those of the message, and [`SizeMismatch`](EncodeError::SizeMismatch) when it
/// writes another number of bytes than it said.
pub fn encode<'b, T: Body + ?Sized>(
  message: &T,
  out: &'b mut [MaybeUninit<u8>],
  context: &Context,
) -> Result<&'b mut [u8], EncodeError> {
  let (len, sizes) = first_pass(message, context);
  let room = out.len();
  let memory = out.get_mut(..len).ok_or(NoRoom::new(len, room))?;
  Out::fill(memory, |out| second_pass(message, len, sizes, out))
}

/// Writes the message into a buffer of the caller's, advances it, and says by how much.
///
/// # Errors
///
/// As for [`encode`]. After an error the buffer has not advanced, and what it holds behind its
/// position means nothing.
pub fn encode_to<T: Body + ?Sized, B: ChunkMut + ?Sized>(
  message: &T,
  out: &mut B,
  context: &Context,
) -> Result<usize, EncodeError> {
  let (len, sizes) = first_pass(message, context);
  let buffer = out.buffer_mut();
  let room = buffer.len();
  let memory = buffer.get_mut(..len).ok_or(NoRoom::new(len, room))?;
  Out::fill(memory, |out| second_pass(message, len, sizes, out))?;
  out.advance_mut(len);
  Ok(len)
}

/// Writes the message behind what `buf` holds.
///
/// # Errors
///
/// As for [`encode`], where [`NoRoom`](EncodeError::NoRoom) is for a buffer that cannot grow so far.
/// After an error `buf` has the length that it had.
///
/// # Panics
///
/// As [`Window::append`](crate::window::Window::append) does, when the message is longer than any
/// buffer can be.
pub fn append<T: Body + ?Sized, B: Tail + ?Sized>(
  message: &T,
  buf: &mut B,
  context: &Context,
) -> Result<(), EncodeError> {
  let (len, sizes) = first_pass(message, context);
  Out::append(buf, len, |out| second_pass(message, len, sizes, out))
}

/// The message in a vector of its own.
///
/// # Errors
///
/// As for [`append`].
///
/// # Panics
///
/// As [`append`] does.
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
pub fn to_vec<T: Body + ?Sized>(
  message: &T,
  context: &Context,
) -> Result<std::vec::Vec<u8>, EncodeError> {
  let mut out = std::vec::Vec::new();
  append(message, &mut out, context)?;
  Ok(out)
}

/// Reads the message that `input` holds. A shape that borrows keeps what `input` lends.
///
/// # Errors
///
/// Those of the message.
pub fn decode<'de, T: DecodeBody<'de>>(
  input: &'de [u8],
  context: &Context,
) -> Result<T, DecodeError> {
  T::decode_body(&mut Reader::new(input), &mut DecodeCx::new(context))
}

#[cfg(all(test, any(feature = "std", feature = "alloc")))]
mod tests;
