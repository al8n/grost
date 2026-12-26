use core::fmt::Debug;
use std::{
  boxed::Box,
  collections::{BTreeMap, BTreeSet},
  string::String,
  vec,
  vec::Vec,
};

use DecodeErrorKind::{
  DuplicateElement, DuplicateField, DuplicateKey, InvalidEntry, InvalidExtension, LengthMismatch,
  MemoryLimit, MixedDelivery, UnexpectedNullElement,
};
use DuplicateFieldPolicy::{LastWins, ProtobufMerge, Refuse};

use super::*;
use crate::{
  codec::{Decode, Grow, Whole},
  context::{Common, DecodeCx, DuplicateFieldPolicy, Flags},
  error::{DecodeError, DecodeErrorKind},
  groto::{
    Context, Key, Reader, Record,
    field::{At, Form, list_form, map_form, read_fields},
    read_entry,
  },
  limits::Limits,
  shape::{Encodable, tree},
  testing::{Refusal, Single, both_ways},
};

/// What tells the records of one container field from the others.
struct Field {
  tag: u32,
  ids: StreamIds,
  form: fn(Key) -> Option<Form>,
}

/// Reads a body that has one container field, and skips every other record.
fn fill<'de, C, E>(
  body: &'de [u8],
  common: Common,
  field: &Field,
  whole: impl Fn(&mut Reader<'de>, &mut DecodeCx<'_, Groto>) -> Result<C, DecodeError>,
  one: impl Fn(&mut Reader<'de>, &mut DecodeCx<'_, Groto>) -> Result<E, DecodeError>,
  null: impl Fn(usize, &mut DecodeCx<'_, Groto>) -> Result<Option<E>, DecodeError>,
) -> Result<Option<C>, Refusal>
where
  C: Grow<'de, Groto, E>,
{
  let context = Context::default().with_common(common);
  let mut cx = DecodeCx::new(&context);
  let mut slot = None;
  read_fields::<1, _, _>(
    &mut Reader::new(body),
    &mut cx,
    |key| {
      let form = (field.form)(key).filter(|_| key.tag() == field.tag);
      form.map(|form| (At::<0>, form))
    },
    |_, mut record| record.container(&field.ids, &mut slot, &whole, &one, &null),
  )
  .map_err(|error| (error.kind(), error.offset()))?;
  Ok(slot)
}

/// A list or a set of `T`, under the tag `tag`.
fn elements<'de, C, T>(tag: u32, body: &'de [u8], common: Common) -> Result<Option<C>, Refusal>
where
  C: Encodable<Groto> + Decode<'de, Groto, Single<C>> + Grow<'de, Groto, T>,
  T: Encodable<Groto> + Decode<'de, Groto, Single<T>>,
{
  let field = Field {
    tag,
    ids: StreamIds::list::<Single<T>>(tag),
    form: list_form::<Single<T>>,
  };
  fill(body, common, &field, C::decode, T::decode, T::null)
}

type Counts = BTreeMap<String, Option<u32>>;

/// The entries of a map under the tag 5.
fn counts(body: &[u8], common: Common) -> Result<Option<Counts>, Refusal> {
  type Key = Single<String>;
  type Value = Single<Option<u32>>;
  let field = Field {
    tag: 5,
    ids: StreamIds::map(5),
    form: map_form,
  };
  let entry = |r: &mut Reader<'_>, cx: &mut DecodeCx<'_, Groto>| {
    read_entry::<Key, Value, String, Option<u32>, _>(
      r,
      cx,
      <String as Decode<'_, Groto, Key>>::decode,
      <Option<u32> as Decode<'_, Groto, Value>>::decode,
      <Option<u32> as Decode<'_, Groto, Value>>::null,
    )
  };
  let whole = <Counts as Decode<'_, Groto, Single<Counts>>>::decode;
  fill(body, common, &field, whole, entry, |_, _| Ok(None))
}

