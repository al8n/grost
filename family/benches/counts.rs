//! What a read and a write of the family's messages cost, to be counted in instructions.
//!
//! `counts CASE TIMES` does one thing so many times, and CI runs it under callgrind: the count for a
//! number of times, less the count for none. `counts` without a case prints the cases.
//!
//! Two cases stand beside the family's own, to say what its form costs:
//! - `read-..-one-match` reads through a loop with one `match`, on the identifier of a record. The
//!   family asks first which field a record belongs to, and then matches the field.
//! - `write-..-plain` writes each field without asking a selector about it.

use std::{hint::black_box, mem::MaybeUninit};

use grost_family::{
  scalars::{Color, PartialScalars, Scalars, ScalarsSelector, Shade},
  thread::{PartialThread, Thread, ThreadSelector},
  user::{PartialUser, User, UserSelector},
};
use grost_proto::{
  codec::Whole,
  context::{DecodeCx, SizeCx, WriteCx},
  error::{DecodeError, EncodeError},
  groto::{
    Body, Context, Groto, Out, Reader, SingleOf, decode, encode,
    encoding::{Fixed64, Fixed128, Fixed256, Varint},
    field::{self, Form, Head, finish_field, read_fields},
    partial_decode, selector,
    stream::StreamIds,
    to_vec,
  },
  marker::{BytesMarker, ListMarker, NullMarker, ScalarMarker},
  selector::Place,
};
use packvec::{Bytes, Utf8Bytes};

type Id = ScalarMarker<[u8; 16], Fixed128>;
type Digest = NullMarker<ScalarMarker<[u8; 32], Fixed256>>;
type Stamp = ScalarMarker<u64, Fixed64>;
type Step = ScalarMarker<i32, Varint>;

const USER_ID: Head = Head::field::<SingleOf<u32>>(1);
const NAME: Head = Head::field::<SingleOf<Utf8Bytes>>(2);
const NICK: Head = Head::field::<SingleOf<Option<Utf8Bytes>>>(3);
const ADMIN: Head = Head::field::<SingleOf<bool>>(4);

const SMALL: Head = Head::field::<SingleOf<Option<u8>>>(1);
const SIGNED: Head = Head::field::<SingleOf<i32>>(2);
const LONG: Head = Head::field::<SingleOf<Option<i64>>>(3);
const WIDE: Head = Head::field::<SingleOf<Option<u128>>>(4);
const HALF: Head = Head::field::<SingleOf<Option<f32>>>(5);
const REAL: Head = Head::field::<SingleOf<f64>>(6);
const LETTER: Head = Head::field::<SingleOf<Option<char>>>(7);
const COLOR: Head = Head::field::<SingleOf<Color>>(8);
const SHADE: Head = Head::field::<SingleOf<Option<Shade>>>(9);
const BLOB: Head = Head::field::<BytesMarker>(10);
const ID: Head = Head::field::<Id>(11);
const DIGEST: Head = Head::field::<Digest>(12);
const STAMP: Head = Head::field::<Stamp>(16);
const STEPS: StreamIds = StreamIds::list::<Step>(17);

/// The identifier of a record, where the loop takes it for the field. No field of the bodies here is
/// a container, so none of them asks for its place.
#[derive(Clone, Copy)]
struct Identifier(u32);

impl From<Identifier> for u32 {
  fn from(_: Identifier) -> Self {
    0
  }
}

impl Place for Identifier {
  const PLACES: u32 = 1;
}

fn user_one_match(body: &[u8], context: &Context) -> Result<User, DecodeError> {
  const ID_VALUE: u32 = USER_ID.identifier();
  const NAME_VALUE: u32 = NAME.identifier();
  const NICK_VALUE: u32 = NICK.identifier();
  const ADMIN_VALUE: u32 = ADMIN.identifier();
  let r = &mut Reader::new(body);
  let cx = &mut DecodeCx::<Groto>::new(context);
  let at = r.offset();
  let (mut id, mut name, mut nick, mut admin) = (None, None, None, None);
  let every = |key: grost_proto::groto::Key| Some((Identifier(key.identifier()), Form::Value));
  read_fields::<1, _, _>(r, cx, every, |field, record| match field.0 {
    ID_VALUE => record.value::<SingleOf<u32>, _>(&mut id),
    NAME_VALUE => record.value::<SingleOf<Utf8Bytes>, _>(&mut name),
    NICK_VALUE => record.value::<SingleOf<Option<Utf8Bytes>>, _>(&mut nick),
    ADMIN_VALUE => record.value::<SingleOf<bool>, _>(&mut admin),
    _ => unreachable!("the body has no other record"),
  })?;
  Ok(User {
    id: finish_field::<SingleOf<u32>, _, _>(id, "User.id", at, cx)?,
    name: finish_field::<SingleOf<Utf8Bytes>, _, _>(name, "User.name", at, cx)?,
    nick: finish_field::<SingleOf<Option<Utf8Bytes>>, _, _>(nick, "User.nick", at, cx)?,
    admin: finish_field::<SingleOf<bool>, _, _>(admin, "User.admin", at, cx)?,
  })
}

