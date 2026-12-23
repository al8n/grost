//! Reads any bytes as a message, in its owned and in its borrowed shape. The first byte picks what a
//! field that comes twice does.
//!
//! When both shapes take the body, what they write is the same message. When the owned one alone
//! refuses it, a key or an element came twice, which a borrowed map and set keep. A refusal stands
//! inside the input.
//!
//! Each body is read within a limit that random bodies reach. No read asks the allocator for more than
//! three times that: a list goes from room to room as it grows, and the counter adds up each of them.

#![no_main]

mod counting;
#[path = "../../grost-proto/tests/sample/mod.rs"]
mod sample;

use grost_proto::{
  context::{Common, DuplicateFieldPolicy},
  error::DecodeErrorKind,
  groto::{Context, decode, to_vec},
  limits::Limits,
};
use libfuzzer_sys::fuzz_target;
use sample::{Sample, SampleRef};

/// The memory that the containers of one read may take.
const MEMORY: usize = 16 << 10;

fuzz_target!(|data: &[u8]| {
  let Some((&policy, body)) = data.split_first() else {
    return;
  };
  let policy = match policy % 3 {
    0 => DuplicateFieldPolicy::Refuse,
    1 => DuplicateFieldPolicy::LastWins,
    _ => DuplicateFieldPolicy::ProtobufMerge,
  };
  let common = Common::default().with_duplicates(policy);
  // What was written is read again under the default limits. A list that came packed can be written
  // as a stream, and then needs more.
  let context = Context::default().with_common(common);
  let limited =
    Context::default().with_common(common.with_limits(Limits::DEFAULT.with_element_memory(MEMORY)));

  let before = counting::bytes();
  let owned = decode::<Sample>(body, &limited);
  assert!(counting::bytes() - before <= 3 * MEMORY);

  let before = counting::bytes();
  let borrowed = decode::<SampleRef<'_>>(body, &limited);
  assert!(counting::bytes() - before <= 3 * MEMORY);
  for error in [owned.as_ref().err(), borrowed.as_ref().err()]
    .into_iter()
    .flatten()
  {
    assert!(error.offset() <= body.len());
    // The two shapes need not take the same memory.
    if error.kind() == DecodeErrorKind::MemoryLimit {
      return;
    }
  }
  match (owned, borrowed) {
    (Ok(owned), Ok(borrowed)) => {
      let written = to_vec(&owned, &context).unwrap();
      let lent = to_vec(&borrowed, &context).unwrap();
      assert_eq!(written.len(), lent.len());
      // The two differ in the order of the map and of the set alone, which the owned shape restores.
      let again = decode::<Sample>(&lent, &context).unwrap();
      assert_eq!(to_vec(&again, &context).unwrap(), written);
      assert_eq!(decode::<Sample>(&written, &context).unwrap(), owned);
    }
    (Err(refused), borrowed) => {
      let repeat = matches!(
        refused.kind(),
        DecodeErrorKind::DuplicateKey | DecodeErrorKind::DuplicateElement
      );
      if !repeat {
        assert_eq!(borrowed.err(), Some(refused));
      }
    }
    (Ok(_), Err(refused)) => panic!("the borrowed shape alone refuses: {refused}"),
  }
});
