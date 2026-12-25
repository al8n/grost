use core::fmt::Debug;
#[cfg(target_has_atomic = "ptr")]
use std::sync::Arc;
use std::{
  borrow::Cow,
  boxed::Box,
  collections::{BTreeMap, BTreeSet},
  rc::Rc,
  string::String,
  vec,
  vec::Vec,
};

use super::*;
use crate::{
  context::Common,
  error::DecodeErrorKind,
  groto::{Context, Groto},
  limits::Limits,
  marker::{Marker, StringMarker},
  testing::{Single, borrow, read, read_within, refusals, same, written, written_part},
};

/// What an `Rc` and an `Arc` allocate beside their value.
type Counters = [usize; 2];

/// The bytes of a value of which nothing is known but how it is written.
fn bytes<T: Encodable<Groto> + ?Sized>(value: &T) -> Vec<u8> {
  let bytes = written::<Single<T>, T>(value);
  assert_eq!(written_part::<Single<T>, T>(value), bytes);
  bytes
}

/// What points to a value is written as the value is.
#[test]
fn whatever_points_to_a_value() {
  const A: &[u8] = &[1, b'a'];
  const LIST: &[u8] = &[0x06, 0x02, 1, b'a', 2, b'b', b'c'];
  assert_eq!(bytes(&String::from("a")), A);
  assert_eq!(bytes("a"), A);
  assert_eq!(bytes(&"a"), A);
  assert_eq!(bytes(&&mut "a"), A);
  assert_eq!(bytes(&Cow::Borrowed("a")), A);
  assert_eq!(bytes(&Cow::<str>::Owned(String::from("a"))), A);
  assert_eq!(bytes(&Box::<str>::from("a")), A);
  assert_eq!(bytes(&Rc::new("a")), A);
  assert_eq!(bytes(&Some("a")), A);

  assert_eq!(bytes(&vec![String::from("a"), String::from("bc")]), LIST);
  assert_eq!(bytes(&["a", "bc"][..]), LIST);
  assert_eq!(bytes(&&["a", "bc"][..]), LIST);
  assert_eq!(bytes(&vec!["a", "bc"]), LIST);
  assert_eq!(bytes(&Box::<[&str]>::from(vec!["a", "bc"])), LIST);
  #[cfg(target_has_atomic = "ptr")]
  assert_eq!(bytes(&Arc::<[&str]>::from(vec!["a", "bc"])), LIST);

  let mut number = 300_u32;
  assert_eq!(bytes(&number), [0xac, 0x02]);
  assert_eq!(bytes(&&Some(number)), [0xac, 0x02]);
  assert_eq!(bytes(&&mut number), [0xac, 0x02]);
}

#[test]
fn every_shape() {
  same(300_u32, &[0xac, 0x02]);
  same(String::from("é"), &[0x02, 0xc3, 0xa9]);
  same(String::new(), &[0x00]);
  same(Some(300_u32), &[0xac, 0x02]);
  same(Box::new(300_u32), &[0xac, 0x02]);
  same(Rc::new(String::from("a")), &[1, b'a']);
  #[cfg(target_has_atomic = "ptr")]
  same(Arc::new(vec![7_u32]), &[0x05, 0x01, 7, 0, 0, 0]);
  same(Some(Box::new(vec![7_u32])), &[0x05, 0x01, 7, 0, 0, 0]);
  same(
    vec![Some(Box::new(7_u32)), None],
    &[0x0a, 0x05, 0x01, 7, 0, 0, 0, 0, 0, 0, 0],
  );
  same::<Vec<Cow<'static, str>>>(
    vec![Cow::Borrowed("a"), Cow::Borrowed("")],
    &[0x04, 0x02, 1, b'a', 0],
  );
}

/// A `Box` around an `Option` has a null, as the `Option` has.
#[test]
fn a_null_inside_a_box() {
  same(
    vec![Box::new(Some(7_u32)), Box::new(None)],
    &[0x0a, 0x05, 0x01, 7, 0, 0, 0, 0, 0, 0, 0],
  );
}

/// Only `Option` has a null, and what points to one.
#[test]
fn a_null() {
  fn nulls<T: Shape<Groto>>() -> (bool, bool, bool) {
    let context = Context::default();
    let mut cx = DecodeCx::new(&context);
    (
      <T as Decode<'_, Groto, Single<T>>>::null(0, &mut cx)
        .unwrap()
        .is_some(),
      T::null_ref(0, &mut cx).unwrap().is_some(),
      T::null_partial_ref(0, &mut cx).unwrap().is_some(),
    )
  }
  assert_eq!(nulls::<u32>(), (false, false, false));
  assert_eq!(nulls::<String>(), (false, false, false));
  assert_eq!(nulls::<Vec<u32>>(), (false, false, false));
  assert_eq!(nulls::<Box<u32>>(), (false, false, false));
  assert_eq!(nulls::<Option<u32>>(), (true, true, true));
  assert_eq!(nulls::<Box<Option<u32>>>(), (true, true, true));
  assert_eq!(nulls::<Rc<Option<String>>>(), (true, true, true));

  let budget = &mut Budget::default();
  assert_eq!(u32::absent(budget), Ok(None));
  assert_eq!(<Vec<u32>>::absent(budget), Ok(None));
  assert_eq!(<Box<u32>>::absent(budget), Ok(None));
  assert_eq!(<Option<u32>>::absent(budget), Ok(Some(None)));
  assert_eq!(<Box<Option<u32>>>::absent(budget), Ok(Some(Box::new(None))));
}

/// A missing field costs what its pointer holds, before that is allocated.
#[test]
fn what_a_missing_field_is_charged() {
  #[track_caller]
  fn costs<T: Complete>(cost: usize) {
    let limit = |memory| Budget::new(Limits::DEFAULT.with_element_memory(memory));
    let budget = &mut limit(2 * cost);
    assert!(matches!(T::absent(budget), Ok(Some(_))));
    assert!(matches!(T::absent(budget), Ok(Some(_))));
    assert_eq!(*budget, limit(0));
    if cost > 0 {
      let refused = T::absent(&mut limit(cost - 1)).err();
      assert_eq!(refused, Some(CompleteError::MemoryLimit));
    }
  }
  let pointer = size_of::<Box<u32>>();
  let inside = size_of::<Option<u32>>();
  costs::<Option<u32>>(0);
  costs::<Option<Box<u32>>>(0);
  costs::<Box<Option<u32>>>(inside);
  let shared = size_of::<(Counters, Option<u32>)>();
  costs::<Rc<Option<u32>>>(shared);
  #[cfg(target_has_atomic = "ptr")]
  costs::<Arc<Option<u32>>>(shared);
  costs::<Box<Rc<Option<u32>>>>(pointer + shared);
}