fn sizes(body: &[u8], common: Common) -> Result<Option<Vec<u32>>, Refusal> {
  elements::<Vec<u32>, u32>(3, body, common)
}

fn notes(body: &[u8], common: Common) -> Result<Option<Vec<Option<String>>>, Refusal> {
  elements::<Vec<Option<String>>, Option<String>>(4, body, common)
}

fn marks(body: &[u8], common: Common) -> Result<Option<BTreeSet<u32>>, Refusal> {
  elements::<BTreeSet<u32>, u32>(6, body, common)
}

fn rows(body: &[u8], common: Common) -> Result<Option<Vec<Vec<u32>>>, Refusal> {
  elements::<Vec<Vec<u32>>, Vec<u32>>(7, body, common)
}

fn text(s: &str) -> String {
  String::from(s)
}

/// Writes a list or a set of `T` as a stream.
fn list_written<T, L>(tag: u32, list: &L) -> Vec<u8>
where
  T: Encodable<Groto>,
  L: EachRef<T> + ?Sized,
{
  let ids = StreamIds::list::<Single<T>>(tag);
  both_ways(
    |cx| list_len::<Single<T>, T, L, _>(&ids, list, &Whole, cx),
    |out, cx| write_list::<Single<T>, T, L, _>(&ids, list, &Whole, out, cx),
  )
}

fn map_written<K, V>(tag: u32, map: &impl EachEntry<K, V>) -> Vec<u8>
where
  K: Encodable<Groto>,
  V: Encodable<Groto>,
{
  let ids = StreamIds::map(tag);
  both_ways(
    |cx| map_len::<Single<K>, Single<V>, K, V, _, _>(&ids, map, &Whole, cx),
    |out, cx| write_map::<Single<K>, Single<V>, K, V, _, _>(&ids, map, &Whole, out, cx),
  )
}

/// What is written as a stream is read as what it was.
#[test]
fn there_and_back() {
  #[track_caller]
  fn is<C: PartialEq + Debug>(
    value: C,
    written: impl Fn(&C) -> Vec<u8>,
    read: impl Fn(&[u8], Common) -> Result<Option<C>, Refusal>,
    bytes: &[u8],
  ) {
    assert_eq!(written(&value), bytes);
    assert_eq!(read(bytes, Common::default()), Ok(Some(value)));
  }

  is(
    vec![1, 300],
    |list| list_written::<u32, _>(3, &list[..]),
    sizes,
    &[0x18, 0x01, 0x18, 0xac, 0x02],
  );
  is(
    vec![Some(text("a")), None, Some(text(""))],
    |list| list_written::<Option<String>, _>(4, list),
    notes,
    &[0x22, 1, b'a', 0x27, 0x02, 0x00, 0x22, 0],
  );
  is(
    Counts::from([(text("a"), Some(1)), (text("b"), None)]),
    |map| map_written(5, map),
    counts,
    &[
      0x2a, 0x05, 0x0a, 1, b'a', 0x10, 1, 0x2a, 0x03, 0x0a, 1, b'b',
    ],
  );
  is(
    BTreeSet::from([1, 3]),
    |set| list_written::<u32, _>(6, set),
    marks,
    &[0x30, 1, 0x30, 3],
  );
  // An element that is a list has another wire type than the whole field.
  is(
    vec![vec![1], vec![]],
    |list| list_written::<Vec<u32>, _>(7, list),
    rows,
    &[0x3a, 0x05, 0x01, 1, 0, 0, 0, 0x3a, 0x01, 0x00],
  );
}

/// An empty container is there, and only one packed record can say so.
#[test]
fn an_empty_stream() {
  let empty = [0x3b, 0x01, 0x00];
  assert_eq!(
    list_written::<Vec<u32>, _>(7, &Vec::<Vec<u32>>::new()),
    empty
  );
  assert_eq!(rows(&empty, Common::default()), Ok(Some(vec![])));

  let empty = [0x2b, 0x01, 0x00];
  assert_eq!(map_written(5, &Counts::new()), empty);
  assert_eq!(counts(&empty, Common::default()), Ok(Some(Counts::new())));

  assert_eq!(sizes(&[], Common::default()), Ok(None));
}

