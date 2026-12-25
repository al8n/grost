//! Encoders that state a wrong size, stop halfway, panic, or put another writer in the place of the
//! one that they were given.
//!
//! They are safe code, so none of them may make a byte readable that nobody wrote. Miri, the
//! sanitizers and valgrind run these tests too. For them, every byte of a caller's memory is read
//! after each error.

use core::mem::{self, MaybeUninit};
#[cfg(any(feature = "std", feature = "alloc"))]
use core::{alloc::Layout, ptr::NonNull};
use std::panic::{AssertUnwindSafe, catch_unwind};

#[cfg(any(feature = "std", feature = "alloc"))]
use grost_proto::alloc::{AllocError, Global};
use grost_proto::{
  alloc::Allocator,
  error::{EncodeError, NoRoom},
  groto::Out,
  window::{Tail, Window},
};
use packvec::{BytesMut, BytesMutN};

const _: () = {
  assert!(size_of::<Window<'static>>() == 3 * size_of::<usize>());
  assert!(size_of::<Out<'static>>() == 3 * size_of::<usize>());
};

/// What these tests ask of a buffer that `append` can lengthen.
trait Buffer: Tail + Sized {
  fn holding(contents: &[u8]) -> Self;
  fn contents(&self) -> &[u8];
  fn room(&self) -> usize;
}

/// It begins with some room, in the handle itself.
impl<A: Allocator + Default> Buffer for BytesMut<A> {
  fn holding(contents: &[u8]) -> Self {
    let mut buffer = Self::new_in(A::default());
    buffer.extend_from_slice(contents);
    buffer
  }

  fn contents(&self) -> &[u8] {
    self.as_slice()
  }

  fn room(&self) -> usize {
    self.capacity() - self.len()
  }
}

/// It begins full.
#[cfg(any(feature = "std", feature = "alloc"))]
impl<A: Allocator + Default> Buffer for Vec<u8, A> {
  fn holding(contents: &[u8]) -> Self {
    let mut buffer = Self::new_in(A::default());
    buffer.reserve_exact(contents.len());
    buffer.extend_from_slice(contents);
    buffer
  }

  fn contents(&self) -> &[u8] {
    self.as_slice()
  }

  fn room(&self) -> usize {
    self.capacity() - self.len()
  }
}

/// Another allocator than the default one.
#[cfg(any(feature = "std", feature = "alloc"))]
#[derive(Debug, Clone, Copy, Default)]
struct Mine;

// SAFETY: every call goes to `Global` as it came.
#[cfg(any(feature = "std", feature = "alloc"))]
unsafe impl Allocator for Mine {
  fn allocate(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
    Global.allocate(layout)
  }

  unsafe fn deallocate(&self, block: NonNull<u8>, layout: Layout) {
    // SAFETY: the caller keeps the contract of `deallocate`, which is the same.
    unsafe { Global.deallocate(block, layout) };
  }
}

/// Runs a check over each kind of buffer that this build has.
macro_rules! each_buffer {
  ($check:ident) => {
    $check::<BytesMut>();
    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      $check::<Vec<u8>>();
      $check::<Vec<u8, Mine>>();
      $check::<BytesMut<Mine>>();
    }
  };
}

/// The error of an encoder that can also fail for a reason of its own.
#[derive(Debug, PartialEq)]
enum Failure {
  Encode(EncodeError),
  Refused,
}

impl From<EncodeError> for Failure {
  fn from(error: EncodeError) -> Self {
    Self::Encode(error)
  }
}

/// Memory that nobody has written, from the heap. An array would not do: the unit tests of the
/// window have a function of this name, which says why.
fn unwritten(len: usize) -> Box<[MaybeUninit<u8>]> {
  Box::new_uninit_slice(len)
}

fn no_room(requested: usize, available: usize) -> EncodeError {
  EncodeError::NoRoom(NoRoom::new(requested, available))
}

/// The tests that a `Window` and an `Out` must both pass.
macro_rules! writer_tests {
  ($name:ident, $Writer:ident) => {
    mod $name {
      use super::*;

      const HELLO: &[u8] = b"\x12\x05hello";

      fn hello(out: &mut $Writer<'_>) -> Result<(), EncodeError> {
        out.put(&[0x12])?;
        let mark = out.mark();
        out.put(b"hello")?;
        out.put_len_before(mark)
      }

      /// Takes out what was written, and leaves an empty writer in the place.
      fn take<'b>(out: &mut $Writer<'b>) -> &'b mut [u8] {
        mem::replace(out, $Writer::new(&mut [])).finish()
      }

      /// Leaves a writer over `own` behind. When that has room, four bytes are written into it.
      fn leave<'b>(out: &mut $Writer<'b>, own: &'b mut [u8]) -> Result<(), EncodeError> {
        let has_room = !own.is_empty();
        *out = $Writer::new(own);
        if has_room { out.put(b"evil") } else { Ok(()) }
      }

      #[test]
      fn an_exact_fit() {
        let mut fresh = unwritten(7);
        assert_eq!($Writer::fill(&mut fresh[..], hello).unwrap(), HELLO);
        let mut plain = [0xff_u8; 7];
        assert_eq!($Writer::fill(&mut plain[..], hello).unwrap(), HELLO);
        assert_eq!(plain, HELLO);

        fn check<B: Buffer>() {
          let mut buffer = B::holding(&[9]);
          $Writer::append(&mut buffer, 12, |out| out.put(&[8])).unwrap();
          let rest = vec![7_u8; buffer.room()];
          assert!(!rest.is_empty());
          $Writer::append(&mut buffer, rest.len(), |out| out.put(&rest)).unwrap();
          let mut expected = vec![9_u8, 8];
          expected.extend_from_slice(&rest);
          assert_eq!(buffer.contents(), expected);

          // It is full now, and a size of 0 makes no room.
          assert_eq!(buffer.room(), 0);
          assert_eq!($Writer::append(&mut buffer, 0, hello), Err(no_room(1, 0)));
          assert_eq!(buffer.contents(), expected);
        }
        each_buffer!(check);
      }

      #[test]
      fn appends() {
        fn check<B: Buffer>() {
          for room in [0, 1, 7, 400] {
            let mut buffer = B::holding(&[9]);
            match $Writer::append(&mut buffer, room, hello) {
              Ok(()) => assert_eq!(buffer.contents(), b"\x09\x12\x05hello"),
              // Only a size that was stated too small can end so.
              Err(error) => {
                assert!(room < HELLO.len() && matches!(error, EncodeError::NoRoom(_)));
                assert_eq!(buffer.contents(), [9]);
              }
            }
          }
        }
        each_buffer!(check);
      }

      #[test]
      fn fails_halfway() {
        fn fails(out: &mut $Writer<'_>) -> Result<(), Failure> {
          out.put(b"ab")?;
          Err(Failure::Refused)
        }

        let mut plain = [7_u8; 8];
        assert_eq!($Writer::fill(&mut plain[..], fails), Err(Failure::Refused));
        assert_eq!(plain, *b"ab\x07\x07\x07\x07\x07\x07");
        let refused = $Writer::fill(&mut plain[..1], fails);
        assert_eq!(refused, Err(Failure::Encode(no_room(2, 1))));

        fn check<B: Buffer>() {
          let mut buffer = B::holding(&[9]);
          let refused = $Writer::append(&mut buffer, 8, fails);
          assert_eq!(refused, Err(Failure::Refused));
          assert_eq!(buffer.contents(), [9]);
        }
        each_buffer!(check);
      }

      #[test]
      fn panics_halfway() {
        fn panics(out: &mut $Writer<'_>) -> Result<(), EncodeError> {
          out.put(b"ab")?;
          panic!("halfway")
        }
        fn panics_while_lent(out: &mut $Writer<'_>) -> Result<(), EncodeError> {
          out.put_with(2, |lent| {
            lent.copy_from_slice(b"ab");
            panic!("halfway")
          })
        }

        for encoder in [panics, panics_while_lent] {
          let mut plain = [7_u8; 8];
          let caught = catch_unwind(AssertUnwindSafe(|| {
            $Writer::fill(&mut plain[..], encoder).map(|written| written.len())
          }));
          assert!(caught.is_err());
          assert_eq!(plain, *b"ab\x07\x07\x07\x07\x07\x07");
        }

        fn check<B: Buffer>() {
          for encoder in [panics, panics_while_lent] {
            let mut buffer = B::holding(&[9]);
            let caught = catch_unwind(AssertUnwindSafe(|| {
              $Writer::append(&mut buffer, 8, encoder)
            }));
            assert!(caught.is_err());
            assert_eq!(buffer.contents(), [9]);
          }
        }
        each_buffer!(check);
      }

      #[test]
      fn another_writer_in_its_place() {
        for size in [0, 8, 4_000] {
          let mut own = vec![0_u8; size];
          let mut fresh = unwritten(16);
          let replaced = $Writer::fill(&mut fresh[..], |out| leave(out, &mut own));
          assert_eq!(replaced, Err(EncodeError::WriterReplaced));
          let mut plain = [7_u8; 16];
          let replaced = $Writer::fill(&mut plain[..], |out| leave(out, &mut own));
          assert_eq!(replaced, Err(EncodeError::WriterReplaced));
          assert_eq!(plain, [7; 16]);
        }

        fn check<B: Buffer>() {
          for size in [0, 8, 4_000] {
            let block = Box::into_raw(vec![0_u8; size].into_boxed_slice());
            // SAFETY: The block lives until it is freed below, and nothing else uses it before.
            let own: &'static mut [u8] = unsafe { &mut *block };
            let mut buffer = B::holding(&[9]);
            let replaced = $Writer::append(&mut buffer, 16, move |out| leave(out, own));
            assert_eq!(replaced, Err(EncodeError::WriterReplaced));
            assert_eq!(buffer.contents(), [9]);
            // SAFETY: The block comes from a `Box`, and the writer over it is gone.
            drop(unsafe { Box::from_raw(block) });
          }
        }
        each_buffer!(check);
      }

      #[test]
      fn the_second_half_of_its_own_memory() {
        fn second_half(out: &mut $Writer<'_>) -> Result<(), EncodeError> {
          out.put(b"wxyz")?;
          let (_, second) = take(out).split_at_mut(2);
          *out = $Writer::new(second);
          out.put(b"!")
        }

        let mut fresh = unwritten(8);
        let replaced = $Writer::fill(&mut fresh[..], second_half);
        assert_eq!(replaced, Err(EncodeError::WriterReplaced));
        let mut plain = [7_u8; 8];
        let replaced = $Writer::fill(&mut plain[..], second_half);
        assert_eq!(replaced, Err(EncodeError::WriterReplaced));
        assert_eq!(plain, *b"wx!z\x07\x07\x07\x07");

        fn check<B: Buffer>() {
          let mut buffer = B::holding(&[9]);
          let replaced = $Writer::append(&mut buffer, 8, second_half);
          assert_eq!(replaced, Err(EncodeError::WriterReplaced));
          assert_eq!(buffer.contents(), [9]);
        }
        each_buffer!(check);
      }

      /// This one is sound: the encoder wrote all that it left behind.
      #[test]
      fn the_front_of_its_own_memory() {
        fn front(out: &mut $Writer<'_>) -> Result<(), EncodeError> {
          out.put(b"wxyz")?;
          let (first, _) = take(out).split_at_mut(2);
          *out = $Writer::new(first);
          out.put(b"ab")
        }

        let mut fresh = unwritten(8);
        assert_eq!($Writer::fill(&mut fresh[..], front).unwrap(), b"ab");
        let mut plain = [7_u8; 8];
        assert_eq!($Writer::fill(&mut plain[..], front).unwrap(), b"ab");
        assert_eq!(plain, *b"abyz\x07\x07\x07\x07");

        fn check<B: Buffer>() {
          let mut buffer = B::holding(&[9]);
          $Writer::append(&mut buffer, 8, front).unwrap();
          assert_eq!(buffer.contents(), b"\x09ab");
        }
        each_buffer!(check);
      }

      /// The memory is empty, and ends where other memory begins. Both have one address, so only the
      /// length tells them apart. A full `Vec` lends such memory, and its block can end where the
      /// block of an encoder begins.
      #[test]
      fn the_memory_behind_an_empty_one() {
        let mut memory = [7_u8; 16];
        let (first, second) = memory.split_at_mut(8);
        let empty = &mut first[8..];
        assert_eq!(empty.as_ptr(), second.as_ptr());
        let replaced = $Writer::fill(empty, move |out| leave(out, second));
        assert_eq!(replaced, Err(EncodeError::WriterReplaced));
        assert_eq!(
          memory,
          *b"\x07\x07\x07\x07\x07\x07\x07\x07evil\x07\x07\x07\x07"
        );
      }

      /// The same through `append`: the buffer is full, and an encoder owns what begins at its end.
      /// The two are halves of one block.
      #[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
      #[test]
      fn the_memory_behind_a_full_buffer() {
        let mut buffer = BytesMut::with_capacity(64);
        buffer.extend_from_slice(&[7; 16]);
        let behind = Box::into_raw(Box::new(buffer.split_off(8)));
        // SAFETY: This half lives until it is freed below, and nothing else uses it before.
        let own: &'static mut [u8] = unsafe { &mut *behind }.as_mut_slice();
        let spare = buffer.spare_capacity_mut();
        assert!(spare.is_empty());
        assert_eq!(spare.as_ptr().cast::<u8>(), own.as_ptr());

        let replaced = $Writer::append(&mut buffer, 0, move |out| leave(out, own));
        assert_eq!(replaced, Err(EncodeError::WriterReplaced));
        assert_eq!(buffer.as_slice(), [7; 8]);
        // SAFETY: It comes from a `Box`, and the writer over it is gone.
        let behind = unsafe { Box::from_raw(behind) };
        assert_eq!(behind.as_slice(), b"evil\x07\x07\x07\x07");
      }

      #[test]
      fn two_writers_swapped() {
        let (mut first, mut second) = ([7_u8; 8], [7_u8; 8]);
        let mut inside = None;
        let outside = $Writer::fill::<EncodeError>(&mut first[..], |outer| {
          outer.put(b"one")?;
          inside = Some($Writer::fill::<EncodeError>(&mut second[..], |inner| {
            inner.put(b"two")?;
            mem::swap(outer, inner);
            Ok(())
          }));
          Ok(())
        });
        assert_eq!(outside, Err(EncodeError::WriterReplaced));
        assert_eq!(inside, Some(Err(EncodeError::WriterReplaced)));
        assert_eq!(first, *b"one\x07\x07\x07\x07\x07");
        assert_eq!(second, *b"two\x07\x07\x07\x07\x07");
      }
    }
  };
}

