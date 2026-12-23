//! Walks any bytes as a message whose fields nobody knows, and opens each value that has a length
//! as a message inside it.

#![no_main]

use std::{
  alloc::{GlobalAlloc, Layout, System},
  sync::atomic::{AtomicUsize, Ordering::Relaxed},
};

use grost_proto::{
  error::DecodeError,
  groto::{Reader, WireType},
};
use libfuzzer_sys::fuzz_target;

/// Counts what is allocated. The counter is an atomic, because a thread-local can itself allocate
/// when it is first touched.
struct Counting;

static ALLOCATED: AtomicUsize = AtomicUsize::new(0);

#[global_allocator]
static ALLOCATOR: Counting = Counting;

// SAFETY: every call goes to `System` as it came, and counting touches no memory but the counter.
unsafe impl GlobalAlloc for Counting {
  unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
    ALLOCATED.fetch_add(1, Relaxed);
    // SAFETY: the caller keeps the contract of `alloc`, which is the same.
    unsafe { System.alloc(layout) }
  }

  unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
    ALLOCATED.fetch_add(1, Relaxed);
    // SAFETY: the caller keeps the contract of `alloc_zeroed`, which is the same.
    unsafe { System.alloc_zeroed(layout) }
  }

  unsafe fn realloc(&self, block: *mut u8, layout: Layout, size: usize) -> *mut u8 {
    ALLOCATED.fetch_add(1, Relaxed);
    // SAFETY: the caller keeps the contract of `realloc`, and `block` came from `System`.
    unsafe { System.realloc(block, layout, size) }
  }

  unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
    // SAFETY: the caller keeps the contract of `dealloc`, and `block` came from `System`.
    unsafe { System.dealloc(block, layout) }
  }
}

fuzz_target!(|data: &[u8]| {
  let before = ALLOCATED.load(Relaxed);
  walk(data);
  numbers(data);
  assert_eq!(ALLOCATED.load(Relaxed), before);
});

fn walk(data: &[u8]) {
  // The readers that are open, the innermost last. They stand in an array, because a walk that
  // called itself would find its own depth and not the reader's.
  let mut open: [Option<Reader<'_>>; 8] = [const { None }; 8];
  open[0] = Some(Reader::new(data));
  let mut level = 0;
  while let Some(reader) = &mut open[level] {
    match record(reader, data) {
      Some(Some(inner)) if level + 1 < open.len() => {
        level += 1;
        open[level] = Some(inner);
      }
      Some(_) => {}
      None => {
        open[level] = None;
        level = level.saturating_sub(1);
      }
    }
  }
}

/// Skips the next record. It gives `None` at the end and behind an error, or else a reader of the
/// value if that has a length.
fn record<'de>(reader: &mut Reader<'de>, data: &'de [u8]) -> Option<Option<Reader<'de>>> {
  let earlier = reader.clone();
  let start = reader.offset();
  let key = match reader.key() {
    Ok(Some(key)) => key,
    Ok(None) => {
      assert!(reader.is_empty());
      return None;
    }
    Err(error) => {
      stands(reader, error, start, data);
      return None;
    }
  };
  assert!(key.tag() > 0);
  assert_eq!(key.code() > 0, key.wire_type() == WireType::Extended);

  let mut value = reader.clone();
  if let Err(error) = reader.skip(key) {
    stands(reader, error, start, data);
    return None;
  }
  // Each step reads something, so the walk is linear.
  let end = reader.offset();
  assert!(end > start);
  assert_eq!(reader.since(&earlier), &data[start..end]);

  match key.wire_type() {
    WireType::LengthDelimited | WireType::Packed | WireType::Extended => {
      // `skip` has just read the same length.
      let inner = value.delimited().unwrap();
      assert!(start < inner.offset());
      assert_eq!(inner.rest(), &data[inner.offset()..end]);
      Some(Some(inner))
    }
    _ => Some(None),
  }
}

/// After an error the reader stands where the error says, inside what it was given.
fn stands(reader: &Reader<'_>, error: DecodeError, start: usize, data: &[u8]) {
  assert_eq!(reader.offset(), error.offset());
  assert!((start..=data.len()).contains(&error.offset()));
}

/// Reads each kind of number, and bytes, at the front of the input.
fn numbers(data: &[u8]) {
  // A number has one form, so the number says how many bytes it took.
  let length = |value: u64| (u64::BITS - value.leading_zeros()).max(1).div_ceil(7) as usize;
  front(data, Reader::varint32, |value| length((*value).into()));
  front(data, Reader::varint64, |value| length(*value));
  for n in [0, 1, data.len(), data.len() + 1, usize::MAX] {
    let taken = front(data, |reader| reader.take(n), |taken| taken.len());
    assert_eq!(taken, data.get(..n));
  }
  let array = front(data, Reader::array::<1>, |array| array.len());
  assert_eq!(array.as_ref(), data.first_chunk());
  let array = front(data, Reader::array::<32>, |array| array.len());
  assert_eq!(array.as_ref(), data.first_chunk());
}

/// Reads one item with a new reader. After it the reader stands behind the item, and after an error
/// at the start.
fn front<'de, T>(
  data: &'de [u8],
  read: impl FnOnce(&mut Reader<'de>) -> Result<T, DecodeError>,
  length: impl FnOnce(&T) -> usize,
) -> Option<T> {
  let mut reader = Reader::new(data);
  match read(&mut reader) {
    Ok(item) => {
      assert_eq!(reader.offset(), length(&item));
      Some(item)
    }
    Err(error) => {
      assert_eq!((reader.offset(), error.offset()), (0, 0));
      None
    }
  }
}
