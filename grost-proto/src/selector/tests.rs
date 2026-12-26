#[cfg(not(feature = "std"))]
extern crate std;

use std::{format, hash::DefaultHasher};

use core::hash::Hasher;

use super::*;

crate::message_selector! {
  /// Of a message with two fields.
  InnerSelector [] InnerIndex 1 {
    x want_x set_x: () = X 0,
    y want_y set_y: () = Y 1,
  }
}

crate::message_selector! {
  /// Of a message with three fields, the third of which is a message. The tags of the places 2 and 3
  /// are gone.
  OuterSelector [] OuterIndex 1 {
    contains want_contains set_contains: () = Contains 0,
    r#type want_type set_type: () = Type 1,
    inner want_inner set_inner: InnerSelector = Inner 4,
  }
}

crate::message_selector! {
  /// Of a message without memory, held in place inside its holder.
  inside PriceSelector [] PriceIndex 1 {
    mantissa want_mantissa set_mantissa: () = Mantissa 0,
    exponent want_exponent set_exponent: () = Exponent 1,
  }
}

crate::message_selector! {
  /// Of a message without memory, holding two others in place.
  inside LegSelector [] LegIndex 1 {
    bid want_bid set_bid: PriceSelector = Bid 0,
    ask want_ask set_ask: PriceSelector = Ask 1,
  }
}

crate::message_selector! {
  /// Of a message with a type parameter.
  PageSelector [S; A] PageIndex 1 {
    items want_items set_items set_items_in: S = Items 0,
    first want_first set_first set_first_in: S = First 1,
  }
}

crate::message_selector! {
  /// Of a message with a type parameter that no field of the selector names.
  TagsSelector [S] TagsIndex 1 {
    all want_all set_all: () = All 0,
  }
}

crate::message_selector! {
  /// Of a message with two type parameters.
  EitherSelector [S, R] EitherIndex 1 {
    right want_right set_right: R = Right 0,
    left want_left set_left: S = Left 1,
  }
}

crate::message_selector! {
  /// Of a message without fields.
  EmptySelector [] EmptyIndex 1 {}
}

crate::message_selector! {
  /// Of a message with nine places, of which it has the last.
  WideSelector [] WideIndex 2 {
    last want_last set_last: () = Last 8,
  }
}

const X: InnerSelector = InnerSelector::of(&[InnerIndex::X]);
const Y: InnerSelector = InnerSelector::of(&[InnerIndex::Y]);
const EVERY_FIELD: OuterSelector =
  OuterSelector::of(&[OuterIndex::Contains, OuterIndex::Type, OuterIndex::Inner]);

fn hash(value: &impl Hash) -> u64 {
  let mut hasher = DefaultHasher::new();
  value.hash(&mut hasher);
  hasher.finish()
}

#[track_caller]
fn one_value<S: Selector>(a: &S, b: &S) {
  assert_eq!(a, b);
  assert_eq!(hash(a), hash(b));
}

/// One selection is one value, whichever way it was made.
#[test]
fn every_road_keeps_one_value() {
  let first = OuterSelector::of(&[OuterIndex::Contains]);
  let both = OuterSelector::of(&[OuterIndex::Contains, OuterIndex::Inner]);

  let mut sel = first.clone();
  sel.set_inner(InnerSelector::ALL).unwrap();
  one_value(&sel, &both);
  sel.set_inner(X).unwrap();
  assert_eq!(sel.want_inner(), Want::Part(&X));
  sel.set_inner(InnerSelector::NONE).unwrap();
  one_value(&sel, &first);
  sel.set_inner(X).unwrap();
  sel.remove(OuterIndex::Inner);
  one_value(&sel, &first);
  assert_eq!(sel.want_inner(), Want::None);
  sel.set_inner(X).unwrap();
  sel.insert(OuterIndex::Inner);
  one_value(&sel, &both);
  assert_eq!(sel.want_inner(), Want::All);

  sel.set_contains(()).unwrap();
  one_value(&sel, &both);

  // Two halves, and a half with the whole.
  let (mut one, mut other) = (first.clone(), OuterSelector::NONE);
  one.set_inner(X).unwrap();
  other.set_inner(Y).unwrap();
  one.merge(other.clone());
  let mut merged = first.clone();
  merged
    .set_inner(InnerSelector::of(&[InnerIndex::Y, InnerIndex::X]))
    .unwrap();
  one_value(&one, &merged);
  one.merge(OuterSelector::of(&[OuterIndex::Inner]));
  one_value(&one, &both);
  one.merge(other);
  one_value(&one, &both);
  one.merge(OuterSelector::ALL);
  one_value(&one, &OuterSelector::ALL);
}