/// `steps` is a container, and the body here has none.
fn scalars_one_match(body: &[u8], context: &Context) -> Result<Scalars, DecodeError> {
  const SMALL_VALUE: u32 = SMALL.identifier();
  const SIGNED_VALUE: u32 = SIGNED.identifier();
  const LONG_VALUE: u32 = LONG.identifier();
  const WIDE_VALUE: u32 = WIDE.identifier();
  const HALF_VALUE: u32 = HALF.identifier();
  const REAL_VALUE: u32 = REAL.identifier();
  const LETTER_VALUE: u32 = LETTER.identifier();
  const COLOR_VALUE: u32 = COLOR.identifier();
  const SHADE_VALUE: u32 = SHADE.identifier();
  const BLOB_VALUE: u32 = BLOB.identifier();
  const ID_VALUE: u32 = ID.identifier();
  const DIGEST_VALUE: u32 = DIGEST.identifier();
  const STAMP_VALUE: u32 = STAMP.identifier();
  let r = &mut Reader::new(body);
  let cx = &mut DecodeCx::<Groto>::new(context);
  let at = r.offset();
  let (mut small, mut signed, mut long, mut wide, mut half) = (None, None, None, None, None);
  let (mut real, mut letter, mut color, mut shade, mut blob) = (None, None, None, None, None);
  let (mut id, mut digest, mut stamp) = (None, None, None);
  let every = |key: grost_proto::groto::Key| Some((Identifier(key.identifier()), Form::Value));
  read_fields::<1, _, _>(r, cx, every, |field, record| match field.0 {
    SMALL_VALUE => record.value::<SingleOf<Option<u8>>, _>(&mut small),
    SIGNED_VALUE => record.value::<SingleOf<i32>, _>(&mut signed),
    LONG_VALUE => record.value::<SingleOf<Option<i64>>, _>(&mut long),
    WIDE_VALUE => record.value::<SingleOf<Option<u128>>, _>(&mut wide),
    HALF_VALUE => record.value::<SingleOf<Option<f32>>, _>(&mut half),
    REAL_VALUE => record.value::<SingleOf<f64>, _>(&mut real),
    LETTER_VALUE => record.value::<SingleOf<Option<char>>, _>(&mut letter),
    COLOR_VALUE => record.value::<SingleOf<Color>, _>(&mut color),
    SHADE_VALUE => record.value::<SingleOf<Option<Shade>>, _>(&mut shade),
    BLOB_VALUE => record.value::<BytesMarker, _>(&mut blob),
    ID_VALUE => record.value::<Id, _>(&mut id),
    DIGEST_VALUE => record.value::<Digest, _>(&mut digest),
    STAMP_VALUE => record.value::<Stamp, _>(&mut stamp),
    _ => unreachable!("the body has no other record"),
  })?;
  Ok(Scalars {
    small: finish_field::<SingleOf<Option<u8>>, _, _>(small, "Scalars.small", at, cx)?,
    signed: finish_field::<SingleOf<i32>, _, _>(signed, "Scalars.signed", at, cx)?,
    long: finish_field::<SingleOf<Option<i64>>, _, _>(long, "Scalars.long", at, cx)?,
    wide: finish_field::<SingleOf<Option<u128>>, _, _>(wide, "Scalars.wide", at, cx)?,
    half: finish_field::<SingleOf<Option<f32>>, _, _>(half, "Scalars.half", at, cx)?,
    real: finish_field::<SingleOf<f64>, _, _>(real, "Scalars.real", at, cx)?,
    letter: finish_field::<SingleOf<Option<char>>, _, _>(letter, "Scalars.letter", at, cx)?,
    color: finish_field::<SingleOf<Color>, _, _>(color, "Scalars.color", at, cx)?,
    shade: finish_field::<SingleOf<Option<Shade>>, _, _>(shade, "Scalars.shade", at, cx)?,
    blob: finish_field::<BytesMarker, _, _>(blob, "Scalars.blob", at, cx)?,
    id: finish_field::<Id, _, _>(id, "Scalars.id", at, cx)?,
    digest: finish_field::<Digest, _, _>(digest, "Scalars.digest", at, cx)?,
    stamp: finish_field::<Stamp, _, _>(stamp, "Scalars.stamp", at, cx)?,
    steps: None,
  })
}

struct PlainUser<'a>(&'a User);

