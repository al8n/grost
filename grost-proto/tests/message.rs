//! A message written by hand, read and written in both of its shapes: each delivery of a container,
//! and each policy for a field that comes twice.
#![cfg(any(feature = "std", feature = "alloc"))]

mod sample;

use core::mem::MaybeUninit;
use std::{format, process::Command, string::String, vec, vec::Vec};

use grost_proto::{
  context::{
    Common,
    DuplicateFieldPolicy::{LastWins, ProtobufMerge, Refuse},
    Flags,
  },
  error::{DecodeError, DecodeErrorKind, EncodeError, NoRoom},
  groto::{Context, append, decode, encode, encode_to, encoded_len, to_vec},
};

use DecodeErrorKind::{
  DuplicateElement, DuplicateField, DuplicateKey, InvalidEntry, InvalidExtension, LengthMismatch,
  MissingField, MixedDelivery, UnexpectedNullElement,
};
use sample::{Sample, SampleRef};

/// The bytes that hexadecimal digits stand for, with any spaces between.
fn hex(digits: &str) -> Vec<u8> {
  digits
    .split_whitespace()
    .map(|byte| u8::from_str_radix(byte, 16).expect("two hexadecimal digits"))
    .collect()
}

/// `id` 1, `on` true, and the four containers that may not be null, empty.
const SMALL: [(u32, &str); 6] = [
  (1, "08 01"),
  (3, "1b 01 00"),
  (5, "2b 01 00"),
  (6, "33 01 00"),
  (7, "3b 01 00"),
  (8, "40 01"),
];

/// The smallest message with `records` in the place of the field `tag`, and where they begin.
fn around(tag: u32, records: &str) -> (Vec<u8>, usize) {
  let part = |keep: &dyn Fn(u32) -> bool| -> Vec<u8> {
    SMALL
      .iter()
      .filter(|field| keep(field.0))
      .flat_map(|field| hex(field.1))
      .collect()
  };
  let before = part(&|field| field < tag);
  let at = before.len();
  let body = [before, hex(records), part(&|field| field > tag)].concat();
  (body, at)
}

/// What a shape says to a body: the bytes of what it read, or the refusal.
type Said = Result<Vec<u8>, DecodeError>;

fn owned(body: &[u8], common: Common) -> Said {
  let context = Context::default().with_common(common);
  let message = decode::<Sample>(body, &context)?;
  Ok(to_vec(&message, &context).unwrap())
}

fn borrowed(body: &[u8], common: Common) -> Said {
  let context = Context::default().with_common(common);
  let message = decode::<SampleRef<'_>>(body, &context)?;
  Ok(to_vec(&message, &context).unwrap())
}

/// What is expected of records in the place of a field: the records that are written there again, or
/// the refusal and where it stands, counted from the first of the records.
type Expected = Result<&'static str, (DecodeErrorKind, usize)>;

#[track_caller]
fn check(said: Said, tag: u32, expected: Expected) {
  let (body, at) = around(tag, expected.unwrap_or(""));
  let expected = expected.map(|_| body).map_err(|(kind, offset)| {
    // A field that is missing is refused where the body begins.
    let at = if matches!(kind, MissingField(_)) {
      0
    } else {
      at
    };
    DecodeError::new(kind, at + offset)
  });
  assert_eq!(said, expected);
}

/// Each row under `Refuse`, `LastWins` and `ProtobufMerge`, for the owned shape and the borrowed one.
#[track_caller]
fn twice(tag: u32, records: &str, owned_says: [Expected; 3], borrowed_says: [Expected; 3]) {
  let (body, _) = around(tag, records);
  for (i, policy) in [Refuse, LastWins, ProtobufMerge].into_iter().enumerate() {
    let common = Common::default().with_duplicates(policy);
    check(owned(&body, common), tag, owned_says[i]);
    check(borrowed(&body, common), tag, borrowed_says[i]);
  }
}

/// The same for both shapes.
#[track_caller]
fn both(tag: u32, records: &str, says: [Expected; 3]) {
  twice(tag, records, says, says);
}

const WHOLE: &str = "08 ac 02 12 03 41 64 61 1b 09 02 01 00 00 00 2c 01 00 00 22 01 61 27 02 00 22 00 \
                     2a 05 0a 01 61 10 01 2a 03 0a 01 62 33 09 02 03 00 00 00 01 00 00 00 \
                     3a 05 01 01 00 00 00 3a 01 00 40 01";