writer_tests!(through_window, Window);
writer_tests!(through_out, Out);

#[test]
fn varints() {
  const VARINTS: [(u32, &[u8]); 5] = [
    (0, b"\x00"),
    (127, b"\x7f"),
    (128, b"\x80\x01"),
    (300, b"\xac\x02"),
    (u32::MAX, b"\xff\xff\xff\xff\x0f"),
  ];

  for (n, bytes) in VARINTS {
    let mut fresh = unwritten(16);
    let written = Out::fill(&mut fresh[..], |out| out.varint32(n)).unwrap();
    assert_eq!(written, bytes);
    let mut fresh = unwritten(16);
    let written = Out::fill(&mut fresh[..], |out| out.varint64(n.into())).unwrap();
    assert_eq!(written, bytes);
  }
  let mut fresh = unwritten(16);
  let written = Out::fill(&mut fresh[..], |out| out.varint64(u64::MAX)).unwrap();
  assert_eq!(written, b"\xff\xff\xff\xff\xff\xff\xff\xff\xff\x01");
}

#[test]
fn a_length_behind_a_varint() {
  let mut fresh = unwritten(16);
  let written = Out::fill(&mut fresh[..], |out| {
    out.varint32(300)?;
    let mark = out.mark();
    out.put(b"ab")?;
    out.put_len_before(mark)
  })
  .unwrap();
  assert_eq!(written, b"\xac\x02\x02ab");
}