/// A `Cow` is read as a copy, so one that is `'static` can be a field of a type that owns its data.
#[test]
fn a_cow_owns() {
  let text = "x".repeat(100);
  let read = {
    let input = bytes(&text);
    let refused = read_within::<StringMarker, Cow<'static, str>>(&input, 99);
    assert_eq!(refused, Err((DecodeErrorKind::MemoryLimit, 0)));
    read_within::<StringMarker, Cow<'static, str>>(&input, 100).unwrap()
  };
  assert!(matches!(&read, Cow::Owned(owned) if *owned == text));

  let budget = &mut Budget::default();
  let part: Cow<'static, str> = read.into_partial(budget).unwrap();
  let whole = <Cow<'static, str> as Complete>::complete(part, budget).unwrap();
  assert!(matches!(whole, Cow::Owned(_)));

  let input = bytes(&whole);
  let lent: &str = borrow::<Cow<'static, str>>(&input, 0).unwrap();
  assert_eq!(lent, text);
  same::<Cow<'static, str>>(whole, &input);
}

/// What a `&str` points to stands in the input.
#[test]
fn what_the_input_lends() {
  /// The caller picks how long the texts live, and the input lives longer.
  fn shorter<'a>() -> Vec<&'a str> {
    const INPUT: &[u8] = &[0x06, 0x02, 1, b'a', 2, b'b', b'c'];
    read::<Single<Vec<&'a str>>, Vec<&'a str>>(INPUT).unwrap()
  }
  let own = String::from("own");
  let mut texts = shorter();
  texts.push(&own);
  assert_eq!(texts, ["a", "bc", "own"]);

  let input = [0x06, 0x02, 1, b'a', 2, b'b', b'c'];
  let texts = read::<Single<Vec<&str>>, Vec<&str>>(&input).unwrap();
  assert_eq!(texts[0].as_ptr(), &raw const input[3]);
  assert_eq!(texts[1].as_ptr(), &raw const input[5]);
  let text = read::<StringMarker, &str>(&input[4..]).unwrap();
  assert_eq!(text.as_ptr(), &raw const input[5]);
}

/// `cost` bytes are enough to read `value` and to copy a borrowed one, and one less is not.
#[track_caller]
fn costs<T: Shape<Groto> + PartialEq + Debug + 'static>(value: T, borrowed: usize, cost: usize) {
  let input = bytes(&value);
  let read = |memory| read_within::<Single<T>, T>(&input, memory);
  assert_eq!(read(cost).as_ref(), Ok(&value));
  let limit = |refusal: (DecodeErrorKind, usize)| refusal.0;
  assert_eq!(
    read(cost - 1).map_err(limit),
    Err(DecodeErrorKind::MemoryLimit)
  );

  assert_eq!(borrow::<T>(&input, borrowed).err(), None);
  if let Some(less) = borrowed.checked_sub(1) {
    assert_eq!(
      borrow::<T>(&input, less).err().map(limit),
      Some(DecodeErrorKind::MemoryLimit)
    );
  }

  let lent = borrow::<T>(&input, borrowed).unwrap();
  let copy = |memory| {
    let limits = Limits::DEFAULT.with_element_memory(memory);
    let context = Context::default().with_common(Common::default().with_limits(limits));
    IntoOwnedShape::<Groto, T>::to_owned_shape(&lent, &mut DecodeCx::new(&context))
  };
  assert_eq!(copy(cost).as_ref(), Ok(&value));
  assert_eq!(
    copy(cost - 1).map_err(|error| (error.kind(), error.offset())),
    Err((DecodeErrorKind::MemoryLimit, 0))
  );
}

#[test]
fn what_is_charged() {
  let pointer = size_of::<Box<u32>>();
  costs(vec![7_u32; 1_000], 0, 4_000);
  costs(
    vec![Box::new(7_u32); 1_000],
    1_000 * (pointer + 4),
    1_000 * (pointer + 4),
  );
  costs(Rc::new(7_u32), 4, size_of::<(Counters, u32)>());
  #[cfg(target_has_atomic = "ptr")]
  costs(Arc::new(7_u8), 1, size_of::<(Counters, u8)>());
  costs(Box::<str>::from("ab"), 0, 2);
  costs(Rc::<str>::from("ab"), 0, size_of::<Counters>() + 2);
  #[cfg(target_has_atomic = "ptr")]
  costs(Arc::<str>::from("ab"), 0, size_of::<Counters>() + 2);
  costs(
    vec![Box::new(7_u64); 1_000],
    1_000 * (size_of::<Box<u64>>() + 8),
    1_000 * (size_of::<Box<u64>>() + 8),
  );
  costs(
    vec![String::from("ab"); 1_000],
    1_000 * size_of::<&str>(),
    1_000 * (size_of::<String>() + 2),
  );
}

/// A thousand nulls need `cost` bytes in both shapes that own, and `borrowed` in both that borrow.
/// With one less the last of them is refused, at its slot of `slot` bytes.
#[track_caller]
fn nulls_cost<T: Shape<Groto> + 'static>(
  null: impl Fn() -> T,
  slot: usize,
  cost: usize,
  borrowed: usize,
) {
  let list: Vec<T> = (0..1_000).map(|_| null()).collect();
  let input = bytes(&list);
  let last = Some((DecodeErrorKind::MemoryLimit, input.len() - slot));
  for (shapes, cost) in [(0..2, cost), (2..4, borrowed)] {
    let refusals = |memory| refusals::<Vec<T>>(&input, memory);
    assert_eq!(refusals(cost)[shapes.clone()], [None; 2]);
    assert_eq!(refusals(cost - 1)[shapes], [last; 2]);
  }
}