/// As [`WHOLE`], as an owned message writes it: the set in its order.
const WHOLE_SORTED: &str = "08 ac 02 12 03 41 64 61 1b 09 02 01 00 00 00 2c 01 00 00 22 01 61 27 02 \
                            00 22 00 2a 05 0a 01 61 10 01 2a 03 0a 01 62 33 09 02 01 00 00 00 03 00 \
                            00 00 3a 05 01 01 00 00 00 3a 01 00 40 01";

/// Each container of [`WHOLE`] in its other delivery.
const TURNED: &str = "08 ac 02 12 03 41 64 61 18 01 18 ac 02 23 06 07 05 01 61 00 00 \
                      2b 0e 05 01 61 01 62 01 01 00 00 00 00 00 00 00 30 03 30 01 \
                      3b 09 02 05 01 01 00 00 00 01 00 40 01";

#[test]
fn three_bodies() {
  let context = Context::default();
  let small: Vec<u8> = SMALL.iter().flat_map(|field| hex(field.1)).collect();
  assert_eq!(owned(&small, Common::default()), Ok(small.clone()));
  assert_eq!(borrowed(&small, Common::default()), Ok(small.clone()));

  for body in [hex(WHOLE), hex(TURNED)] {
    assert_eq!(owned(&body, Common::default()), Ok(hex(WHOLE_SORTED)));
    assert_eq!(borrowed(&body, Common::default()), Ok(hex(WHOLE)));
  }
  let read = |body: &[u8]| decode::<Sample>(body, &context).unwrap();
  assert_eq!(read(&hex(WHOLE)), read(&hex(TURNED)));
}

#[test]
fn a_field_that_comes_twice() {
  both(
    1,
    "08 01 08 02",
    [Err((DuplicateField, 2)), Ok("08 02"), Ok("08 02")],
  );
  both(
    3,
    "1b 05 01 01 00 00 00 1b 05 01 02 00 00 00",
    [
      Err((DuplicateField, 7)),
      Ok("1b 05 01 02 00 00 00"),
      Ok("1b 09 02 01 00 00 00 02 00 00 00"),
    ],
  );
  both(
    3,
    "1b 05 01 01 00 00 00 18 02",
    [
      Err((MixedDelivery, 7)),
      Ok("1b 05 01 02 00 00 00"),
      Ok("1b 09 02 01 00 00 00 02 00 00 00"),
    ],
  );
  both(
    3,
    "18 01 1b 05 01 02 00 00 00",
    [
      Err((MixedDelivery, 2)),
      Ok("1b 05 01 02 00 00 00"),
      Ok("1b 09 02 01 00 00 00 02 00 00 00"),
    ],
  );
  both(
    3,
    "18 01 1b 05 01 02 00 00 00 18 03",
    [
      Err((MixedDelivery, 2)),
      Ok("1b 05 01 03 00 00 00"),
      Ok("1b 0d 03 01 00 00 00 02 00 00 00 03 00 00 00"),
    ],
  );
  // Another field between two elements. It is written in its place, in front of the list.
  let between = Ok("12 01 78 1b 09 02 01 00 00 00 02 00 00 00");
  both(3, "18 01 12 01 78 18 02", [between, between, between]);
  both(
    4,
    "22 01 61 27 02 00 23 03 03 00 00",
    [
      Err((MixedDelivery, 6)),
      Ok("27 02 00"),
      Ok("22 01 61 27 02 00 27 02 00"),
    ],
  );
  both(
    5,
    "2b 07 02 01 61 01 00 00 00 2b 08 03 01 62 00 00 00 00 00",
    [
      Err((DuplicateField, 9)),
      Ok("2a 03 0a 01 62"),
      Ok("2a 05 0a 01 61 10 01 2a 03 0a 01 62"),
    ],
  );
  both(
    7,
    "3a 05 01 01 00 00 00 3b 07 01 05 01 02 00 00 00",
    [
      Err((MixedDelivery, 7)),
      Ok("3a 05 01 02 00 00 00"),
      Ok("3a 05 01 01 00 00 00 3a 05 01 02 00 00 00"),
    ],
  );
  // A record that the policy refuses is not read. This one has a wrong count.
  both(
    3,
    "1b 01 00 1b 05 02 01 00 00 00",
    [
      Err((DuplicateField, 3)),
      Err((LengthMismatch, 5)),
      Err((LengthMismatch, 5)),
    ],
  );
}

