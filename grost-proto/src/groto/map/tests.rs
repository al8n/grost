use core::fmt::Debug;
use std::{
  collections::{BTreeMap, BTreeSet},
  string::String,
  vec,
  vec::Vec,
};

use DecodeErrorKind::{
  DuplicateElement, DuplicateKey, IntegerOverflow, InvalidBool, InvalidUtf8, LengthMismatch,
  MemoryLimit, NoNullInBitmap, NonZeroNullSlot, NullsInEmptyContainer, UnexpectedEnd,
};

use super::*;
use crate::{
  codec::{Decode, PartialDecode},
  context::{Common, Flags},
  error::DecodeErrorKind,
  groto::{
    Context,
    encoding::{Fixed8, Fixed32, Varint},
  },
  marker::{MapMarker, NullMarker, ScalarMarker, SetMarker, StringMarker},
  numbers::Numbers,
  shape::{IntoOwnedShape, Shape, tree},
  testing::{
    Refusal, Single, borrow, read, read_within, refusals, refused, same, written, written_part,
  },
};

fn text(s: &str) -> String {
  String::from(s)
}

fn set<T: Ord, const N: usize>(items: [T; N]) -> BTreeSet<T> {
  BTreeSet::from(items)
}

#[test]
fn sets() {
  same::<BTreeSet<u32>>(set([]), &[0x01, 0x00]);
  same(
    set([text("a"), text("bc")]),
    &[0x06, 0x02, 1, b'a', 2, b'b', b'c'],
  );
  same(
    vec![Some(set([7_u32])), None, Some(set([]))],
    &[0x0b, 0x07, 0x05, 0x05, 0x01, 7, 0, 0, 0, 0x00, 0x01, 0x00],
  );
}

