//! The same values in both flavors: groto, and a text flavor that this crate adds.
#![cfg(any(feature = "std", feature = "alloc"))]

mod flavor;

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

use flavor::Json;
use grost_proto::{
  codec::{Decode, Encode},
  context::{Common, DecodeCx, SizeCx, WriteCx},
  error::{DecodeErrorKind, Rejected},
  flavor::Flavor,
  groto::{Context, Groto, Out},
  limits::Limits,
  marker::{StringMarker, Wire},
  shape::{Encodable, IntoOwnedShape, Shape},
};

/// The marker of `T` behind an identifier.
type Single<F, T> = <T as Encodable<F>>::Single;

/// A flavor that can write a value into memory of its own.
trait Writes: Flavor {
  fn write<M: Wire<Self>, T: Encode<Self, M> + ?Sized>(value: &T) -> Vec<u8>;
}

impl Writes for Groto {
  fn write<M: Wire<Self>, T: Encode<Self, M> + ?Sized>(value: &T) -> Vec<u8> {
    let context = Context::default();
    let mut sizes = SizeCx::new(&context);
    let mut memory = vec![0; value.encoded_len(&mut sizes)];
    let mut cx = WriteCx::after(sizes).unwrap();
    value.encode(&mut Out::new(&mut memory), &mut cx).unwrap();
    cx.finish().unwrap();
    memory
  }
}

impl Writes for Json {
  fn write<M: Wire<Self>, T: Encode<Self, M> + ?Sized>(value: &T) -> Vec<u8> {
    let context = Common::default();
    let len = value.encoded_len(&mut SizeCx::new(&context));
    let mut out = String::new();
    value.encode(&mut out, &mut WriteCx::new(&context)).unwrap();
    assert_eq!(out.len(), len);
    out.into_bytes()
  }
}

/// The bytes of a value of which nothing is known but how it is written.
fn bytes<F: Writes, T: Encodable<F> + ?Sized>(value: &T) -> Vec<u8> {
  F::write::<Single<F, T>, T>(value)
}

/// Written, read whole, and read by borrowing, with code that knows no flavor.
#[track_caller]
fn round_trip<F, T>(value: T) -> Vec<u8>
where
  F: Writes,
  T: Shape<F> + PartialEq + Debug + 'static,
{
  let written = bytes::<F, T>(&value);
  let context = F::Context::default();

  let read = <T as Decode<'_, F, Single<F, T>>>::decode(
    &mut F::reader(&written),
    &mut DecodeCx::new(&context),
  );
  assert_eq!(read.as_ref(), Ok(&value));

  // What is borrowed is gone before the bytes are given back.
  {
    let borrowed = T::decode_ref(&mut F::reader(&written), &mut DecodeCx::new(&context)).unwrap();
    assert_eq!(F::write::<Single<F, T>, T::Ref<'_>>(&borrowed), written);
    let owned = IntoOwnedShape::<F, T>::to_owned_shape(&borrowed, &mut DecodeCx::new(&context));
    assert_eq!(owned.as_ref(), Ok(&value));
  }
  written
}

