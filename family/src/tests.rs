//! Each message by its bytes: what its four shapes say to a body. The bytes come from the reference, a
//! script.

use core::fmt::Debug;

use grost_proto::{
  context::{
    Common, DecodeCx,
    DuplicateFieldPolicy::{self, LastWins, ProtobufMerge, Refuse},
  },
  error::DecodeError,
  groto::{
    Body, Context, Groto, Projection, decode, encoded_len, partial_decode,
    selector::{self, ReadSelector},
    to_vec,
  },
  shape::IntoOwnedShape,
};
use packvec::{Bytes, Utf8Bytes};

use crate::{
  comment::{Comment, CommentRef, CommentSelector, PartialComment, PartialCommentRef},
  event::{Event, EventSelector},
  page::{Page, PageRef, PageSelector, PartialPage, PartialPageRef},
  scalars::{
    Color, PartialScalars, PartialScalarsRef, Scalars, ScalarsRef, ScalarsSelector, Shade,
  },
  thread::{PartialThread, PartialThreadRef, Thread, ThreadRef, ThreadSelector},
  tree::{PartialTree, PartialTreeRef, Tree, TreeRef, TreeSelector},
  user::{PartialUser, PartialUserRef, User, UserRef, UserSelector},
};

mod defaults;
mod marked;
mod presence;
mod properties;

/// The bytes that hexadecimal digits stand for, with any spaces between.
fn hex(digits: &str) -> Vec<u8> {
  let digits: Vec<u8> = digits.bytes().filter(|digit| *digit != b' ').collect();
  digits
    .chunks(2)
    .map(|byte| {
      let byte = str::from_utf8(byte).expect("ASCII");
      u8::from_str_radix(byte, 16).expect("two hexadecimal digits")
    })
    .collect()
}

