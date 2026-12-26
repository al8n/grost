use core::fmt::Debug;
use std::vec::Vec;

use super::*;

/// The bytes of a list of `u32`, each in four bytes.
fn le(numbers: &[u32]) -> Vec<u8> {
  numbers.iter().flat_map(|n| n.to_le_bytes()).collect()
}

/// `get`, `iter`, `to_vec` and `copy_to_slice` agree on `want`, and the iterator knows at each step
/// how many are left.
#[track_caller]
fn holds<E: NumberItem + PartialEq + Debug>(view: &Numbers<'_, E>, want: &[E]) {
  assert_eq!((view.len(), view.is_empty()), (want.len(), want.is_empty()));
  let mut iter = view.iter();
  for (i, item) in want.iter().enumerate() {
    assert_eq!(iter.len(), want.len() - i);
    assert_eq!(iter.next().as_ref(), Some(item));
    assert_eq!(view.get(i).as_ref(), Some(item));
  }
  assert_eq!((iter.len(), iter.next()), (0, None));
  assert_eq!(view.get(want.len()), None);
  assert_eq!(view.get(usize::MAX), None);
  assert_eq!(view.to_vec(), want);
  let mut copy: Vec<E> = want.iter().rev().cloned().collect();
  view.copy_to_slice(&mut copy).unwrap();
  assert_eq!(copy, want);
}

/// A signed number, and one that is another type with the same bits.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Signed(i32);

impl Number for Signed {
  type Raw = u32;
  fn from_raw(raw: u32) -> Option<Self> {
    Some(Self(raw as i32))
  }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Id(u64);

impl Number for Id {
  type Raw = u64;
  fn from_raw(raw: u64) -> Option<Self> {
    Some(Self(raw))
  }
}

/// A number that is never zero.
#[derive(Debug, Clone, Copy, PartialEq)]
struct NonZero(u32);

impl Number for NonZero {
  type Raw = u32;
  fn from_raw(raw: u32) -> Option<Self> {
    (raw != 0).then_some(Self(raw))
  }
}

const VARINT: Layout = Layout::Varint { zigzag: false };
const ZIGZAG: Layout = Layout::Varint { zigzag: true };

#[test]
fn fixed() {
  let bytes = le(&[5, 0]);
  let view = Numbers::<Option<u32>>::packed(Layout::Fixed, 2, Some(&[0b01]), &bytes);
  assert!(view.is_indexed());
  holds(&view, &[Some(5), None]);
  let bytes = le(&[1, 2, 3]);
  holds(
    &Numbers::<u32>::packed(Layout::Fixed, 3, None, &bytes),
    &[1, 2, 3],
  );
  holds(&Numbers::<u32>::packed(Layout::Fixed, 0, None, &[]), &[]);
}

#[test]
fn varint() {
  let view = Numbers::<u32>::packed(VARINT, 2, None, &[0x01, 0xac, 0x02]);
  assert!(!view.is_indexed());
  holds(&view, &[1, 300]);
  // A null has a zero in the values, whatever their form.
  let view = Numbers::<Option<u32>>::packed(VARINT, 3, Some(&[0b101]), &[0x01, 0x00, 0xac, 0x02]);
  holds(&view, &[Some(1), None, Some(300)]);
  let bytes = [0x09, 0xd8, 0x04, 0x01, 0xff, 0xff, 0xff, 0xff, 0x0f];
  holds(
    &Numbers::<Signed>::packed(ZIGZAG, 4, None, &bytes),
    &[Signed(-5), Signed(300), Signed(-1), Signed(i32::MIN)],
  );
  let bytes = [0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01];
  holds(
    &Numbers::<Id>::packed(VARINT, 1, None, &bytes),
    &[Id(u64::MAX)],
  );
  holds(
    &Numbers::<Id>::packed(ZIGZAG, 1, None, &bytes),
    &[Id(i64::MIN as u64)],
  );
}

#[test]
fn caller() {
  const OWN: Numbers<'static, u32> = Numbers::from_slice(&[7, 8]);
  assert!(OWN.is_indexed());
  holds(&OWN, &[7, 8]);
  holds(&Numbers::from_slice(&[Some(7_u32), None]), &[Some(7), None]);
}

#[test]
fn parts() {
  let bytes = le(&[5, 0, 7]);
  let view = Numbers::<Option<u32>>::packed(Layout::Fixed, 3, Some(&[0b101]), &bytes);
  let (bitmap, values) = view.parts().unwrap();
  assert_eq!(bitmap, Some(&[0b101][..]));
  holds(&values, &[5, 0, 7]);
  let view = Numbers::<Option<u32>>::packed(Layout::Fixed, 3, None, &bytes);
  assert_eq!(view.parts().unwrap().0, None);
  assert!(
    Numbers::<Option<u32>>::from_slice(&[None])
      .parts()
      .is_none()
  );
}

#[test]
fn a_newtype() {
  let bytes = [1_u64, 0].map(u64::to_le_bytes).concat();
  let varints = [1, 0];
  let whole = [Id(1), Id(0)];
  for view in [
    Numbers::packed(Layout::Fixed, 2, None, &bytes),
    Numbers::packed(VARINT, 2, None, &varints),
    Numbers::from_slice(&whole),
  ] {
    holds(&view, &whole);
  }
  let holed = [Some(Id(1)), None];
  for view in [
    Numbers::packed(Layout::Fixed, 2, Some(&[0b01]), &bytes),
    Numbers::packed(VARINT, 2, Some(&[0b01]), &varints),
    Numbers::from_slice(&holed),
  ] {
    holds(&view, &holed);
  }
}

/// Decoding refuses such a list. If one is made all the same, a zero is no number, and it moves no
/// other.
#[test]
fn a_number_that_is_refused() {
  let bytes = le(&[5, 0, 7]);
  for view in [
    Numbers::<NonZero>::packed(Layout::Fixed, 3, None, &bytes),
    Numbers::packed(VARINT, 3, None, &[5, 0, 7]),
  ] {
    assert_eq!(
      [view.get(0), view.get(1), view.get(2)],
      [Some(NonZero(5)), None, Some(NonZero(7))]
    );
    assert_eq!(view.to_vec(), [NonZero(5), NonZero(7)]);
  }
  // Under a null the zero is right.
  let view = Numbers::<Option<NonZero>>::packed(Layout::Fixed, 3, Some(&[0b101]), &bytes);
  holds(&view, &[Some(NonZero(5)), None, Some(NonZero(7))]);
}

#[test]
fn a_slice_of_another_length() {
  let view = Numbers::from_slice(&[7_u32, 8]);
  let mut out = [1; 3];
  let refused = view.copy_to_slice(&mut out).unwrap_err();
  assert_eq!((refused.expected(), refused.found()), (2, 3));
  assert_eq!(out, [1; 3]);
}