/// A view of numbers is written as a stream too.
#[test]
fn a_stream_from_a_view() {
  use crate::numbers::Numbers;
  let view = Numbers::from_slice(&[Some(1_u32), None, Some(300)]);
  assert_eq!(
    list_written::<Option<u32>, _>(3, &view),
    [0x18, 0x01, 0x1f, 0x02, 0x00, 0x18, 0xac, 0x02]
  );
}

/// So is a map that makes its entries on the way, and holds none.
#[test]
fn a_stream_from_a_map_that_holds_nothing() {
  struct Squares;
  impl EachEntry<u32, Option<u32>> for Squares {
    fn each<X>(&self, mut f: impl FnMut(&u32, &Option<u32>) -> Result<(), X>) -> Result<(), X> {
      (1..=3).try_for_each(|n| f(&n, &(n != 2).then_some(n * n)))
    }
  }
  assert_eq!(
    map_written(5, &Squares),
    [
      0x2a, 0x04, 0x08, 1, 0x10, 1, 0x2a, 0x02, 0x08, 2, 0x2a, 0x04, 0x08, 3, 0x10, 9
    ]
  );
}

/// The kept length of each entry, and of each list that is an element, comes back in order.
#[test]
fn lengths_in_a_stream() {
  let map = BTreeMap::from([(1_u32, vec![vec![text("a")], vec![]]), (2, vec![])]);
  assert_eq!(
    map_written(1, &map),
    [
      0x0a, 0x0b, 0x08, 1, 0x13, 0x07, 0x02, 0x03, 0x01, 1, b'a', 0x01, 0x00, 0x0a, 0x05, 0x08, 2,
      0x13, 0x01, 0x00
    ]
  );
}

/// What a body gives under `Refuse`, `LastWins` and `ProtobufMerge`.
#[track_caller]
fn twice<C: PartialEq + Debug>(
  read: impl Fn(&[u8], Common) -> Result<Option<C>, Refusal>,
  body: &[u8],
  expected: [Result<C, Refusal>; 3],
) {
  let said = [Refuse, LastWins, ProtobufMerge]
    .map(|policy| read(body, Common::default().with_duplicates(policy)));
  assert_eq!(said, expected.map(|value| value.map(Some)));
}

#[test]
fn a_list_that_comes_twice() {
  const ONE: [u8; 7] = [0x1b, 0x05, 0x01, 1, 0, 0, 0];
  const TWO: [u8; 7] = [0x1b, 0x05, 0x01, 2, 0, 0, 0];
  twice(
    sizes,
    &[ONE, TWO].concat(),
    [Err((DuplicateField, 7)), Ok(vec![2]), Ok(vec![1, 2])],
  );
  twice(
    sizes,
    &[&ONE[..], &[0x18, 2]].concat(),
    [Err((MixedDelivery, 7)), Ok(vec![2]), Ok(vec![1, 2])],
  );
  twice(
    sizes,
    &[&[0x18, 1][..], &TWO].concat(),
    [Err((MixedDelivery, 2)), Ok(vec![2]), Ok(vec![1, 2])],
  );
  twice(
    sizes,
    &[&[0x18, 1][..], &TWO, &[0x18, 3]].concat(),
    [Err((MixedDelivery, 2)), Ok(vec![3]), Ok(vec![1, 2, 3])],
  );
  // The second element behind a packed record adds to the first one.
  twice(
    sizes,
    &[&ONE[..], &[0x18, 2, 0x18, 3]].concat(),
    [Err((MixedDelivery, 7)), Ok(vec![2, 3]), Ok(vec![1, 2, 3])],
  );
  // Elements with another field between them are one stream.
  twice(
    sizes,
    &[0x18, 1, 0x12, 1, b'x', 0x18, 2],
    [Ok(vec![1, 2]), Ok(vec![1, 2]), Ok(vec![1, 2])],
  );
  let a = Some(text("a"));
  twice(
    notes,
    &[0x22, 1, b'a', 0x27, 2, 0, 0x23, 0x03, 0x03, 0, 0],
    [
      Err((MixedDelivery, 6)),
      Ok(vec![None]),
      Ok(vec![a, None, None]),
    ],
  );
  twice(
    rows,
    &[
      0x3a, 0x05, 0x01, 1, 0, 0, 0, 0x3b, 0x07, 0x01, 0x05, 0x01, 2, 0, 0, 0,
    ],
    [
      Err((MixedDelivery, 7)),
      Ok(vec![vec![2]]),
      Ok(vec![vec![1], vec![2]]),
    ],
  );
}