/// A null costs a bit and its slot in the input. In a pointer it takes what the pointer holds.
#[test]
fn what_a_null_is_charged() {
  let pointer = size_of::<Box<u32>>();
  let inside = size_of::<Option<u32>>();
  let boxed = 1_000 * (pointer + inside);
  nulls_cost(|| Box::new(None::<u32>), 4, boxed, boxed);
  let shared = 1_000 * (pointer + size_of::<(Counters, Option<u32>)>());
  nulls_cost(|| Rc::new(None::<u32>), 4, shared, boxed);
  let twice = 1_000 * (2 * pointer + inside);
  nulls_cost(|| Box::new(Box::new(None::<u32>)), 4, twice, twice);
  let wide = 1_000 * (size_of::<Box<u64>>() + size_of::<Option<u64>>());
  nulls_cost(|| Box::new(None::<u64>), 8, wide, wide);

  // Outside of the pointer it takes no more than its place in the list.
  let list: Vec<Option<Box<u64>>> = vec![None; 1_000];
  let input = bytes(&list);
  assert_eq!(
    refusals::<Vec<Option<Box<u64>>>>(&input, 1_000 * size_of::<Box<u64>>()),
    [None; 4]
  );
  let list: Vec<Option<Box<u32>>> = vec![None; 1_000];
  let input = bytes(&list);
  type List = Vec<Option<Box<u32>>>;
  assert_eq!(refusals::<List>(&input, 1_000 * pointer), [None; 4]);
  let header = (DecodeErrorKind::MemoryLimit, 2);
  assert_eq!(
    refusals::<List>(&input, 1_000 * pointer - 1),
    [Some(header); 4]
  );
}

/// `second` read into `first`, whole and in part.
fn merged<T>(first: T, second: &T, memory: usize) -> Result<T, (DecodeErrorKind, usize)>
where
  T: Shape<Groto> + Clone + PartialEq + Debug,
{
  let limits = Limits::DEFAULT.with_element_memory(memory);
  let context = Context::default().with_common(Common::default().with_limits(limits));
  let bytes = written::<Single<T>, T>(second);
  let refusal = |error: DecodeError| (error.kind(), error.offset());

  let whole = <T as Decode<'_, Groto, Single<T>>>::merge(
    first.clone(),
    &mut Groto::reader(&bytes),
    &mut DecodeCx::new(&context),
  )
  .map_err(refusal);
  let part = <T::Partial as PartialDecode<'_, Groto, Single<T>>>::partial_merge(
    first.into_partial(&mut Budget::default()).unwrap(),
    &mut Groto::reader(&bytes),
    &<T as Selectable>::Selector::ALL,
    &mut DecodeCx::new(&context),
  )
  .map_err(refusal)
  .map(|part| T::complete(part, &mut Budget::default()).unwrap());
  assert_eq!(whole, part);
  whole
}

/// A leaf takes the place of the one before it. A container adds up, and what stands around one hands
/// the record inward.
#[test]
fn a_second_record() {
  fn adds_up<T: Shape<Groto> + Clone + PartialEq + Debug>(first: T, second: T, both: T) {
    assert_eq!(merged(first, &second, 1 << 20), Ok(both));
  }
  fn list(items: &[u32]) -> Vec<u32> {
    items.into()
  }
  adds_up(1_u32, 2, 2);
  adds_up(String::from("a"), String::from("b"), String::from("b"));
  adds_up(Some(1_u32), Some(2), Some(2));
  adds_up(None, Some(2_u32), Some(2));
  adds_up(list(&[1]), list(&[2, 1]), list(&[1, 2, 1]));
  adds_up(Some(list(&[1])), Some(list(&[2])), Some(list(&[1, 2])));
  adds_up(None, Some(list(&[2])), Some(list(&[2])));
  adds_up(
    Box::new(list(&[1])),
    Box::new(list(&[2])),
    Box::new(list(&[1, 2])),
  );
  adds_up(
    Rc::new(list(&[1])),
    Rc::new(list(&[2])),
    Rc::new(list(&[1, 2])),
  );
  #[cfg(target_has_atomic = "ptr")]
  adds_up(
    Arc::new(list(&[1])),
    Arc::new(list(&[2])),
    Arc::new(list(&[1, 2])),
  );
  adds_up(
    BTreeSet::from([1_u32, 3]),
    BTreeSet::from([2]),
    BTreeSet::from([1, 2, 3]),
  );
  adds_up(
    BTreeMap::from([(1_u32, list(&[1]))]),
    BTreeMap::from([(2, list(&[2]))]),
    BTreeMap::from([(1, list(&[1])), (2, list(&[2]))]),
  );
}

/// What the two have in common is a repeat, as it is in one record.
#[test]
fn a_second_record_with_a_repeat() {
  let set = BTreeSet::from([1_u32]);
  let refused = merged(set.clone(), &set, 1 << 20);
  assert_eq!(refused, Err((DecodeErrorKind::DuplicateElement, 0)));
  let map = BTreeMap::from([(1_u32, 2_u32)]);
  let refused = merged(map.clone(), &map, 1 << 20);
  assert_eq!(refused, Err((DecodeErrorKind::DuplicateKey, 0)));
}

/// What the second list holds is paid for when it is read, and that pays for its room in the first.
#[test]
fn what_a_second_record_is_charged() {
  let first = vec![1_u32];
  let second = vec![2; 100];
  assert!(merged(first.clone(), &second, 400).is_ok());
  let refused = merged(first, &second, 399);
  assert_eq!(refused, Err((DecodeErrorKind::MemoryLimit, 2)));
}

