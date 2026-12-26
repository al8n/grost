// The tests have `std` in every build, also where the crate has none.
#[cfg(not(feature = "std"))]
extern crate std;

use super::*;

#[test]
fn the_defaults() {
  let limits = Limits::default();
  assert_eq!(limits, Limits::DEFAULT);
  assert_eq!(limits.depth(), 100);
  assert_eq!(limits.element_memory(), 33_554_432);
  assert_eq!(limits.unknown_fields(), 1_000_000);
}

#[test]
fn each_limit_is_set_alone() {
  let limits = Limits::DEFAULT.with_depth(1);
  assert_eq!(limits.depth(), 1);
  assert_eq!(limits.with_depth(100), Limits::DEFAULT);
  let limits = Limits::DEFAULT.with_element_memory(2);
  assert_eq!(limits.element_memory(), 2);
  assert_eq!(limits.with_element_memory(33_554_432), Limits::DEFAULT);
  let limits = Limits::DEFAULT.with_unknown_fields(3);
  assert_eq!(limits.unknown_fields(), 3);
  assert_eq!(limits.with_unknown_fields(1_000_000), Limits::DEFAULT);
}

#[test]
fn elements() {
  let refused = |offset| Err(DecodeError::new(DecodeErrorKind::MemoryLimit, offset));
  let mut budget = Budget::new(Limits::DEFAULT.with_element_memory(100));
  assert_eq!(budget.charge_elements(10, 4, 0), Ok(()));

  let before = budget.clone();
  assert_eq!(budget.charge_elements(61, 1, 5), refused(5));
  assert_eq!(budget.charge_elements(usize::MAX, 2, 6), refused(6));
  // This product would wrap to 0.
  assert_eq!(budget.charge_elements(usize::MAX / 2 + 1, 2, 7), refused(7));
  assert_eq!(budget, before);

  assert_eq!(budget.charge_elements(15, 4, 0), Ok(()));
  assert_eq!(budget.charge_elements(1, 1, 8), refused(8));
  assert_eq!(budget.charge_elements(0, 4, 0), Ok(()));
}

#[test]
fn growth() {
  let refused = Err(CompleteError::MemoryLimit);
  let mut budget = Budget::new(Limits::DEFAULT.with_element_memory(100));
  assert_eq!(budget.charge_growth::<u8, [u8; 9]>(10), Ok(()));

  let before = budget.clone();
  assert_eq!(budget.charge_growth::<(), [u8; 3]>(7), refused);
  // This product would wrap to 0.
  assert_eq!(budget.charge_growth::<(), u16>(usize::MAX / 2 + 1), refused);
  // What is no larger costs nothing, however many there are.
  assert_eq!(budget.charge_growth::<u16, u16>(usize::MAX), Ok(()));
  assert_eq!(budget.charge_growth::<u16, u8>(usize::MAX), Ok(()));
  assert_eq!(budget, before);

  assert_eq!(budget.charge_growth::<(), u16>(10), Ok(()));
  assert_eq!(budget.charge_growth::<(), u8>(1), refused);
  assert_eq!(Budget::default(), Budget::new(Limits::DEFAULT));
}

#[test]
fn unknown_fields() {
  let refused = |offset| Err(DecodeError::new(DecodeErrorKind::UnknownFieldLimit, offset));
  let mut budget = Budget::new(Limits::DEFAULT.with_unknown_fields(3));
  assert_eq!(budget.charge_unknown(1, 0), Ok(()));

  let before = budget.clone();
  assert_eq!(budget.charge_unknown(3, 5), refused(5));
  assert_eq!(budget.charge_unknown(u32::MAX, 6), refused(6));
  assert_eq!(budget, before);

  assert_eq!(budget.charge_unknown(2, 0), Ok(()));
  assert_eq!(budget.charge_unknown(1, 7), refused(7));
}

#[test]
fn depth() {
  let refused = |offset| Err(DecodeError::new(DecodeErrorKind::DepthLimit, offset));
  let mut budget = Budget::new(Limits::DEFAULT);
  for offset in 0..100 {
    assert_eq!(budget.enter::<u8>(offset), Ok(()));
  }
  let before = budget.clone();
  assert_eq!(budget.enter::<u8>(100), refused(100));
  assert_eq!(budget, before);

  budget.leave::<u8>();
  assert_eq!(budget.enter::<u8>(101), Ok(()));
  assert_eq!(budget.enter::<u8>(102), refused(102));

  for _ in 0..100 {
    budget.leave::<u8>();
  }
  assert_eq!(budget, Budget::new(Limits::DEFAULT));
}

