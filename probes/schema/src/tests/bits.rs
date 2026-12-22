//! What a check rests on. Decoding skips the fields that were not selected, and a check looks at
//! them before a message is sent on. Two bits say when there is nothing to look at, and every edit
//! keeps them true.
use super::*;
use comment::{Comment, CommentSelector, PartialCommentRef};
use page_groto::PartialPageRef;
use tree::{PartialTreeRef, Tree, TreeSelector};

type Inner = Page<u32>;
type Outer = ObjectMarker<Page<Inner>>;

/// A page of numbers: empty lists, `maybe` 5 and `first` 7.
const GOOD: &[u8] = &[0x0b, 1, 0, 0x10, 5, 0x18, 7, 0x23, 1, 0];
/// The same, but `maybe` is 2^32, which no `u32` holds.
const BAD: &[u8] = &[
  0x0b, 1, 0, 0x10, 0x80, 0x80, 0x80, 0x80, 0x10, 0x18, 7, 0x23, 1, 0,
];
/// A page of pages: empty lists, `maybe` as given, and `first` a good one.
fn pages(maybe: &[u8]) -> Vec<u8> {
  [
    &[0x0b, 1, 0, 0x12, maybe.len() as u8][..],
    maybe,
    &[0x1a, GOOD.len() as u8],
    GOOD,
    &[0x23, 1, 0],
  ]
  .concat()
}
fn only_first() -> PageSelector<bool> {
  sel(false, false, true, false)
}
/// A page of pages, read with `maybe.first` alone.
fn read(body: &[u8]) -> PartialPageRef<'_, Inner> {
  let none = PageSelector::NONE;
  let maybe_first = sel(none.clone(), only_first(), none.clone(), none);
  page_groto::partial_decode::<Inner>(body, &maybe_first, &groto::Context::default()).unwrap()
}
/// A page of numbers whose bad field was not selected, so decoding did not see it. A shape with a
/// parameter is invariant in its lifetime, so this one is made for whatever lifetime is asked.
fn unseen<'a>() -> PartialPageRef<'a, u32> {
  page_groto::partial_decode::<u32>(BAD, &only_first(), &groto::Context::default()).unwrap()
}

/// The page is generic. That its `maybe` is a message with something skipped in it is known to
/// `Forward`, which the bound on `T` already gives.
#[test]
fn validate_reaches_a_parameter() {
  let ctx = groto::Context::default();
  let (bad, good) = (pages(BAD), pages(GOOD));
  assert_eq!(read(&bad).validate(&ctx), Err("varint overflow"));
  assert_eq!(sent::<Outer>(&read(&bad)), Err("varint overflow"));
  assert_eq!(read(&good).validate(&ctx), Ok(()));
}

#[test]
fn validate_once() {
  let body = pages(GOOD);
  let mut page = read(&body);
  let before = checks();
  page.validate(&groto::Context::default()).unwrap();
  let after = checks();
  assert!(after > before);
  assert_eq!(sent::<Outer>(&page).unwrap(), body);
  assert_eq!(sent::<Outer>(&page).unwrap(), body);
  assert_eq!(checks(), after);
}

/// What was checked is not what comes in.
#[test]
fn an_edit_asks_again() {
  let body = pages(GOOD);
  let mut page = read(&body);
  page.validate(&groto::Context::default()).unwrap();
  page.set_maybe(Some(unseen()));
  assert_eq!(sent::<Outer>(&page), Err("varint overflow"));
}

/// 9, "p", and a quoted comment: 1, "ok".
const QUOTING: &[u8] = &[
  0x08, 9, 0x12, 1, b'p', 0x1b, 1, 0, 0x2a, 6, 0x08, 1, 0x12, 2, b'o', b'k',
];
fn comment<'a>(body: &'a [u8], sel: &CommentSelector) -> PartialCommentRef<'a> {
  comment::partial_decode(body, sel, &groto::Context::default()).unwrap()
}
/// 1, and a text that is no UTF-8. Only `id` was selected, so nobody has seen the text.
fn unseen_comment<'a>() -> Box<PartialCommentRef<'a>> {
  let id = CommentSelector {
    id: true,
    ..CommentSelector::NONE
  };
  Box::new(comment(&[0x08, 1, 0x12, 1, 0xff], &id))
}

