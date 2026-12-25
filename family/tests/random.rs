//! Compares the family with the reference, a script, on random selectors and bodies: each message in
//! its four shapes, under each policy, whole and through the selector.

use std::process::Command;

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
  context::{
    Common,
    DuplicateFieldPolicy::{LastWins, ProtobufMerge, Refuse},
  },
  error::DecodeError,
  groto::{Body, Context, Projection, decode, partial_decode, selector, to_vec},
};
use packvec::Utf8Bytes;

/// How many lines the script makes.
const COUNT: usize = 50_000;

/// Each result that the lines have to bring about, or else the comparison says little.
const RESULTS: [&str; 16] = [
  "ok",
  "UnexpectedEnd",
  "OverlongVarint",
  "IntegerOverflow",
  "InvalidTag",
  "InvalidExtension",
  "LengthMismatch",
  "InvalidBool",
  "InvalidUtf8",
  "UnexpectedElement",
  "UnexpectedNullElement",
  "DuplicateField",
  "MixedDelivery",
  "DuplicateKey",
  "InvalidEntry",
  "MissingField",
];

/// The bytes that hexadecimal digits stand for. `-` stands for none.
fn hex(digits: &str) -> Vec<u8> {
  if digits == "-" {
    return Vec::new();
  }
  (0..digits.len())
    .step_by(2)
    .map(|at| u8::from_str_radix(&digits[at..at + 2], 16).expect("two hexadecimal digits"))
    .collect()
}

/// Bytes as the script prints them.
fn digits(value: &impl Body, context: &Context) -> String {
  let bytes = to_vec(value, context).expect("what was read is written");
  if bytes.is_empty() {
    return "-".into();
  }
  bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// What a reader says, as the script says it.
fn said<T: Body>(read: &Result<T, DecodeError>, context: &Context) -> String {
  match read {
    Ok(value) => digits(value, context),
    Err(error) => {
      // The script gives a missing field no name.
      let kind = format!("{:?}", error.kind());
      let name = kind.split('(').next().unwrap_or_default();
      format!("{name}@{}", error.offset())
    }
  }
}

/// Writes a function for each message. It reads the selector, writes it again, reads the body in four
/// shapes and says what each has read. Where a whole shape takes the body, a projection of its value
/// writes what the partial shape read.
macro_rules! shapes {
  ($(fn $name:ident($whole:ty, $lent:ty, $part:ty, $lent_part:ty, $sel:ty);)*) => {$(
    fn $name(selector: &[u8], body: &[u8], context: &Context) -> [String; 4] {
      let (sel, unknown) = selector::decode::<$sel>(selector, context).expect("a selector");
      assert!(unknown.is_none());
      assert_eq!(selector::to_vec(&sel).expect("written"), selector);

      let whole = decode::<$whole>(body, context);
      let lent = decode::<$lent>(body, context);
      let part = said(&partial_decode::<$part, _>(body, &sel, context), context);
      let lent_part = said(&partial_decode::<$lent_part, _>(body, &sel, context), context);
      if let Ok(whole) = &whole {
        assert_eq!(digits(&Projection::new(whole, &sel), context), part);
      }
      if let Ok(lent) = &lent {
        assert_eq!(digits(&Projection::new(lent, &sel), context), lent_part);
      }
      [said(&whole, context), said(&lent, context), part, lent_part]
    }
  )*};
}
shapes! {
  fn user(User, UserRef<'_>, PartialUser, PartialUserRef<'_>, UserSelector);
  fn scalars(Scalars, ScalarsRef<'_>, PartialScalars, PartialScalarsRef<'_>, ScalarsSelector);
  fn thread(Thread, ThreadRef<'_>, PartialThread, PartialThreadRef<'_>, ThreadSelector);
  fn comment(Comment, CommentRef<'_>, PartialComment, PartialCommentRef<'_>, CommentSelector);
  fn numbers(
    Page<Option<u32>>, PageRef<'_, Option<u32>>,
    PartialPage<Option<u32>>, PartialPageRef<'_, Option<u32>>, PageSelector<()>
  );
  fn texts(
    Page<Option<Utf8Bytes>>, PageRef<'_, Option<Utf8Bytes>>,
    PartialPage<Option<Utf8Bytes>>, PartialPageRef<'_, Option<Utf8Bytes>>, PageSelector<()>
  );
  fn lists(
    Page<Option<Vec<Option<Utf8Bytes>>>>, PageRef<'_, Option<Vec<Option<Utf8Bytes>>>>,
    PartialPage<Option<Vec<Option<Utf8Bytes>>>>, PartialPageRef<'_, Option<Vec<Option<Utf8Bytes>>>>,
    PageSelector<()>
  );
  fn users(
    Page<User>, PageRef<'_, User>, PartialPage<User>, PartialPageRef<'_, User>,
    PageSelector<UserSelector>
  );
  fn tree(
    Tree<Option<u32>>, TreeRef<'_, Option<u32>>,
    PartialTree<Option<u32>>, PartialTreeRef<'_, Option<u32>>, TreeSelector<()>
  );
}

/// A struct that borrows has one shape. Its first result is what it reads, and its third what a
/// projection of that writes, which there is where the read succeeds. The other two say nothing.
fn event(selector: &[u8], body: &[u8], context: &Context, expected: [&str; 4]) {
  let (sel, unknown) = selector::decode::<EventSelector>(selector, context).expect("a selector");
  assert!(unknown.is_none());
  assert_eq!(selector::to_vec(&sel).expect("written"), selector);

  let read = decode::<Event<'_, '_>>(body, context);
  assert_eq!(said(&read, context), expected[0]);
  if let Ok(read) = &read {
    assert_eq!(digits(&Projection::new(read, &sel), context), expected[2]);
  }
}

/// Set `GROST_SEED` to the seed that a failure prints, to see it again.
#[test]
#[ignore = "needs python3"]
fn random_messages() {
  let seed = std::env::var("GROST_SEED").unwrap_or_else(|_| "1".into());
  let script = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../grost-proto/tests/reference/family.py"
  );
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
  for line in lines.lines() {
    let parts: Vec<&str> = line.split(' ').collect();
    let &[message, policy, selector, body, a, b, c, d] = &parts[..] else {
      panic!("seed {seed}, a line of another shape: {line}");
    };
    let policy = match policy {
      "Refuse" => Refuse,
      "LastWins" => LastWins,
      "ProtobufMerge" => ProtobufMerge,
      other => panic!("no policy {other}"),
    };
    let context = Context::default().with_common(Common::default().with_duplicates(policy));
    let (selector, body) = (hex(selector), hex(body));
    let expected = [a, b, c, d];
    let shapes = match message {
      "User" => user,
      "Scalars" => scalars,
      "Thread" => thread,
      "Comment" => comment,
      "Page<u32>" => numbers,
      "Page<str>" => texts,
      "Page<[str]>" => lists,
      "Page<User!>" => users,
      "Tree<u32>" => tree,
      "Event" => {
        event(&selector, &body, &context, expected);
        count += 1;
        continue;
      }
      other => panic!("no message {other}"),
    };
    assert_eq!(
      shapes(&selector, &body, &context),
      expected,
      "seed {seed}, line: {line}"
    );
    for result in expected {
      let name = result.split_once('@').map_or("ok", |(name, _)| name);
      if let Some(index) = RESULTS.iter().position(|&known| known == name) {
        seen[index] += 1;
      }
    }
    count += 1;
  }
  assert_eq!(count, COUNT, "seed {seed}");
  assert!(!seen.contains(&0), "seed {seed}: {RESULTS:?} {seen:?}");
}
