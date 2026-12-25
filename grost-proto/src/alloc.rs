//! Where memory comes from: std's names, and one for whoever names none.

pub use core::alloc::{AllocError, Allocator};
#[cfg(any(feature = "std", feature = "alloc"))]
pub use std::alloc::Global;

/// The allocator of whoever names none. A build without a heap has nothing to give, so this one refuses
/// each request. It is that of packvec's handles, whose default one lies over it too.
#[cfg(not(any(feature = "std", feature = "alloc")))]
pub type Global = <packvec::Bytes as sealed::Of>::Alloc;

#[cfg(not(any(feature = "std", feature = "alloc")))]
mod sealed {
  /// The allocator of a handle.
  pub trait Of {
    type Alloc;
  }

  impl<T, S: packvec::InlineSize, A: packvec::Allocator> Of for packvec::Vec<T, S, A> {
    type Alloc = A;
  }
}