#[test]
fn what_adds_up() {
  fn adds<T: Shape<Groto>>() -> bool {
    assert_eq!(
      <Single<T>>::MERGES,
      <<T as Encodable<Groto>>::Value>::MERGES
    );
    <Single<T>>::MERGES
  }
  assert!(!adds::<u32>() && !adds::<bool>() && !adds::<f64>() && !adds::<char>());
  assert!(!adds::<String>() && !adds::<Cow<'static, str>>() && !adds::<Rc<str>>());
  assert!(!adds::<Option<u32>>() && !adds::<Box<String>>() && !adds::<Option<Rc<u32>>>());
  assert!(adds::<Vec<u32>>() && adds::<Option<Box<Vec<u32>>>>());
  assert!(adds::<BTreeSet<u32>>() && adds::<BTreeMap<u32, u32>>());
}

/// A list keeps each element in its partial shapes, and on the way back.
#[test]
fn a_list_in_its_other_shapes() {
  let list = vec![Some(7_u32), None];
  let budget = &mut Budget::default();
  assert_eq!(list.clone().into_partial(budget), Ok(list.clone()));
  assert_eq!(
    list.clone().into_partial_value(budget),
    Ok(Some(list.clone()))
  );
  let whole = <Vec<Option<u32>>>::complete_value(list.clone(), budget);
  assert_eq!(whole, Ok(list));
}

/// What a list is asked to keep, each of its elements is asked to keep.
#[test]
fn a_list_asks_each_element_to_keep() {
  /// Refuses to be asked twice.
  struct Asked(bool);
  impl Keep<()> for Asked {
    fn keep(&mut self, _: &()) -> Result<(), Edited> {
      if core::mem::replace(&mut self.0, true) {
        Err(Edited)
      } else {
        Ok(())
      }
    }
  }

  let mut list = vec![Asked(false), Asked(false)];
  assert_eq!(list.keep(&()), Ok(()));
  assert!(list.iter().all(|element| element.0));
  assert_eq!(list.keep(&()), Err(Edited));
}

#[derive(Clone, Copy)]
struct Field0;

impl From<Field0> for u32 {
  fn from(_: Field0) -> u32 {
    0
  }
}

impl crate::selector::Place for Field0 {
  const PLACES: u32 = 1;
}

#[test]
fn arrays_and_vecdeque_and_slices() {
  use std::collections::VecDeque;

  use crate::{
    codec::EachRef,
    groto::{
      Reader,
      encoding::Fixed8,
      field::{list_form, read_fields},
      stream::{StreamIds, list_len, write_list},
    },
    marker::{BytesMarker, ScalarMarker},
    testing::both_ways,
  };

  // Fixed-length arrays `[T; N]` in all four shapes and under `BytesMarker`.
  same(
    [1_u32, 2, 3],
    &[0x0d, 0x03, 1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0],
  );
  same([0_u32; 0], &[0x01, 0x00]);
  same(
    [Some(7_u32), None],
    &[0x0a, 0x05, 0x01, 7, 0, 0, 0, 0, 0, 0, 0],
  );
  same(
    [String::from("a"), String::from("bc")],
    &[0x06, 0x02, 1, b'a', 2, b'b', b'c'],
  );
  same([1_u8, 2, 3], &[0x04, 0x03, 1, 2, 3]);
  assert_eq!(written::<BytesMarker, [u8; 3]>(&[1, 2, 3]), [0x03, 1, 2, 3]);
  assert_eq!(
    written_part::<BytesMarker, [u8; 3]>(&[1, 2, 3]),
    [0x03, 1, 2, 3]
  );
  assert_eq!(
    read::<BytesMarker, [u8; 3]>(&[0x03, 1, 2, 3]),
    Ok([1, 2, 3])
  );
  assert_eq!(
    read::<BytesMarker, [u8; 2]>(&[0x03, 1, 2, 3]),
    Err((DecodeErrorKind::CapacityExceeded, 0))
  );
  assert_eq!(
    read::<BytesMarker, [u8; 4]>(&[0x03, 1, 2, 3]),
    Err((DecodeErrorKind::LengthMismatch, 0))
  );

  // Too many or too few elements on `[T; N]`.
  let three = [0x0d, 0x03, 1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0];
  let one = [0x05, 0x01, 1, 0, 0, 0];
  assert_eq!(
    read::<Single<[u32; 2]>, [u32; 2]>(&three),
    Err((DecodeErrorKind::CapacityExceeded, 1))
  );
  assert_eq!(
    read::<Single<[u32; 2]>, [u32; 2]>(&one),
    Err((DecodeErrorKind::LengthMismatch, 1))
  );
  assert_eq!(
    read::<Single<[u32; 2]>, [u32; 2]>(&[0x01, 0x00]),
    Err((DecodeErrorKind::LengthMismatch, 1))
  );
  // Merging empty into `[T; N]` succeeds; non-empty returns `CapacityExceeded`.
  let empty_list = [0x01, 0x00];
  let context = Context::default();
  assert_eq!(
    <[u32; 2] as Decode<'_, Groto, Single<[u32; 2]>>>::merge(
      [1, 2],
      &mut Reader::new(&empty_list),
      &mut DecodeCx::new(&context),
    ),
    Ok([1, 2])
  );
  assert_eq!(
    <[u32; 2] as Decode<'_, Groto, Single<[u32; 2]>>>::merge(
      [1, 2],
      &mut Reader::new(&one),
      &mut DecodeCx::new(&context),
    )
    .map_err(|e| (e.kind(), e.offset())),
    Err((DecodeErrorKind::CapacityExceeded, 1))
  );
  // `IntoOwnedShape` checks length.
  let borrowed_three = borrow::<[u32; 2]>(&three, 0).unwrap();
  assert_eq!(
    IntoOwnedShape::<Groto, [u32; 2]>::to_owned_shape(
      &borrowed_three,
      &mut DecodeCx::new(&context)
    )
    .map_err(|e| (e.kind(), e.offset())),
    Err((DecodeErrorKind::CapacityExceeded, 0))
  );
  let borrowed_one = borrow::<[u32; 2]>(&one, 0).unwrap();
  assert_eq!(
    IntoOwnedShape::<Groto, [u32; 2]>::to_owned_shape(&borrowed_one, &mut DecodeCx::new(&context))
      .map_err(|e| (e.kind(), e.offset())),
    Err((DecodeErrorKind::LengthMismatch, 0))
  );

  // `VecDeque` encodes in logical order even when wrapped across two slices.
  let mut deque = VecDeque::with_capacity(4);
  deque.push_back(10_u32);
  deque.push_back(20);
  deque.push_front(5);
  deque.pop_back();
  deque.push_back(30);
  assert_eq!(
    bytes(&deque),
    [0x0d, 0x03, 5, 0, 0, 0, 10, 0, 0, 0, 30, 0, 0, 0]
  );
  let mut seen = Vec::new();
  deque
    .each(|&n| {
      seen.push(n);
      Ok::<(), ()>(())
    })
    .unwrap();
  assert_eq!(seen, [5, 10, 30]);

  // `Box<[T]>`, `Rc<[T]>`, `Arc<[T]>`: all four shapes, `BytesMarker`, `merge`, `Grow`, `Keep`.
  same(
    Box::<[u32]>::from([1_u32, 2]),
    &[0x09, 0x02, 1, 0, 0, 0, 2, 0, 0, 0],
  );
  same(
    Box::<[Option<u32>]>::from([Some(7), None]),
    &[0x0a, 0x05, 0x01, 7, 0, 0, 0, 0, 0, 0, 0],
  );
  same(
    Rc::<[u32]>::from([1_u32, 2]),
    &[0x09, 0x02, 1, 0, 0, 0, 2, 0, 0, 0],
  );
  same(
    Rc::<[String]>::from([String::from("a"), String::from("bc")]),
    &[0x06, 0x02, 1, b'a', 2, b'b', b'c'],
  );
  #[cfg(target_has_atomic = "ptr")]
  same(
    Arc::<[u32]>::from([1_u32, 2]),
    &[0x09, 0x02, 1, 0, 0, 0, 2, 0, 0, 0],
  );

  // `BytesMarker` vs `ListMarker` on slice pointers.
  let octets = [0x03, 0xde, 0xad, 0xbe];
  let list_u8 = [0x04, 0x03, 0xde, 0xad, 0xbe];
  assert_eq!(
    written::<BytesMarker, _>(&Box::<[u8]>::from([0xde, 0xad, 0xbe])),
    octets
  );
  assert_eq!(
    read::<BytesMarker, Box<[u8]>>(&octets).unwrap().as_ref(),
    &[0xde, 0xad, 0xbe]
  );
  assert_eq!(
    written::<ListMarker<ScalarMarker<u8, Fixed8>>, _>(&Box::<[u8]>::from([0xde, 0xad, 0xbe])),
    list_u8
  );
  assert_eq!(
    read::<BytesMarker, Rc<[u8]>>(&octets).unwrap().as_ref(),
    &[0xde, 0xad, 0xbe]
  );
  #[cfg(target_has_atomic = "ptr")]
  assert_eq!(
    read::<BytesMarker, Arc<[u8]>>(&octets).unwrap().as_ref(),
    &[0xde, 0xad, 0xbe]
  );

  // `merge` on `Box<[u32]>`, `Rc<[u32]>`, `Arc<[u32]>`.
  assert_eq!(
    merged(
      Box::<[u32]>::from([1]),
      &Box::<[u32]>::from([2, 3]),
      1 << 20
    ),
    Ok(Box::<[u32]>::from([1, 2, 3]))
  );
  assert_eq!(
    merged(Rc::<[u32]>::from([1]), &Rc::<[u32]>::from([2, 3]), 1 << 20),
    Ok(Rc::<[u32]>::from([1, 2, 3]))
  );
  #[cfg(target_has_atomic = "ptr")]
  assert_eq!(
    merged(
      Arc::<[u32]>::from([1]),
      &Arc::<[u32]>::from([2, 3]),
      1 << 20
    ),
    Ok(Arc::<[u32]>::from([1, 2, 3]))
  );

  // Streamed `Grow` on `Box<[u32]>` and `Rc<[u32]>`.
  let ids = StreamIds::list::<Single<u32>>(2);
  let streamed = both_ways(
    |cx| list_len::<Single<u32>, u32, _, _>(&ids, &vec![10_u32, 20, 30], &crate::codec::Whole, cx),
    |out, cx| {
      write_list::<Single<u32>, u32, _, _>(
        &ids,
        &vec![10_u32, 20, 30],
        &crate::codec::Whole,
        out,
        cx,
      )
    },
  );
  let mut box_slot: Option<Box<[u32]>> = None;
  read_fields::<1, _, _>(
    &mut Reader::new(&streamed),
    &mut DecodeCx::new(&context),
    |key| {
      list_form::<Single<u32>>(key)
        .filter(|_| key.tag() == 2)
        .map(|form| (Field0, form))
    },
    |_, record| record.list::<Single<Box<[u32]>>, Single<u32>, _, _>(&ids, &mut box_slot),
  )
  .unwrap();
  assert_eq!(box_slot.unwrap().as_ref(), &[10, 20, 30]);

  let mut rc_slot: Option<Rc<[u32]>> = None;
  read_fields::<1, _, _>(
    &mut Reader::new(&streamed),
    &mut DecodeCx::new(&context),
    |key| {
      list_form::<Single<u32>>(key)
        .filter(|_| key.tag() == 2)
        .map(|form| (Field0, form))
    },
    |_, record| record.list::<Single<Rc<[u32]>>, Single<u32>, _, _>(&ids, &mut rc_slot),
  )
  .unwrap();
  assert_eq!(rc_slot.unwrap().as_ref(), &[10, 20, 30]);

  // `Keep` on both unique and shared `Rc<[R]>`.
  #[derive(Clone)]
  struct Track(bool);
  impl Keep<()> for Track {
    fn keep(&mut self, _: &()) -> Result<(), Edited> {
      self.0 = true;
      Ok(())
    }
  }
  let mut unique = Rc::<[Track]>::from([Track(false)]);
  unique.keep(&()).unwrap();
  assert!(unique[0].0);
  let mut shared = Rc::<[Track]>::from([Track(false)]);
  let alias = Rc::clone(&shared);
  shared.keep(&()).unwrap();
  assert!(shared[0].0);
  assert!(!alias[0].0);
}