/// *Everything* takes in what a later version adds, and every field by its name does not.
#[test]
fn everything_is_more_than_every_field() {
  assert_ne!(EVERY_FIELD, OuterSelector::ALL);
  assert!(OuterSelector::ALL.is_all() && !EVERY_FIELD.is_all());
  assert!(EVERY_FIELD.is_subset_of(&OuterSelector::ALL));
  assert!(!OuterSelector::ALL.is_subset_of(&EVERY_FIELD));

  let mut sel = OuterSelector::ALL;
  sel.insert(OuterIndex::Type);
  one_value(&sel, &OuterSelector::ALL);
  sel.remove(OuterIndex::Type);
  assert!(!sel.contains(OuterIndex::Type) && sel.contains(OuterIndex::Inner));
  sel.insert(OuterIndex::Type);
  one_value(&sel, &EVERY_FIELD);

  let mut sel = OuterSelector::ALL;
  sel.set_inner(X).unwrap();
  assert!(sel.contains(OuterIndex::Contains) && !sel.is_all());
  assert_eq!(sel.want_inner(), Want::Part(&X));

  // One bit is past the last place, whatever that is.
  let last = WideSelector::of(&[WideIndex::Last]);
  assert_ne!(last, WideSelector::ALL);
  assert!(last.contains(WideIndex::Last));
}

/// Which of the four leaves a selection wants.
fn leaves(sel: &OuterSelector) -> [bool; 4] {
  let inner = |field| match sel.want_inner() {
    Want::None => false,
    Want::All => true,
    Want::Part(part) => part.contains(field),
  };
  [
    sel.contains(OuterIndex::Contains),
    sel.contains(OuterIndex::Type),
    inner(InnerIndex::X),
    inner(InnerIndex::Y),
  ]
}

/// Of each leaf exactly one of a selection and its flip wants it, and no flip is everything.
#[test]
fn flipped() {
  let parts = [
    InnerSelector::NONE,
    X,
    Y,
    InnerSelector::of(&[InnerIndex::X, InnerIndex::Y]),
    InnerSelector::ALL,
  ];
  let flip = |sel: &OuterSelector| {
    let mut flipped = sel.clone();
    flipped.flip();
    flipped
  };
  for part in parts {
    for bits in 0..4 {
      let mut sel = OuterSelector::NONE;
      sel.set_inner(part.clone()).unwrap();
      if bits & 1 == 1 {
        sel.insert(OuterIndex::Contains);
      }
      if bits & 2 == 2 {
        sel.insert(OuterIndex::Type);
      }
      let flipped = flip(&sel);
      let want = leaves(&sel).map(|wanted| !wanted);
      assert_eq!(leaves(&flipped), want, "{sel:?}");
      assert!(!flipped.is_all(), "{sel:?}");
      assert!(!matches!(flipped.want_inner(), Want::Part(part) if part.is_none() || part.is_all()));
    }
  }
  one_value(&flip(&OuterSelector::ALL), &OuterSelector::NONE);
  one_value(&flip(&OuterSelector::NONE), &EVERY_FIELD);
  one_value(&flip(&EVERY_FIELD), &OuterSelector::NONE);
}

#[test]
fn a_part_of_a_selection() {
  let mut sel = OuterSelector::NONE;
  sel.set_inner(X).unwrap();
  assert!(sel.is_subset_of(&EVERY_FIELD) && !EVERY_FIELD.is_subset_of(&sel));
  assert!(OuterSelector::NONE.is_subset_of(&sel));
  let mut other = OuterSelector::NONE;
  other.set_inner(Y).unwrap();
  assert!(!sel.is_subset_of(&other));
  assert!(sel.is_subset_of(&sel));
}

#[test]
fn through() {
  let through = |want: Want<'_, InnerSelector>| want.through(Clone::clone);
  assert_eq!(through(Want::Part(&X)), Some(X));
  assert_eq!(through(Want::All), Some(InnerSelector::ALL));
  assert_eq!(through(Want::None), None);
}

#[test]
fn names() {
  let mut sel = OuterSelector::of(&[OuterIndex::Type]);
  sel.set_inner(Y).unwrap();
  assert_eq!(format!("{sel:?}"), "{type, inner: {y}}");
  assert_eq!(format!("{:?}", OuterSelector::NONE), "{}");
  assert_eq!(format!("{:?}", OuterSelector::ALL), "everything");
  assert_eq!(format!("{EVERY_FIELD:?}"), "{contains, type, inner}");
}

#[test]
fn a_message_without_fields() {
  let mut sel = EmptySelector::NONE;
  assert!(sel.is_none() && !sel.is_all());
  sel.flip();
  one_value(&sel, &EmptySelector::NONE);
  sel.merge(EmptySelector::ALL);
  one_value(&sel, &EmptySelector::ALL);
  assert_ne!(EmptySelector::of(&[]), EmptySelector::ALL);
  sel.flip();
  assert!(sel.is_none());
}