/// The memory may be uninitialised, so `Debug` must not look at it.
#[test]
fn debug_shows_no_memory() {
  let mut fresh = unwritten(8);
  let mut window = Window::uninit(&mut fresh);
  window.put(b"ab").unwrap();
  assert_eq!(format!("{window:?}"), "Window { written: 2, room: 6 }");

  let mut out = Out::uninit(&mut fresh);
  out.put(b"abc").unwrap();
  assert_eq!(
    format!("{out:?}"),
    "Out { window: Window { written: 3, room: 5 } }"
  );
}

/// One word has no room for a pointer to a block, so this buffer cannot grow in any build.
#[test]
fn a_buffer_that_cannot_grow() {
  type Word = BytesMutN<{ size_of::<usize>() }>;
  const ALL: usize = Word::INLINE_CAPACITY;

  let mut buffer = Word::new();
  let message = [0x5a_u8; ALL + 1];
  let refused = Window::append(&mut buffer, message.len(), |out| out.put(&message));
  assert_eq!(refused, Err(no_room(ALL + 1, ALL)));
  assert!(buffer.is_empty());

  // The contents do not begin at the front. One byte is free behind them and one before them, and
  // the size is stated too large. The message fits all the same, once the contents have moved.
  buffer.extend_from_slice(&message[..ALL - 1]);
  buffer.advance(1);
  let mut expected = buffer.as_slice().to_vec();
  expected.extend_from_slice(b"ab");
  Window::append(&mut buffer, 40, |out| out.put(b"ab")).unwrap();
  assert_eq!(buffer.as_slice(), expected);
}