#[cfg(feature = "std")]
#[test]
fn hash_maps_and_hash_sets() {
  use core::hash::{BuildHasherDefault, Hasher};
  use std::collections::{HashMap, HashSet};

  use crate::{
    context::{DuplicateFieldPolicy, Flags},
    groto::{
      Reader,
      field::{list_form, map_form, read_fields},
      stream::{StreamIds, list_len, map_len, write_list, write_map},
    },
    testing::both_ways,
  };

  #[derive(Default)]
  struct Fnv(u64);
  impl Hasher for Fnv {
    fn finish(&self) -> u64 {
      self.0
    }
    fn write(&mut self, bytes: &[u8]) {
      for &b in bytes {
        self.0 = self.0.wrapping_mul(0x100000001b3) ^ u64::from(b);
      }
    }
  }
  type CustomBuild = BuildHasherDefault<Fnv>;

  // Empty and single-entry hash containers have a unique wire encoding.
  same::<HashMap<String, u32>>(HashMap::new(), &[0x01, 0x00]);
  same(
    HashMap::from([(String::from("a"), 7_u32)]),
    &[0x08, 0x01, 1, b'a', 7, 0, 0, 0],
  );
  same::<HashSet<u32>>(HashSet::new(), &[0x01, 0x00]);
  same(HashSet::from([7_u32]), &[0x05, 0x01, 7, 0, 0, 0]);

  // Multi-entry hash containers: never compare serialized bytes, only decoded values.
  let map = HashMap::from([
    (String::from("a"), Some(1_u32)),
    (String::from("b"), None),
    (String::from("c"), Some(3)),
  ]);
  let encoded_map = written::<Single<HashMap<String, Option<u32>>>, _>(&map);
  assert_eq!(
    read::<Single<HashMap<String, Option<u32>>>, HashMap<String, Option<u32>>>(&encoded_map),
    Ok(map.clone())
  );
  let borrowed = borrow::<HashMap<String, Option<u32>>>(&encoded_map, 1 << 20).unwrap();
  let context = Context::default();
  let copied: HashMap<String, Option<u32>> = borrowed
    .to_owned_shape(&mut DecodeCx::new(&context))
    .unwrap();
  assert_eq!(copied, map);

  // Custom hasher `S` works for `HashMap` and `HashSet`.
  let mut custom_map: HashMap<u32, String, CustomBuild> = HashMap::with_hasher(Default::default());
  custom_map.insert(1, String::from("one"));
  custom_map.insert(2, String::from("two"));
  let raw = written::<Single<HashMap<u32, String, CustomBuild>>, _>(&custom_map);
  let back =
    read::<Single<HashMap<u32, String, CustomBuild>>, HashMap<u32, String, CustomBuild>>(&raw)
      .unwrap();
  assert_eq!(back, custom_map);

  let mut custom_set: HashSet<u32, CustomBuild> = HashSet::with_hasher(Default::default());
  custom_set.insert(10);
  custom_set.insert(20);
  let raw_set = written::<Single<HashSet<u32, CustomBuild>>, _>(&custom_set);
  let back_set =
    read::<Single<HashSet<u32, CustomBuild>>, HashSet<u32, CustomBuild>>(&raw_set).unwrap();
  assert_eq!(back_set, custom_set);

  // Duplicate keys/elements refused by default, allowed when flag is off.
  let dup_map = [0x0d, 0x02, 1, b'a', 1, b'a', 1, 0, 0, 0, 2, 0, 0, 0];
  assert_eq!(
    read::<Single<HashMap<String, u32>>, HashMap<String, u32>>(&dup_map),
    Err((DecodeErrorKind::DuplicateKey, 4))
  );
  let dup_set = [0x09, 0x02, 1, 0, 0, 0, 1, 0, 0, 0];
  assert_eq!(
    read::<Single<HashSet<u32>>, HashSet<u32>>(&dup_set),
    Err((DecodeErrorKind::DuplicateElement, 6))
  );
  let allow_dups = Context::default().with_common(
    Common::default()
      .without_flag(Flags::ERR_ON_DUPLICATED_MAP_KEYS | Flags::ERR_ON_DUPLICATED_KEYS),
  );
  let map_dup = <HashMap<String, u32> as Decode<'_, Groto, Single<HashMap<String, u32>>>>::decode(
    &mut Reader::new(&dup_map),
    &mut DecodeCx::new(&allow_dups),
  )
  .unwrap();
  assert_eq!(map_dup, HashMap::from([(String::from("a"), 2)]));
  let set_dup = <HashSet<u32> as Decode<'_, Groto, Single<HashSet<u32>>>>::decode(
    &mut Reader::new(&dup_set),
    &mut DecodeCx::new(&allow_dups),
  )
  .unwrap();
  assert_eq!(set_dup, HashSet::from([1]));

  // `merge` and streamed `Grow`.
  assert_eq!(
    merged(
      HashMap::from([(1_u32, 10_u32)]),
      &HashMap::from([(2, 20)]),
      1 << 20
    ),
    Ok(HashMap::from([(1, 10), (2, 20)]))
  );
  assert_eq!(
    merged(
      HashMap::from([(1_u32, 10_u32)]),
      &HashMap::from([(1, 20)]),
      1 << 20
    ),
    Err((DecodeErrorKind::DuplicateKey, 0))
  );
  assert_eq!(
    merged(HashSet::from([1_u32]), &HashSet::from([2]), 1 << 20),
    Ok(HashSet::from([1, 2]))
  );
  assert_eq!(
    merged(HashSet::from([1_u32]), &HashSet::from([1]), 1 << 20),
    Err((DecodeErrorKind::DuplicateElement, 0))
  );

  let map_ids = StreamIds::map(1);
  let streamed_map = both_ways(
    |cx| {
      map_len::<Single<u32>, Single<u32>, u32, u32, _, _>(
        &map_ids,
        &BTreeMap::from([(1_u32, 10_u32), (2, 20)]),
        &crate::codec::Whole,
        cx,
      )
    },
    |out, cx| {
      write_map::<Single<u32>, Single<u32>, u32, u32, _, _>(
        &map_ids,
        &BTreeMap::from([(1_u32, 10_u32), (2, 20)]),
        &crate::codec::Whole,
        out,
        cx,
      )
    },
  );
  let merging_ctx = Context::default()
    .with_common(Common::default().with_duplicates(DuplicateFieldPolicy::ProtobufMerge));
  let mut hmap_slot: Option<HashMap<u32, u32>> = None;
  read_fields::<1, _, _>(
    &mut Reader::new(&streamed_map),
    &mut DecodeCx::new(&merging_ctx),
    |key| {
      map_form(key)
        .filter(|_| key.tag() == 1)
        .map(|form| (Field0, form))
    },
    |_, record| {
      record.map::<Single<HashMap<u32, u32>>, Single<u32>, Single<u32>, _, _, _>(
        &map_ids,
        &mut hmap_slot,
      )
    },
  )
  .unwrap();
  assert_eq!(hmap_slot.unwrap(), HashMap::from([(1, 10), (2, 20)]));

  let set_ids = StreamIds::list::<Single<u32>>(3);
  let streamed_set = both_ways(
    |cx| list_len::<Single<u32>, u32, _, _>(&set_ids, &vec![4_u32, 5], &crate::codec::Whole, cx),
    |out, cx| {
      write_list::<Single<u32>, u32, _, _>(&set_ids, &vec![4_u32, 5], &crate::codec::Whole, out, cx)
    },
  );
  let mut hset_slot: Option<HashSet<u32>> = None;
  read_fields::<1, _, _>(
    &mut Reader::new(&streamed_set),
    &mut DecodeCx::new(&merging_ctx),
    |key| {
      list_form::<Single<u32>>(key)
        .filter(|_| key.tag() == 3)
        .map(|form| (Field0, form))
    },
    |_, record| record.list::<Single<HashSet<u32>>, Single<u32>, _, _>(&set_ids, &mut hset_slot),
  )
  .unwrap();
  assert_eq!(hset_slot.unwrap(), HashSet::from([4, 5]));
}

