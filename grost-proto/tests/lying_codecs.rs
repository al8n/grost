//! Codecs that do not keep their word: they state a wrong size, change their mind between the two
//! passes, forget a length, or put another writer in the place of the one that they were given.
//!
//! Each stands in a list of lists, in memory with room to spare. So the lists have to notice it, and
//! not the end of the memory. None of them may panic.
#![cfg(any(feature = "std", feature = "alloc"))]

use core::{cell::Cell, mem, slice};

use grost_proto::{
  codec::{Encode, Whole},
  context::{SizeCx, WriteCx},
  error::EncodeError,
  flavor::Flavor,
  groto::{Context, Groto, Out, encoding::Varint},
  marker::{ListMarker, NullMarker, ScalarMarker, Wire},
};

type Number = ScalarMarker<u32, Varint>;

/// Writes `[[value]]`, after a first pass and without one.
fn in_lists<M, T>(value: T) -> [Result<Vec<u8>, EncodeError>; 2]
where
  M: Wire<Groto>,
  T: Encode<Groto, M>,
{
  let lists = vec![vec![value]];
  let context = Context::default();
  let write = |mut cx: WriteCx<'_, Groto>| {
    let mut memory = [0; 256];
    Out::fill(&mut memory[..], |out| {
      <Vec<Vec<T>> as Encode<Groto, ListMarker<ListMarker<M>>>>::encode(&lists, out, &mut cx)?;
      cx.finish()
    })
    .map(|written| written.to_vec())
  };
  let mut sizes = SizeCx::new(&context);
  <Vec<Vec<T>> as Encode<Groto, ListMarker<ListMarker<M>>>>::encoded_len(&lists, &mut sizes);
  [
    WriteCx::after(sizes).and_then(write),
    write(WriteCx::new(&context)),
  ]
}

/// Writes one byte, and says that it is `self.0`.
struct Misstated(usize);

impl Encode<Groto, Number> for Misstated {
  fn encoded_len(&self, _: &mut SizeCx<'_, Groto>) -> usize {
    self.0
  }

  fn encode(&self, out: &mut Out<'_>, _: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
    out.put(&[7])
  }
}

#[test]
fn a_wrong_size() {
  for size in [0, 2] {
    let [after, alone] = in_lists::<Number, _>(Misstated(size));
    assert_eq!(after, Err(EncodeError::SizeMismatch));
    // Here nobody asked for the size.
    assert_eq!(alone.unwrap(), [0x04, 0x01, 0x02, 0x01, 7]);
  }
  let [after, _] = in_lists::<Number, _>(Misstated(1));
  assert_eq!(after.unwrap(), [0x04, 0x01, 0x02, 0x01, 7]);
}

/// Grows once somebody has asked for its size.
struct Growing(Cell<u32>);

impl Encode<Groto, Number> for Growing {
  fn encoded_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize {
    let number = self.0.replace(300);
    <u32 as Encode<Groto, Number>>::encoded_len(&number, cx)
  }

  fn encode(&self, out: &mut Out<'_>, cx: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
    <u32 as Encode<Groto, Number>>::encode(&self.0.get(), out, cx)
  }
}

#[test]
fn a_value_that_changes_between_the_passes() {
  let [after, _] = in_lists::<Number, _>(Growing(Cell::new(1)));
  assert_eq!(after, Err(EncodeError::SizeMismatch));
}

/// An empty list. It keeps its length in one of the passes alone.
struct HalfMeasured {
  in_the_first: bool,
}

impl Encode<Groto, Number> for HalfMeasured {
  fn encoded_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize {
    if self.in_the_first {
      cx.delimited(|_| 1)
    } else {
      2
    }
  }

  fn encode(&self, out: &mut Out<'_>, cx: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
    if self.in_the_first {
      out.put(&[1, 0])
    } else {
      cx.delimited(out, |out, _| out.put(&[0]))
    }
  }
}

#[test]
fn a_length_that_one_pass_does_not_know() {
  for in_the_first in [true, false] {
    let [after, alone] = in_lists::<Number, _>(HalfMeasured { in_the_first });
    assert_eq!(after, Err(EncodeError::SizeMismatch));
    assert_eq!(alone.unwrap(), [0x05, 0x01, 0x03, 0x01, 0x01, 0x00]);
  }
}

type Items = [Option<u32>];

/// A list that is another one each time that somebody walks it.
#[derive(Clone, Copy)]
struct Shifting<'e> {
  /// What the walk sees that writes the elements, and the one of the first pass.
  written: &'e Items,
  /// What each walk sees that comes before it in the second pass.
  before: [&'e Items; 2],
}

struct Walk<'e> {
  list: Shifting<'e>,
  clones: Cell<usize>,
  items: slice::Iter<'e, Option<u32>>,
}