/// `{3, 1}`: a borrowed set keeps the order of the writer, and an owned one is in its own.
#[test]
fn a_set_in_the_order_of_its_writer() {
  let came = [0x09, 0x02, 3, 0, 0, 0, 1, 0, 0, 0];
  let sorted = [0x09, 0x02, 1, 0, 0, 0, 3, 0, 0, 0];
  type Set = BTreeSet<u32>;
  let owned = read::<Single<Set>, Set>(&came).unwrap();
  assert_eq!(owned, set([1, 3]));
  assert_eq!(written::<Single<Set>, Set>(&owned), sorted);

  let borrowed = borrow::<Set>(&came, 0).unwrap();
  assert_eq!(borrowed.to_vec(), [3, 1]);
  assert_eq!(written::<Single<Set>, Numbers<'_, u32>>(&borrowed), came);
  assert_eq!(
    written_part::<Single<Set>, Numbers<'_, u32>>(&borrowed),
    came
  );
}

#[test]
fn maps() {
  same(
    BTreeMap::from([(text("a"), Some(1_u32)), (text("b"), None)]),
    &[0x0e, 0x05, 1, b'a', 1, b'b', 0x01, 1, 0, 0, 0, 0, 0, 0, 0],
  );
  same::<BTreeMap<String, u32>>(BTreeMap::new(), &[0x01, 0x00]);
  same::<BTreeMap<String, Option<u32>>>(BTreeMap::new(), &[0x01, 0x00]);
  same(
    BTreeMap::from([(1_u32, text("x")), (2, text(""))]),
    &[0x0c, 0x02, 1, 0, 0, 0, 2, 0, 0, 0, 1, b'x', 0],
  );
  same(
    BTreeMap::from([(text("a"), Some(vec![1_u32])), (text("b"), None)]),
    &[
      0x0d, 0x05, 1, b'a', 1, b'b', 0x01, 0x05, 0x01, 1, 0, 0, 0, 0x00,
    ],
  );
  // Both columns have a fixed width.
  same(
    BTreeMap::from([(true, 7_u16), (false, 8)]),
    &[0x07, 0x02, 0, 1, 8, 0, 7, 0],
  );
}

/// The keys of a map in a map, and the lengths of what stands among its values, come back in order.
#[test]
fn a_map_in_a_map() {
  let inside = BTreeMap::from([(text("x"), vec![text("yz")])]);
  same(
    BTreeMap::from([(1_u8, inside), (2, BTreeMap::new())]),
    &[
      0x0e, 0x02, 1, 2, 0x08, 0x01, 1, b'x', 0x04, 0x01, 2, b'y', b'z', 0x01, 0x00,
    ],
  );
}

/// The keys stand under an encoding that only a marker can name.
#[test]
fn a_map_under_a_marker_by_name() {
  type Marker = MapMarker<ScalarMarker<u32, Varint>, NullMarker<ScalarMarker<bool, Fixed8>>>;
  let bytes = [0x06, 0x04, 1, 0xac, 0x02, 1, 0];

  type Owned = BTreeMap<u32, Option<bool>>;
  let owned = Owned::from([(1, Some(true)), (300, Some(false))]);
  assert_eq!(written::<Marker, Owned>(&owned), bytes);
  assert_eq!(read::<Marker, Owned>(&bytes), Ok(owned));

  type Borrowed = Vec<(u32, Option<bool>)>;
  let entries = vec![(1, Some(true)), (300, Some(false))];
  assert_eq!(written::<Marker, Borrowed>(&entries), bytes);
  assert_eq!(read::<Marker, Borrowed>(&bytes), Ok(entries));

  type Set = SetMarker<ScalarMarker<u32, Varint>>;
  let bytes = [0x04, 0x02, 1, 0xac, 0x02];
  assert_eq!(read::<Set, BTreeSet<u32>>(&bytes), Ok(set([1, 300])));
  assert_eq!(read::<Set, Vec<u32>>(&bytes), Ok(vec![1, 300]));
  let view = read::<Set, Numbers<'_, u32>>(&bytes).unwrap();
  assert_eq!(written::<Set, Numbers<'_, u32>>(&view), bytes);
}

/// The decoders of a part, where a marker is named.
#[test]
fn a_part_under_a_marker_by_name() {
  fn part<'de, M, T>(bytes: &'de [u8]) -> T
  where
    M: Wire<Groto, Selector = ()>,
    T: PartialDecode<'de, Groto, M>,
  {
    let context = Context::default();
    T::partial_decode(&mut Reader::new(bytes), &(), &mut DecodeCx::new(&context)).unwrap()
  }
  type Map = MapMarker<StringMarker, ScalarMarker<bool, Fixed8>>;
  let bytes = [0x04, 0x01, 1, b'a', 1];
  assert_eq!(part::<Map, Vec<(&str, bool)>>(&bytes), [("a", true)]);

  type Set = SetMarker<ScalarMarker<u32, Varint>>;
  assert_eq!(part::<Set, Vec<u32>>(&[0x02, 0x01, 7]), [7]);
  assert_eq!(
    part::<Set, Numbers<'_, u32>>(&[0x02, 0x01, 7]).to_vec(),
    [7]
  );
}

type Row = (&'static [u8], Refusal);

#[test]
fn maps_that_are_refused() {
  #[track_caller]
  fn each<T: Shape<Groto> + 'static>(rows: &[Row]) {
    for (bytes, refusal) in rows {
      assert_eq!(refused::<T>(bytes), *refusal, "{bytes:02x?}");
    }
  }

  each::<BTreeMap<String, u32>>(&[
    (&[0x05, 0x02, 1, b'a', 1, b'b'], (LengthMismatch, 1)),
    (&[0x05, 0xff, 0xff, 0xff, 0xff, 0x0f], (LengthMismatch, 1)),
    (
      &[0x09, 0x01, 1, b'a', 1, 0, 0, 0, 0, 0],
      (LengthMismatch, 1),
    ),
    (&[0x07, 0x01, 6, b'a', 1, 0, 0, 0], (UnexpectedEnd, 3)),
    (&[0x07, 0x01, 1, 0xff, 1, 0, 0, 0], (InvalidUtf8, 3)),
    (&[0x00], (UnexpectedEnd, 1)),
  ]);
  each::<BTreeMap<String, String>>(&[(&[0x04, 0x02, 1, b'a', 0], (LengthMismatch, 1))]);
  each::<BTreeMap<u32, String>>(&[
    (&[0x07, 0x01, 1, 0, 0, 0, 0, 0], (LengthMismatch, 7)),
    (&[0x02, 0x00, 0x00], (LengthMismatch, 2)),
  ]);
  each::<BTreeMap<String, Option<u32>>>(&[
    (
      &[0x09, 0x03, 1, b'a', 0x01, 1, 0, 0, 0, 0],
      (NoNullInBitmap, 4),
    ),
    (
      &[0x08, 0x03, 1, b'a', 0x00, 1, 0, 0, 0],
      (NonZeroNullSlot, 5),
    ),
    (&[0x01, 0x01], (NullsInEmptyContainer, 1)),
    (&[0x05, 0x80, 0x80, 0x80, 0x80, 0x40], (IntegerOverflow, 1)),
  ]);
}

/// The frame of every key is checked before the first key is read.
#[test]
fn the_frame_of_the_keys_comes_first() {
  // The first key is no UTF-8, and the second one runs past the end.
  let bytes = [0x07, 0x02, 1, 0xff, 9, 0, 0, 0];
  assert_eq!(
    refused::<BTreeMap<String, String>>(&bytes),
    (UnexpectedEnd, 5)
  );
}

/// What an owned container refuses, and a borrowed one sends on as it came.
#[track_caller]
fn twice<T>(bytes: &[u8], refusal: Refusal)
where
  T: Shape<Groto> + PartialEq + Debug + 'static,
{
  assert_eq!(
    refusals::<T>(bytes, 1 << 20),
    [Some(refusal), Some(refusal), None, None]
  );
  let borrowed = borrow::<T>(bytes, 1 << 20).unwrap();
  assert_eq!(written::<Single<T>, T::Ref<'_>>(&borrowed), bytes);

  // To copy it is to build the owned one.
  let context = Context::default();
  let copy = IntoOwnedShape::<Groto, T>::to_owned_shape(&borrowed, &mut DecodeCx::new(&context));
  assert_eq!(copy, Err(DecodeError::new(refusal.0, 0)));
}

#[test]
fn what_comes_twice() {
  twice::<BTreeSet<u32>>(&[0x09, 0x02, 1, 0, 0, 0, 1, 0, 0, 0], (DuplicateElement, 6));
  twice::<BTreeMap<String, u32>>(
    &[0x0d, 0x02, 1, b'a', 1, b'a', 1, 0, 0, 0, 2, 0, 0, 0],
    (DuplicateKey, 4),
  );
}

/// A key is refused before its value is looked at, and so is the slot of a null.
#[test]
fn a_key_that_comes_twice_before_a_wrong_value() {
  let bytes = [0x07, 0x02, 1, b'a', 1, b'a', 1, 2];
  assert_eq!(
    read::<Single<BTreeMap<String, bool>>, BTreeMap<String, bool>>(&bytes),
    Err((DuplicateKey, 4))
  );
  assert_eq!(
    refusals::<BTreeMap<String, bool>>(&bytes, 1 << 20)[2],
    Some((InvalidBool, 7))
  );
  let bytes = [0x08, 0x05, 1, b'a', 1, b'a', 0x01, 1, 1];
  type Map = BTreeMap<String, Option<bool>>;
  assert_eq!(read::<Single<Map>, Map>(&bytes), Err((DuplicateKey, 4)));
}

/// With a flag off, the later value of a key stands. Each flag is about its own container.
#[test]
fn a_flag_that_is_off() {
  fn with<T: Shape<Groto>>(off: Flags, bytes: &[u8]) -> Result<T, DecodeErrorKind> {
    let common = Common::default().with_flags(Flags::all().difference(off));
    let context = Context::default().with_common(common);
    <T as Decode<'_, Groto, Single<T>>>::decode(
      &mut Reader::new(bytes),
      &mut DecodeCx::new(&context),
    )
    .map_err(|error| error.kind())
  }
  let map = [0x0d, 0x02, 1, b'a', 1, b'a', 1, 0, 0, 0, 2, 0, 0, 0];
  type Map = BTreeMap<String, u32>;
  let later = Map::from([(text("a"), 2)]);
  assert_eq!(
    with::<Map>(Flags::ERR_ON_DUPLICATED_MAP_KEYS, &map),
    Ok(later)
  );
  assert_eq!(
    with::<Map>(Flags::ERR_ON_DUPLICATED_KEYS, &map),
    Err(DuplicateKey)
  );

  let twice = [0x09, 0x02, 1, 0, 0, 0, 1, 0, 0, 0];
  type Set = BTreeSet<u32>;
  assert_eq!(
    with::<Set>(Flags::ERR_ON_DUPLICATED_KEYS, &twice),
    Ok(set([1]))
  );
  assert_eq!(
    with::<Set>(Flags::ERR_ON_DUPLICATED_MAP_KEYS, &twice),
    Err(DuplicateElement)
  );
}

/// A text whose order, and so whose equality, does not look at the case.
#[derive(Debug)]
struct Caseless(String);

impl Ord for Caseless {
  fn cmp(&self, other: &Self) -> core::cmp::Ordering {
    let lower = |text: &str| text.to_ascii_lowercase();
    lower(&self.0).cmp(&lower(&other.0))
  }
}

impl PartialOrd for Caseless {
  fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
    Some(self.cmp(other))
  }
}

