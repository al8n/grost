use crate::Places;

/// Each of these is made when the program is compiled.
const FEW: Places<1> = Places::of(&[1, 2]);
const MANY: Places<17> = Places::of(&[0, 7, 8, 64, 129]);

#[test]
fn a_set() {
  assert_eq!((size_of::<Places<1>>(), size_of::<Places<17>>()), (1, 17));
  assert!(FEW.has(1) && !FEW.has(0) && !FEW.is_nothing() && !FEW.is_everything());
  assert_eq!(FEW.with(4).without(1), Places::of(&[2, 4]));
  assert_eq!(FEW.or(Places::of(&[0])), Places::of(&[0, 1, 2]));
  assert_eq!(FEW.without(1).without(2), Places::NOTHING);
  assert_eq!(MANY.iter().collect::<Vec<_>>(), [0, 7, 8, 64, 129]);
  assert_eq!(MANY.or(Places::of(&[128])).iter().count(), 6);
  assert_eq!(format!("{FEW:?} {MANY:?}"), "{1, 2} {0, 7, 8, 64, 129}");
}

/// Every place, each by its bit, is less than everything.
#[test]
fn everything_is_more_than_every_place() {
  let every = Places::<1>::of(&[0, 1, 2, 3, 4, 5, 6]);
  assert!(!every.is_everything() && Places::<1>::EVERYTHING.is_everything());
  assert_ne!(every, Places::EVERYTHING);
  assert_eq!(every.or(Places::EVERYTHING), Places::EVERYTHING);
  assert!(Places::<17>::EVERYTHING.has(129));
  assert_eq!(format!("{:?}", Places::<17>::EVERYTHING), "everything");
}

/// What is counted has to give the right answers too.
#[test]
fn as_bools_say() {
  use crate::kept::*;
  let sets: [&[u32]; 5] = [&[], &[0], &[1, 2], &[0, 3, 4], &[0, 1, 2, 3, 4]];
  for a in sets {
    let (mut bits, mut bools) = (Places::<1>::of(a), [false; 5]);
    a.iter().for_each(|place| bools[*place as usize] = true);
    assert_eq!(bits_5_nothing(&bits), bools_5_nothing(&bools));
    assert_eq!(bits_5_second(&bits), bools_5_second(&bools));
    // Every field is not everything, and one `bool` for each cannot tell the two apart.
    assert!(!bits_5_everything(&bits) && bools_5_everything(&bools) == (a.len() == 5));
    bits_5_merge(&mut bits, &Places::of(&[3]));
    bools_5_merge(&mut bools, &[false, false, false, true, false]);
    assert!((0..5).all(|place| bits_5_has(&bits, place) == bools_5_has(&bools, place)));
  }
  let (mut bits, mut bools) = (MANY, [false; 130]);
  MANY.iter().for_each(|place| bools[place as usize] = true);
  assert!(!bits_130_nothing(&bits) && !bools_130_nothing(&bools));
  assert!(!bits_130_second(&bits) && !bools_130_second(&bools));
  assert!(!bits_130_everything(&bits) && !bools_130_everything(&bools));
  let mut more = [false; 130];
  more[100] = true;
  bits_130_merge(&mut bits, &Places::of(&[100]));
  bools_130_merge(&mut bools, &more);
  assert!((0..130).all(|place| bits_130_has(&bits, place) == bools_130_has(&bools, place)));
}