impl Clone for Walk<'_> {
  fn clone(&self) -> Self {
    let turn = self.clones.get();
    self.clones.set(turn + 1);
    Self {
      list: self.list,
      clones: Cell::new(0),
      items: self.list.before[turn.min(1)].iter(),
    }
  }
}

impl<'e> Iterator for Walk<'e> {
  type Item = &'e Option<u32>;

  fn next(&mut self) -> Option<&'e Option<u32>> {
    self.items.next()
  }
}

impl<'e> Shifting<'e> {
  fn walk(&self) -> Walk<'e> {
    Walk {
      list: *self,
      clones: Cell::new(0),
      items: self.written.iter(),
    }
  }
}

impl Encode<Groto, ListMarker<NullMarker<Number>>> for Shifting<'_> {
  fn encoded_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize {
    Groto::list_len::<NullMarker<Number>, Option<u32>, _, _>(self.walk(), &Whole, cx)
  }

  fn encode(&self, out: &mut Out<'_>, cx: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
    Groto::write_list::<NullMarker<Number>, Option<u32>, _, _>(self.walk(), &Whole, out, cx)
  }
}

/// Fewer elements in as many bytes, so that the count alone can tell.
#[test]
fn fewer_elements_than_before() {
  let two: &Items = &[Some(1), Some(1)];
  let list = Shifting {
    written: &[Some(300)],
    before: [two, two],
  };
  for result in in_lists::<ListMarker<NullMarker<Number>>, _>(list) {
    assert_eq!(result, Err(EncodeError::SizeMismatch));
  }
}

/// The bitmap has room for eight, and then there are nine.
#[test]
fn more_elements_than_before() {
  let mut nine = [Some(1); 9];
  nine[0] = None;
  let list = Shifting {
    written: &nine,
    before: [&nine[..8], &nine],
  };
  for result in in_lists::<ListMarker<NullMarker<Number>>, _>(list) {
    assert_eq!(result, Err(EncodeError::SizeMismatch));
  }
}

type Entry = (u32, Option<u32>);

/// The entries of a map that is another one each time that somebody clones the walk.
struct MapWalk<'e> {
  /// What each clone sees, in turn.
  before: [&'e [Entry]; 3],
  clones: Cell<usize>,
  entries: slice::Iter<'e, Entry>,
}

impl Clone for MapWalk<'_> {
  fn clone(&self) -> Self {
    let turn = self.clones.get();
    self.clones.set(turn + 1);
    Self {
      before: self.before,
      clones: Cell::new(0),
      entries: self.before[turn].iter(),
    }
  }
}

impl<'e> Iterator for MapWalk<'e> {
  type Item = (&'e u32, &'e Option<u32>);

  fn next(&mut self) -> Option<Self::Item> {
    self.entries.next().map(|entry| (&entry.0, &entry.1))
  }
}

fn write_walk<'e>(before: [&'e [Entry]; 3], values: &'e [Entry]) -> Result<Vec<u8>, EncodeError> {
  let walk = MapWalk {
    before,
    clones: Cell::new(0),
    entries: values.iter(),
  };
  let context = Context::default();
  let mut memory = [0; 256];
  Out::fill(&mut memory[..], |out| {
    let cx = &mut WriteCx::new(&context);
    Groto::write_map::<Number, NullMarker<Number>, _, _, _, _>(walk, &Whole, out, cx)
  })
  .map(|written| written.to_vec())
}

/// A map is walked for its count, its keys, its bitmap and its values. The count tells behind each
/// column.
#[test]
fn a_map_that_changes_between_the_walks() {
  let one: &[Entry] = &[(1, None)];
  let two: &[Entry] = &[(1, None), (2, Some(3))];
  let nine: &[Entry] = &[(1, Some(3)); 9];
  let right = write_walk([two; 3], two);
  assert_eq!(right.unwrap(), [0x06, 0x05, 1, 2, 0b10, 0, 3]);
  for (before, values) in [
    ([two, one, two], two),
    ([one, two, one], one),
    ([two; 3], one),
    ([one; 3], two),
    // The bitmap has room for eight.
    ([two, two, nine], nine),
  ] {
    assert_eq!(write_walk(before, values), Err(EncodeError::SizeMismatch));
  }
}

/// Writes one byte, and leaves a writer behind that has written as much as the one that it was given,
/// over other memory.
struct Replacing;

impl Encode<Groto, Number> for Replacing {
  fn encoded_len(&self, _: &mut SizeCx<'_, Groto>) -> usize {
    1
  }

  fn encode(&self, out: &mut Out<'_>, _: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
    let mark = out.mark();
    out.put_with(mark + 16, |_| {})?;
    let memory = mem::replace(out, Out::new(&mut [])).finish();
    *out = Out::new(&mut memory[1..]);
    out.put_with(mark + 1, |_| {})
  }
}

#[test]
fn another_writer() {
  for result in in_lists::<Number, _>(Replacing) {
    assert_eq!(result, Err(EncodeError::WriterReplaced));
  }
}