/// A record that the policy refuses is not read. This one has a wrong count.
#[test]
fn the_policy_is_asked_before_the_value() {
  let wrong = (LengthMismatch, 5);
  twice(
    sizes,
    &[0x1b, 0x01, 0x00, 0x1b, 0x05, 0x02, 1, 0, 0, 0],
    [Err((DuplicateField, 3)), Err(wrong), Err(wrong)],
  );
}

/// What a null takes in memory is asked for last, when nothing else is wrong with its record.
#[test]
fn the_policy_stands_before_the_memory() {
  type Item = Box<Option<u32>>;
  let list = |body: &[u8], common| elements::<Vec<Item>, Item>(3, body, common);
  // What an element of a packed record takes: the pointer in the list, and what it points to.
  let one = size_of::<Item>() + size_of::<Option<u32>>();
  const BODY: [u8; 10] = [0x1b, 0x05, 0x02, 7, 0, 0, 0, 0x1f, 0x02, 0x00];
  let seven: Item = Box::new(Some(7));
  let null: Item = Box::new(None);

  for (memory, expected) in [
    (
      one,
      [
        Err((MixedDelivery, 7)),
        Err((MemoryLimit, 7)),
        Err((MemoryLimit, 7)),
      ],
    ),
    (
      1 << 10,
      [
        Err((MixedDelivery, 7)),
        Ok(Some(vec![null.clone()])),
        Ok(Some(vec![seven.clone(), null.clone()])),
      ],
    ),
  ] {
    for (policy, expected) in [Refuse, LastWins, ProtobufMerge].into_iter().zip(expected) {
      let said = list(&BODY, within(memory).with_duplicates(policy));
      assert_eq!(said, expected, "{policy:?} within {memory}");
    }
  }

  for policy in [Refuse, LastWins, ProtobufMerge] {
    let common = within(0).with_duplicates(policy);
    assert_eq!(
      list(&[0x1f, 0x02, 0x01, 0x00], common),
      Err((InvalidExtension, 2))
    );
    // Where the elements have no null, that is what is wrong, whatever came before.
    let common = Common::default().with_duplicates(policy);
    assert_eq!(
      sizes(&[0x1b, 0x05, 0x01, 1, 0, 0, 0, 0x1f, 0x02, 0x00], common),
      Err((UnexpectedNullElement, 7))
    );
  }
}

