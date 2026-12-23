use core::fmt::Debug;
#[cfg(target_has_atomic = "ptr")]
use std::sync::Arc;
use std::{borrow::Cow, boxed::Box, rc::Rc, string::String, vec, vec::Vec};

use super::*;
use crate::{
  context::Common,
  error::DecodeErrorKind,
  groto::{Context, Groto},
  limits::Limits,
  marker::StringMarker,
  testing::{Single, borrow, read, read_within, same, written, written_part},
};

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

#[test]
fn a_missing_field() {
  fn absent<T: Shape<Groto>>() -> (Option<T>, bool, bool) {
    (
      T::absent(),
      T::absent_ref().is_some(),
      T::absent_partial_ref().is_some(),
    )
  }
  assert_eq!(absent::<u32>(), (None, false, false));
  assert_eq!(absent::<String>(), (None, false, false));
  assert_eq!(absent::<Vec<u32>>(), (None, false, false));
  assert_eq!(absent::<Option<u32>>(), (Some(None), true, true));
  assert_eq!(
    absent::<Box<Option<u32>>>(),
    (Some(Box::new(None)), true, true)
  );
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

  let part: Cow<'static, str> = read.into_partial();
  let whole = <Cow<'static, str> as OwnedShape>::complete(part).unwrap();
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
  costs(Rc::new(7_u32), 4, 4);
  costs(
    vec![String::from("ab"); 1_000],
    1_000 * size_of::<&str>(),
    1_000 * (size_of::<String>() + 2),
  );
}