impl Body for PlainUser<'_> {
  fn body_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize {
    let user = self.0;
    field::len::<SingleOf<u32>, _, _>(&USER_ID, Some(&user.id), &Whole, cx)
      + field::len::<SingleOf<Utf8Bytes>, _, _>(&NAME, Some(&user.name), &Whole, cx)
      + field::len::<SingleOf<Option<Utf8Bytes>>, _, _>(&NICK, Some(&user.nick), &Whole, cx)
      + field::len::<SingleOf<bool>, _, _>(&ADMIN, Some(&user.admin), &Whole, cx)
  }

  fn encode_body(&self, out: &mut Out<'_>, cx: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
    let user = self.0;
    field::put::<SingleOf<u32>, _, _>(&USER_ID, Some(&user.id), &Whole, out, cx)?;
    field::put::<SingleOf<Utf8Bytes>, _, _>(&NAME, Some(&user.name), &Whole, out, cx)?;
    field::put::<SingleOf<Option<Utf8Bytes>>, _, _>(&NICK, Some(&user.nick), &Whole, out, cx)?;
    field::put::<SingleOf<bool>, _, _>(&ADMIN, Some(&user.admin), &Whole, out, cx)
  }
}

struct PlainScalars<'a>(&'a Scalars);

impl Body for PlainScalars<'_> {
  fn body_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize {
    let s = self.0;
    let mut len = field::len::<SingleOf<Option<u8>>, _, _>(&SMALL, Some(&s.small), &Whole, cx);
    len += field::len::<SingleOf<i32>, _, _>(&SIGNED, Some(&s.signed), &Whole, cx);
    len += field::len::<SingleOf<Option<i64>>, _, _>(&LONG, Some(&s.long), &Whole, cx);
    len += field::len::<SingleOf<Option<u128>>, _, _>(&WIDE, Some(&s.wide), &Whole, cx);
    len += field::len::<SingleOf<Option<f32>>, _, _>(&HALF, Some(&s.half), &Whole, cx);
    len += field::len::<SingleOf<f64>, _, _>(&REAL, Some(&s.real), &Whole, cx);
    len += field::len::<SingleOf<Option<char>>, _, _>(&LETTER, Some(&s.letter), &Whole, cx);
    len += field::len::<SingleOf<Color>, _, _>(&COLOR, Some(&s.color), &Whole, cx);
    len += field::len::<SingleOf<Option<Shade>>, _, _>(&SHADE, Some(&s.shade), &Whole, cx);
    len += field::len::<BytesMarker, _, _>(&BLOB, Some(&s.blob), &Whole, cx);
    len += field::len::<Id, _, _>(&ID, Some(&s.id), &Whole, cx);
    len += field::len::<Digest, _, _>(&DIGEST, Some(&s.digest), &Whole, cx);
    len += field::len::<Stamp, _, _>(&STAMP, Some(&s.stamp), &Whole, cx);
    len + field::len::<ListMarker<Step>, _, _>(STEPS.packed(), s.steps.as_ref(), &Whole, cx)
  }

  fn encode_body(&self, out: &mut Out<'_>, cx: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
    let s = self.0;
    field::put::<SingleOf<Option<u8>>, _, _>(&SMALL, Some(&s.small), &Whole, out, cx)?;
    field::put::<SingleOf<i32>, _, _>(&SIGNED, Some(&s.signed), &Whole, out, cx)?;
    field::put::<SingleOf<Option<i64>>, _, _>(&LONG, Some(&s.long), &Whole, out, cx)?;
    field::put::<SingleOf<Option<u128>>, _, _>(&WIDE, Some(&s.wide), &Whole, out, cx)?;
    field::put::<SingleOf<Option<f32>>, _, _>(&HALF, Some(&s.half), &Whole, out, cx)?;
    field::put::<SingleOf<f64>, _, _>(&REAL, Some(&s.real), &Whole, out, cx)?;
    field::put::<SingleOf<Option<char>>, _, _>(&LETTER, Some(&s.letter), &Whole, out, cx)?;
    field::put::<SingleOf<Color>, _, _>(&COLOR, Some(&s.color), &Whole, out, cx)?;
    field::put::<SingleOf<Option<Shade>>, _, _>(&SHADE, Some(&s.shade), &Whole, out, cx)?;
    field::put::<BytesMarker, _, _>(&BLOB, Some(&s.blob), &Whole, out, cx)?;
    field::put::<Id, _, _>(&ID, Some(&s.id), &Whole, out, cx)?;
    field::put::<Digest, _, _>(&DIGEST, Some(&s.digest), &Whole, out, cx)?;
    field::put::<Stamp, _, _>(&STAMP, Some(&s.stamp), &Whole, out, cx)?;
    field::put::<ListMarker<Step>, _, _>(STEPS.packed(), s.steps.as_ref(), &Whole, out, cx)
  }
}