/// The same key, and the same element, are refused under every policy.
#[test]
fn a_map_and_a_set_that_come_twice() {
  let twice_a = &[
    0x2a, 0x05, 0x0a, 1, b'a', 0x10, 1, 0x2a, 0x05, 0x0a, 1, b'a', 0x10, 2,
  ];
  let refused = (DuplicateKey, 7);
  twice(counts, twice_a, [Err(refused), Err(refused), Err(refused)]);
  twice(
    counts,
    &[
      0x2b, 0x07, 0x02, 1, b'a', 1, 0, 0, 0, 0x2b, 0x08, 0x03, 1, b'b', 0, 0, 0, 0, 0,
    ],
    [
      Err((DuplicateField, 9)),
      Ok(Counts::from([(text("b"), None)])),
      Ok(Counts::from([(text("a"), Some(1)), (text("b"), None)])),
    ],
  );

  let refused = (DuplicateElement, 2);
  twice(
    marks,
    &[0x30, 1, 0x30, 1],
    [Err(refused), Err(refused), Err(refused)],
  );
  let one_then_two = [
    0x33, 0x05, 0x01, 1, 0, 0, 0, 0x33, 0x09, 0x02, 2, 0, 0, 0, 1, 0, 0, 0,
  ];
  twice(
    marks,
    &one_then_two,
    [
      Err((DuplicateField, 7)),
      Ok(BTreeSet::from([1, 2])),
      Err((DuplicateElement, 7)),
    ],
  );

  let lenient = Common::default().without_flag(Flags::all());
  let later = Counts::from([(text("a"), Some(2))]);
  assert_eq!(counts(twice_a, lenient), Ok(Some(later)));
  assert_eq!(
    marks(&[0x30, 1, 0x30, 1], lenient),
    Ok(Some(BTreeSet::from([1])))
  );
  assert_eq!(
    marks(&one_then_two, lenient.with_duplicates(ProtobufMerge)),
    Ok(Some(BTreeSet::from([1, 2])))
  );
}

/// What no policy takes. A null element that may not stand there is named before its length is read.
#[test]
fn records_that_are_refused() {
  for policy in [Refuse, LastWins, ProtobufMerge] {
    let common = Common::default().with_duplicates(policy);
    let null = Err((UnexpectedNullElement, 0));
    assert_eq!(sizes(&[0x1f, 2, 0], common), null);
    assert_eq!(sizes(&[0x1f, 2, 1, 0], common), null);
    assert_eq!(
      counts(&[0x2f, 2, 0], common),
      Err((UnexpectedNullElement, 0))
    );
    assert_eq!(
      marks(&[0x37, 2, 0], common),
      Err((UnexpectedNullElement, 0))
    );
    assert_eq!(notes(&[0x27, 2, 1, 0], common), Err((InvalidExtension, 2)));
    assert_eq!(
      counts(&[0x2a, 0x05, 0x10, 1, 0x0a, 1, b'a'], common),
      Err((InvalidEntry, 2))
    );
    assert_eq!(
      rows(&[0x3a, 0x05, 0x02, 1, 0, 0, 0], common),
      Err((LengthMismatch, 2))
    );
  }
}

fn within(memory: usize) -> Common {
  let limits = Limits::DEFAULT.with_element_memory(memory);
  Common::default().with_limits(limits)
}

/// Each element is charged when it comes, and what a packed record holds when it is read.
#[test]
fn what_a_stream_is_charged() {
  let stream = [0x18, 7].repeat(1_000);
  let list = sizes(&stream, within(4_000)).unwrap().unwrap();
  assert_eq!(list, vec![7; 1_000]);
  assert_eq!(sizes(&stream, within(3_999)), Err((MemoryLimit, 2 * 999)));

  // 1,000 numbers in one record, and one more.
  let mut body = vec![0x1b, 0xa2, 0x1f, 0xe8, 0x07];
  body.resize(5 + 4_000, 0);
  body.extend_from_slice(&[0x18, 7]);
  let merge = |memory| within(memory).with_duplicates(ProtobufMerge);
  assert_eq!(sizes(&body, merge(4_004)).unwrap().unwrap().len(), 1_001);
  assert_eq!(sizes(&body, merge(4_003)), Err((MemoryLimit, 4_005)));

  // To join two lists costs what the two have cost.
  let two = [0x1b, 0x05, 0x01, 1, 0, 0, 0].repeat(2);
  assert_eq!(sizes(&two, merge(8)), Ok(Some(vec![1, 1])));
  assert_eq!(sizes(&two, merge(7)), Err((MemoryLimit, 9)));

  // The node of the tree, and the byte of the key.
  let entry = [0x2a, 0x03, 0x0a, 1, b'a'];
  let cost = tree::memory::<String, Option<u32>>(1) + 1;
  assert!(counts(&entry, within(cost)).is_ok());
  assert_eq!(counts(&entry, within(cost - 1)), Err((MemoryLimit, 0)));
}

