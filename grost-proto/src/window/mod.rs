//! Output memory that is filled from the front, and that may be uninitialised.
//!
//! A value is encoded in two passes: the first adds up its size, and the second writes into memory
//! of that size. The memory may be room that nobody has written yet, such as the spare capacity of
//! a vector or a free slot of a ring buffer. [`Window`] takes it as it is, so no message needs its
//! memory zeroed first.
//!
//! The code that writes is not trusted. An encoder is safe code, and anybody may write one. It can
//! state a wrong size, stop halfway, panic, or put another window in the place of the one that it
//! was given. Each of these gives a wrong value or an error, and none is undefined behaviour. So
//! the `unsafe` code of every writer stands in this module, and it relies on nothing that a safe
//! trait promises.

use core::{fmt, mem::MaybeUninit};

use packvec::buf::UninitSlice;

use crate::error::{EncodeError, NoRoom};

mod tail;
#[cfg(test)]
mod tests;

pub use tail::Tail;

/// Output memory, filled from the front. It may be uninitialised.
///
/// A refused write leaves the window as it was.
///
/// ```
/// use core::mem::MaybeUninit;
/// use grost_proto::{error::EncodeError, window::Window};
///
/// let mut memory = [MaybeUninit::<u8>::uninit(); 16];
/// let written = Window::fill(&mut memory[..], |out| {
///   out.put(&[0x12])?;
///   let mark = out.mark();
///   out.put(b"hello")?;
///   out.put_len_before(mark)
/// })?;
/// assert_eq!(written, b"\x12\x05hello");
/// # Ok::<(), EncodeError>(())
/// ```
///
/// # What it keeps to itself
///
/// It lends no raw memory, because whoever had it could count a byte that was never written, or
/// write an uninitialised one over a caller's `&mut [u8]`:
///
/// ```compile_fail,E0616
/// # use grost_proto::window::Window;
/// # let mut memory = [0; 8];
/// # let window = Window::new(&mut memory);
/// let raw = window.memory;
/// ```
///
/// ```compile_fail,E0599
/// # use grost_proto::window::Window;
/// # let mut memory = [0; 8];
/// # let mut window = Window::new(&mut memory);
/// let raw = window.as_uninit_slice_mut();
/// ```
///
/// It has one owner, because two windows could give back the same bytes twice:
///
/// ```compile_fail,E0599
/// # use grost_proto::window::Window;
/// # let mut memory = [0; 8];
/// # let window = Window::new(&mut memory);
/// let twin = window.clone();
/// ```
pub struct Window<'b> {
  // INVARIANT: this module wrote each of the first `pos` bytes of `memory`. So `pos` is at most its
  // length, and those bytes are initialised. A window begins with `pos` at 0, and `pos` moves in
  // `put` alone: after the copy, and by what was copied. Everything else that writes calls `put`.
  memory: &'b mut UninitSlice,
  pos: usize,
}

impl<'b> Window<'b> {
  /// A window on memory that may be uninitialised.
  #[inline]
  pub fn uninit(memory: &'b mut [MaybeUninit<u8>]) -> Self {
    Self {
      memory: UninitSlice::uninit(memory),
      pos: 0,
    }
  }

  /// A window on memory that is initialised, and stays so whatever happens.
  ///
  /// ```
  /// use grost_proto::window::Window;
  ///
  /// let mut memory = [0; 8];
  /// let mut window = Window::new(&mut memory);
  /// window.put(b"ab").unwrap();
  /// assert_eq!(window.finish(), b"ab");
  /// ```
  #[inline]
  pub fn new(memory: &'b mut [u8]) -> Self {
    Self {
      memory: UninitSlice::new(memory),
      pos: 0,
    }
  }