#[cfg(feature = "arrayvec_0_7")]
#[test]
fn arrayvec_containers() {
  use arrayvec_0_7::ArrayVec;

  use crate::{
    groto::{
      Reader,
      field::{list_form, read_fields},
      stream::{StreamIds, list_len, write_list},
    },
    marker::BytesMarker,
    testing::both_ways,
  };

  let mut av = ArrayVec::<u32, 3>::new();
  same(av.clone(), &[0x01, 0x00]);
  av.push(1);
  av.push(2);
  same(av.clone(), &[0x09, 0x02, 1, 0, 0, 0, 2, 0, 0, 0]);
  let mut opt_av = ArrayVec::<Option<u32>, 3>::new();
  opt_av.push(Some(7));
  opt_av.push(None);
  same(opt_av, &[0x0a, 0x05, 0x01, 7, 0, 0, 0, 0, 0, 0, 0]);

  let four = [0x11, 0x04, 1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 4, 0, 0, 0];
  assert_eq!(
    read::<Single<ArrayVec<u32, 3>>, ArrayVec<u32, 3>>(&four),
    Err((DecodeErrorKind::CapacityExceeded, 1))
  );
  // Merge within capacity succeeds; over capacity fails with `CapacityExceeded`.
  let mut one = ArrayVec::<u32, 3>::new();
  one.push(3);
  let mut expected = av.clone();
  expected.push(3);
  assert_eq!(merged(av.clone(), &one, 1 << 20), Ok(expected));
  assert_eq!(
    merged(av.clone(), &av, 1 << 20),
    Err((DecodeErrorKind::CapacityExceeded, 1))
  );

  // `BytesMarker`.
  let mut bytes_av = ArrayVec::<u8, 3>::new();
  bytes_av.try_extend_from_slice(&[0xaa, 0xbb]).unwrap();
  assert_eq!(written::<BytesMarker, _>(&bytes_av), [0x02, 0xaa, 0xbb]);
  assert_eq!(
    read::<BytesMarker, ArrayVec<u8, 3>>(&[0x02, 0xaa, 0xbb]),
    Ok(bytes_av)
  );
  assert_eq!(
    read::<BytesMarker, ArrayVec<u8, 3>>(&[0x04, 1, 2, 3, 4]),
    Err((DecodeErrorKind::CapacityExceeded, 0))
  );

  // Streamed `Grow`: 3 items fit, 4th exceeds capacity.
  let ids = StreamIds::list::<Single<u32>>(4);
  let streamed4 = both_ways(
    |cx| list_len::<Single<u32>, u32, _, _>(&ids, &vec![1_u32, 2, 3, 4], &crate::codec::Whole, cx),
    |out, cx| {
      write_list::<Single<u32>, u32, _, _>(
        &ids,
        &vec![1_u32, 2, 3, 4],
        &crate::codec::Whole,
        out,
        cx,
      )
    },
  );
  let context = Context::default();
  let mut slot: Option<ArrayVec<u32, 3>> = None;
  let err = read_fields::<1, _, _>(
    &mut Reader::new(&streamed4),
    &mut DecodeCx::new(&context),
    |key| {
      list_form::<Single<u32>>(key)
        .filter(|_| key.tag() == 4)
        .map(|form| (Field0, form))
    },
    |_, record| record.list::<Single<ArrayVec<u32, 3>>, Single<u32>, _, _>(&ids, &mut slot),
  )
  .unwrap_err();
  assert_eq!(err.kind(), DecodeErrorKind::CapacityExceeded);
}

