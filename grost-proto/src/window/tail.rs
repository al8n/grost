use core::mem::MaybeUninit;

use packvec::{InlineSize, TryReserveError, VecMut};

use crate::alloc::Allocator;

/// A buffer that [`Window::append`](super::Window::append) can lengthen:
/// `packvec::VecMut<u8, S, A>`, and, with `std` or `alloc`, `Vec<u8, A>`, each over any allocator.
///
/// The trait is sealed.
pub trait Tail: sealed::Tail {}

impl<B: sealed::Tail + ?Sized> Tail for B {}

mod sealed {
  use core::mem::MaybeUninit;

  /// The end of a buffer, for `Window::append` alone.
  ///
  /// # Safety
  ///
  /// `spare_mut` lends the memory right behind the contents, and the same memory again as long as
  /// nothing else touches the buffer. `grow(n)` makes the first `n` bytes of it part of the contents,
  /// and moves and changes nothing.
  #[allow(unsafe_code, reason = "`append` relies on both methods")]
  pub unsafe trait Tail {
    /// Makes room for `room` more bytes, and never ends the process. A buffer that cannot have so
    /// many makes all the room that it can have, and one whose allocator gives no memory stays as
    /// it is.
    fn reserve(&mut self, room: usize);

    /// The room behind the contents.
    fn spare_mut(&mut self) -> &mut [MaybeUninit<u8>];

    /// Makes the first `n` bytes of the room part of the contents.
    ///
    /// # Safety
    ///
    /// `spare_mut` lent at least `n` bytes, the first `n` of them are initialised, and nothing has
    /// touched the buffer since.
    unsafe fn grow(&mut self, n: usize);
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[allow(unsafe_code, reason = "a buffer says where its spare capacity begins")]
// SAFETY: `spare_capacity_mut` lends what lies between the length and the capacity, so it begins
// right behind the contents. `set_len` moves the length and nothing else. Neither asks the
// allocator.
unsafe impl<A: Allocator> sealed::Tail for std::vec::Vec<u8, A> {
  #[inline]
  fn reserve(&mut self, room: usize) {
    // Where there is no memory the room is too small, and the window says so.
    let _ = self.try_reserve(room);
  }

  #[inline]
  fn spare_mut(&mut self) -> &mut [MaybeUninit<u8>] {
    self.spare_capacity_mut()
  }

  #[inline]
  unsafe fn grow(&mut self, n: usize) {
    let len = self.len() + n;
    // SAFETY: `Vec` asks that "`new_len` must be less than or equal to [`capacity()`]" and that "The
    // elements at `old_len..new_len` must be initialized." These elements are the first `n` bytes of
    // the spare capacity. The caller promises that there are so many, and that they are initialised.
    unsafe { self.set_len(len) };
  }
}

#[allow(unsafe_code, reason = "a buffer says where its spare capacity begins")]
// SAFETY: As for `Vec`: `spare_capacity_mut` lends what lies between the length and the capacity,
// whether that is in the handle or in a block, and `set_len` moves the length and nothing else.
unsafe impl<S: InlineSize, A: Allocator> sealed::Tail for VecMut<u8, S, A> {
  fn reserve(&mut self, room: usize) {
    // Where there is no memory the room is too small, and the window says so.
    if let Err(TryReserveError::Bounded(refused)) = self.try_reserve(room) {
      // This buffer cannot grow, and `available` is all the room that it can ever have. A part of it
      // may lie in front of the contents, and then this call moves them there. It answers `true`,
      // because so much room exists. If it did not, the window would say what does not fit.
      let _ = self.try_reclaim(refused.available);
    }
  }

  fn spare_mut(&mut self) -> &mut [MaybeUninit<u8>] {
    self.spare_capacity_mut()
  }

  unsafe fn grow(&mut self, n: usize) {
    let len = self.len() + n;
    // SAFETY: packvec asks that "`len` must be at most [`Self::capacity`]. Every newly exposed slot
    // must already contain a valid T." The new slots are the first `n` bytes of the spare capacity.
    // The caller promises that there are so many, and that they are initialised.
    unsafe { self.set_len(len) };
  }
}