  /// Runs `f` over a window on `memory`, and gives back the front that was written.
  ///
  /// `memory` is a `&mut [u8]` or a `&mut [MaybeUninit<u8>]`. The result begins at the address
  /// where `memory` begins, and its length says how many bytes at the front of `memory` are sure to
  /// be initialised now. To go back to `memory`, use that length and a pointer of your own, and not
  /// the result's: an empty result may be a slice of other memory.
  ///
  /// # Errors
  ///
  /// What `f` answers, and [`WriterReplaced`](EncodeError::WriterReplaced) when the window that `f`
  /// leaves behind is not over the front of `memory`. If that window has written nothing, it may
  /// pass all the same, and the result is empty.
  ///
  /// After an error, assume nothing about what `memory` holds.
  pub fn fill<E: From<EncodeError>>(
    memory: impl Into<&'b mut UninitSlice>,
    f: impl FnOnce(&mut Self) -> Result<(), E>,
  ) -> Result<&'b mut [u8], E> {
    let memory = memory.into();
    let (start, room) = (memory.as_mut_ptr().addr(), memory.len());
    let mut window = Self { memory, pos: 0 };
    f(&mut window)?;
    let written = window.finish();
    // Whoever holds `&mut Window` can put another window in its place, and then `written` is
    // elsewhere. Both halves of the check are needed. Two pieces of live memory that are not empty
    // begin at one address only if they are the same memory. But memory without room can stand at
    // the very address where other memory begins. There the length decides, because anything that
    // was written is longer than 0.
    if written.as_ptr().addr() != start || written.len() > room {
      return Err(EncodeError::WriterReplaced.into());
    }
    Ok(written)
  }

  /// Writes `bytes`.
  ///
  /// # Errors
  ///
  /// [`NoRoom`](EncodeError::NoRoom) when they do not all fit. Then none of them is written.
  #[inline]
  pub fn put(&mut self, bytes: &[u8]) -> Result<(), EncodeError> {
    let refused = NoRoom::new(bytes.len(), self.memory.len() - self.pos);
    let end = self.pos.checked_add(bytes.len()).ok_or(refused)?;
    self
      .memory
      .try_index_mut(self.pos..end)
      .map_err(|_| refused)?
      .copy_from_slice(bytes);
    self.pos = end;
    Ok(())
  }

  /// Writes `n` zeros and lends them to `f`, for a formatter or another writer that needs a slice.
  ///
  /// All `n` bytes count as written, whatever `f` does with them.
  ///
  /// # Errors
  ///
  /// [`NoRoom`](EncodeError::NoRoom) when `n` bytes do not fit. Then nothing is written, and `f` is
  /// not called.
  pub fn put_with(&mut self, n: usize, f: impl FnOnce(&mut [u8])) -> Result<(), EncodeError> {
    const ZEROS: [u8; 64] = [0; 64];
    let room = self.memory.len() - self.pos;
    if n > room {
      return Err(NoRoom::new(n, room).into());
    }
    let start = self.pos;
    let mut left = n;
    while left > 0 {
      let block = left.min(ZEROS.len());
      self.put(&ZEROS[..block])?;
      left -= block;
    }
    f(&mut self.written_mut()[start..]);
    Ok(())
  }

  /// How much was written so far. [`put_len_before`](Self::put_len_before) takes it.
  #[inline]
  pub const fn mark(&self) -> usize {
    self.pos
  }

  /// Writes the length of everything behind `mark` in front of it, as a varint of 32 bits.
  ///
  /// The length is written behind and then turned to the front, so no byte is ever counted before it
  /// is written. The turn moves everything behind `mark`, so each call is linear in that length.
  ///
  /// It also moves what an older mark behind this one points to. With such a mark the result means
  /// nothing, but nothing panics.
  ///
  /// # Errors
  ///
  /// [`InvalidMark`](EncodeError::InvalidMark) when `mark` lies past what was written,
  /// [`TooLong`](EncodeError::TooLong) when the length needs more than 32 bits, and
  /// [`NoRoom`](EncodeError::NoRoom) when the varint does not fit.
  pub fn put_len_before(&mut self, mark: usize) -> Result<(), EncodeError> {
    let len = self.pos.checked_sub(mark).ok_or(EncodeError::InvalidMark)?;
    let len = u32::try_from(len).map_err(|_| EncodeError::TooLong)?;
    let head = varing::encode_u32_varint(len);
    self.put(&head)?;
    self.written_mut()[mark..].rotate_right(head.len());
    Ok(())
  }

  #[inline]
  fn written_mut(&mut self) -> &mut [u8] {
    Window {
      memory: &mut *self.memory,
      pos: self.pos,
    }
    .finish()
  }

  /// What this window wrote.
  ///
  /// To take a length from it for memory of your own, use [`fill`](Self::fill), which checks that the
  /// window is still over that memory.
  #[allow(
    unsafe_code,
    reason = "the first `pos` bytes are initialised, by the invariant of the type"
  )]
  #[inline]
  pub fn finish(self) -> &'b mut [u8] {
    let Self { memory, pos } = self;
    // SAFETY: Two contracts hold here.
    //
    // packvec's, for `as_uninit_slice_mut`: "The caller **must not** read from the referenced memory
    // and **must not** write **uninitialized** bytes to the slice either. This is because `BufMut`
    // implementation that created the `UninitSlice` knows which parts are initialized."
    // - Nothing is written here.
    // - The first `pos` bytes will be read, by whoever gets the result. The reason above allows that
    //   for these bytes: this module knows that they are initialised, because it wrote each of them
    //   (the invariant of `Window`).
    // - Nothing behind `pos` leaves this function.
    //
    // std's, for `assume_init_mut`: "it is up to the caller to guarantee that every `MaybeUninit<T>`
    // in the slice really is in an initialized state". They are the same `pos` bytes, and the
    // invariant says it of each. The index checks that there are so many.
    unsafe { memory.as_uninit_slice_mut()[..pos].assume_init_mut() }
  }
}

/// Shows how much was written and how much room is left, and none of the memory.
impl fmt::Debug for Window<'_> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Window")
      .field("written", &self.pos)
      .field("room", &(self.memory.len() - self.pos))
      .finish()
  }
}

impl Window<'_> {
  /// Runs `f` over a window on the room behind the contents of `buf`, and lengthens `buf` by what was
  /// written.
  ///
  /// The window has at least `room` bytes, or all that `buf` can have when it cannot grow so far.
  /// Nothing else depends on `room`. When `f` fails or panics, `buf` keeps its length.
  ///
  /// It makes room as `Vec::reserve` does, so many appends to one buffer take linear time.
  ///
  /// # Errors
  ///
  /// As for [`fill`](Self::fill).
  ///
  /// # Panics
  ///
  /// Where `Vec::reserve` does: when the buffer would have to hold more than `isize::MAX` bytes.
  #[allow(
    unsafe_code,
    reason = "lengthens the buffer by what `fill` found written"
  )]
  pub fn append<B: Tail + ?Sized, E: From<EncodeError>>(
    buf: &mut B,
    room: usize,
    f: impl FnOnce(&mut Window<'_>) -> Result<(), E>,
  ) -> Result<(), E> {
    buf.reserve(room);
    let written = Window::fill(buf.spare_mut(), f)?.len();
    // SAFETY: `grow` asks for `written` initialised bytes at the front of what `spare_mut` lends, and
    // for a buffer that nothing has touched since.
    // - `fill` compared the address and the number of the bytes that it gave back with the memory that
    //   `spare_mut` lent. So they are the first `written` bytes of that memory, or `written` is 0.
    // - What a window gives back is initialised.
    // - `buf` was borrowed from `spare_mut` until the line above.
    unsafe { buf.grow(written) };
    Ok(())
  }
}
