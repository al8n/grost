use core::{
  fmt,
  mem::{self, MaybeUninit},
};

use packvec::buf::UninitSlice;

use crate::{
  error::EncodeError,
  window::{Tail, Window},
};

/// The writer of the binary format: a [`Window`] that also writes varints.
///
/// ```
/// use grost_proto::{error::EncodeError, groto::Out};
///
/// let mut memory = [0_u8; 8];
/// let written = Out::fill(&mut memory[..], |out| {
///   out.varint32(300)?;
///   out.put(b"ab")
/// })?;
/// assert_eq!(written, b"\xac\x02ab");
/// # Ok::<(), EncodeError>(())
/// ```
pub struct Out<'b> {
  window: Window<'b>,
}

impl<'b> Out<'b> {
  /// A writer on memory that may be uninitialised.
  #[inline]
  pub fn uninit(memory: &'b mut [MaybeUninit<u8>]) -> Self {
    Self {
      window: Window::uninit(memory),
    }
  }

  /// A writer on memory that is initialised, and stays so whatever happens.
  #[inline]
  pub fn new(memory: &'b mut [u8]) -> Self {
    Self {
      window: Window::new(memory),
    }
  }

  /// Runs `f` over a writer on `memory`, and gives back the front that was written.
  ///
  /// # Errors
  ///
  /// As for [`Window::fill`].
  pub fn fill<E: From<EncodeError>>(
    memory: impl Into<&'b mut UninitSlice>,
    f: impl FnOnce(&mut Self) -> Result<(), E>,
  ) -> Result<&'b mut [u8], E> {
    Window::fill(memory, |window| over(window, f))
  }

  /// Writes `bytes`, as [`Window::put`] does.
  ///
  /// # Errors
  ///
  /// [`NoRoom`](EncodeError::NoRoom) when they do not all fit. Then none of them is written.
  #[inline]
  pub fn put(&mut self, bytes: &[u8]) -> Result<(), EncodeError> {
    self.window.put(bytes)
  }

  /// Writes `n` zeros and lends them to `f`, as [`Window::put_with`] does.
  ///
  /// # Errors
  ///
  /// [`NoRoom`](EncodeError::NoRoom) when `n` bytes do not fit. Then nothing is written, and `f` is
  /// not called.
  pub fn put_with(&mut self, n: usize, f: impl FnOnce(&mut [u8])) -> Result<(), EncodeError> {
    self.window.put_with(n, f)
  }

  /// Writes a varint of at most 32 bits.
  ///
  /// # Errors
  ///
  /// [`NoRoom`](EncodeError::NoRoom) when it does not fit. Then nothing is written.
  #[inline]
  pub fn varint32(&mut self, n: u32) -> Result<(), EncodeError> {
    self.window.put(&varing::encode_u32_varint(n))
  }

  /// Writes a varint of at most 64 bits.
  ///
  /// # Errors
  ///
  /// [`NoRoom`](EncodeError::NoRoom) when it does not fit. Then nothing is written.
  #[inline]
  pub fn varint64(&mut self, n: u64) -> Result<(), EncodeError> {
    self.window.put(&varing::encode_u64_varint(n))
  }

  /// How much was written so far. [`put_len_before`](Self::put_len_before) takes it.
  #[inline]
  pub const fn mark(&self) -> usize {
    self.window.mark()
  }

  /// Writes the length of everything behind `mark` in front of it, as [`Window::put_len_before`]
  /// does.
  ///
  /// # Errors
  ///
  /// As for [`Window::put_len_before`].
  pub fn put_len_before(&mut self, mark: usize) -> Result<(), EncodeError> {
    self.window.put_len_before(mark)
  }

  /// What this writer wrote. To take a length from it for memory of your own, use
  /// [`fill`](Self::fill).
  #[inline]
  pub fn finish(self) -> &'b mut [u8] {
    self.window.finish()
  }
}

/// Shows what its window shows: how much was written and how much room is left.
impl fmt::Debug for Out<'_> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Out").field("window", &self.window).finish()
  }
}

impl Out<'_> {
  /// Runs `f` over a writer on the room behind the contents of `buf`, and lengthens `buf` by what was
  /// written. When `f` fails or panics, `buf` keeps its length.
  ///
  /// # Errors
  ///
  /// As for [`Window::append`].
  ///
  /// # Panics
  ///
  /// As [`Window::append`] does.
  pub fn append<B: Tail + ?Sized, E: From<EncodeError>>(
    buf: &mut B,
    room: usize,
    f: impl FnOnce(&mut Out<'_>) -> Result<(), E>,
  ) -> Result<(), E> {
    Window::append(buf, room, |window| over(window, f))
  }
}

/// Lends the window to `f` as an [`Out`], and puts back what `f` leaves, which [`Window::fill`] then
/// checks.
///
/// When `f` panics, an empty window stays in the place, and nothing is given back.
fn over<'w, E>(
  window: &mut Window<'w>,
  f: impl FnOnce(&mut Out<'w>) -> Result<(), E>,
) -> Result<(), E> {
  let mut out = Out {
    window: mem::replace(window, Window::new(&mut [])),
  };
  let done = f(&mut out);
  *window = out.window;
  done
}
