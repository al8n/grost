//! Each option, through everything that a field's type can be.
use crate::options::*;
use clock::Timestamp;
use ids::UserId;
use traits::{grost::*, groto::*};

fn options() -> Options {
  let millis = Timestamp::from_millis;
  Options {
    a: 300,
    b: UserId(300),
    c: vec![1, 300],
    d: vec![1, 300],
    e: Some(1),
    f: millis(1000),
    g: vec![vec![millis(1000)], vec![]],
    h: vec![UserId(1), UserId(300)],
  }
}
/// One record for each field.
const RECORDS: [&[u8]; 8] = [
  &[0x09, 0x2c, 1, 0, 0, 0, 0, 0, 0],
  &[0x11, 0x2c, 1, 0, 0, 0, 0, 0, 0],
  &[0x1b, 4, 2, 1, 0xac, 2],
  &[0x23, 4, 2, 1, 0xac, 2],
  &[0x29, 1, 0, 0, 0, 0, 0, 0, 0],
  &[0x31, 0xe8, 3, 0, 0, 0, 0, 0, 0],
  &[0x3b, 13, 2, 9, 1, 0xe8, 3, 0, 0, 0, 0, 0, 0, 1, 0],
  &[0x43, 4, 2, 1, 0xac, 2],
];

#[test]
fn every_option() {
  let ctx = Context::default();
  let mut cx = DecodeCx::<Groto>::new(&ctx, 1 << 20);
  let (options, bytes) = (options(), RECORDS.concat());
  assert_eq!(options.body(&ctx).unwrap(), bytes);
  assert_eq!(Options::decode(&bytes, &ctx).unwrap(), options);
  let r = OptionsRef::decode(&bytes, &ctx).unwrap();
  assert_eq!(r.body(&ctx).unwrap(), bytes);
  let back = <OptionsRef<'_> as IntoOwnedShape<Groto, Options>>::to_owned_shape(&r, &mut cx);
  assert_eq!(back.unwrap(), options);
  // The view stands over the varints that the option asked for.
  assert_eq!((r.c.is_indexed(), r.c.get(1)), (false, Some(300)));
  assert_eq!((r.h.is_indexed(), r.h.get(1)), (false, Some(UserId(300))));
}

/// A null behind an option is no record, as without one.
#[test]
fn a_null_behind_an_option() {
  let ctx = Context::default();
  let none = Options {
    e: None,
    ..options()
  };
  let bytes = [&RECORDS[..4], &RECORDS[5..]].concat().concat();
  assert_eq!(none.body(&ctx).unwrap(), bytes);
  assert_eq!(Options::decode(&bytes, &ctx).unwrap(), none);
  assert_eq!(OptionsRef::decode(&bytes, &ctx).unwrap().e, None);
}

/// The encoding that the type has by itself is not the field's any more, so its record is unknown.
#[test]
fn the_other_encoding_is_not_the_fields() {
  let ctx = Context::default();
  let bytes = [&[0x08, 0xac, 2][..], &RECORDS[1..].concat()].concat();
  assert_eq!(Options::decode(&bytes, &ctx).err(), Some("Options.a"));
  assert_eq!(OptionsRef::decode(&bytes, &ctx).err(), Some("Options.a"));
}