/// Nothing was skipped here or below, so nobody has to validate. It must not stay that way when
/// something comes in.
#[test]
fn an_edit_where_nothing_was_skipped() {
  let read_whole = || comment(QUOTING, &CommentSelector::ALL);
  let before = checks();
  assert_eq!(sent(&read_whole()).unwrap(), QUOTING);
  assert_eq!(checks(), before);

  let mut parent = read_whole();
  parent.set_quoted(Some(unseen_comment()));
  assert_eq!(sent(&parent), Err("utf-8"));

  let (mut parent, mut child) = (read_whole(), Some(unseen_comment()));
  core::mem::swap(parent.quoted_mut(), &mut child);
  assert_eq!(sent(&parent), Err("utf-8"));

  let mut parent = read_whole();
  parent.set_replies(Some(vec![*unseen_comment()]));
  assert_eq!(sent(&parent), Err("utf-8"));

  let body = pages(GOOD);
  let ctx = groto::Context::default();
  let mut page = page_groto::partial_decode::<Inner>(&body, &PageSelector::ALL, &ctx).unwrap();
  page.set_maybe(Some(unseen()));
  assert_eq!(sent::<Outer>(&page), Err("varint overflow"));
}

/// Where a compiler knows that the field holds a message, the new value says itself whether
/// something was skipped. So a whole one costs no check.
#[test]
fn a_setter_takes_over() {
  type Obj = ObjectMarker<Tree<u32>>;
  const BODY: &[u8] = &[0x08, 1, 0x13, 1, 0, 0x1a, 5, 0x08, 2, 0x13, 1, 0];
  let ctx = groto::Context::default();
  let read = |body: &'static [u8], sel: &TreeSelector<bool>| -> PartialTreeRef<'static, u32> {
    tree::partial_decode::<u32>(body, sel, &ctx).unwrap()
  };
  let before = checks();
  let mut tree = read(BODY, &TreeSelector::ALL);
  let whole = read(&[0x08, 9, 0x13, 1, 0], &TreeSelector::ALL);
  tree.set_next(Some(Box::new(whole)));
  let want = [&BODY[..7], &[0x08, 9, 0x13, 1, 0]].concat();
  assert_eq!(sent::<Obj>(&tree).unwrap(), want);
  assert_eq!(checks(), before);

  let kids = TreeSelector {
    kids: Nested::ALL,
    ..TreeSelector::NONE
  };
  let unseen = read(&[0x08, 0x80, 0x80, 0x80, 0x80, 0x10, 0x13, 1, 0], &kids);
  tree.set_next(Some(Box::new(unseen)));
  assert_eq!(sent::<Obj>(&tree), Err("varint overflow"));
}

/// So a service can validate once and stamp one field for each receiver.
#[test]
fn a_leaf_edit_does_not() {
  let text = CommentSelector {
    text: true,
    ..CommentSelector::NONE
  };
  let mut c = comment(QUOTING, &text);
  c.validate(&groto::Context::default()).unwrap();
  let before = checks();
  c.set_text("q");
  let want = [&[0x12, 1, b'q'][..], &QUOTING[..2], &QUOTING[5..]].concat();
  assert_eq!(sent::<ObjectMarker<Comment>>(&c).unwrap(), want);
  assert_eq!(checks(), before);
}

/// A narrower view does not forward less, whether a field was let go here or in a value below.
#[test]
fn narrowed_below() {
  let ctx = groto::Context::default();
  let body = pages(GOOD);
  let mut page = page_groto::partial_decode::<Inner>(&body, &PageSelector::ALL, &ctx).unwrap();
  let (all, none) = (PageSelector::ALL, PageSelector::NONE);
  Keep::keep(&mut page, &sel(all, only_first(), none.clone(), none)).unwrap();
  assert_eq!(sent::<Outer>(&page).unwrap(), body);
  let less = page.body(None, &ctx).unwrap();
  assert_eq!(less, [0x0b, 1, 0, 0x12, 2, 0x18, 7]);
}

