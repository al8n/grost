//! Reads any bytes as one of the family's messages. The first byte picks the message, the second what
//! a field that comes twice does, and the third a selector.
//!
//! When the owned and the borrowed shape both take the body, they write the same message, but for the
//! order of a map. And a part is by definition the part of the whole: where a whole shape takes the
//! body, its partial shape reads through the selector what a projection of the value writes.

#![no_main]

use grost_family::{
  comment::{Comment, CommentRef, CommentSelector, PartialComment, PartialCommentRef},
  event::{Event, EventSelector},
  page::{Page, PageRef, PageSelector, PartialPage, PartialPageRef},
  scalars::{PartialScalars, PartialScalarsRef, Scalars, ScalarsRef, ScalarsSelector},
  thread::{PartialThread, PartialThreadRef, Thread, ThreadRef, ThreadSelector},
  tree::{PartialTree, PartialTreeRef, Tree, TreeRef, TreeSelector},
  user::{PartialUser, PartialUserRef, User, UserRef, UserSelector},
};
use grost_proto::{
  context::{Common, DuplicateFieldPolicy},
  error::DecodeErrorKind,
  groto::{
    Context, Projection, decode, partial_decode,
    selector::{self, ReadSelector},
    to_vec,
  },
};
use libfuzzer_sys::fuzz_target;
use packvec::Utf8Bytes;

/// The selector that `pick` names among those of `selectors`, each as it is on the wire.
fn choose<S: ReadSelector>(selectors: &[&[u8]], pick: u8) -> S {
  let bytes = selectors[usize::from(pick) % selectors.len()];
  let (sel, unknown) = selector::decode(bytes, &Context::default()).expect("a selector");
  assert!(unknown.is_none());
  sel
}

macro_rules! shapes {
  ($(fn $name:ident($whole:ty, $lent:ty, $part:ty, $lent_part:ty, $sel:ty, $selectors:expr);)*) => {$(
    fn $name(pick: u8, body: &[u8], context: &Context) {
      let sel: $sel = choose($selectors, pick);
      let whole = decode::<$whole>(body, context);
      let lent = decode::<$lent>(body, context);
      for error in [whole.as_ref().err(), lent.as_ref().err()].into_iter().flatten() {
        assert!(error.offset() <= body.len());
      }

      if let Ok(whole) = &whole {
        match partial_decode::<$part, _>(body, &sel, context) {
          Ok(part) => assert_eq!(
            to_vec(&part, context).unwrap(),
            to_vec(&Projection::new(whole, &sel), context).unwrap()
          ),
          // A part can take more memory than the whole.
          Err(error) => assert_eq!(error.kind(), DecodeErrorKind::MemoryLimit),
        }
      }
      if let Ok(lent) = &lent {
        match partial_decode::<$lent_part, _>(body, &sel, context) {
          Ok(part) => assert_eq!(
            to_vec(&part, context).unwrap(),
            to_vec(&Projection::new(lent, &sel), context).unwrap()
          ),
          Err(error) => assert_eq!(error.kind(), DecodeErrorKind::MemoryLimit),
        }
      }
      if let (Ok(whole), Ok(lent)) = (&whole, &lent) {
        // What was written is read again under the default policy, which refuses a repeat.
        let context = Context::default();
        let written = to_vec(whole, &context).unwrap();
        let lent = to_vec(lent, &context).unwrap();
        assert_eq!(written.len(), lent.len());
        let again = decode::<$whole>(&lent, &context).unwrap();
        assert_eq!(to_vec(&again, &context).unwrap(), written);
      }
    }
  )*};
}

const USER: &[&[u8]] = &[&[0x01], &[0x00], &[0x04], &[0x1e]];
const SCALARS: &[&[u8]] = &[&[0x01], &[0x00], &[0x80, 0x90, 0x01], &[0x80, 0x10]];
const THREAD: &[&[u8]] = &[
  &[0x01],
  &[0x89, 0x01, 0x03, 0x02, 0x08],
  &[0x61, 0x03, 0x10, 0x10],
  &[0x81, 0x02, 0x01, 0x18],
];
const COMMENT: &[&[u8]] = &[&[0x01], &[0x02], &[0x20], &[0x45, 0x02, 0x04]];
const PAGE: &[&[u8]] = &[&[0x01], &[0x00], &[0x02], &[0x04], &[0x1e]];
const USERS: &[&[u8]] = &[&[0x01], &[0x02], &[0x0d, 0x01, 0x02]];
const TREE: &[&[u8]] = &[&[0x01], &[0x00], &[0x02], &[0x0e]];
const EVENT: &[&[u8]] = &[&[0x01], &[0x00], &[0x24], &[0x3e]];

shapes! {
  fn user(User, UserRef<'_>, PartialUser, PartialUserRef<'_>, UserSelector, USER);
  fn scalars(Scalars, ScalarsRef<'_>, PartialScalars, PartialScalarsRef<'_>, ScalarsSelector, SCALARS);
  fn thread(Thread, ThreadRef<'_>, PartialThread, PartialThreadRef<'_>, ThreadSelector, THREAD);
  fn comment(Comment, CommentRef<'_>, PartialComment, PartialCommentRef<'_>, CommentSelector, COMMENT);
  fn numbers(
    Page<Option<u32>>, PageRef<'_, Option<u32>>,
    PartialPage<Option<u32>>, PartialPageRef<'_, Option<u32>>, PageSelector<()>, PAGE
  );
  fn lists(
    Page<Option<Vec<Option<Utf8Bytes>>>>, PageRef<'_, Option<Vec<Option<Utf8Bytes>>>>,
    PartialPage<Option<Vec<Option<Utf8Bytes>>>>, PartialPageRef<'_, Option<Vec<Option<Utf8Bytes>>>>,
    PageSelector<()>, PAGE
  );
  fn users(
    Page<User>, PageRef<'_, User>, PartialPage<User>, PartialPageRef<'_, User>,
    PageSelector<UserSelector>, USERS
  );
  fn tree(
    Tree<Option<u32>>, TreeRef<'_, Option<u32>>,
    PartialTree<Option<u32>>, PartialTreeRef<'_, Option<u32>>, TreeSelector<()>, TREE
  );
}

/// A struct that borrows: what is read is written and read again, and so is a projection of it.
fn event(pick: u8, body: &[u8], context: &Context) {
  let sel: EventSelector = choose(EVENT, pick);
  let Ok(read) = decode::<Event<'_, '_>>(body, context) else {
    return;
  };
  let written = to_vec(&read, context).unwrap();
  assert_eq!(decode::<Event<'_, '_>>(&written, context).unwrap(), read);
  to_vec(&Projection::new(&read, &sel), context).unwrap();
}

fuzz_target!(|data: &[u8]| {
  let [message, policy, pick, body @ ..] = data else {
    return;
  };
  let policy = match policy % 3 {
    0 => DuplicateFieldPolicy::Refuse,
    1 => DuplicateFieldPolicy::LastWins,
    _ => DuplicateFieldPolicy::ProtobufMerge,
  };
  let context = Context::default().with_common(Common::default().with_duplicates(policy));
  let read = match message % 9 {
    0 => user,
    1 => scalars,
    2 => thread,
    3 => comment,
    4 => numbers,
    5 => lists,
    6 => users,
    7 => tree,
    _ => event,
  };
  read(*pick, body, &context);
});
