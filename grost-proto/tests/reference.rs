//! Compares the reader with the reference decoder, a script, on random bodies.

use std::process::Command;

use grost_proto::{error::DecodeError, groto::Reader};

/// How many bodies the script makes.
const COUNT: usize = 50_000;

/// Each result that the bodies have to bring about, or else the comparison says little.
const RESULTS: [&str; 6] = [
  "ok",
  "UnexpectedEnd",
  "OverlongVarint",
  "IntegerOverflow",
  "InvalidTag",
  "InvalidExtension",
];

/// Set `GROST_SEED` to the seed that a failure prints, to see it again.
#[test]
#[ignore = "needs python3"]
fn random_bodies() {
  let seed = std::env::var("GROST_SEED").unwrap_or_else(|_| "1".into());
  let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/reference/skips.py");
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
    let (body, expected) = line.split_once(' ').expect("a body and its result");
    let result = match walk(&bytes(body)) {
      Ok(()) => "ok".to_owned(),
      Err(error) => format!("{:?} {}", error.kind(), error.offset()),
    };
    assert_eq!(result, expected, "seed {seed}, line: {line}");
    let name = expected.split(' ').next();
    let index = RESULTS.iter().position(|&known| Some(known) == name);
    seen[index.expect("a known result")] += 1;
  }
  assert_eq!(seen.iter().sum::<usize>(), COUNT, "seed {seed}");
  assert!(!seen.contains(&0), "seed {seed}: {RESULTS:?} {seen:?}");
}

/// Skips every record of a body.
fn walk(body: &[u8]) -> Result<(), DecodeError> {
  let mut reader = Reader::new(body);
  while let Some(key) = reader.key()? {
    reader.skip(key)?;
  }
  Ok(())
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
