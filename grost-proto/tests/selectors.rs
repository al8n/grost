//! Compares the reader and the writer of selectors with the reference, a script, on random selectors.
#![cfg(any(feature = "std", feature = "alloc"))]

use std::{fmt::Write, process::Command};

use grost_proto::groto::{
  Context,
  selector::{decode, to_vec},
};

grost_proto::message_selector! {
  /// Of a message with three numbers.
  tagged InnerSelector [] InnerIndex 1 {
    one want_one set_one: () = One 0,
    two want_two set_two: () = Two 1,
    three want_three set_three: () = Three 2,
  }
}

grost_proto::message_selector! {
  /// Of a message with nine fields, of which the fifth is a message.
  tagged NineSelector [] NineIndex 2 {
    a want_a set_a: () = A 0,
    b want_b set_b: () = B 1,
    c want_c set_c: () = C 2,
    d want_d set_d: () = D 3,
    inner want_inner set_inner: InnerSelector = Inner 4,
    f want_f set_f: () = F 5,
    g want_g set_g: () = G 6,
    h want_h set_h: () = H 7,
    i want_i set_i: () = I 8,
  }
}

/// How many selectors the script makes.
const COUNT: usize = 50_000;

/// Each result that the selectors have to bring about, or else the comparison says little: known
/// whole, known in part, and refused.
const RESULTS: [&str; 5] = [
  "known",
  "reported",
  "InvalidSelector",
  "OverlongVarint",
  "UnexpectedEnd",
];

/// Set `GROST_SEED` to the seed that a failure prints, to see it again.
#[test]
#[ignore = "needs python3"]
fn random_selectors() {
  let seed = std::env::var("GROST_SEED").unwrap_or_else(|_| "1".into());
  let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/reference/selection.py");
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
  let mut seen = [0; RESULTS.len()];
  for line in lines.lines() {
    let (input, expected) = line.split_once(' ').expect("a selector and its result");
    let (said, result) = says(&bytes(input));
    assert_eq!(said, expected, "seed {seed}, line: {line}");
    if let Some(index) = RESULTS.iter().position(|&known| known == result) {
      seen[index] += 1;
    }
  }
  assert_eq!(lines.lines().count(), COUNT, "seed {seed}");
  assert!(!seen.contains(&0), "seed {seed}: {RESULTS:?} {seen:?}");
}

/// What a reader takes from it, written again, and what it does not know. Or the refusal and its
/// place. And which of the results that is.
fn says(input: &[u8]) -> (String, String) {
  let (sel, unknown) = match decode::<NineSelector>(input, &Context::default()) {
    Ok(read) => read,
    Err(error) => {
      let name = format!("{:?}", error.kind());
      return (format!("{name}@{}", error.offset()), name);
    }
  };
  let again = to_vec(&sel).expect("a selector that was read is written");
  assert_eq!(unknown.is_none(), again == input);
  let result = if unknown.is_none() {
    "known"
  } else {
    "reported"
  };
  let said = format!("{} {}", hex(&again), hex(unknown.as_bytes()));
  (said, result.into())
}

fn hex(bytes: &[u8]) -> String {
  bytes.iter().fold(String::new(), |mut digits, byte| {
    write!(digits, "{byte:02x}").expect("a string takes everything");
    digits
  })
}

/// The bytes that hexadecimal digits stand for. `-` stands for none.
fn bytes(hex: &str) -> Vec<u8> {
  if hex == "-" {
    return Vec::new();
  }
  assert!(hex.len().is_multiple_of(2), "{hex}");
  (0..hex.len())
    .step_by(2)
    .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).expect("two hexadecimal digits"))
    .collect()
}