/// The rows in which the two shapes differ: only the owned one looks for a repeat.
#[test]
fn a_key_and_an_element_that_come_twice() {
  let kept = Ok("2a 05 0a 01 61 10 01 2a 05 0a 01 61 10 02");
  twice(
    5,
    "2a 05 0a 01 61 10 01 2a 05 0a 01 61 10 02",
    [Err((DuplicateKey, 7)); 3],
    [kept; 3],
  );
  let kept = Ok("33 09 02 01 00 00 00 01 00 00 00");
  twice(6, "30 01 30 01", [Err((DuplicateElement, 2)); 3], [kept; 3]);
  twice(
    6,
    "33 05 01 01 00 00 00 33 09 02 02 00 00 00 01 00 00 00",
    [
      Err((DuplicateField, 7)),
      Ok("33 09 02 01 00 00 00 02 00 00 00"),
      Err((DuplicateElement, 7)),
    ],
    [
      Err((DuplicateField, 7)),
      Ok("33 09 02 02 00 00 00 01 00 00 00"),
      Ok("33 0d 03 01 00 00 00 02 00 00 00 01 00 00 00"),
    ],
  );
}

#[test]
fn flags_that_are_off() {
  let lenient = Common::default().with_flags(Flags::empty());
  let (body, _) = around(5, "2a 05 0a 01 61 10 01 2a 05 0a 01 61 10 02");
  check(owned(&body, lenient), 5, Ok("2a 05 0a 01 61 10 02"));
  let (body, _) = around(6, "30 01 30 01");
  check(owned(&body, lenient), 6, Ok("33 05 01 01 00 00 00"));
  let (body, _) = around(6, "33 05 01 01 00 00 00 33 09 02 02 00 00 00 01 00 00 00");
  check(
    owned(&body, lenient.with_duplicates(ProtobufMerge)),
    6,
    Ok("33 09 02 01 00 00 00 02 00 00 00"),
  );
}

#[test]
fn refused_under_every_policy() {
  let rows: [(u32, &str, Expected); 9] = [
    (3, "1f 02 00", Err((UnexpectedNullElement, 0))),
    (5, "2f 02 00", Err((UnexpectedNullElement, 0))),
    (6, "37 02 00", Err((UnexpectedNullElement, 0))),
    (2, "17 02 00", Err((UnexpectedNullElement, 0))),
    // What may not stand there is named before its length is read.
    (3, "1f 02 01 00", Err((UnexpectedNullElement, 0))),
    (4, "27 02 01 00", Err((InvalidExtension, 2))),
    (3, "", Err((MissingField("Sample.sizes"), 0))),
    (5, "2a 05 10 01 0a 01 61", Err((InvalidEntry, 2))),
    (7, "3a 05 02 01 00 00 00", Err((LengthMismatch, 2))),
  ];
  for (tag, records, expected) in rows {
    both(tag, records, [expected; 3]);
  }
}

/// A record that is no part of its field is skipped, and the field is as if it were not there.
#[test]
fn unknown_fields() {
  for record in ["10 01", "17 01 00", "17 03 01 aa", "13 01 00", "48 01"] {
    let (body, _) = around(2, record);
    let small = around(2, "").0;
    assert_eq!(
      owned(&body, Common::default()),
      Ok(small.clone()),
      "{record}"
    );
    assert_eq!(borrowed(&body, Common::default()), Ok(small), "{record}");
  }
}