fn user() -> User {
  User {
    id: 300,
    name: "Ada".into(),
    nick: Some("countess".into()),
    admin: true,
  }
}

/// Every field but `steps`.
fn scalars() -> Scalars {
  Scalars {
    small: Some(7),
    signed: -5,
    long: Some(i64::MIN),
    wide: Some(1),
    half: Some(1.5),
    real: 1.5,
    letter: Some('A'),
    color: Color::Blue,
    shade: Some(Shade::Unknown(-2)),
    blob: Bytes::copy_from_slice(&[0xde, 0xad]),
    id: [1; 16],
    digest: Some([2; 32]),
    stamp: 1000,
    steps: None,
  }
}

fn thread() -> Thread {
  Thread {
    id: 1,
    owner: user(),
    users: vec![user(), user()],
    comments: vec![],
    by_name: [("ada".into(), user())].into(),
    maybe: Some(vec![Some(user()), None]),
    by_nick: None,
  }
}

/// Does `what` `times` times.
fn times<T>(times: u32, mut what: impl FnMut() -> T) {
  for _ in 0..times {
    black_box(what());
  }
}

const CASES: [&str; 13] = [
  "read-user",
  "read-user-one-match",
  "read-scalars",
  "read-scalars-one-match",
  "read-thread",
  "part-user",
  "part-scalars",
  "part-thread",
  "write-user",
  "write-user-plain",
  "write-scalars",
  "write-scalars-plain",
  "write-thread",
];

fn main() {
  let mut args = std::env::args().skip(1).filter(|arg| arg != "--bench");
  let Some(case) = args.next() else {
    for case in CASES {
      println!("{case}");
    }
    return;
  };
  let n: u32 = args.next().map_or(1, |n| n.parse().expect("a number"));

  let context = Context::default();
  let (user, scalars, thread) = (user(), scalars(), thread());
  let user_body = to_vec(&user, &context).expect("written");
  let scalars_body = to_vec(&scalars, &context).expect("written");
  let thread_body = to_vec(&thread, &context).expect("written");
  // What the second loop and the second writer do is what the family does.
  assert_eq!(user_one_match(&user_body, &context), Ok(user.clone()));
  assert_eq!(
    scalars_one_match(&scalars_body, &context),
    Ok(scalars.clone())
  );
  assert_eq!(to_vec(&PlainUser(&user), &context), Ok(user_body.clone()));
  assert_eq!(
    to_vec(&PlainScalars(&scalars), &context),
    Ok(scalars_body.clone())
  );

  // The name; `id` and `stamp`; of the owner the id, and of each in `maybe` the nick.
  let user_part: UserSelector = selector::decode(&[0x04], &context).expect("a selector").0;
  let scalars_part: ScalarsSelector = selector::decode(&[0x80, 0x90, 0x01], &context)
    .expect("a selector")
    .0;
  let thread_part: ThreadSelector = selector::decode(&[0x89, 0x01, 0x03, 0x02, 0x08], &context)
    .expect("a selector")
    .0;
  let mut memory = [MaybeUninit::uninit(); 1024];

  match case.as_str() {
    "read-user" => times(n, || decode::<User>(black_box(&user_body), &context)),
    "read-user-one-match" => times(n, || user_one_match(black_box(&user_body), &context)),
    "read-scalars" => times(n, || decode::<Scalars>(black_box(&scalars_body), &context)),
    "read-scalars-one-match" => times(n, || scalars_one_match(black_box(&scalars_body), &context)),
    "read-thread" => times(n, || decode::<Thread>(black_box(&thread_body), &context)),
    "part-user" => times(n, || {
      partial_decode::<PartialUser, _>(black_box(&user_body), &user_part, &context)
    }),
    "part-scalars" => times(n, || {
      partial_decode::<PartialScalars, _>(black_box(&scalars_body), &scalars_part, &context)
    }),
    "part-thread" => times(n, || {
      partial_decode::<PartialThread, _>(black_box(&thread_body), &thread_part, &context)
    }),
    "write-user" => times(n, || {
      encode(black_box(&user), &mut memory, &context).map(|bytes| bytes.len())
    }),
    "write-user-plain" => times(n, || {
      encode(&PlainUser(black_box(&user)), &mut memory, &context).map(|bytes| bytes.len())
    }),
    "write-scalars" => times(n, || {
      encode(black_box(&scalars), &mut memory, &context).map(|bytes| bytes.len())
    }),
    "write-scalars-plain" => times(n, || {
      encode(&PlainScalars(black_box(&scalars)), &mut memory, &context).map(|bytes| bytes.len())
    }),
    "write-thread" => times(n, || {
      encode(black_box(&thread), &mut memory, &context).map(|bytes| bytes.len())
    }),
    other => panic!("no case {other}"),
  }
}