#[test]
fn a_second_flavor() {
  let numbers = vec![Some(1_u32), None, Some(300)];
  assert_eq!(round_trip::<Json, _>(numbers.clone()), b"[1,null,300]");
  assert_eq!(
    round_trip::<Groto, _>(numbers),
    [0x0e, 0x07, 0x05, 1, 0, 0, 0, 0, 0, 0, 0, 0x2c, 0x01, 0, 0]
  );

  let texts = vec![Some(String::from("a")), None];
  assert_eq!(round_trip::<Json, _>(texts.clone()), br#"["a",null]"#);
  assert_eq!(
    round_trip::<Groto, _>(texts),
    [0x05, 0x05, 0x01, 1, b'a', 0]
  );

  let lists = vec![vec![7_u64], vec![]];
  assert_eq!(round_trip::<Json, _>(lists.clone()), b"[[7],[]]");
  round_trip::<Groto, _>(lists);

  let boxed = Box::new(vec![Box::new(Some(7_u32)), Box::new(None)]);
  assert_eq!(round_trip::<Json, _>(boxed.clone()), b"[7,null]");
  round_trip::<Groto, _>(boxed);

  let map = BTreeMap::from([(String::from("a"), Some(1_u32)), (String::from("b"), None)]);
  assert_eq!(round_trip::<Json, _>(map.clone()), br#"{"a":1,"b":null}"#);
  assert_eq!(
    round_trip::<Groto, _>(map),
    [0x0e, 0x05, 1, b'a', 1, b'b', 0x01, 1, 0, 0, 0, 0, 0, 0, 0]
  );

  let sets = BTreeMap::from([(1_u32, BTreeSet::from([2_u64, 3])), (4, BTreeSet::new())]);
  assert_eq!(round_trip::<Json, _>(sets.clone()), b"{1:[2,3],4:[]}");
  round_trip::<Groto, _>(sets);
}

/// A key that comes twice is refused here too, and a flavor that knows no count pays for a node of
/// the tree when it needs one.
#[test]
fn a_map_of_a_second_flavor() {
  type Map = BTreeMap<String, Option<u32>>;
  let read = |input: &str, memory| {
    let limits = Limits::DEFAULT.with_element_memory(memory);
    let context = Common::default().with_limits(limits);
    <Map as Decode<'_, Json, Single<Json, Map>>>::decode(
      &mut Json::reader(input.as_bytes()),
      &mut DecodeCx::new(&context),
    )
    .map_err(|error| (error.kind(), error.offset()))
  };
  let twice = r#"{"a":1,"a":2}"#;
  assert_eq!(
    read(twice, 1 << 20),
    Err((DecodeErrorKind::DuplicateKey, 7))
  );

  // Two entries stand in the node that one needs, and that node is paid for at the first key.
  let least = (0..4_096)
    .find(|&memory| read(r#"{"a":1}"#, memory).is_ok())
    .expect("a node is small");
  let two = r#"{"a":1,"b":null}"#;
  assert_eq!(read(two, least).unwrap().len(), 2);
  assert_eq!(read(two, least - 1), Err((DecodeErrorKind::MemoryLimit, 1)));
}

/// A set and a map of borrows are written as their owned twins are, in either flavor.
#[test]
fn what_borrows_in_a_container() {
  fn both<A, B>(borrowed: &A, owned: &B)
  where
    A: Encodable<Json> + Encodable<Groto>,
    B: Encodable<Json> + Encodable<Groto>,
  {
    assert_eq!(bytes::<Json, A>(borrowed), bytes::<Json, B>(owned));
    assert_eq!(bytes::<Groto, A>(borrowed), bytes::<Groto, B>(owned));
  }
  let numbers = BTreeSet::from([1_u32, 300]);
  both::<BTreeSet<&u32>, _>(&numbers.iter().collect(), &numbers);

  type Borrowed<'a> = BTreeMap<&'a str, Option<&'a str>>;
  let owned = BTreeMap::from([
    (String::from("a"), Some(String::from("x"))),
    (String::from("b"), None),
  ]);
  let borrowed: Borrowed<'_> = owned
    .iter()
    .map(|(key, value)| (key.as_str(), value.as_deref()))
    .collect();
  both(&borrowed, &owned);

  // The map is read as it stands, and all of it points into the input.
  macro_rules! lent {
    ($f:ty) => {{
      let input = bytes::<$f, Borrowed<'_>>(&borrowed);
      let context = <$f as Flavor>::Context::default();
      let read = <Borrowed<'_> as Decode<'_, $f, Single<$f, Borrowed<'_>>>>::decode(
        &mut <$f as Flavor>::reader(&input),
        &mut DecodeCx::new(&context),
      )
      .unwrap();
      assert_eq!(read, borrowed);
      let texts = read.iter().flat_map(|(key, value)| [Some(*key), *value]);
      for text in texts.flatten() {
        assert!(input.as_ptr_range().contains(&text.as_ptr()));
      }
    }};
  }
  lent!(Json);
  lent!(Groto);
}

/// What points to a value is written as the value is, by either flavor.
macro_rules! points {
  ($f:ty, $text:expr, $list:expr, $number:expr) => {{
    let (text, list, number): (&[u8], &[u8], &[u8]) = ($text, $list, $number);
    assert_eq!(bytes::<$f, String>(&String::from("a")), text);
    assert_eq!(bytes::<$f, str>("a"), text);
    assert_eq!(bytes::<$f, &str>(&"a"), text);
    assert_eq!(bytes::<$f, Cow<'_, str>>(&Cow::Borrowed("a")), text);
    assert_eq!(
      bytes::<$f, Cow<'_, str>>(&Cow::Owned(String::from("a"))),
      text
    );
    assert_eq!(bytes::<$f, Box<str>>(&Box::from("a")), text);
    assert_eq!(bytes::<$f, Rc<&str>>(&Rc::new("a")), text);
    assert_eq!(bytes::<$f, Option<&str>>(&Some("a")), text);

    let owned = vec![String::from("a"), String::from("bc")];
    assert_eq!(bytes::<$f, Vec<String>>(&owned), list);
    assert_eq!(bytes::<$f, [&str]>(&["a", "bc"]), list);
    assert_eq!(bytes::<$f, &[&str]>(&&["a", "bc"][..]), list);
    assert_eq!(bytes::<$f, Vec<&str>>(&vec!["a", "bc"]), list);
    #[cfg(target_has_atomic = "ptr")]
    assert_eq!(bytes::<$f, Arc<[&str]>>(&Arc::from(vec!["a", "bc"])), list);

    let mut own = 300_u32;
    assert_eq!(bytes::<$f, &Option<u32>>(&&Some(own)), number);
    assert_eq!(bytes::<$f, &mut u32>(&&mut own), number);
  }};
}

#[test]
fn whatever_points_to_a_value() {
  points!(Json, br#""a""#, br#"["a","bc"]"#, b"300");
  points!(
    Groto,
    &[1, b'a'],
    &[0x06, 0x02, 1, b'a', 2, b'b', b'c'],
    &[0xac, 0x02]
  );
}

#[test]
fn a_text_flavor_lends_what_it_can() {
  fn read(input: &[u8]) -> Result<&str, DecodeErrorKind> {
    let context = Common::default();
    <&str as Decode<'_, Json, StringMarker>>::decode(
      &mut Json::reader(input),
      &mut DecodeCx::new(&context),
    )
    .map_err(|error| error.kind())
  }

  let input = br#""ab""#;
  let text = read(input).unwrap();
  assert_eq!(text.as_ptr(), input[1..].as_ptr());
  assert_eq!(
    read(br#""a\"b""#),
    Err(DecodeErrorKind::Rejected(Rejected::new("an escape")))
  );
}

/// Each element is charged when it comes, a null too.
#[test]
fn a_count_that_nobody_knows() {
  let input = format!("[{}]", vec!["null"; 1_000].join(","));
  let read = |memory| {
    let limits = Limits::DEFAULT.with_element_memory(memory);
    let context = Common::default().with_limits(limits);
    <Vec<Option<u64>> as Decode<'_, Json, Single<Json, Vec<Option<u64>>>>>::decode(
      &mut Json::reader(input.as_bytes()),
      &mut DecodeCx::new(&context),
    )
    .map_err(|error| (error.kind(), error.offset()))
  };
  let cost = 1_000 * size_of::<Option<u64>>();
  assert_eq!(read(cost), Ok(vec![None; 1_000]));
  let last = 1 + 999 * 5;
  assert_eq!(read(cost - 1), Err((DecodeErrorKind::MemoryLimit, last)));
}