impl PartialEq for Caseless {
  fn eq(&self, other: &Self) -> bool {
    self.cmp(other).is_eq()
  }
}

impl Eq for Caseless {}

impl<'de> Decode<'de, Groto, StringMarker> for Caseless {
  fn decode(r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    <String as Decode<'de, Groto, StringMarker>>::decode(r, cx).map(Self)
  }

  #[inline]
  fn merge(self, r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    <Self as Decode<'de, Groto, StringMarker>>::decode(r, cx)
  }
}

/// Of two keys, or two elements, that are equal, the first one stays, as in every container of std.
/// A key that comes twice gets the later value.
#[test]
fn which_of_two_equal_keys_stays() {
  type U32 = ScalarMarker<u32, Fixed32>;
  let common = Common::default().with_flags(Flags::empty());
  let context = Context::default().with_common(common);

  let bytes = [0x05, 0x02, 1, b'A', 1, b'a'];
  let set = <BTreeSet<Caseless> as Decode<'_, Groto, SetMarker<StringMarker>>>::decode(
    &mut Reader::new(&bytes),
    &mut DecodeCx::new(&context),
  )
  .unwrap();
  let texts: Vec<_> = set.iter().map(|key| key.0.as_str()).collect();
  assert_eq!(texts, ["A"]);

  let bytes = [0x0d, 0x02, 1, b'A', 1, b'a', 1, 0, 0, 0, 2, 0, 0, 0];
  let map = <BTreeMap<Caseless, u32> as Decode<'_, Groto, MapMarker<StringMarker, U32>>>::decode(
    &mut Reader::new(&bytes),
    &mut DecodeCx::new(&context),
  )
  .unwrap();
  let entries: Vec<_> = map
    .iter()
    .map(|(key, value)| (key.0.as_str(), *value))
    .collect();
  assert_eq!(entries, [("A", 2)]);
}