/// `maybe` was not selected, and the page in it lacks `first`. A partial message may lack a field
/// lawfully, and a service in the middle did not ask. So it goes on as it came, and whoever reads
/// the page whole refuses it.
#[test]
fn a_child_that_is_not_complete_goes_on() {
  let ctx = groto::Context::default();
  let none = PageSelector::<bool>::NONE;
  let first = sel(none.clone(), none.clone(), PageSelector::ALL, none);
  let read = |body: &[u8]| -> Result<Vec<u8>, EncodeError> {
    let mut page = page_groto::partial_decode::<Inner>(body, &first, &ctx).unwrap();
    page.validate(&ctx)?;
    sent::<Outer>(&page)
  };
  let lacking = pages(LACKING);
  assert_eq!(read(&lacking), Ok(lacking.clone()));
  let whole = page_groto::decode::<Inner>(&lacking, &ctx).err();
  assert_eq!(whole, Some("Page.first"));
  // The same child with something malformed: a record's frame, a number, a null where none may be.
  let malformed: [(&[u8], &str); 3] = [
    (&[0x12, 9], "end of input"),
    (&[0x10, 0x80, 0x80, 0x80, 0x80, 0x10], "varint overflow"),
    (&[0x0f, 2, 0], "null element"),
  ];
  for (field, why) in malformed {
    let body = pages(&[LACKING, field].concat());
    assert_eq!(read(&body), Err(why));
  }
  // The duplicate policy looks at decoded fields alone, so a field that comes twice there goes on.
  let twice = pages(&[LACKING, LACKING].concat());
  assert_eq!(read(&twice), Ok(twice.clone()));
}
/// A page of numbers: empty lists and `maybe` 5. There is no `first`.
const LACKING: &[u8] = &[0x0b, 1, 0, 0x10, 5, 0x23, 1, 0];

/// The same for a comment, whose derive knows less, and at every depth.
#[test]
fn an_incomplete_comment_goes_on() {
  let id = CommentSelector {
    id: true,
    ..CommentSelector::NONE
  };
  // 9, which quotes a comment that has a text alone, which quotes one that has nothing.
  let deep: [u8; 9] = [0x08, 9, 0x2a, 5, 0x12, 1, b'q', 0x2a, 0];
  assert_eq!(sent(&comment(&deep, &id)).unwrap(), deep);
  let malformed = [0x08, 9, 0x2a, 7, 0x12, 1, b'q', 0x2a, 2, 0x08, 0x80];
  assert_eq!(sent(&comment(&malformed, &id)), Err("end of input"));
}

/// A lazy shape goes on by replay, so its `validate` asks the same, of every field.
#[test]
fn a_lazy_shape_validates_the_form() {
  let ctx = groto::Context::default();
  let mut cx = DecodeCx::<Groto>::new(&ctx, 1 << 20);
  let lacking = [&[LACKING.len() as u8][..], LACKING].concat();
  let mut lazy = <Inner as Shape<Groto>>::lazy(&lacking[..], Place::Single, &cx).unwrap();
  assert_eq!(
    LazyShape::<Groto, Inner>::validate(&mut lazy, &mut cx),
    Ok(())
  );
  let whole = LazyShape::<Groto, Inner>::to_owned_shape(&lazy, &mut cx);
  assert_eq!(whole.err(), Some("Page.first"));
  // `maybe` is malformed and not selected.
  let malformed: [u8; 7] = [6, 0x10, 0x80, 0x80, 0x80, 0x80, 0x10];
  let mut lazy =
    <Inner as Shape<Groto>>::lazy_partial(&malformed[..], Place::Single, only_first(), &cx)
      .unwrap();
  assert_eq!(
    LazyPartialShape::<Groto, Inner>::validate(&mut lazy, &mut cx),
    Err("varint overflow")
  );
}