/// A message counts by what it takes: one level for each KiB, rounded up, and one at least.
#[test]
fn levels_of_a_type() {
  assert_eq!(levels::<()>(), 1);
  assert_eq!(levels::<[u8; 1 << 10]>(), 1);
  assert_eq!(levels::<[u8; (1 << 10) + 1]>(), 2);
  assert_eq!(levels::<[u8; 5 << 9]>(), 3);

  let mut budget = Budget::new(Limits::DEFAULT.with_depth(5));
  assert_eq!(budget.enter::<[u8; 5 << 9]>(0), Ok(()));
  let before = budget.clone();
  assert_eq!(
    budget.enter::<[u8; 5 << 9]>(7),
    Err(DecodeError::new(DecodeErrorKind::DepthLimit, 7))
  );
  assert_eq!(budget, before);
  assert_eq!(budget.enter::<[u8; 2 << 10]>(0), Ok(()));
  budget.leave::<[u8; 2 << 10]>();
  budget.leave::<[u8; 5 << 9]>();
  assert_eq!(budget, Budget::new(Limits::DEFAULT.with_depth(5)));
}

/// A list that grows takes each of its rooms before it makes it: four elements, twice as many each
/// time, and no more than the limit allows.
#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn rooms() {
  use std::vec::Vec;

  let mut budget = Budget::new(Limits::DEFAULT.with_element_memory(80));
  let mut list = Vec::new();
  let mut capacities = Vec::new();
  for element in 0..20_u32 {
    budget.make_room(&mut list, 1, 7).unwrap();
    list.push(element);
    if capacities.last() != Some(&list.capacity()) {
      capacities.push(list.capacity());
    }
  }
  assert_eq!(capacities, [4, 8, 16, 20]);
  let refused = DecodeError::new(DecodeErrorKind::MemoryLimit, 7);
  assert_eq!(budget.make_room(&mut list, 1, 7), Err(refused));
  assert_eq!(list.capacity(), 20);

  // Of elements of more than a kilobyte there is room for one at first.
  let mut list = Vec::<[u8; 2_000]>::new();
  Budget::default().make_room(&mut list, 1, 0).unwrap();
  assert_eq!(list.capacity(), 1);
}

/// More elements than any list has. The limit says so first, and where it has room for everything,
/// or where they cost nothing, the list does.
#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn a_room_that_no_list_has() {
  use std::{vec, vec::Vec};

  let limit = Err(DecodeError::new(DecodeErrorKind::MemoryLimit, 7));
  let memory = Err(DecodeError::new(DecodeErrorKind::OutOfMemory, 7));
  let mut unlimited = Budget::new(Limits::DEFAULT.with_element_memory(usize::MAX));

  let mut list = Vec::<u8>::new();
  let made = Budget::default().make_room(&mut list, usize::MAX, 7);
  assert_eq!(made, limit);
  assert_eq!(unlimited.make_room(&mut list, usize::MAX, 7), memory);
  assert_eq!(unlimited.make_room(&mut vec![0_u16], usize::MAX, 7), limit);
  assert_eq!(list.capacity(), 0);

  let mut list = vec![()];
  assert_eq!(Budget::default().make_room(&mut list, 1_000, 7), Ok(()));
  let made = Budget::default().make_room(&mut list, usize::MAX, 7);
  assert_eq!(made, memory);
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn header_and_items_pads_and_checks_overflow() {
  type Header = ([usize; 2], ());
  let word = size_of::<usize>();

  assert_eq!(header_and_items::<(), u8>(0, 0), Ok(0));
  assert_eq!(header_and_items::<(), u8>(5, 0), Ok(5));
  assert_eq!(header_and_items::<Header, u8>(0, 0), Ok(2 * word));
  assert_eq!(header_and_items::<Header, u8>(1, 0), Ok(3 * word));
  assert_eq!(header_and_items::<Header, u8>(word, 0), Ok(3 * word));
  assert_eq!(header_and_items::<Header, u8>(word + 1, 0), Ok(4 * word));
  assert_eq!(
    header_and_items::<Header, u8>(usize::MAX, 9),
    Err(DecodeError::new(DecodeErrorKind::MemoryLimit, 9))
  );
  assert_eq!(
    header_and_items::<Header, u8>(isize::MAX as usize, 9),
    Err(DecodeError::new(DecodeErrorKind::MemoryLimit, 9))
  );
}