#[test]
fn the_entry_points() {
  let context = Context::default();
  let body = hex(WHOLE);
  let message = decode::<SampleRef<'_>>(&body, &context).unwrap();
  let len = body.len();
  assert_eq!(encoded_len(&message, &context), len);

  let mut memory = vec![MaybeUninit::uninit(); len + 8];
  let front = memory.as_ptr().addr();
  let written = encode(&message, &mut memory, &context).unwrap();
  assert_eq!(written.as_ptr().addr(), front);
  assert_eq!(written, &body[..]);

  let mut memory = vec![MaybeUninit::uninit(); len - 1];
  let refused = encode(&message, &mut memory, &context).map(|written| written.len());
  assert_eq!(refused, Err(EncodeError::NoRoom(NoRoom::new(len, len - 1))));

  let mut memory = vec![0; len + 8];
  let mut slot = &mut memory[..];
  assert_eq!(encode_to(&message, &mut slot, &context), Ok(len));
  assert_eq!(slot.len(), 8);
  assert_eq!(memory[..len], body);

  let mut buffer = vec![7, 8, 9];
  append(&message, &mut buffer, &context).unwrap();
  assert_eq!(buffer[..3], [7, 8, 9]);
  assert_eq!(buffer[3..], body);

  assert_eq!(to_vec(&message, &context).unwrap(), body);
}

/// How many bodies the script makes.
const COUNT: usize = 50_000;

/// Each result that the bodies have to bring about, or else the comparison says little.
const RESULTS: [&str; 16] = [
  "ok",
  "UnexpectedEnd",
  "OverlongVarint",
  "IntegerOverflow",
  "InvalidTag",
  "InvalidExtension",
  "LengthMismatch",
  "NonZeroNullSlot",
  "InvalidBool",
  "InvalidUtf8",
  "UnexpectedNullElement",
  "DuplicateField",
  "MixedDelivery",
  "DuplicateKey",
  "DuplicateElement",
  "InvalidEntry",
];

/// What a shape says, as the script says it.
fn verdict(said: Said) -> String {
  match said {
    Ok(bytes) if bytes.is_empty() => "-".into(),
    Ok(bytes) => bytes.iter().map(|byte| format!("{byte:02x}")).collect(),
    Err(error) => {
      // The script gives a missing field no name.
      let kind = format!("{:?}", error.kind());
      let name = kind.split('(').next().unwrap_or_default();
      format!("{name}@{}", error.offset())
    }
  }
}

/// Whole bodies, against the reference. Set `GROST_SEED` to the seed that a failure prints, to see it
/// again.
#[test]
#[ignore = "needs python3"]
fn random_bodies() {
  let seed = std::env::var("GROST_SEED").unwrap_or_else(|_| "1".into());
  let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/reference/messages.py");
  let output = Command::new("python3")
    .args(["-I", script, &seed, &COUNT.to_string()])
    .output()
    .expect("python3 starts");
  assert!(
    output.status.success(),
    "seed {seed}: {}",
    String::from_utf8_lossy(&output.stderr)
  );

  let lines = String::from_utf8(output.stdout).expect("the script prints ASCII");
  let mut count = 0;
  let mut seen = [0; RESULTS.len()];
  let mut missing = 0;
  for line in lines.lines() {
    let mut parts = line.split(' ');
    let mut part = || parts.next().expect("a policy, a body and two results");
    let (policy, body, owned_says, borrowed_says) = (part(), part(), part(), part());
    let policy = match policy {
      "Refuse" => Refuse,
      "LastWins" => LastWins,
      "ProtobufMerge" => ProtobufMerge,
      other => panic!("no policy {other}"),
    };
    let common = Common::default().with_duplicates(policy);
    let body: Vec<u8> = if body == "-" {
      Vec::new()
    } else {
      (0..body.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&body[at..at + 2], 16).expect("two hexadecimal digits"))
        .collect()
    };
    assert_eq!(
      verdict(owned(&body, common)),
      owned_says,
      "seed {seed}, line: {line}"
    );
    assert_eq!(
      verdict(borrowed(&body, common)),
      borrowed_says,
      "seed {seed}, line: {line}"
    );
    for result in [owned_says, borrowed_says] {
      let name = result.split_once('@').map_or("ok", |(name, _)| name);
      match RESULTS.iter().position(|&known| known == name) {
        Some(index) => seen[index] += 1,
        // Too rare to ask for, or the one that has a name of its own.
        None => missing += usize::from(name == "MissingField"),
      }
    }
    count += 1;
  }
  assert_eq!(count, COUNT, "seed {seed}");
  assert!(
    !seen.contains(&0) && missing > 0,
    "seed {seed}: {RESULTS:?} {seen:?}"
  );
}