/// The same with more room, which only a build without a heap bounds.
#[cfg(not(any(feature = "std", feature = "alloc")))]
#[test]
fn a_buffer_without_a_heap() {
  let mut buffer = BytesMutN::<32>::new();
  let refused = Window::append(&mut buffer, 40, |out| out.put(&[0x5a; 40]));
  assert_eq!(refused, Err(no_room(40, 30)));
  assert!(buffer.is_empty());

  buffer.extend_from_slice(b"0123456789abcdefghij");
  buffer.advance(10);
  Window::append(&mut buffer, 40, |out| out.put(b"klmnopqrstuvwxy")).unwrap();
  assert_eq!(buffer.as_slice(), b"abcdefghijklmnopqrstuvwxy");
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn many_appends_grow_a_few_times() {
  fn check<B: Buffer>() {
    let mut buffer = B::holding(&[]);
    let mut grown = 0;
    for i in 0..1_000_u32 {
      let before = buffer.contents().len() + buffer.room();
      let message = [i.to_le_bytes(), i.to_be_bytes()].concat();
      Window::append(&mut buffer, 8, |out| out.put(&message)).unwrap();
      assert!(buffer.contents().ends_with(&message));
      grown += u32::from(buffer.contents().len() + buffer.room() != before);
    }
    assert_eq!(buffer.contents().len(), 8_000);
    assert!(grown <= 20, "the buffer grew {grown} times");
  }
  each_buffer!(check);
}

/// There is no such room, so the window is over the room that there is. What does not fit is
/// refused.
#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn a_size_that_no_buffer_can_have() {
  fn check<B: Buffer>() {
    let mut buffer = B::holding(&[9]);
    let room = buffer.room();
    let refused = Window::append(&mut buffer, usize::MAX, |out| out.put(&vec![7; room + 1]));
    assert_eq!(refused, Err(no_room(room + 1, room)));
    assert_eq!(buffer.contents(), [9]);

    Window::append(&mut buffer, usize::MAX, |out| out.put(&vec![7; room])).unwrap();
    assert_eq!(buffer.contents(), [&[9][..], &vec![7; room]].concat());
  }
  each_buffer!(check);
}

