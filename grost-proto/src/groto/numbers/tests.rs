use core::cell::Cell;
use std::{vec, vec::Vec};

#[cfg(not(feature = "std"))]
extern crate std;

use super::*;
use crate::{
  error::DecodeErrorKind::{
    LengthMismatch, NonZeroNullSlot, OverlongVarint, UnexpectedNullElement,
  },
  groto::{
    Context,
    encoding::{Fixed32, Varint},
  },
  marker::{NullMarker, ScalarMarker},
  testing::{Refusal, read, read_within, written, written_part},
};

type Fixed = ScalarMarker<u32, Fixed32>;
type Varints = ScalarMarker<u32, Varint>;

/// `[1, 300]` under each encoding.
const FIXED: &[u8] = &[0x09, 0x02, 1, 0, 0, 0, 0x2c, 0x01, 0, 0];
const VARINTS: &[u8] = &[0x04, 0x02, 0x01, 0xac, 0x02];

/// A view that was read under one encoding is written in the one that it is written under.
#[test]
fn each_encoding_from_each() {
  let views = [
    read::<ListMarker<Fixed>, Numbers<'_, u32>>(FIXED).unwrap(),
    read::<ListMarker<Varints>, Numbers<'_, u32>>(VARINTS).unwrap(),
    Numbers::from_slice(&[1, 300]),
  ];
  assert_eq!(
    views.each_ref().map(Numbers::is_indexed),
    [true, false, true]
  );
  for view in &views {
    assert_eq!(view.to_vec(), [1, 300]);
    assert_eq!(written::<ListMarker<Fixed>, _>(view), FIXED);
    assert_eq!(written::<ListMarker<Varints>, _>(view), VARINTS);
    assert_eq!(written_part::<ListMarker<Fixed>, _>(view), FIXED);
    assert_eq!(written_part::<ListMarker<Varints>, _>(view), VARINTS);
  }
  let list = vec![1_u32, 300];
  assert_eq!(written::<ListMarker<Varints>, _>(&list), VARINTS);
  assert_eq!(
    read::<ListMarker<Varints>, Vec<u32>>(VARINTS),
    Ok(vec![1, 300])
  );
}

#[test]
fn each_encoding_from_each_with_a_null() {
  const FIXED: &[u8] = &[0x0e, 0x07, 0b101, 1, 0, 0, 0, 0, 0, 0, 0, 0x2c, 0x01, 0, 0];
  const VARINTS: &[u8] = &[0x06, 0x07, 0b101, 0x01, 0x00, 0xac, 0x02];
  let list = [Some(1), None, Some(300)];
  let views = [
    read::<ListMarker<NullMarker<Fixed>>, Numbers<'_, Option<u32>>>(FIXED).unwrap(),
    read::<ListMarker<NullMarker<Varints>>, Numbers<'_, Option<u32>>>(VARINTS).unwrap(),
    Numbers::from_slice(&list),
  ];
  for view in &views {
    assert_eq!(view.to_vec(), list);
    assert_eq!(written::<ListMarker<NullMarker<Fixed>>, _>(view), FIXED);
    assert_eq!(written::<ListMarker<NullMarker<Varints>>, _>(view), VARINTS);
  }
}

#[test]
fn varints_that_are_refused() {
  for (bytes, refusal) in [
    (&[0x03, 0x01, 0x80, 0x00][..], (OverlongVarint, 2)),
    (&[0x02, 0x02, 0x01], (LengthMismatch, 1)),
    (&[0x03, 0x01, 0x01, 0x01], (LengthMismatch, 3)),
  ] {
    let view = read::<ListMarker<Varints>, Numbers<'_, u32>>(bytes);
    assert_eq!(view.err(), Some(refusal));
    let list = read::<ListMarker<Varints>, Vec<u32>>(bytes);
    assert_eq!(list, Err(refusal));
  }
}

/// A view keeps the bytes of the input, and costs nothing.
#[test]
fn a_view_is_free() {
  let input = FIXED;
  let view = read_within::<ListMarker<Fixed>, Numbers<'_, u32>>(input, 0).unwrap();
  let (_, _, values) = view.as_packed().unwrap();
  assert_eq!(values.as_ptr(), input[2..].as_ptr());
}

std::thread_local! {
  static DECODED: Cell<usize> = const { Cell::new(0) };
}

/// A number that counts how often it is decoded. `EVERY` is what it says of its patterns.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Counted<const EVERY: bool>(u32);

