//! The heaps of these tests: the system's, which can be told to give nothing, an arena, and handles
//! to one.

use core::{
  alloc::{GlobalAlloc, Layout},
  cell::Cell,
  marker::PhantomData,
  ptr::{self, NonNull},
};
use std::alloc::System;

use grost_proto::alloc::{AllocError, Allocator, Global};

/// The system's heap, as this process has it. It counts what each thread asks for, and can be told
/// how often it still gives something.
///
/// It does not panic, for a global allocator may not unwind. It answers that there is no memory. So
/// a call that cannot fail ends the process of the tests, and one that can fail shows as an error.
struct Heap;

#[global_allocator]
static HEAP: Heap = Heap;

thread_local! {
  static ASKED: Cell<usize> = const { Cell::new(0) };
  static GRANTS: Cell<usize> = const { Cell::new(usize::MAX) };
}

/// Whether this thread gets what it asks for. One that panics does, so that it can say why.
fn grants() -> bool {
  if std::thread::panicking() {
    return true;
  }
  let _ = ASKED.try_with(|asked| asked.set(asked.get() + 1));
  let granted = GRANTS.try_with(|grants| match grants.get() {
    usize::MAX => true,
    0 => false,
    left => {
      grants.set(left - 1);
      true
    }
  });
  // At the end of a thread there may be nothing to count with.
  granted.unwrap_or(true)
}

// SAFETY: every call goes to `System` as it came, or is answered by a null, which says that there
// is no memory and leaves a block that was to grow as it is.
unsafe impl GlobalAlloc for Heap {
  unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
    if !grants() {
      return ptr::null_mut();
    }
    // SAFETY: the caller keeps the contract of `alloc`, which is the same.
    unsafe { System.alloc(layout) }
  }

  unsafe fn realloc(&self, block: *mut u8, layout: Layout, size: usize) -> *mut u8 {
    if !grants() {
      return ptr::null_mut();
    }
    // SAFETY: the caller keeps the contract of `realloc`, which is the same.
    unsafe { System.realloc(block, layout, size) }
  }

  unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
    // SAFETY: the caller keeps the contract of `dealloc`, which is the same.
    unsafe { System.dealloc(block, layout) }
  }
}

/// What `f` gives where the system's heap grants its first `n` requests, and how often it was
/// asked.
pub fn heap_granting<T>(n: usize, f: impl FnOnce() -> T) -> (T, usize) {
  ASKED.set(0);
  GRANTS.set(n);
  let value = f();
  GRANTS.set(usize::MAX);
  (value, ASKED.get())
}

/// What `f` gives where the system's heap gives nothing. Nobody asks it, not even one that could
/// cope.
#[track_caller]
pub fn without_heap<T>(f: impl FnOnce() -> T) -> T {
  let (value, asked) = heap_granting(0, f);
  assert_eq!(asked, 0, "the system's heap was asked");
  value
}

/// An arena. It gives one block behind the other out of its room, and never the same room twice. It
/// counts what goes out and what comes back, and can be told how often it gives something.
pub struct Arena {
  room: NonNull<u8>,
  len: usize,
  used: Cell<usize>,
  asked: Cell<usize>,
  given: Cell<usize>,
  back: Cell<usize>,
  grants: Cell<usize>,
  /// Whether a block came back that is none of this arena's.
  wrong: Cell<bool>,
}

impl Arena {
  const ALIGN: usize = 16;

  pub fn new() -> Self {
    Self::granting(usize::MAX)
  }

  /// It refuses every request behind the first `n`.
  pub fn granting(n: usize) -> Self {
    Self::with_room(1 << 18, n)
  }

  pub fn with_room(len: usize, grants: usize) -> Self {
    let layout = Layout::from_size_align(len, Self::ALIGN).expect("a layout");
    Self {
      room: Global.allocate(layout).expect("memory").cast(),
      len,
      used: Cell::new(0),
      asked: Cell::new(0),
      given: Cell::new(0),
      back: Cell::new(0),
      grants: Cell::new(grants),
      wrong: Cell::new(false),
    }
  }

  /// How often it was asked for a block.
  pub fn asked(&self) -> usize {
    self.asked.get()
  }

  /// How many bytes it gave in all, by what was asked for.
  pub fn given(&self) -> usize {
    self.given.get()
  }

  /// Whether all that it gave came back, and nothing else.
  pub fn is_even(&self) -> bool {
    self.given.get() == self.back.get() && !self.wrong.get()
  }
}

impl Drop for Arena {
  fn drop(&mut self) {
    let layout = Layout::from_size_align(self.len, Self::ALIGN).expect("a layout");
    // SAFETY: `with_room` got the room from `Global` for this layout. Whatever lies in it borrows
    // the arena, so nothing does any more.
    unsafe { Global.deallocate(self.room, layout) };
  }
}

// SAFETY: a block lies in the room, behind every one that was given before it, and is aligned as it
// was asked for. The room stays where it is until the arena is dropped, and no safe function gives
// a part of it back.
unsafe impl Allocator for Arena {
  fn allocate(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
    self.asked.set(self.asked.get() + 1);
    let grants = self.grants.get().checked_sub(1).ok_or(AllocError)?;
    let base = self.room.addr().get();
    let at = (base + self.used.get()).next_multiple_of(layout.align()) - base;
    let end = at.checked_add(layout.size()).filter(|end| *end <= self.len);
    self.used.set(end.ok_or(AllocError)?);
    self.grants.set(grants);
    self.given.set(self.given.get() + layout.size());
    // SAFETY: `at` lies in the room, or at its end where the block has no size.
    let block = unsafe { self.room.add(at) };
    Ok(NonNull::slice_from_raw_parts(block, layout.size()))
  }

  unsafe fn deallocate(&self, block: NonNull<u8>, layout: Layout) {
    self.back.set(self.back.get() + layout.size());
    let base = self.room.addr().get();
    if !(base..=base + self.used.get()).contains(&block.addr().get()) {
      self.wrong.set(true);
    }
  }
}

/// A handle that has no size, to an arena of the thread, which it does not leave.
#[derive(Clone)]
pub struct Lane(PhantomData<*const ()>);

thread_local! {
  static LANE: Arena = Arena::with_room(1 << 23, usize::MAX);
}

impl Lane {
  /// Makes the arena of this thread, if it is not there yet.
  pub fn open() -> Self {
    LANE.with(|_| Self(PhantomData))
  }

  /// How many bytes that arena gave in all.
  pub fn given() -> usize {
    LANE.with(Arena::given)
  }
}

// SAFETY: every call goes to the one arena of the thread, which stays until the thread ends. A
// `Lane` holds a pointer, so it is not `Send`, and stays in its thread.
unsafe impl Allocator for Lane {
  fn allocate(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
    LANE.with(|arena| arena.allocate(layout))
  }

  unsafe fn deallocate(&self, block: NonNull<u8>, layout: Layout) {
    // SAFETY: the caller keeps the contract of `deallocate`, which is the same.
    LANE.with(|arena| unsafe { arena.deallocate(block, layout) });
  }
}

/// A handle that is `N` words larger than a pointer.
#[derive(Clone)]
pub struct Wide<'a, const N: usize>(pub &'a Arena, pub [usize; N]);

// SAFETY: every call goes to the arena as it came.
unsafe impl<const N: usize> Allocator for Wide<'_, N> {
  fn allocate(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
    self.0.allocate(layout)
  }

  unsafe fn deallocate(&self, block: NonNull<u8>, layout: Layout) {
    // SAFETY: the caller keeps the contract of `deallocate`, which is the same.
    unsafe { self.0.deallocate(block, layout) };
  }
}
