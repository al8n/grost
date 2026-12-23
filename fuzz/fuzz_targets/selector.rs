//! Reads any bytes as the selectors of `User`, `Thread` and `Comment`.
//!
//! What is taken holds to four things. The report of what is not known is never longer than the input.
//! Read by the same type, the report is nothing that is known, and its report is itself. Where the
//! report is none, what is written is the input, byte for byte. Where it is not, what is written is
//! another selector, which is read with a report of none, and written back as it is.

#![no_main]

use grost_family::{comment::CommentSelector, thread::ThreadSelector, user::UserSelector};
use grost_proto::groto::{
  Context,
  selector::{self, WireSelector},
};
use libfuzzer_sys::fuzz_target;

fn read<S: WireSelector>(input: &[u8]) {
  let context = Context::default();
  let Ok((sel, unknown)) = selector::decode::<S>(input, &context) else {
    return;
  };
  let report = unknown.as_bytes();
  assert!(report.len() <= input.len());
  let written = selector::to_vec(&sel).unwrap();

  let (of_the_report, again) = selector::decode::<S>(report, &context).unwrap();
  assert_eq!(selector::to_vec(&of_the_report).unwrap(), [0]);
  assert_eq!(again.as_bytes(), report);

  if unknown.is_none() {
    assert_eq!(written, input);
  } else {
    assert_ne!(written, input);
    let (read, rest) = selector::decode::<S>(&written, &context).unwrap();
    assert!(rest.is_none());
    assert_eq!(selector::to_vec(&read).unwrap(), written);
  }
}

fuzz_target!(|input: &[u8]| {
  read::<UserSelector>(input);
  read::<ThreadSelector>(input);
  read::<CommentSelector>(input);
});
