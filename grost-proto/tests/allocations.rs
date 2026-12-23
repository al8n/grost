//! What is allocated, as an allocator counts it: nothing for a list whose head lies, and nothing
//! before the budget has allowed it.
#![cfg(any(feature = "std", feature = "alloc"))]

use std::{
  alloc::{GlobalAlloc, Layout, System},
  cell::Cell,
  hint::black_box,
};

use grost_proto::{
  codec::{Decode, Encode},
  context::{Common, DecodeCx, SizeCx, WriteCx},
  error::{DecodeError, DecodeErrorKind},
  groto::{Context, Groto, Out, Reader},
  limits::{Budget, Limits},
  shape::{Encodable, OwnedShape, Shape},
};

struct Counting;

#[global_allocator]
static ALLOCATOR: Counting = Counting;

thread_local! {
  /// How often this thread has allocated, and how many bytes. The test harness has threads of its
  /// own. A constant that needs no drop is there without an allocation.
  static ALLOCATED: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
}

fn count(bytes: usize) {
  // At the end of a thread there may be nothing to count with.
  let _ = ALLOCATED.try_with(|allocated| {
    let (times, sum) = allocated.get();
    allocated.set((times + 1, sum + bytes));
  });
}

// SAFETY: every call goes to `System` as it came, and counting touches no memory but the counter.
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
    count(size);
    // SAFETY: the caller keeps the contract of `realloc`, which is the same.
    unsafe { System.realloc(block, layout, size) }
  }

  unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
    // SAFETY: the caller keeps the contract of `dealloc`, which is the same.
    unsafe { System.dealloc(block, layout) }
  }
}

/// What `f` gives, and how often and how much it allocated.
fn counted<T>(f: impl FnOnce() -> T) -> (T, (usize, usize)) {
  ALLOCATED.set((0, 0));
  // Without `black_box` an optimised build may leave an allocation out that nobody looks at.
  let value = black_box(f());
  (value, ALLOCATED.get())
}

fn within(memory: usize) -> Context {
  let limits = Limits::DEFAULT.with_element_memory(memory);
  Context::default().with_common(Common::default().with_limits(limits))
}

fn read<T: Shape<Groto>>(bytes: &[u8], context: &Context) -> Result<T, DecodeError> {
  <T as Decode<'_, Groto, <T as Encodable<Groto>>::Single>>::decode(
    &mut Reader::new(bytes),
    &mut DecodeCx::new(context),
  )
}

/// Neither the owned decoder of `T` nor the borrowed one allocates before it refuses.
#[track_caller]
fn costs_nothing<T: Shape<Groto>>(bytes: &[u8]) {
  let context = Context::default();
  let (owned, allocated) = counted(|| read::<T>(bytes, &context).err());
  assert!(owned.is_some());
  assert_eq!(allocated, (0, 0));
  let (borrowed, allocated) =
    counted(|| T::decode_ref(&mut Reader::new(bytes), &mut DecodeCx::new(&context)).err());
  assert_eq!(borrowed, owned);
  assert_eq!(allocated, (0, 0));
}

#[test]
fn a_count_that_lies_costs_nothing() {
  // The counter counts.
  assert_eq!(counted(|| Vec::<u8>::with_capacity(7)).1, (1, 7));

  for bytes in [
    &[0x06, 0x03, 0x01, 1, 0, 0, 0][..],
    &[0x06, 0x03, 0x02, 0, 0, 0, 0],
    &[0x01, 0x01],
    &[0x05, 0x80, 0x80, 0x80, 0x80, 0x40],
    &[0x05, 0xff, 0xff, 0xff, 0xff, 0x1f],
  ] {
    costs_nothing::<Vec<Option<u32>>>(bytes);
    costs_nothing::<Vec<Option<String>>>(bytes);
  }
  for bytes in [
    &[0x05, 0x02, 1, 0, 0, 0][..],
    &[0x05, 0xff, 0xff, 0xff, 0xff, 0x0f],
    &[0x05, 0x80, 0x80, 0x80, 0x80, 0x04],
    &[0x06, 0x01, 1, 0, 0, 0, 0],
    &[0x80, 0x80, 0x80, 0x80, 0x10],
    &[0x04, 0x00],
    &[0x00],
  ] {
    costs_nothing::<Vec<u32>>(bytes);
  }
  costs_nothing::<Vec<String>>(&[0x02, 0x03, 0x00]);
}

#[test]
fn the_budget_is_asked_first() {
  // A thousand numbers.
  let mut bytes = vec![0xa2, 0x1f, 0xe8, 0x07];
  bytes.resize(4_004, 0);

  let context = within(3_999);
  let (refused, allocated) = counted(|| read::<Vec<u32>>(&bytes, &context).err());
  assert_eq!(
    refused,
    Some(DecodeError::new(DecodeErrorKind::MemoryLimit, 2))
  );
  assert_eq!(allocated, (0, 0));

  let context = within(4_000);
  let (list, allocated) = counted(|| read::<Vec<u32>>(&bytes, &context).unwrap());
  assert_eq!(list.len(), 1_000);
  assert_eq!(allocated, (1, 4_000));

  let context = within(0);
  let (view, allocated) = counted(|| {
    <Vec<u32> as Shape<Groto>>::decode_ref(&mut Reader::new(&bytes), &mut DecodeCx::new(&context))
      .unwrap()
  });
  assert_eq!(view.len(), 1_000);
  assert_eq!(allocated, (0, 0));
}

/// A missing field takes nothing in the input, and in a pointer it takes memory.
#[test]
fn a_missing_pointer() {
  type Field = Box<Option<u32>>;
  let size = size_of::<Option<u32>>();
  let budget = |memory| Budget::new(Limits::DEFAULT.with_element_memory(memory));

  let (missing, allocated) = counted(|| Field::absent(3, &mut budget(size)));
  assert_eq!(missing, Ok(Some(Box::new(None))));
  assert_eq!(allocated, (1, size));

  let (refused, allocated) = counted(|| Field::absent(3, &mut budget(size - 1)));
  assert_eq!(
    refused,
    Err(DecodeError::new(DecodeErrorKind::MemoryLimit, 3))
  );
  assert_eq!(allocated, (0, 0));
}

/// Up to 16 lengths are kept without an allocation.
#[test]
fn a_small_value_is_written_without_an_allocation() {
  type List = Vec<Vec<u32>>;
  type Marker = <List as Encodable<Groto>>::Single;

  let context = Context::default();
  let write = |list: &List| {
    let mut memory = [0; 256];
    let mut sizes = SizeCx::new(&context);
    let len = <List as Encode<Groto, Marker>>::encoded_len(list, &mut sizes);
    let mut cx = WriteCx::after(sizes).unwrap();
    let mut out = Out::new(&mut memory[..len]);
    <List as Encode<Groto, Marker>>::encode(list, &mut out, &mut cx).unwrap();
    cx.finish().unwrap();
  };
  let list = vec![vec![7]; 15];
  assert_eq!(counted(|| write(&list)).1, (0, 0));
  let list = vec![vec![7]; 16];
  assert_eq!(counted(|| write(&list)).1.0, 1);
}