/// A tree pays for its nodes, at the header. The entries of a borrowed map are a list, and pay for
/// themselves.
#[test]
fn what_a_map_is_charged() {
  type Map = BTreeMap<u32, Option<u64>>;
  let map: Map = (0..10).map(|key| (key, Some(1))).collect();
  let bytes = written::<Single<Map>, Map>(&map);
  // Ten entries stand in one node.
  let cost = tree::memory::<u32, Option<u64>>(10);
  #[cfg(target_pointer_width = "64")]
  assert_eq!(cost, 232);
  assert_eq!(read_within::<Single<Map>, Map>(&bytes, cost), Ok(map));
  assert_eq!(
    read_within::<Single<Map>, Map>(&bytes, cost - 1),
    Err((MemoryLimit, 1))
  );

  // The entries of a borrowed map stand in a list, each with its padding.
  let cost = 10 * size_of::<(u32, Option<u64>)>();
  assert_eq!(borrow::<Map>(&bytes, cost).unwrap().len(), 10);
  assert_eq!(
    borrow::<Map>(&bytes, cost - 1).err(),
    Some((MemoryLimit, 1))
  );

  type Set = BTreeSet<u32>;
  let set: Set = (0..10).collect();
  let bytes = written::<Single<Set>, Set>(&set);
  let cost = tree::memory::<u32, ()>(10);
  #[cfg(target_pointer_width = "64")]
  assert_eq!(cost, 56);
  assert_eq!(read_within::<Single<Set>, Set>(&bytes, cost), Ok(set));
  assert_eq!(
    read_within::<Single<Set>, Set>(&bytes, cost - 1),
    Err((MemoryLimit, 1))
  );
}

/// A key whose codec takes fewer bytes than its marker says leaves something of the keys behind.
#[test]
fn a_key_that_is_not_read_whole() {
  struct Short;
  impl<'de> Decode<'de, Groto, StringMarker> for Short {
    fn decode(r: &mut Reader<'de>, _: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
      r.take(1).map(|_| Self)
    }

    #[inline]
    fn merge(self, r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
      <Self as Decode<'de, Groto, StringMarker>>::decode(r, cx)
    }
  }
  type Map = MapMarker<StringMarker, ScalarMarker<bool, Fixed8>>;
  let read = read::<Map, Vec<(Short, bool)>>(&[0x04, 0x01, 1, b'a', 1]);
  assert_eq!(read.err(), Some((LengthMismatch, 3)));
}
