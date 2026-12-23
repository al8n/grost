use DecodeErrorKind::{
  IntegerOverflow, InvalidUtf8, LengthMismatch, NoNullInBitmap, NonZeroBitmapPadding,
  NonZeroNullSlot, NullsInEmptyContainer, UnexpectedEnd, UnexpectedNullElement,
};
use std::{string::String, vec, vec::Vec};

use super::*;
use crate::{
  codec::Decode,
  marker::{ListMarker, NullMarker},
  shape::{Encodable, Shape},
  testing::{Refusal, borrow, read, read_within, refused, same},
};

fn text(s: &str) -> String {
  String::from(s)
}

#[test]
fn lists() {
  same::<Vec<u32>>(vec![], &[0x01, 0x00]);
  same::<Vec<Option<u32>>>(vec![], &[0x01, 0x00]);
  same(
    vec![1_u32, 2, 3],
    &[0x0d, 0x03, 1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0],
  );
  same(
    vec![Some(10_u32), None, Some(30)],
    &[0x0e, 0x07, 0x05, 10, 0, 0, 0, 0, 0, 0, 0, 30, 0, 0, 0],
  );
  same(
    vec![Some(10_u32), Some(20)],
    &[0x09, 0x04, 10, 0, 0, 0, 20, 0, 0, 0],
  );
  same::<Vec<Option<u32>>>(vec![None], &[0x06, 0x03, 0, 0, 0, 0, 0]);
  same(
    vec![Some(text("")), None, Some(text("hi"))],
    &[0x07, 0x07, 0x05, 0, 0, 2, b'h', b'i'],
  );
  same(
    vec![vec![1_u32], vec![]],
    &[0x09, 0x02, 0x05, 0x01, 1, 0, 0, 0, 0x01, 0x00],
  );
  same(
    vec![Some(vec![Some(text("a")), None]), None, Some(vec![])],
    &[
      0x0b, 0x07, 0x05, 0x05, 0x05, 0x01, 1, b'a', 0, 0, 0x01, 0x00,
    ],
  );
}

/// The bitmap at the end of a byte, and one past it.
#[test]
fn a_bitmap_of_two_bytes() {
  let texts = |count: usize| {
    let mut list = vec![Some(text("")); count - 1];
    list.push(None);
    list
  };
  same(texts(8), &[0x0a, 0x11, 0x7f, 0, 0, 0, 0, 0, 0, 0, 0]);
  same(
    texts(9),
    &[0x0c, 0x13, 0xff, 0x00, 0, 0, 0, 0, 0, 0, 0, 0, 0],
  );
}

#[test]
fn every_prefix_ends() {
  fn cut<T: Shape<Groto> + 'static>(bytes: &[u8]) {
    for end in 0..bytes.len() {
      refused::<T>(&bytes[..end]);
    }
  }

  cut::<Vec<u32>>(&[0x0d, 0x03, 1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0]);
  cut::<Vec<Option<u32>>>(&[0x0e, 0x07, 0x05, 10, 0, 0, 0, 0, 0, 0, 0, 30, 0, 0, 0]);
  cut::<Vec<Option<String>>>(&[0x07, 0x07, 0x05, 0, 0, 2, b'h', b'i']);
  cut::<Vec<Vec<u32>>>(&[0x09, 0x02, 0x05, 0x01, 1, 0, 0, 0, 0x01, 0x00]);
}