#[cfg(feature = "smallvec_1")]
#[test]
fn smallvec_containers() {
  use smallvec_1::SmallVec;

  use crate::{
    groto::{
      Reader,
      field::{list_form, read_fields},
      stream::{StreamIds, list_len, write_list},
    },
    marker::BytesMarker,
    testing::both_ways,
  };

  // Inline (`len <= 2`) and spilled (`len > 2`) in all four shapes.
  same(
    SmallVec::<[u32; 2]>::from_slice(&[1, 2]),
    &[0x09, 0x02, 1, 0, 0, 0, 2, 0, 0, 0],
  );
  same(
    SmallVec::<[u32; 2]>::from_slice(&[1, 2, 3]),
    &[0x0d, 0x03, 1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0],
  );
  same(
    SmallVec::<[Option<u32>; 2]>::from_slice(&[Some(7), None]),
    &[0x0a, 0x05, 0x01, 7, 0, 0, 0, 0, 0, 0, 0],
  );

  // `merge` spilling from inline to heap.
  assert_eq!(
    merged(
      SmallVec::<[u32; 2]>::from_slice(&[1, 2]),
      &SmallVec::<[u32; 2]>::from_slice(&[3, 4]),
      1 << 20,
    ),
    Ok(SmallVec::<[u32; 2]>::from_slice(&[1, 2, 3, 4]))
  );

  // `BytesMarker` inline and spilled.
  assert_eq!(
    read::<BytesMarker, SmallVec<[u8; 2]>>(&[0x02, 0xaa, 0xbb])
      .unwrap()
      .as_slice(),
    &[0xaa, 0xbb]
  );
  assert_eq!(
    read::<BytesMarker, SmallVec<[u8; 2]>>(&[0x04, 1, 2, 3, 4])
      .unwrap()
      .as_slice(),
    &[1, 2, 3, 4]
  );
  assert_eq!(
    read_within::<BytesMarker, SmallVec<[u8; 2]>>(&[0x02, 0xaa, 0xbb], 0)
      .unwrap()
      .as_slice(),
    &[0xaa, 0xbb]
  );
  assert_eq!(
    read_within::<BytesMarker, SmallVec<[u8; 2]>>(&[0x04, 1, 2, 3, 4], 3),
    Err((DecodeErrorKind::MemoryLimit, 0))
  );

  // Streamed `Grow` transitioning from inline across spill boundary.
  let ids = StreamIds::list::<Single<u32>>(5);
  let streamed = both_ways(
    |cx| {
      list_len::<Single<u32>, u32, _, _>(&ids, &vec![1_u32, 2, 3, 4, 5], &crate::codec::Whole, cx)
    },
    |out, cx| {
      write_list::<Single<u32>, u32, _, _>(
        &ids,
        &vec![1_u32, 2, 3, 4, 5],
        &crate::codec::Whole,
        out,
        cx,
      )
    },
  );
  let context = Context::default();
  let mut slot: Option<SmallVec<[u32; 2]>> = None;
  read_fields::<1, _, _>(
    &mut Reader::new(&streamed),
    &mut DecodeCx::new(&context),
    |key| {
      list_form::<Single<u32>>(key)
        .filter(|_| key.tag() == 5)
        .map(|form| (Field0, form))
    },
    |_, record| record.list::<Single<SmallVec<[u32; 2]>>, Single<u32>, _, _>(&ids, &mut slot),
  )
  .unwrap();
  assert_eq!(slot.unwrap().as_slice(), &[1, 2, 3, 4, 5]);
}

