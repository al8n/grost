//! Reads any bytes as a message, in its owned and in its borrowed shape. The first byte picks what a
//! field that comes twice does.
//!
//! When both shapes take the body, what they write is the same message. When the owned one alone
//! refuses it, a key or an element came twice, which a borrowed map and set keep. A refusal stands
//! inside the input.
//!
//! What a read takes from the allocator is not compared with the limit: the owned shape holds a tree,
//! which allocates whole nodes and is charged for its elements alone.

#![no_main]

#[path = "../../grost-proto/tests/sample/mod.rs"]
mod sample;

use grost_proto::{
  context::{Common, DuplicateFieldPolicy},
  error::DecodeErrorKind,
  groto::{Context, decode, to_vec},
};
use libfuzzer_sys::fuzz_target;
use sample::{Sample, SampleRef};

fuzz_target!(|data: &[u8]| {
  let Some((&policy, body)) = data.split_first() else {
    return;
  };
  let policy = match policy % 3 {
    0 => DuplicateFieldPolicy::Refuse,
    1 => DuplicateFieldPolicy::LastWins,
    _ => DuplicateFieldPolicy::ProtobufMerge,
  };
  let context = Context::default().with_common(Common::default().with_duplicates(policy));

  let owned = decode::<Sample>(body, &context);
  let borrowed = decode::<SampleRef<'_>>(body, &context);
  for error in [owned.as_ref().err(), borrowed.as_ref().err()]
    .into_iter()
    .flatten()
  {
    assert!(error.offset() <= body.len());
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
