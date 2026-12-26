//! An allocator that counts what is allocated. Each target that asks what a decoder takes is built
//! with it.

use std::{
  alloc::{GlobalAlloc, Layout, System},
  sync::atomic::{AtomicUsize, Ordering::Relaxed},
};

/// Counts what is allocated. The counters are atomics, because a thread-local can itself allocate
/// when it is first touched.
struct Counting;

static CALLS: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);
static ALIVE: AtomicUsize = AtomicUsize::new(0);
static MOST: AtomicUsize = AtomicUsize::new(0);

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// How often anything was allocated so far.
#[allow(dead_code, reason = "not every target asks for each count")]
pub fn calls() -> usize {
  CALLS.load(Relaxed)
}

/// How many bytes were asked for so far.
#[allow(dead_code, reason = "not every target asks for each count")]
pub fn bytes() -> usize {
  BYTES.load(Relaxed)
}

/// What `f` gives, and how many bytes more than before were alive at once while it ran.
#[allow(dead_code, reason = "not every target asks for each count")]
pub fn most_alive<T>(f: impl FnOnce() -> T) -> (T, usize) {
  let before = ALIVE.load(Relaxed);
  MOST.store(before, Relaxed);
  let value = f();
  (value, MOST.load(Relaxed) - before)
}

fn count(bytes: usize) {
  CALLS.fetch_add(1, Relaxed);
  BYTES.fetch_add(bytes, Relaxed);
  let alive = ALIVE.fetch_add(bytes, Relaxed) + bytes;
  MOST.fetch_max(alive, Relaxed);
}

// SAFETY: every call goes to `System` as it came, and counting touches no memory but the counters.
unsafe impl GlobalAlloc for Counting {
  unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
    count(layout.size());
    // SAFETY: the caller keeps the contract of `alloc`, which is the same.
    unsafe { System.alloc(layout) }
  }

  unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
    count(layout.size());
    // SAFETY: the caller keeps the contract of `alloc_zeroed`, which is the same.
    unsafe { System.alloc_zeroed(layout) }
  }

  unsafe fn realloc(&self, block: *mut u8, layout: Layout, size: usize) -> *mut u8 {
    // The old block stands beside the new one while it is copied, unless it grows where it is.
    count(size);
    ALIVE.fetch_sub(layout.size(), Relaxed);
    // SAFETY: the caller keeps the contract of `realloc`, and `block` came from `System`.
    unsafe { System.realloc(block, layout, size) }
  }

  unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
    ALIVE.fetch_sub(layout.size(), Relaxed);
    // SAFETY: the caller keeps the contract of `dealloc`, and `block` came from `System`.
    unsafe { System.dealloc(block, layout) }
  }
}
