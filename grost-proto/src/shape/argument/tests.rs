use std::{string::String, vec, vec::Vec};

use super::*;
use crate::{
  groto::Groto,
  testing::{Single, written, written_part},
};

/// The scope of a schema, as the crate has it that holds the schema.
enum Scope {}

impl Nullness<Scope> for u32 {
  type NonNull = Self;
}

impl Nullness<Scope> for String {
  type NonNull = Self;
}

impl Nullness<Scope> for &str {
  type NonNull = Self;
}

type NonNull<T> = <T as Nullness<Scope>>::NonNull;
type Value<T> = <T as Encodable<Groto>>::Value;

/// `T!` as a message writes it that knows `T` alone.
fn not_null<T: EncodeParam<Scope, Groto>>(value: &NonNull<T>) -> Vec<u8> {
  let bytes = written::<Value<T>, NonNull<T>>(value);
  assert_eq!(written_part::<Value<T>, NonNull<T>>(value), bytes);
  bytes
}

/// There and back, for an argument that owns what it holds. `T!` has the partial value of `T`.
fn whole<T: Param<Scope, Groto>>(value: NonNull<T>) -> (Option<Vec<u8>>, bool) {
  let budget = &mut Default::default();
  let part = <NonNull<T> as Complete>::into_partial_value(value, budget).unwrap();
  let bytes = part.as_ref().map(written_part::<Value<T>, T::PartialValue>);
  let back = part.map(|part| <T as Complete>::complete_value(part, budget));
  (bytes, back.is_some_and(|back| back.is_ok()))
}

#[test]
fn one_bound_for_an_argument() {
  assert_eq!(not_null::<u32>(&300), [0xac, 0x02]);
  assert_eq!(not_null::<Option<u32>>(&300), [0xac, 0x02]);
  assert_eq!(not_null::<&str>(&"a"), [1, b'a']);
  assert_eq!(not_null::<Option<&str>>(&"a"), [1, b'a']);
  assert_eq!(written::<Single<Option<u32>>, _>(&Some(300)), [0xac, 0x02]);

  assert_eq!(whole::<Option<u32>>(300), (Some(vec![0xac, 0x02]), true));
  let text = whole::<Option<String>>(String::from("a"));
  assert_eq!(text, (Some(vec![1, b'a']), true));
}