#[cfg(feature = "indexmap_2")]
#[test]
fn indexmap_and_indexset() {
  use core::hash::{BuildHasherDefault, Hasher};

  use indexmap_2::{IndexMap, IndexSet};

  #[derive(Default)]
  struct Fnv(u64);
  impl Hasher for Fnv {
    fn finish(&self) -> u64 {
      self.0
    }
    fn write(&mut self, bytes: &[u8]) {
      for &b in bytes {
        self.0 = self.0.wrapping_mul(0x100000001b3) ^ u64::from(b);
      }
    }
  }
  type CustomBuild = BuildHasherDefault<Fnv>;

  // Insertion order is preserved verbatim on the wire (unlike sorted `BTreeMap`/`BTreeSet`).
  let mut map: IndexMap<u32, Option<u32>, CustomBuild> = IndexMap::with_hasher(Default::default());
  map.insert(2, Some(20));
  map.insert(1, None);
  same(
    map,
    &[
      0x12, 0x05, 2, 0, 0, 0, 1, 0, 0, 0, 0x01, 20, 0, 0, 0, 0, 0, 0, 0,
    ],
  );

  let mut set: IndexSet<u32, CustomBuild> = IndexSet::with_hasher(Default::default());
  set.insert(3);
  set.insert(1);
  same(set, &[0x09, 0x02, 3, 0, 0, 0, 1, 0, 0, 0]);

  // Duplicates refused by default.
  let dup_map = [0x0d, 0x02, 1, b'a', 1, b'a', 1, 0, 0, 0, 2, 0, 0, 0];
  assert_eq!(
    read::<Single<IndexMap<String, u32, CustomBuild>>, IndexMap<String, u32, CustomBuild>>(
      &dup_map
    ),
    Err((DecodeErrorKind::DuplicateKey, 4))
  );
  let dup_set = [0x09, 0x02, 1, 0, 0, 0, 1, 0, 0, 0];
  assert_eq!(
    read::<Single<IndexSet<u32, CustomBuild>>, IndexSet<u32, CustomBuild>>(&dup_set),
    Err((DecodeErrorKind::DuplicateElement, 6))
  );

  // Merge preserves insertion order of `first` followed by `second`.
  let mut a: IndexMap<u32, u32, CustomBuild> = IndexMap::with_hasher(Default::default());
  a.insert(2, 20);
  let mut b: IndexMap<u32, u32, CustomBuild> = IndexMap::with_hasher(Default::default());
  b.insert(1, 10);
  let joined = merged(a, &b, 1 << 20).unwrap();
  let entries: Vec<(u32, u32)> = joined.into_iter().collect();
  assert_eq!(entries, [(2, 20), (1, 10)]);
}

#[cfg(all(feature = "triomphe_0_1", target_has_atomic = "ptr"))]
#[test]
fn triomphe_arcs() {
  use triomphe_0_1::Arc as TriompheArc;

  use crate::marker::BytesMarker;

  same(TriompheArc::new(300_u32), &[0xac, 0x02]);
  same(TriompheArc::new(Some(7_u32)), &[7]);
  same(TriompheArc::<str>::from("é"), &[0x02, 0xc3, 0xa9]);
  same(
    TriompheArc::<[u32]>::from(vec![1_u32, 2]),
    &[0x09, 0x02, 1, 0, 0, 0, 2, 0, 0, 0],
  );
  same(
    TriompheArc::<[Option<u32>]>::from(vec![Some(7), None]),
    &[0x0a, 0x05, 0x01, 7, 0, 0, 0, 0, 0, 0, 0],
  );

  // `BytesMarker` on `triomphe::Arc<[u8]>`.
  let octets = [0x03, 0xde, 0xad, 0xbe];
  let arc_bytes = TriompheArc::<[u8]>::from(&[0xde_u8, 0xad, 0xbe][..]);
  assert_eq!(written::<BytesMarker, _>(&arc_bytes), octets);
  assert_eq!(
    read::<BytesMarker, TriompheArc<[u8]>>(&octets)
      .unwrap()
      .as_ref(),
    &[0xde, 0xad, 0xbe]
  );

  // `merge` on `triomphe::Arc<[u32]>`.
  assert_eq!(
    merged(
      TriompheArc::<[u32]>::from(vec![1_u32]),
      &TriompheArc::<[u32]>::from(vec![2, 3]),
      1 << 20,
    ),
    Ok(TriompheArc::<[u32]>::from(vec![1_u32, 2, 3]))
  );

  // Single counter cost (not two!).
  costs(TriompheArc::new(7_u8), 1, size_of::<(usize, u8)>());
}