/// An element that a set has already takes no memory, so it is named as what it is.
#[test]
fn a_repeat_costs_nothing() {
  // The elements 1 to 11 fill one node. A twelfth would split it.
  let mut body: Vec<u8> = (1..=11).flat_map(|element| [0x30, element]).collect();
  body.extend_from_slice(&[0x30, 11].repeat(1_000));
  let full = within(tree::memory::<u32, ()>(11));

  assert_eq!(
    marks(&body, full.without_flag(Flags::all())),
    Ok(Some((1..=11).collect()))
  );
  assert_eq!(marks(&body, full), Err((DuplicateElement, 22)));
}

/// Two trees that are joined pay for the nodes that they need together.
#[test]
fn two_trees_joined() {
  let packed = |from: u32| {
    let mut record = vec![0x33, 0x2d, 0x0b];
    record.extend((from..from + 11).flat_map(u32::to_le_bytes));
    record
  };
  let body = [packed(0), packed(11)].concat();
  let merge = |memory| within(memory).with_duplicates(ProtobufMerge);
  let cost = tree::memory::<u32, ()>(22);
  assert_eq!(marks(&body, merge(cost)), Ok(Some((0..22).collect())));
  assert_eq!(marks(&body, merge(cost - 1)), Err((MemoryLimit, 47)));
}

/// A container that keeps where its records stand, and nothing else.
#[derive(Debug, PartialEq)]
struct Stretch<'a>(&'a [u8], u32);

impl<'a> Grow<'a, Groto, u32> for Stretch<'a> {
  fn grow(
    container: &mut Option<Self>,
    _: u32,
    _: usize,
    record: Record<'a>,
    _: &mut DecodeCx<'_, Groto>,
  ) -> Result<(), DecodeError> {
    let stretch = match container {
      Some(list) => record.since(list.0).unwrap(),
      None => record.stretch(),
    };
    *container = Some(Self(stretch, record.element()));
    Ok(())
  }

  fn join(
    self,
    _: Self,
    _: usize,
    record: Record<'a>,
    _: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    Ok(Self(record.since(self.0).unwrap(), record.element()))
  }
}

/// The stretch of a container begins with the first record that it holds something of.
#[test]
fn where_the_records_stand() {
  fn stretch(body: &[u8], policy: DuplicateFieldPolicy) -> Option<Stretch<'_>> {
    let field = Field {
      tag: 3,
      ids: StreamIds::list::<Single<u32>>(3),
      form: list_form::<Single<u32>>,
    };
    fill(
      body,
      Common::default().with_duplicates(policy),
      &field,
      |r, _| r.delimited().map(|_| Stretch(&[], 0)),
      <u32 as Decode<'_, Groto, Single<u32>>>::decode,
      |_, _| Ok(None),
    )
    .unwrap()
  }

  // Records of other fields stand in front of the first one, between the two, and behind them.
  let body = [0x08, 9, 0x18, 1, 0x12, 1, b'x', 0x18, 2, 0x08, 9];
  let all = Some(Stretch(&body[2..9], 0x18));
  assert_eq!(stretch(&body, Refuse), all);

  let body = [0x18, 1, 0x1b, 0x05, 0x01, 2, 0, 0, 0, 0x18, 3];
  let last = Some(Stretch(&body[9..], 0x18));
  assert_eq!(stretch(&body, LastWins), last);
  let all = Some(Stretch(&body[..], 0x18));
  assert_eq!(stretch(&body, ProtobufMerge), all);
  // Two elements behind the packed record: the stretch begins with the first of them.
  let body = [&body[..], &[0x18, 4]].concat();
  assert_eq!(stretch(&body, LastWins), Some(Stretch(&body[9..], 0x18)));
}