/// An allocator that gives nothing.
#[cfg(any(feature = "std", feature = "alloc"))]
#[derive(Debug, Clone, Copy, Default)]
struct Empty;

// SAFETY: it gives no block, so none can come back.
#[cfg(any(feature = "std", feature = "alloc"))]
unsafe impl Allocator for Empty {
  fn allocate(&self, _: Layout) -> Result<NonNull<[u8]>, AllocError> {
    Err(AllocError)
  }

  unsafe fn deallocate(&self, _: NonNull<u8>, _: Layout) {}
}

/// That there is no memory is an error of the write that needs it, and no end of the process.
#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn a_buffer_without_memory() {
  fn check<B: Buffer>() {
    let mut buffer = B::holding(&[]);
    let room = buffer.room();
    let refused = Window::append(&mut buffer, room + 1, |out| out.put(&vec![7; room + 1]));
    assert_eq!(refused, Err(no_room(room + 1, room)));
    assert!(buffer.contents().is_empty());

    Window::append(&mut buffer, room, |out| out.put(&vec![7; room])).unwrap();
    assert_eq!(buffer.contents(), vec![7; room]);
  }
  check::<Vec<u8, Empty>>();
  check::<BytesMut<Empty>>();
}

/// Nobody owns the address of an empty slice, so the two may be equal. Nothing is claimed either
/// way.
#[test]
fn an_empty_window_for_an_empty_buffer() {
  fn empty(out: &mut Window<'_>) -> Result<(), EncodeError> {
    *out = Window::new(&mut []);
    Ok(())
  }

  let mut buffer = BytesMutN::<0>::new();
  let answer = Window::append(&mut buffer, 0, empty);
  assert!(matches!(answer, Ok(()) | Err(EncodeError::WriterReplaced)));
  assert!(buffer.is_empty());

  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    let mut buffer = Vec::<u8>::new();
    let answer = Window::append(&mut buffer, 0, empty);
    assert!(matches!(answer, Ok(()) | Err(EncodeError::WriterReplaced)));
    assert!(buffer.is_empty());
  }
}