/// Bytes as the reference prints them: `-` stands for none.
fn digits(bytes: &[u8]) -> String {
  if bytes.is_empty() {
    return "-".into();
  }
  bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn bytes(value: &impl Body, context: &Context) -> Vec<u8> {
  let bytes = to_vec(value, context).expect("what was read is written");
  assert_eq!(encoded_len(value, context), bytes.len());
  bytes
}

/// What a reader says: the value, written again, or the name of the rule that is broken and the place.
fn said<T: Body>(read: &Result<T, DecodeError>, context: &Context) -> String {
  match read {
    Ok(value) => digits(&bytes(value, context)),
    Err(error) => {
      let kind = format!("{:?}", error.kind());
      let name = kind.split('(').next().expect("a name");
      format!("{name}@{}", error.offset())
    }
  }
}

fn sel<S: ReadSelector>(digits: &str) -> S {
  let bytes = hex(digits);
  let (sel, unknown) = selector::decode::<S>(&bytes, &Context::default()).expect("a selector");
  assert!(unknown.is_none(), "{digits} names what nobody here knows");
  sel
}

fn under(policy: DuplicateFieldPolicy) -> Context {
  Context::default().with_common(Common::default().with_duplicates(policy))
}

#[track_caller]
fn same<T: PartialEq + Debug>(a: &T, b: &T) {
  assert_eq!(a, b);
}

/// Writes a function for each message. It reads a body in four shapes, the two partial ones through
/// `sel`, and says what each has read: owned, borrowed, the part of an owned one, and of a borrowed
/// one. On the way it checks what holds for every body: a part that is read is what a projection of
/// the whole writes, and each conversion gives what the reader of its target gives.
macro_rules! shapes {
  ($(fn $name:ident($whole:ty, $lent:ty, $part:ty, $lent_part:ty, $sel:ty);)*) => {$(
    #[track_caller]
    fn $name(body: &[u8], sel: &$sel, context: &Context) -> [String; 4] {
      let whole = decode::<$whole>(body, context);
      let lent = decode::<$lent>(body, context);
      let part = partial_decode::<$part, _>(body, sel, context);
      let lent_part = partial_decode::<$lent_part, _>(body, sel, context);
      let cx = &mut DecodeCx::<Groto>::new(context);

      if let Ok(whole) = &whole {
        let projected = digits(&bytes(&Projection::new(whole, sel), context));
        assert_eq!(said(&part, context), projected);
        let every_field = whole.clone().into_partial().expect("no limit");
        same(&bytes(&every_field, context), &bytes(whole, context));
        same(&every_field.clone().complete().expect("complete"), whole);
        same(&<$whole>::try_from(every_field).expect("complete"), whole);
      }
      if let Ok(lent) = &lent {
        let projected = digits(&bytes(&Projection::new(lent, sel), context));
        assert_eq!(said(&lent_part, context), projected);
        let owned: $whole = lent.to_owned_shape(cx).expect("within the limits");
        same(&owned, whole.as_ref().expect("the owned shape takes it too"));
      }
      if let (Ok(part), Ok(lent_part)) = (&part, &lent_part) {
        let owned: $part = lent_part.to_owned_shape(cx).expect("within the limits");
        same(&owned, part);
      }
      [
        said(&whole, context),
        said(&lent, context),
        said(&part, context),
        said(&lent_part, context),
      ]
    }
  )*};
}
shapes! {
  fn user(User, UserRef<'_>, PartialUser, PartialUserRef<'_>, UserSelector);
  fn comment(Comment, CommentRef<'_>, PartialComment, PartialCommentRef<'_>, CommentSelector);
  fn scalars(Scalars, ScalarsRef<'_>, PartialScalars, PartialScalarsRef<'_>, ScalarsSelector);
  fn thread(Thread, ThreadRef<'_>, PartialThread, PartialThreadRef<'_>, ThreadSelector);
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

/// A shape of a message, as [`shapes`] writes it.
type Shapes<S> = fn(&[u8], &S, &Context) -> [String; 4];

const ADA: &str = "08 ac 02 12 03 41 64 61 20 01";
const COMMENT: &str = "08 09 12 01 70 1b 01 00 23 11 01 0f 08 02 12 01 62 1b 05 01 07 00 00 00 \
  23 01 00 2a 0c 08 01 12 02 6f 6b 1b 01 00 23 01 00";
const NUMBERS: &str = "0b 0a 05 01 2c 01 00 00 00 00 00 00 10 ac 02 18 07 20 ac 02 27 02 00 20 01";
const TEXTS: &str = "0b 05 05 01 01 61 00 1a 01 71 22 01 62 27 02 00";
const PAGE: &str = "0b 0c 01 0a 08 ac 02 12 03 41 64 61 20 01 12 0c 08 02 12 03 42 6f 62 1a 01 62 \
  20 00 1a 0a 08 ac 02 12 03 41 64 61 20 01 23 01 00";
const TREE: &str = "08 01 13 07 01 05 08 02 13 01 00 1a 03 13 01 00";
const SCALARS: &str = "08 07 10 09 18 ff ff ff ff ff ff ff ff ff 01 24 01 00 00 00 00 00 00 00 00 00 \
  00 00 00 00 00 00 2d 00 00 c0 3f 31 00 00 00 00 00 00 f8 3f 38 41 40 02 48 03 52 02 de ad 5c 00 \
  01 02 03 04 05 06 07 08 09 0a 0b 0c 0d 0e 0f 66 00 01 02 03 04 05 06 07 08 09 0a 0b 0c 0d 0e 0f \
  10 11 12 13 14 15 16 17 18 19 1a 1b 1c 1d 1e 1f 81 01 e8 03 00 00 00 00 00 00 8b 01 03 02 02 01";
const LEAST: &str = "10 00 31 00 00 00 00 00 00 00 00 40 00 52 00 5c 00 00 00 00 00 00 00 00 00 00 \
  00 00 00 00 00 00 81 01 00 00 00 00 00 00 00 00";
const THREAD: &str = "08 01 12 0a 08 ac 02 12 03 41 64 61 20 01 1b 0e 01 0c 08 02 12 03 42 6f 62 1a \
  01 62 20 00 22 0f 08 02 12 01 62 1b 05 01 07 00 00 00 23 01 00 2b 10 01 03 61 64 61 0a 08 ac 02 \
  12 03 41 64 61 20 01 32 0c 08 02 12 03 42 6f 62 1a 01 62 20 00 37 02 00";
const BY_NICK: &str = "08 01 12 0a 08 ac 02 12 03 41 64 61 20 01 1b 01 00 23 01 00 2b 01 00 3a 0f 0a \
  01 61 12 0a 08 ac 02 12 03 41 64 61 20 01 3a 11 0a 01 62 12 0c 08 02 12 03 42 6f 62 1a 01 62 20 \
  00";
const EVENT: &str = "08 ac 02 12 01 61 1a 03 01 02 03 23 05 02 02 62 63 00 2a 01 6e";

fn ada() -> User {
  User {
    id: 300,
    name: "Ada".into(),
    nick: None,
    admin: true,
  }
}

fn bob() -> User {
  User {
    id: 2,
    name: "Bob".into(),
    nick: Some("b".into()),
    admin: false,
  }
}

fn all_scalars() -> Scalars {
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
    id: core::array::from_fn(|i| i as u8),
    digest: Some(core::array::from_fn(|i| i as u8)),
    stamp: 1000,
    steps: Some(vec![1, -1]),
  }
}

/// The least that is complete: zeros, no bytes, and the rest null.
fn least_scalars() -> Scalars {
  Scalars {
    small: None,
    signed: 0,
    long: None,
    wide: None,
    half: None,
    real: 0.0,
    letter: None,
    color: Color::Red,
    shade: None,
    blob: Bytes::new(),
    id: [0; 16],
    digest: None,
    stamp: 0,
    steps: None,
  }
}

/// Ada's thread, with Bob in it.
fn thread_of_ada() -> Thread {
  let marked = Comment {
    id: 2,
    text: "b".into(),
    marks: vec![7],
    replies: vec![],
    quoted: None,
  };
  Thread {
    id: 1,
    owner: ada(),
    users: vec![bob()],
    comments: vec![marked],
    by_name: [("ada".into(), ada())].into(),
    maybe: Some(vec![Some(bob()), None]),
    by_nick: None,
  }
}

/// A thread with nothing in it but who takes part, by the nick.
fn thread_by_nick() -> Thread {
  Thread {
    users: vec![],
    comments: vec![],
    by_name: Default::default(),
    maybe: None,
    by_nick: Some([("a".into(), ada()), ("b".into(), bob())].into()),
    ..thread_of_ada()
  }
}

/// Each value of the family that is whole, with its bytes in all four shapes.
#[test]
fn whole_messages() {
  #[track_caller]
  fn same_bytes<T: Body, S: ReadSelector>(value: &T, body: &str, shapes: Shapes<S>) {
    let context = Context::default();
    let body = hex(body);
    assert_eq!(digits(&bytes(value, &context)), digits(&body));
    assert_eq!(
      shapes(&body, &S::ALL, &context),
      [(); 4].map(|()| digits(&body))
    );
  }

  same_bytes(&ada(), ADA, user);
  same_bytes(&all_scalars(), SCALARS, scalars);
  same_bytes(&least_scalars(), LEAST, scalars);
  same_bytes(&thread_of_ada(), THREAD, thread);
  same_bytes(&thread_by_nick(), BY_NICK, thread);

  let ok = Comment {
    id: 1,
    text: "ok".into(),
    marks: vec![],
    replies: vec![],
    quoted: None,
  };
  let reply = Comment {
    id: 2,
    text: "b".into(),
    marks: vec![7],
    ..ok.clone()
  };
  let value = Comment {
    id: 9,
    text: "p".into(),
    marks: vec![],
    replies: vec![reply],
    quoted: Some(Box::new(ok)),
  };
  same_bytes(&value, COMMENT, comment);

  let value = Page::<Option<u32>> {
    items: vec![Some(300), None],
    maybe: Some(300),
    first: 7,
    feed: vec![Some(300), None, Some(1)],
  };
  same_bytes(&value, NUMBERS, numbers);
  let value = Page::<Option<Utf8Bytes>> {
    items: vec![Some("a".into()), None],
    maybe: None,
    first: "q".into(),
    feed: vec![Some("b".into()), None],
  };
  same_bytes(&value, TEXTS, texts);
  let value = Page::<User> {
    items: vec![ada()],
    maybe: bob(),
    first: ada(),
    feed: vec![],
  };
  same_bytes(&value, PAGE, users);

  let leaf = |value| Tree::<Option<u32>> {
    value: Box::new(value),
    kids: vec![],
    next: None,
  };
  let value = Tree {
    kids: vec![leaf(Some(2))],
    next: Some(Box::new(leaf(None))),
    ..leaf(Some(1))
  };
  same_bytes(&value, TREE, tree);
}

/// A selector, and what it leaves of a message.
#[test]
fn parts_of_messages() {
  #[track_caller]
  fn part<S: ReadSelector>(body: &str, selector: &str, want: &str, shapes: Shapes<S>) {
    let [whole, lent, part, lent_part] = shapes(&hex(body), &sel(selector), &Context::default());
    let (body, want) = (digits(&hex(body)), digits(&hex(want)));
    assert_eq!([whole, lent], [body.clone(), body]);
    assert_eq!([part, lent_part], [want.clone(), want]);
  }
  part(ADA, "04", "12 03 41 64 61", user);
  part(ADA, "00", "", user);
  part(ADA, "1e", ADA, user);
  part(COMMENT, "45 02 04", "08 09 2a 04 12 02 6f 6b", comment);
  part(
    PAGE,
    "0d 01 02",
    "0b 05 01 03 08 ac 02 12 0c 08 02 12 03 42 6f 62 1a 01 62 20 00",
    users,
  );
  // `id`, and `stamp`, which stands behind the reserved tag.
  part(
    SCALARS,
    "80 90 01",
    "5c 00 01 02 03 04 05 06 07 08 09 0a 0b 0c 0d 0e 0f 81 01 e8 03 00 00 00 00 00 00",
    scalars,
  );
  // Of the owner the id, and of each in `maybe` the nick.
  part(
    THREAD,
    "89 01 03 02 08",
    "12 03 08 ac 02 32 03 1a 01 62 37 02 00",
    thread,
  );
  // Of each value of `by_name` whether it is an admin, and of each comment its replies.
  part(
    THREAD,
    "61 03 10 10",
    "22 03 23 01 00 2b 08 01 03 61 64 61 02 20 01",
    thread,
  );
  // Of each value of `by_nick` the nick, and whether it is an admin.
  part(
    BY_NICK,
    "81 02 01 18",
    "3a 07 0a 01 61 12 02 20 01 3a 0a 0a 01 62 12 05 1a 01 62 20 00",
    thread,
  );
}

/// What a caller asks who names a field that nobody here knows, what is left of the message, and what is
/// reported.
#[test]
fn from_a_newer_caller() {
  #[track_caller]
  fn newer<S: ReadSelector>(body: &str, asked: [&str; 2], want: &str, shapes: Shapes<S>) {
    let context = Context::default();
    let [selector, report] = asked.map(hex);
    let (sel, unknown) = selector::decode::<S>(&selector, &context).expect("a selector");
    assert_eq!(unknown.as_bytes(), report);
    let [_, _, part, lent_part] = shapes(&hex(body), &sel, &context);
    let want = digits(&hex(want));
    assert_eq!([part, lent_part], [want.clone(), want]);
  }
  newer(ADA, ["24", "20"], "12 03 41 64 61", user);
  newer(THREAD, ["0d 02 20", "09 01 20"], "08 01 12 00", thread);
  newer(
    THREAD,
    ["91 01 03 20 20", "91 01 03 20 20"],
    "1b 02 01 00 32 00 37 02 00",
    thread,
  );
  newer(
    THREAD,
    ["41 01 20", "41 01 20"],
    "2b 06 01 03 61 64 61 00",
    thread,
  );
  newer(
    BY_NICK,
    ["81 02 01 20", "81 02 01 20"],
    "3a 05 0a 01 61 12 00 3a 05 0a 01 62 12 00",
    thread,
  );
  newer(
    COMMENT,
    ["41 01 49 02 40", "41 01 41 01 40"],
    "2a 04 12 02 6f 6b",
    comment,
  );
}

/// A field that comes twice, under each policy.
#[test]
fn what_comes_twice() {
  #[track_caller]
  fn twice<S: ReadSelector>(body: &str, want: [[&str; 2]; 3], shapes: Shapes<S>) {
    for (policy, [owned, lent]) in [Refuse, LastWins, ProtobufMerge].into_iter().zip(want) {
      let said = shapes(&hex(body), &S::ALL, &under(policy));
      let want = |want: &str| {
        if want.contains('@') {
          want.to_owned()
        } else {
          digits(&hex(want))
        }
      };
      assert_eq!(said[..2], [want(owned), want(lent)], "{policy:?}");
    }
  }

  // The owner Ada, and then a record with the name "Eve" and the nick "e" alone.
  twice(
    "08 01 12 0a 08 ac 02 12 03 41 64 61 20 01 12 08 12 03 45 76 65 1a 01 65 1b 01 00 23 01 00 \
     2b 01 00",
    [
      ["DuplicateField@14", "DuplicateField@14"],
      ["MissingField@16", "MissingField@16"],
      [
        "08 01 12 0d 08 ac 02 12 03 45 76 65 1a 01 65 20 01 1b 01 00 23 01 00 2b 01 00",
        "DuplicateField@14",
      ],
    ],
    thread,
  );
  // A message at a type parameter: 300 "Ada", and then a record with `admin` false alone.
  twice(
    "0b 01 00 12 0a 08 ac 02 12 03 41 64 61 20 01 12 02 20 00 1a 0c 08 02 12 03 42 6f 62 1a 01 62 \
     20 00 23 01 00",
    [
      ["DuplicateField@15", "DuplicateField@15"],
      ["MissingField@17", "MissingField@17"],
      [
        "0b 01 00 12 0a 08 ac 02 12 03 41 64 61 20 00 1a 0c 08 02 12 03 42 6f 62 1a 01 62 20 00 \
         23 01 00",
        "DuplicateField@15",
      ],
    ],
    users,
  );
  // A comment that quotes 1 "ok", marked 7, and then in a second record the mark 8 alone.
  twice(
    "08 09 12 01 70 1b 01 00 23 01 00 2a 10 08 01 12 02 6f 6b 1b 05 01 07 00 00 00 \
     23 01 00 2a 07 1b 05 01 08 00 00 00",
    [
      ["DuplicateField@29", "DuplicateField@29"],
      ["MissingField@31", "MissingField@31"],
      [
        "08 09 12 01 70 1b 01 00 23 01 00 2a 14 08 01 12 02 6f 6b 1b 09 02 07 00 00 00 \
     08 00 00 00 23 01 00",
        "DuplicateField@29",
      ],
    ],
    comment,
  );
  // A number there: 1, and then 2.
  let two = "0b 01 00 10 02 18 07 23 01 00";
  twice(
    "0b 01 00 10 01 10 02 18 07 23 01 00",
    [
      ["DuplicateField@5", "DuplicateField@5"],
      [two, two],
      [two, two],
    ],
    numbers,
  );
  // A list there: "a", and then "b".
  let b = "0b 01 00 13 03 02 01 62 1b 01 00 23 01 00";
  twice(
    "0b 01 00 13 03 02 01 61 13 03 02 01 62 1b 01 00 23 01 00",
    [
      ["DuplicateField@8", "DuplicateField@8"],
      [b, b],
      [
        "0b 01 00 13 05 04 01 61 01 62 1b 01 00 23 01 00",
        "DuplicateField@8",
      ],
    ],
    lists,
  );
}

/// Bodies that a whole shape refuses, and a part of them that is taken.
#[test]
fn what_is_refused() {
  let context = Context::default();
  // No `admin`.
  let [whole, lent, part, lent_part] = user(&hex("08 01 12 01 61"), &sel("02"), &context);
  assert_eq!([whole, lent], ["MissingField@0"; 2]);
  assert_eq!([part, lent_part], ["0801"; 2]);
  // An element, where a list fills the type parameter.
  let body = hex("0b 01 00 12 01 61 1b 01 00 23 01 00");
  let [whole, lent, part, lent_part] = lists(&body, &sel("02"), &context);
  assert_eq!([whole, lent], ["UnexpectedElement@3"; 2]);
  assert_eq!([part, lent_part], ["0b0100"; 2]);
  // No `admin` in the owner: the place is that of the message inside.
  let body = hex("08 01 12 05 08 01 12 01 61 1b 01 00 23 01 00 2b 01 00");
  let [whole, lent, part, lent_part] = thread(&body, &sel("02"), &context);
  assert_eq!([whole, lent], ["MissingField@4"; 2]);
  assert_eq!([part, lent_part], ["0801"; 2]);
  // The second of `users` ends inside its `id`.
  let body = hex(
    "08 01 12 0a 08 ac 02 12 03 41 64 61 20 01 1b 0f 02 0a 08 ac 02 12 03 41 64 61 20 01 02 08 \
     80 23 01 00 2b 01 00",
  );
  let [whole, lent, part, lent_part] = thread(&body, &sel("02"), &context);
  assert_eq!([whole, lent], ["UnexpectedEnd@30"; 2]);
  assert_eq!([part, lent_part], ["0801"; 2]);
  // A null element under `stamp`, which stands behind the reserved tag. `id` alone takes it.
  let body = hex(
    "10 00 31 00 00 00 00 00 00 00 00 40 00 52 00 5c 00 00 00 00 00 00 00 00 00 00 00 00 00 00 \
     00 00 87 01 02 00",
  );
  let [whole, lent, part, lent_part] = scalars(&body, &sel("80 10"), &context);
  assert_eq!([whole, lent], ["UnexpectedNullElement@32"; 2]);
  assert_eq!([part, lent_part], ["5c00000000000000000000000000000000"; 2]);
}

/// What a borrowed shape lends stands in the input.
#[test]
fn what_is_borrowed() {
  let body = hex(ADA);
  let lent: UserRef<'_> = decode(&body, &Context::default()).unwrap();
  assert_eq!(
    (lent.id(), lent.name(), lent.nick(), lent.admin()),
    (300, "Ada", None, true)
  );
  assert_eq!(lent.name().as_ptr(), body[5..].as_ptr());

  let body = hex(COMMENT);
  let lent: CommentRef<'_> = decode(&body, &Context::default()).unwrap();
  assert_eq!(lent.quoted().map(CommentRef::text), Some("ok"));
  assert_eq!(lent.replies()[0].marks().get(0), Some(7));

  let id = sel::<CommentSelector>("02");
  let part: PartialCommentRef<'_> = partial_decode(&body, &id, &Context::default()).unwrap();
  assert_eq!((part.id(), part.text()), (Some(9), None));
  assert!(part.quoted().is_none() && part.replies().is_none());
}

/// A page that borrows is written, and nothing else.
#[test]
fn a_page_of_references() {
  let context = Context::default();
  let (ada, bob) = (ada(), bob());
  let page = Page::<&User> {
    items: vec![&ada],
    maybe: &bob,
    first: &ada,
    feed: vec![],
  };
  assert_eq!(bytes(&page, &context), hex(PAGE));
  let part = sel::<PageSelector<UserSelector>>("0d 01 02");
  assert_eq!(
    digits(&bytes(&Projection::new(&page, &part), &context)),
    "0b05010308ac02120c08021203426f621a01622000"
  );

  let page = Page::<&str> {
    items: vec!["a"],
    maybe: "b",
    first: "q",
    feed: vec!["b", ""],
  };
  assert_eq!(
    digits(&bytes(&page, &context)),
    "0b030101611201621a01712201622200"
  );
}

/// Whatever borrows can be printed, by the names of its fields, and cloned.
#[test]
fn printed_and_cloned() {
  let context = Context::default();
  let body = hex(NUMBERS);
  let page: PageRef<'_, Option<u32>> = decode(&body, &context).unwrap();
  let printed = format!("{page:?}");
  assert!(printed.starts_with("PageRef { items: "), "{printed}");
  assert!(
    printed.contains(", maybe: Some(300), first: 7, feed: "),
    "{printed}"
  );
  assert!(!printed.contains("meta"), "{printed}");
  assert_eq!(bytes(&page.clone(), &context), body);

  let body = hex(COMMENT);
  let lent: CommentRef<'_> = decode(&body, &context).unwrap();
  assert_eq!(bytes(&lent.clone(), &context), body);
}

/// A struct that borrows: whole, and what a projection of it writes.
#[test]
fn an_event() {
  let context = Context::default();
  let body = hex(EVENT);
  let event = Event {
    id: 300,
    topic: "a",
    data: &[1, 2, 3],
    labels: vec!["bc", ""],
    note: Some("n"),
  };
  assert_eq!(bytes(&event, &context), body);
  let read: Event<'_, '_> = decode(&body, &context).unwrap();
  assert_eq!(read, event);

  // Its topic and its note.
  let part = sel::<EventSelector>("24");
  assert_eq!(
    digits(&bytes(&Projection::new(&event, &part), &context)),
    "1201612a016e"
  );
}