type Row = (&'static [u8], Refusal);

#[test]
fn lists_that_are_refused() {
  const NULLABLE: &[Row] = &[
    (
      &[
        0x0e, 0x07, 0x05, 10, 0, 0, 0, 0xde, 0xad, 0xbe, 0xef, 30, 0, 0, 0,
      ],
      (NonZeroNullSlot, 7),
    ),
    (&[0x06, 0x03, 0x01, 1, 0, 0, 0], (NoNullInBitmap, 2)),
    (&[0x06, 0x03, 0x02, 0, 0, 0, 0], (NonZeroBitmapPadding, 2)),
    (&[0x01, 0x01], (NullsInEmptyContainer, 1)),
    (&[0x05, 0x80, 0x80, 0x80, 0x80, 0x40], (IntegerOverflow, 1)),
    (&[0x05, 0xff, 0xff, 0xff, 0xff, 0x1f], (UnexpectedEnd, 6)),
  ];
  const PLAIN: &[Row] = &[
    (&[0x05, 0x02, 1, 0, 0, 0], (LengthMismatch, 1)),
    (&[0x05, 0xff, 0xff, 0xff, 0xff, 0x0f], (LengthMismatch, 1)),
    (&[0x05, 0x80, 0x80, 0x80, 0x80, 0x04], (LengthMismatch, 1)),
    (&[0x06, 0x01, 1, 0, 0, 0, 0], (LengthMismatch, 1)),
    (&[0x80, 0x80, 0x80, 0x80, 0x10], (IntegerOverflow, 0)),
    (&[0x04, 0x00], (UnexpectedEnd, 1)),
    (&[0x00], (UnexpectedEnd, 1)),
  ];
  const TEXTS: &[Row] = &[
    (&[0x02, 0x03, 0x00], (LengthMismatch, 1)),
    (&[0x03, 0x01, 0x00, 0x00], (LengthMismatch, 3)),
    (&[0x04, 0x02, 0x00, 0x01, 0xff], (InvalidUtf8, 4)),
    (&[0x03, 0x01, 0x05, b'a'], (UnexpectedEnd, 3)),
  ];
  for (bytes, refusal) in NULLABLE {
    assert_eq!(refused::<Vec<Option<u32>>>(bytes), *refusal);
  }
  for (bytes, refusal) in PLAIN {
    assert_eq!(refused::<Vec<u32>>(bytes), *refusal);
  }
  for (bytes, refusal) in TEXTS {
    assert_eq!(refused::<Vec<String>>(bytes), *refusal);
  }
  assert_eq!(
    refused::<Vec<Option<String>>>(&[0x04, 0x05, 0x01, 0x00, 0x01]),
    (NonZeroNullSlot, 4)
  );
  assert_eq!(
    refused::<Vec<Vec<u32>>>(&[0x03, 0x01, 0x01, 0x01]),
    (LengthMismatch, 3)
  );
}

/// The error of a list inside a list counts from the start of the whole input.
#[test]
fn an_error_deep_inside() {
  for (bytes, (kind, at)) in [
    (&[0x05, 0x02, 1, 0, 0, 0][..], (LengthMismatch, 1)),
    (&[0x01, 0x01], (LengthMismatch, 1)),
  ] {
    // `[[], bytes]`
    let mut outer = vec![bytes.len() as u8 + 3, 0x02, 0x01, 0x00];
    outer.extend_from_slice(bytes);
    assert_eq!(refused::<Vec<Vec<u32>>>(&outer), (kind, at + 4));
  }
}

/// A type without a null, under a marker that allows one.
#[test]
fn a_null_for_a_type_that_has_none() {
  type Nullable = ListMarker<NullMarker<<u32 as Encodable<Groto>>::Element>>;

  /// Reads a `u32`, and says nothing of a null.
  struct Plain;
  impl<'de, M: Wire<Groto>> Decode<'de, Groto, M> for Plain {
    fn decode(r: &mut Reader<'de>, _: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
      r.take(4).map(|_| Self)
    }

    #[inline]
    fn merge(self, r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
      <Self as Decode<'de, Groto, M>>::decode(r, cx)
    }
  }

  let bytes = [0x0a, 0x05, 0x01, 1, 0, 0, 0, 0, 0, 0, 0];
  let read = read::<Nullable, Vec<Plain>>(&bytes);
  assert_eq!(read.err(), Some((UnexpectedNullElement, 7)));
}

/// Up to 16 lengths are kept in place, and here there are 41, and then 17.
#[test]
fn forty_lists() {
  let mut bytes = vec![0xa1, 0x01, 40];
  for _ in 0..40 {
    bytes.extend_from_slice(&[0x03, 0x01, 0x01, b'x']);
  }
  same(vec![vec![text("x")]; 40], &bytes);

  type Four<T> = Vec<Vec<Vec<Vec<T>>>>;
  fn four<T>(inside: T) -> Four<T> {
    vec![vec![vec![vec![inside]]]]
  }
  let mut bytes = vec![0x05, 0x01, 7, 0, 0, 0];
  for _ in 0..16 {
    let inside = bytes;
    bytes = vec![inside.len() as u8 + 1, 0x01];
    bytes.extend_from_slice(&inside);
  }
  same(four(four(four(four(vec![7_u32])))), &bytes);
}

/// Nobody hears of a list whose head is refused, so nothing can be allocated for it.
#[test]
fn a_refused_head_begins_nothing() {
  struct Never;
  impl<'de> Elements<'de, Groto> for Never {
    fn begin(
      &mut self,
      count: Option<usize>,
      _: usize,
      _: &mut DecodeCx<'_, Groto>,
    ) -> Result<(), DecodeError> {
      panic!("a list of {count:?} began")
    }
    fn value(
      &mut self,
      _: &mut Reader<'de>,
      _: &mut DecodeCx<'_, Groto>,
    ) -> Result<(), DecodeError> {
      unreachable!()
    }
    fn null(&mut self, _: usize, _: &mut DecodeCx<'_, Groto>) -> Result<(), DecodeError> {
      unreachable!()
    }
  }

  type Element = <u32 as Encodable<Groto>>::Element;
  let context = Context::default();
  let mut cx = DecodeCx::new(&context);
  for bytes in [
    &[0x05, 0xff, 0xff, 0xff, 0xff, 0x0f][..],
    &[0x05, 0x80, 0x80, 0x80, 0x80, 0x04],
    &[0x06, 0x01, 1, 0, 0, 0, 0],
  ] {
    Groto::read_list::<Element, _>(&mut Reader::new(bytes), &mut Never, &mut cx).unwrap_err();
  }
  for bytes in [
    &[0x06, 0x03, 0x01, 1, 0, 0, 0][..],
    &[0x06, 0x03, 0x02, 0, 0, 0, 0],
    &[0x01, 0x01],
    &[0x05, 0xff, 0xff, 0xff, 0xff, 0x1f],
  ] {
    let mut r = Reader::new(bytes);
    Groto::read_list::<NullMarker<Element>, _>(&mut r, &mut Never, &mut cx).unwrap_err();
  }
}

/// The memory of a list is charged at its header, all of it at once, and exactly so much is taken.
#[test]
fn a_thousand_numbers() {
  type List = <Vec<u32> as Encodable<Groto>>::Single;
  let mut bytes = vec![0xa2, 0x1f, 0xe8, 0x07];
  bytes.resize(4_004, 0);
  assert_eq!(
    read_within::<List, Vec<u32>>(&bytes, 3_999),
    Err((DecodeErrorKind::MemoryLimit, 2))
  );
  let list = read_within::<List, Vec<u32>>(&bytes, 4_000).unwrap();
  assert_eq!((list.len(), list.capacity()), (1_000, 1_000));
  assert_eq!(borrow::<Vec<u32>>(&bytes, 0).unwrap().len(), 1_000);
}