#[test]
fn sizes() {
  const POINTER: usize = size_of::<usize>();
  let inner = if cfg!(feature = "std") || cfg!(feature = "alloc") {
    POINTER
  } else {
    1
  };
  assert_eq!(size_of::<InnerSelector>(), 1);
  assert_eq!(size_of::<Part<InnerSelector>>(), inner);
  assert_eq!(size_of::<OuterSelector>(), 2 * inner);
  assert_eq!(size_of::<PriceSelector>(), 1);
  assert_eq!(size_of::<InPlace<PriceSelector>>(), 1);
  assert_eq!(size_of::<LegSelector>(), 3);
  assert_eq!(size_of::<PageSelector<()>>(), 1);
  assert_eq!(size_of::<PageSelector<InnerSelector>>(), 3 * inner);
  assert_eq!(size_of::<WideSelector>(), 2);
}

#[test]
fn in_place() {
  let mantissa = PriceSelector::of(&[PriceIndex::Mantissa]);
  let exponent = PriceSelector::of(&[PriceIndex::Exponent]);
  let mut leg = LegSelector::none();
  leg.set_bid(mantissa.clone()).unwrap();
  let mut other = LegSelector::none();
  other.set_bid(exponent.clone()).unwrap();
  other.set_ask(mantissa.clone()).unwrap();
  assert!(!leg.is_subset_of(&other));
  leg.merge(other);
  assert!(leg.is_subset_of(&LegSelector::ALL));
  assert!(!LegSelector::ALL.is_subset_of(&leg));
  assert_eq!(leg.want_ask(), Want::Part(&mantissa));
  assert_eq!(
    leg.want_bid(),
    Want::Part(&PriceSelector::of(&[
      PriceIndex::Mantissa,
      PriceIndex::Exponent
    ]))
  );
  leg.flip();
  assert_eq!(leg.want_bid(), Want::None);
  assert_eq!(leg.want_ask(), Want::Part(&exponent));
}

#[test]
fn a_type_parameter() {
  let mut leaf = PageSelector::<()>::NONE;
  leaf.set_items(()).unwrap();
  assert_eq!(leaf, PageSelector::of(&[PageIndex::Items]));
  let mut page = PageSelector::<InnerSelector>::NONE;
  page.set_first(Y).unwrap();
  assert_eq!(page.want_first(), Want::Part(&Y));
  assert_eq!(page.want_items(), Want::None);
}

#[test]
fn a_parameter_that_no_field_names() {
  let mut tags = TagsSelector::<InnerSelector>::NONE;
  tags.insert(TagsIndex::All);
  assert_eq!(tags, TagsSelector::of(&[TagsIndex::All]));
  assert_eq!(size_of::<TagsSelector<InnerSelector>>(), 1);

  let mut either = EitherSelector::<InnerSelector, ()>::NONE;
  either.set_left(X).unwrap();
  either.set_right(()).unwrap();
  assert_eq!(format!("{either:?}"), "{right, left: {x}}");
}

/// The places of a set, over the bytes that it has.
#[test]
fn a_set_of_places() {
  let set = Places::<3>::of(&[0, 7, 8, 21]);
  assert!(set.iter().eq([0, 7, 8, 21]));
  assert!(set.has(8) && !set.has(9));
  assert!(set.without(8).iter().eq([0, 7, 21]));
  assert_eq!(set.without(8).or(Places::of(&[8])), set);
  assert!(Places::<3>::NONE.is_none() && !set.is_none());
  assert!(Places::<3>::ALL.is_all() && !set.is_all());
  assert_eq!(format!("{set:?}"), "{0, 7, 8, 21}");
  assert!(OuterIndex::Inner.place() == 4 && u32::from(WideIndex::Last) == 8);
  assert_eq!(OuterIndex::at(4), Some(OuterIndex::Inner));
  assert_eq!((OuterIndex::at(2), EmptyIndex::at(0)), (None, None));
}

/// A message that contains itself. That needs a heap.
#[cfg(any(feature = "std", feature = "alloc"))]
mod recursive {
  use super::*;

  crate::message_selector! {
    /// Of a message that contains itself, and has a type parameter.
    TreeSelector [S; A] TreeIndex 1 {
      value want_value set_value set_value_in: S = Value 0,
      kids want_kids set_kids set_kids_in: TreeSelector<S, A> = Kids 1,
    }
  }

  #[test]
  fn a_tree() {
    let value = TreeSelector::<()>::of(&[TreeIndex::Value]);
    let mut kid = TreeSelector::NONE;
    kid.set_kids(value.clone()).unwrap();
    let mut tree = TreeSelector::NONE;
    tree.set_kids(kid.clone()).unwrap();
    tree.merge(kid.clone());
    assert_eq!(format!("{tree:?}"), "{kids: {value, kids: {value}}}");
    assert!(kid.is_subset_of(&tree) && !tree.is_subset_of(&kid));
    tree.flip();
    assert_eq!(format!("{tree:?}"), "{value, kids: {kids: {kids}}}");
  }
}
