use super::*;

// The tests have `std` in every build, also where the crate has none.
#[cfg(not(feature = "std"))]
extern crate std;

/// Bytes to write. They have no period, so a wrong turn shows.
static CONTENT: [u8; LONGEST] = {
  let mut content = [0; LONGEST];
  let mut i = 0;
  while i < LONGEST {
    content[i] = (i ^ (i >> 8)) as u8;
    i += 1;
  }
  content
};
const LONGEST: usize = 16_384;

/// Memory that nobody has written, from the heap.
///
/// An array would not do. `[MaybeUninit::uninit(); N]` compiles to a `memset` of no byte in
/// particular. The memory sanitizer takes that for a write, and then has nothing to report.
fn unwritten(len: usize) -> std::boxed::Box<[MaybeUninit<u8>]> {
  std::boxed::Box::new_uninit_slice(len)
}

/// Runs `test` over `N` bytes that nobody has written, and over `N` bytes of a caller's.
fn both<const N: usize>(test: impl Fn(Window<'_>)) {
  test(Window::uninit(&mut unwritten(N)));
  test(Window::new(&mut [0xff; N]));
}

fn no_room(requested: usize, available: usize) -> Result<(), EncodeError> {
  Err(EncodeError::NoRoom(NoRoom::new(requested, available)))
}

#[test]
fn gives_back_what_was_written() {
  both::<16>(|mut window| {
    window.put(&[0x12]).unwrap();
    let mark = window.mark();
    window.put(b"hello").unwrap();
    window.put_len_before(mark).unwrap();
    assert_eq!(window.finish(), b"\x12\x05hello");
  });
}

#[test]
fn too_little_room() {
  both::<3>(|mut window| {
    window.put(&[0x12]).unwrap();
    assert_eq!(window.put(b"hello"), no_room(5, 2));
    assert_eq!(window.finish(), b"\x12");
  });
}

#[test]
fn a_refused_write_changes_nothing() {
  both::<4>(|mut window| {
    window.put(b"abc").unwrap();
    assert_eq!(window.put(b"de"), no_room(2, 1));
    assert_eq!(window.mark(), 3);
    window.put(b"d").unwrap();
    assert_eq!(window.put_len_before(0), no_room(1, 0));
    assert_eq!(window.finish(), b"abcd");
  });

  // More than one block of zeros, of which the first would fit.
  both::<100>(|mut window| {
    window.put(b"abc").unwrap();
    let refused = window.put_with(120, |_| panic!("lent what does not fit"));
    assert_eq!(refused, no_room(120, 97));
    assert_eq!(window.finish(), b"abc");
  });
}

#[test]
fn lends_zeros() {
  for n in [0, 1, 63, 64, 65, 129] {
    both::<130>(|mut window| {
      window.put(&[0xaa]).unwrap();
      window
        .put_with(n, |lent| {
          assert_eq!(lent, &[0u8; 129][..n]);
          if let Some(first) = lent.first_mut() {
            *first = 1;
          }
        })
        .unwrap();

      let mut expected = [0u8; 130];
      expected[0] = 0xaa;
      if n > 0 {
        expected[1] = 1;
      }
      assert_eq!(window.finish(), &expected[..=n]);
    });
  }
}

#[test]
fn lengths() {
  const HEADS: [(usize, &[u8]); 6] = [
    (0, b"\x00"),
    (1, b"\x01"),
    (127, b"\x7f"),
    (128, b"\x80\x01"),
    (16_383, b"\xff\x7f"),
    (LONGEST, b"\x80\x80\x01"),
  ];

  for (len, head) in HEADS {
    both::<{ LONGEST + 4 }>(|mut window| {
      window.put(&[0xaa]).unwrap();
      let mark = window.mark();
      window.put(&CONTENT[..len]).unwrap();
      window.put_len_before(mark).unwrap();

      let written = window.finish();
      assert_eq!(written.len(), 1 + head.len() + len);
      assert_eq!(written[0], 0xaa);
      assert_eq!(&written[1..][..head.len()], head);
      assert_eq!(&written[1 + head.len()..], &CONTENT[..len]);
    });
  }
}

/// Only 4 GiB of output bring a window to such a count, so this one is made by hand.
///
/// It breaks the invariant of the type on purpose, because nobody wrote what it counts. So it must
/// never come to `finish` or `written_mut`. Here it does not: the count alone decides, before
/// anything looks at the memory.
#[cfg(target_pointer_width = "64")]
#[test]
fn a_length_that_32_bits_cannot_hold() {
  let mut window = Window {
    memory: UninitSlice::new(&mut []),
    pos: u32::MAX as usize + 1,
  };
  assert_eq!(window.put_len_before(0), Err(EncodeError::TooLong));
}

#[test]
fn nested_lengths() {
  both::<8>(|mut window| {
    let outer = window.mark();
    window.put(&[1]).unwrap();
    let inner = window.mark();
    window.put(&[2, 3]).unwrap();
    window.put_len_before(inner).unwrap();
    window.put_len_before(outer).unwrap();
    assert_eq!(window.finish(), &[4, 1, 2, 2, 3]);
  });
}

#[test]
fn a_mark_from_elsewhere() {
  both::<8>(|mut window| {
    assert_eq!(window.put_len_before(1), Err(EncodeError::InvalidMark));
    assert!(window.finish().is_empty());
  });
}

/// A mark that was taken inside a value whose length has moved what the mark points to.
#[test]
fn a_stale_mark() {
  both::<8>(|mut window| {
    window.put(&[1, 2]).unwrap();
    let stale = window.mark();
    window.put(&[3]).unwrap();
    window.put_len_before(0).unwrap();
    window.put_len_before(stale).unwrap();
    assert_eq!(window.finish(), &[3, 1, 2, 2, 3]);
  });
}

#[test]
fn nothing_into_a_full_window() {
  both::<2>(|mut window| {
    window.put(b"ab").unwrap();
    window.put(b"").unwrap();
    window.put_with(0, |lent| assert!(lent.is_empty())).unwrap();
    assert_eq!(window.finish(), b"ab");
  });
  both::<0>(|mut window| {
    window.put(b"").unwrap();
    assert_eq!(window.put(b"a"), no_room(1, 0));
    assert!(window.finish().is_empty());
  });
}

const ROOM: usize = 160;

/// What a window must do, on an array. Each write goes straight to its place.
struct Model {
  bytes: [u8; ROOM],
  len: usize,
  room: usize,
}

impl Model {
  fn insert(&mut self, at: usize, bytes: &[u8]) -> Result<(), EncodeError> {
    let left = self.room - self.len;
    if bytes.len() > left {
      return no_room(bytes.len(), left);
    }
    self.bytes.copy_within(at..self.len, at + bytes.len());
    self.bytes[at..][..bytes.len()].copy_from_slice(bytes);
    self.len += bytes.len();
    Ok(())
  }

  fn put(&mut self, bytes: &[u8]) -> Result<(), EncodeError> {
    self.insert(self.len, bytes)
  }

  fn put_len_before(&mut self, mark: usize) -> Result<(), EncodeError> {
    if mark > self.len {
      return Err(EncodeError::InvalidMark);
    }
    // No length in `ROOM` bytes needs more than two of them.
    let len = self.len - mark;
    if len < 0x80 {
      self.insert(mark, &[len as u8])
    } else {
      self.insert(mark, &[len as u8 | 0x80, (len >> 7) as u8])
    }
  }
}

/// A small generator with a fixed seed, so that a failure can be repeated.
struct Random(u64);

impl Random {
  fn below(&mut self, limit: usize) -> usize {
    self.0 ^= self.0 >> 12;
    self.0 ^= self.0 << 25;
    self.0 ^= self.0 >> 27;
    (self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 33) as usize % limit
  }
}

#[test]
fn against_a_model() {
  let sequences = if cfg!(miri) { 100 } else { 10_000 };
  let mut random = Random(1);
  for sequence in 0..sequences {
    let room = random.below(ROOM + 1);
    let mut fresh = unwritten(ROOM);
    let mut plain = [0xff; ROOM];
    let mut window = if random.below(2) == 0 {
      Window::uninit(&mut fresh[..room])
    } else {
      Window::new(&mut plain[..room])
    };
    let mut model = Model {
      bytes: [0; ROOM],
      len: 0,
      room,
    };

    let mut mark = 0;
    for step in 0..random.below(24) {
      let start = random.below(1000);
      let bytes = &CONTENT[start..][..random.below(80)];
      let (done, expected) = match random.below(5) {
        0 | 1 => (window.put(bytes), model.put(bytes)),
        2 => (
          window.put_with(bytes.len(), |lent| lent.copy_from_slice(bytes)),
          model.put(bytes),
        ),
        // A mark of this value, one that a length has moved since, or one past the end.
        3 => {
          mark = random.below(model.len + 2);
          continue;
        }
        _ => (window.put_len_before(mark), model.put_len_before(mark)),
      };
      assert_eq!(done, expected, "sequence {sequence}, step {step}");
      assert_eq!(
        window.written_mut(),
        &model.bytes[..model.len],
        "sequence {sequence}, step {step}"
      );
    }
    assert_eq!(window.finish(), &model.bytes[..model.len]);
  }
}
