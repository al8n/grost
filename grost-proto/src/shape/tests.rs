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
  costs(Rc::<str>::from("ab"), 0, size_of::<(Counters, [u8; 2])>());
  #[cfg(target_has_atomic = "ptr")]
  costs(Arc::<str>::from("ab"), 0, size_of::<(Counters, [u8; 2])>());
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
