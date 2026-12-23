use core::fmt::Debug;
use std::{string::String, vec, vec::Vec};

use DecodeErrorKind::{InvalidEntry, InvalidTag, UnexpectedEnd};

use super::*;
use crate::{
  codec::{Decode, Encode, Whole},
  groto::{
    Context,
    stream::{StreamIds, map_len, write_map},
  },
  shape::Encodable,
  testing::{Refusal, Single, both_ways},
};

/// Reads all of `bytes` as one entry.
fn read<'de, K, V>(bytes: &'de [u8]) -> Result<(K, V), Refusal>
where
  K: Encodable<Groto> + Decode<'de, Groto, Single<K>>,
  V: Encodable<Groto> + Decode<'de, Groto, Single<V>>,
{
  let context = Context::default();
  let mut r = Reader::new(bytes);
  let entry = read_entry::<Single<K>, Single<V>, K, V>(
    &mut r,
    &mut DecodeCx::new(&context),
    K::decode,
    V::decode,
    V::null,
  )
  .map_err(|error| (error.kind(), error.offset()))?;
  assert!(r.is_empty());
  Ok(entry)
}

fn written<K, V>(entry: &(K, V)) -> Vec<u8>
where
  K: Encodable<Groto> + Encode<Groto, Single<K>>,
  V: Encodable<Groto> + Encode<Groto, Single<V>>,
{
  let ids = StreamIds::map(1);
  let entries = || core::iter::once((&entry.0, &entry.1));
  let bytes = both_ways(
    |cx| map_len::<Single<K>, Single<V>, K, V, _, _>(&ids, entries(), &Whole, cx),
    |out, cx| write_map::<Single<K>, Single<V>, K, V, _, _>(&ids, entries(), &Whole, out, cx),
  );
  assert_eq!(bytes[0], 0x0a);
  bytes[1..].to_vec()
}

#[track_caller]
fn same<K, V>(key: K, value: V, bytes: &[u8])
where
  K: Encodable<Groto> + for<'de> Decode<'de, Groto, Single<K>> + PartialEq + Debug,
  V: Encodable<Groto> + for<'de> Decode<'de, Groto, Single<V>> + PartialEq + Debug,
{
  let entry = (key, value);
  assert_eq!(written(&entry), bytes);
  assert_eq!(read::<K, V>(bytes), Ok(entry));
  for end in 0..bytes.len() {
    assert!(read::<K, V>(&bytes[..end]).is_err());
  }
}

fn text(s: &str) -> String {
  String::from(s)
}

#[test]
fn entries() {
  same(text("a"), Some(1_u32), &[0x05, 0x0a, 1, b'a', 0x10, 1]);
  same(text("b"), None::<u32>, &[0x03, 0x0a, 1, b'b']);
  same(300_u32, text("x"), &[0x06, 0x08, 0xac, 0x02, 0x12, 1, b'x']);
  same(
    text("a"),
    vec![1_u32],
    &[0x0a, 0x0a, 1, b'a', 0x13, 0x05, 0x01, 1, 0, 0, 0],
  );
  same(true, -5_i32, &[0x04, 0x08, 0x01, 0x10, 0x09]);
}

/// An entry is a key and then a value.
#[test]
fn entries_that_are_refused() {
  for (bytes, refusal) in [
    (&[0x05, 0x10, 1, 0x0a, 1, b'a'][..], (InvalidEntry, 1)),
    (&[0x03, 0x0a, 1, b'a'], (InvalidEntry, 4)),
  ] {
    assert_eq!(read::<String, u32>(bytes), Err(refusal));
  }
  for (bytes, refusal) in [
    (&[0x00][..], (InvalidEntry, 1)),
    (&[0x05, 0x0a, 1, b'a', 0x08, 1], (InvalidEntry, 4)),
    (&[0x07, 0x0a, 1, b'a', 0x10, 1, 0x10, 1], (InvalidEntry, 6)),
    (
      &[0x07, 0x0a, 1, b'a', 0x12, 2, b'h', b'i'],
      (InvalidEntry, 4),
    ),
    (&[0x06, 0x0a, 1, b'a', 0x17, 2, 0], (InvalidEntry, 4)),
    (&[0x07, 0x0a, 1, b'a', 0x10, 1, 0x18, 1], (InvalidEntry, 6)),
    (&[0x04, 0x0a, 1, b'a', 0x02], (InvalidTag, 4)),
    (&[0x04, 0x0a, 1, b'a'], (UnexpectedEnd, 1)),
  ] {
    assert_eq!(read::<String, Option<u32>>(bytes), Err(refusal));
  }
}