/// A consumer that owns memory, lends the free part of it, and takes the written front back.
struct Slot {
  memory: Box<[MaybeUninit<u8>]>,
  len: usize,
}

impl Slot {
  fn fill_with<E>(
    &mut self,
    f: impl for<'w> FnOnce(&'w mut [MaybeUninit<u8>]) -> Result<&'w mut [u8], E>,
  ) -> Result<(), E> {
    let free = &mut self.memory[self.len..];
    let (start, room) = (free.as_ptr().addr(), free.len());
    let written = f(free)?;
    assert!(
      written.as_ptr().addr() == start && written.len() <= room,
      "not the front of the slot"
    );
    self.len += written.len();
    Ok(())
  }

  fn contents(&self) -> &[u8] {
    // SAFETY: `len` moved only over bytes that came back as a `&mut [u8]` from the front of the
    // free part.
    unsafe { self.memory[..self.len].assume_init_ref() }
  }
}

#[test]
fn a_consumer_with_a_slot() {
  fn message(out: &mut Out<'_>) -> Result<(), EncodeError> {
    out.varint32(300)
  }
  fn replaced(out: &mut Out<'_>) -> Result<(), EncodeError> {
    *out = Out::new(&mut []);
    Ok(())
  }

  let mut slot = Slot {
    memory: unwritten(32),
    len: 0,
  };
  slot.fill_with(|free| Out::fill(free, message)).unwrap();
  assert_eq!(
    slot.fill_with(|free| Out::fill(free, replaced)),
    Err(EncodeError::WriterReplaced)
  );
  slot.fill_with(|free| Out::fill(free, message)).unwrap();
  assert_eq!(slot.contents(), b"\xac\x02\xac\x02");
}