impl<const EVERY: bool> Number for Counted<EVERY> {
  type Raw = u32;
  const EVERY_PATTERN: bool = EVERY;

  fn from_raw(raw: u32) -> Option<Self> {
    Some(Self(raw))
  }
}

impl<'de, const EVERY: bool> Decode<'de, Groto, Fixed> for Counted<EVERY> {
  fn decode(r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    DECODED.set(DECODED.get() + 1);
    <u32 as Decode<'de, Groto, Fixed>>::decode(r, cx).map(Self)
  }

  #[inline]
  fn merge(self, r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    <Self as Decode<'de, Groto, Fixed>>::decode(r, cx)
  }
}

/// What a view of the list says, and how many numbers were decoded for it.
fn decoded<'a, M, E>(bytes: &'a [u8]) -> (Result<Numbers<'a, E>, Refusal>, usize)
where
  M: Wire<Groto>,
  E: Decode<'a, Groto, M> + NumberItem,
{
  DECODED.set(0);
  let view = read::<ListMarker<M>, Numbers<'a, E>>(bytes);
  (view, DECODED.get())
}

/// Where every pattern is a number, the size of the list says all that there is to know.
#[test]
fn a_million_numbers() {
  // 4,000,003 bytes, of which the first three are the count.
  let mut bytes = vec![0x83, 0x92, 0xf4, 0x01, 0xc0, 0x84, 0x3d];
  bytes.resize(4 + 4_000_003, 0);
  bytes[4 + 4_000_002] = 1;
  let (view, times) = decoded::<Fixed, Counted<true>>(&bytes);
  let view = view.unwrap();
  assert_eq!((view.len(), times), (1_000_000, 0));
  assert_eq!(view.get(999_999), Some(Counted(1 << 24)));

  // Otherwise each number is asked.
  let list = vec![7; 1_000];
  let bytes = written::<ListMarker<Fixed>, Vec<u32>>(&list);
  let (view, times) = decoded::<Fixed, Counted<false>>(&bytes);
  assert_eq!((view.unwrap().len(), times), (1_000, 1_000));
}

/// The nulls are looked at in both ways, and what is said of them is the same.
#[test]
fn a_view_that_looks_at_the_nulls_alone() {
  type Nullable = NullMarker<Fixed>;
  #[track_caller]
  fn both(bytes: &[u8]) -> Result<Vec<Option<u32>>, Refusal> {
    let (skips, none) = decoded::<Nullable, Option<Counted<true>>>(bytes);
    let (walks, _) = decoded::<Nullable, Option<Counted<false>>>(bytes);
    assert_eq!(none, 0);
    let skips = skips.map(|view| view.iter().map(|n| n.map(|n| n.0)).collect());
    let walks = walks.map(|view| view.iter().map(|n| n.map(|n| n.0)).collect());
    assert_eq!(skips, walks);
    walks
  }

  let mut list: Vec<Option<u32>> = (0..19).map(Some).collect();
  for null in [0, 7, 8, 18] {
    list[null] = None;
  }
  let bytes = written::<ListMarker<Nullable>, Vec<Option<u32>>>(&list);
  assert_eq!(both(&bytes), Ok(list.clone()));
  assert_eq!(both(&[0x01, 0x00]), Ok(vec![]));

  // The length, the header and three bytes of bitmap, and then four for each element.
  for (i, item) in list.iter().enumerate() {
    let mut bytes = bytes.clone();
    let slot = 5 + 4 * i;
    bytes[slot + 3] = 1;
    let refused = both(&bytes).err();
    assert_eq!(
      refused,
      item.is_none().then_some((NonZeroNullSlot, slot)),
      "element {i}"
    );
  }
}

/// A number without a null, under a marker that allows one.
#[test]
fn a_view_of_a_type_that_has_no_null() {
  let context = Context::default();
  let bytes = [0x0a, 0x05, 0x01, 7, 0, 0, 0, 0, 0, 0, 0];
  let view = <Numbers<'_, u32> as ReadList<'_, Groto, NullMarker<Fixed>, u32>>::read(
    &mut Reader::new(&bytes),
    |_, _| Ok(None),
    <u32 as Decode<'_, Groto, Fixed>>::decode,
    &mut DecodeCx::new(&context),
  );
  let refused = view.err().map(|error| (error.kind(), error.offset()));
  assert_eq!(refused, Some((UnexpectedNullElement, 7)));
}
