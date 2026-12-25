use core::cell::Cell;

use super::*;
use crate::testing::Ledger;

/// A value that counts how often it is dropped.
struct Dropped<'c>(&'c Cell<usize>);

impl Drop for Dropped<'_> {
  fn drop(&mut self) {
    self.0.set(self.0.get() + 1);
  }
}

/// Aligned to more than an allocator does by itself.
#[derive(Debug, Clone, Copy, PartialEq)]
#[repr(align(256))]
struct Wide(u8);

/// Of an alignment, and of no size.
#[derive(Debug, Clone, Copy, PartialEq)]
#[repr(align(64))]
struct Nothing;

/// One block for each value that has a size, and it goes back when the box does.
#[test]
fn a_box_of_its_own_allocator() {
  #[track_caller]
  fn stands<T: PartialEq + core::fmt::Debug + Copy>(value: T) {
    let alloc = Ledger::new();
    let boxed = boxed(value, &alloc).unwrap();
    assert_eq!(*boxed, value);
    assert!((&raw const *boxed).is_aligned());
    assert_eq!(alloc.asked(), usize::from(size_of::<T>() > 0));
    assert_eq!(alloc.holds(), size_of::<T>());
    drop(boxed);
    assert!(alloc.is_even());
  }
  stands(7_u8);
  stands([1_u8, 2, 3]);
  stands(u128::MAX);
  stands([0x55_u64; 100]);
  stands(Wide(9));
  stands(());
  stands(Nothing);
}

/// The allocator moves into the box, and gives the block that it is asked for from there.
#[test]
fn an_allocator_that_is_counted() {
  let alloc = std::rc::Rc::new(Ledger::new());
  let boxed = boxed([1_u32, 2], alloc.clone()).unwrap();
  assert_eq!((*boxed, alloc.holds()), ([1, 2], 8));
  assert_eq!(std::rc::Rc::strong_count(&alloc), 2);
  drop(boxed);
  assert!(alloc.is_even());
  assert_eq!(std::rc::Rc::strong_count(&alloc), 1);
}

/// Where there is no memory the value is dropped, once. What has no size asks nobody.
#[test]
fn no_memory() {
  let drops = Cell::new(0);
  let alloc = Ledger::granting(0);
  assert!(boxed(Dropped(&drops), &alloc).is_err());
  assert_eq!((drops.get(), alloc.asked()), (1, 1));
  assert!(boxed(Nothing, &alloc).is_ok());
  assert_eq!(alloc.asked(), 1);
  assert!(alloc.is_even());
}

/// Another value of the same layout takes the place of the first one.
#[test]
fn the_same_room() {
  let alloc = Ledger::granting(1);
  let first = boxed(7_u32, &alloc).unwrap();
  let place = (&raw const *first).addr();
  let (value, room) = Box::take(first);
  let second: Box<f32, _> = refilled(room, value as f32).unwrap();
  assert_eq!(((&raw const *second).addr(), *second), (place, 7.0));
  assert_eq!((alloc.asked(), alloc.holds()), (1, 4));
  drop(second);
  assert!(alloc.is_even());
}

/// One of another size, or of another alignment, gets a block of its own, and the first one goes
/// back.
#[test]
fn another_room() {
  #[track_caller]
  fn moves<T: Default, U: PartialEq + core::fmt::Debug + Copy>(value: U) {
    let alloc = Ledger::new();
    let (_, room) = Box::take(boxed(T::default(), &alloc).unwrap());
    let second = refilled(room, value).unwrap();
    assert_eq!(*second, value);
    let asked = usize::from(size_of::<T>() > 0) + usize::from(size_of::<U>() > 0);
    assert_eq!((alloc.asked(), alloc.holds()), (asked, size_of::<U>()));
    drop(second);
    assert!(alloc.is_even());
  }
  moves::<u64, _>(7_u32);
  moves::<u32, _>(7_u64);
  moves::<u32, _>([1_u8, 2, 3, 4]);
  moves::<(), _>(7_u8);
  moves::<u8, _>(());
  moves::<(), _>(Nothing);
}

/// Where the second block is refused, or something fails before it is asked for, everything goes
/// back.
#[test]
fn nothing_is_lost() {
  let drops = Cell::new(0);
  let alloc = Ledger::granting(1);
  let (first, room) = Box::take(boxed([Dropped(&drops), Dropped(&drops)], &alloc).unwrap());
  assert_eq!(drops.get(), 0);
  drop(first);
  assert!(refilled(room, Dropped(&drops)).is_err());
  assert_eq!((drops.get(), alloc.asked()), (3, 2));
  assert!(alloc.is_even());

  let alloc = Ledger::new();
  let failed = || -> Result<Box<u32, &Ledger>, ()> {
    let (value, room) = Box::take(boxed(7_u32, &alloc).map_err(|_| ())?);
    let value: u32 = if value == 7 { Err(()) } else { Ok(value) }?;
    refilled(room, value).map_err(|_| ())
  };
  assert!(failed().is_err());
  assert!(alloc.is_even());
}
