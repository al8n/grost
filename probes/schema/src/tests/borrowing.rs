//! What borrows is written as its owned twin is. A type with lifetimes is read from an input that
//! outlives them.
use super::*;
use comment::{Comment, CommentSelector};
use event::{Event, EventSelector, Notice, NoticeSelector};
use std::{
  collections::{BTreeMap, BTreeSet},
  rc::Rc,
  sync::Arc,
};

/// One value in each flavor. One bound for each is all it asks, so it takes what owns, what
/// borrows, and what has no size of its own.
fn in_both<T: Encodable<Groto> + Encodable<Json> + ?Sized>(value: &T) -> (Vec<u8>, String) {
  let ctx = groto::Context::default();
  let (mut bytes, mut text) = (Vec::new(), String::new());
  <T as Encode<Groto, <T as Encodable<Groto>>::Single>>::encode(
    value,
    &mut groto::Out { buf: &mut bytes },
    &mut WriteCx { ctx: &ctx },
  )
  .unwrap();
  <T as Encode<Json, <T as Encodable<Json>>::Single>>::encode(
    value,
    &mut text,
    &mut WriteCx { ctx: &() },
  )
  .unwrap();
  (bytes, text)
}
fn same<B, O>(borrowed: &B, owned: &O)
where
  B: Encodable<Groto> + Encodable<Json> + ?Sized,
  O: Encodable<Groto> + Encodable<Json>,
{
  assert_eq!(in_both(borrowed), in_both(owned));
}

#[test]
fn whatever_points_to_a_value() {
  let texts = || vec![String::from("a"), String::from("bc")];
  same("a", &String::from("a"));
  same(&"a", &String::from("a"));
  same(&Box::<str>::from("a"), &String::from("a"));
  same(&Rc::new("a"), &String::from("a"));
  same(&["a", "bc"][..], &texts());
  same(&&["a", "bc"][..], &texts());
  same(&vec!["a", "bc"], &texts());
  same(&Arc::<[&str]>::from(vec!["a", "bc"]), &texts());
  same(&Some("a"), &Some(String::from("a")));
  same(&&Some(300u32), &Some(300u32));
  same(
    &BTreeSet::from([&2u32, &1u32]),
    &BTreeSet::from([2u32, 1u32]),
  );
  let owned = |s: &str| String::from(s);
  same(
    &BTreeMap::from([("k", Some("v")), ("l", None)]),
    &BTreeMap::from([(owned("k"), Some(owned("v"))), (owned("l"), None)]),
  );
}

/// A generic message is written with nothing known of `T` but how it is written.
fn page_in_both<T>(page: &Page<T>) -> (Vec<u8>, String)
where
  T: EncodeParam<Scope, Groto> + EncodeParam<Scope, Json>,
{
  in_both(page)
}

/// `&str` and `&Page<u32>` fill a type parameter, a null beside them.
#[test]
fn a_page_of_references() {
  let ctx = groto::Context::default();
  let texts = Page::<Option<&str>> {
    items: vec![Some("a"), None],
    maybe: None,
    first: "q",
    feed: vec![Some("b"), None],
  };
  let some = |s: &str| Some(String::from(s));
  let owned = Page::<Option<String>> {
    items: vec![some("a"), None],
    maybe: None,
    first: "q".into(),
    feed: vec![some("b"), None],
  };
  assert_eq!(page_in_both(&texts), page_in_both(&owned));
  same(&&owned, &owned);
  assert_eq!(
    texts.body(None, &ctx).unwrap(),
    [
      0x0b, 5, 5, 0b01, 1, b'a', 0, 0x1a, 1, b'q', 0x22, 1, b'b', 0x27, 2, 0
    ]
  );
  let part = sel(true, false, false, true);
  assert_eq!(texts.body(Some(&part), &ctx), owned.body(Some(&part), &ctx));

  let inner = Page::<u32> {
    items: vec![1, 2],
    maybe: 3,
    first: 4,
    feed: vec![5],
  };
  let pages = Page::<&Page<u32>> {
    items: vec![&inner],
    maybe: &inner,
    first: &inner,
    feed: vec![],
  };
  let owned = Page::<Page<u32>> {
    items: vec![inner.clone()],
    maybe: inner.clone(),
    first: inner.clone(),
    feed: vec![],
  };
  assert_eq!(page_in_both(&pages), page_in_both(&owned));
}

fn comment(id: u32, text: &str) -> Comment {
  Comment {
    id,
    text: text.into(),
    marks: vec![],
    replies: vec![],
    quoted: None,
  }
}
/// One message that stands elsewhere fills several places. One selector serves the reference and
/// what it points to.
#[test]
fn a_page_of_one_message() {
  let ctx = groto::Context::default();
  let (a, b) = (comment(1, "a"), comment(2, "b"));
  let refs = Page::<Option<&Comment>> {
    items: vec![Some(&a), None],
    maybe: Some(&b),
    first: &a,
    feed: vec![Some(&b), None],
  };
  let owned = Page::<Option<Comment>> {
    items: vec![Some(a.clone()), None],
    maybe: Some(b.clone()),
    first: a.clone(),
    feed: vec![Some(b.clone()), None],
  };
  assert_eq!(refs.body(None, &ctx), owned.body(None, &ctx));
  let id = CommentSelector {
    id: true,
    ..CommentSelector::NONE
  };
  let part = sel(id.clone(), CommentSelector::ALL, id, CommentSelector::NONE);
  assert_eq!(refs.body(Some(&part), &ctx), owned.body(Some(&part), &ctx));
}

const BODY: &[u8] = &[
  0x08, 0xac, 2, 0x12, 1, b'a', 0x1a, 3, 1, 2, 3, 0x23, 5, 2, 2, b'b', b'c', 0, 0x2a, 1, b'n',
];
fn event() -> Event<'static, 'static> {
  Event {
    id: 300,
    topic: "a",
    data: &[1, 2, 3],
    labels: vec!["bc", ""],
    note: Some("n"),
  }
}
/// A body behind its length, which is below 128 in all of these.
fn value(body: &[u8]) -> Vec<u8> {
  [&[body.len() as u8][..], body].concat()
}

#[test]
fn an_event_is_written() {
  let ctx = groto::Context::default();
  assert_eq!(event().body(None, &ctx).unwrap(), BODY);
  let part = EventSelector {
    topic: true,
    note: true,
    ..EventSelector::NONE
  };
  assert_eq!(
    event().body(Some(&part), &ctx).unwrap(),
    [0x12, 1, b'a', 0x2a, 1, b'n']
  );
  let text = r#"{"id":300,"topic":"a","data":"010203","labels":["bc",""],"note":"n"}"#;
  assert_eq!(in_both(&event()), (value(BODY), String::from(text)));
  // It fills a type parameter too.
  let page = Page::<Event<'_, '_>> {
    items: vec![event()],
    maybe: event(),
    first: event(),
    feed: vec![],
  };
  let one = value(BODY);
  let items = value(&[&[1u8][..], &one[..]].concat());
  let want = [
    &[0x0b][..],
    &items[..],
    &[0x12],
    &one[..],
    &[0x1a],
    &one[..],
    &[0x23, 1, 0],
  ]
  .concat();
  assert_eq!(page.body(None, &ctx).unwrap(), want);
  assert_eq!(page_in_both(&page).0, value(&want));
}

/// Reads one value, which may borrow from the input. That is all it asks.
fn read<'de, F, T>(r: &mut F::Reader<'de>, ctx: &F::Context) -> Result<T, DecodeError>
where
  F: Flavor,
  T: Encodable<F> + Decode<'de, F, <T as Encodable<F>>::Single>,
{
  <T as Decode<'de, F, <T as Encodable<F>>::Single>>::decode(r, &mut DecodeCx::new(ctx, 1 << 20))
}

#[test]
fn an_event_is_read_by_borrowing() {
  let ctx = groto::Context::default();
  let body = BODY.to_vec();
  let got = event::decode(&body, &ctx).unwrap();
  assert_eq!(got, event());
  // Nothing was copied.
  let input = body.as_ptr_range();
  let borrowed = [
    got.topic.as_ptr(),
    got.data.as_ptr(),
    got.labels[0].as_ptr(),
  ];
  assert!(borrowed.iter().all(|p| input.contains(p)));
  // The list as a stream, no `note`, and a record of tag 15.
  let turned = [
    0x22, 2, b'b', b'c', 0x22, 0, 0x78, 1, 0x1a, 0, 0x12, 1, b'a', 0x08, 1,
  ];
  let want = Event {
    id: 1,
    data: &[],
    note: None,
    ..event()
  };
  assert_eq!(event::decode(&turned, &ctx).unwrap(), want);
  let no_topic = [0x08, 1, 0x1a, 0, 0x23, 1, 0];
  assert_eq!(event::decode(&no_topic, &ctx).err(), Some("Event.topic"));
  let null_label = [0x27, 2, 0];
  assert_eq!(event::decode(&null_label, &ctx).err(), Some("null element"));
  // Behind a length, alone and in a list.
  let one = value(&body);
  let got: Event<'_, '_> = read::<Groto, _>(&mut Groto::reader(&one), &ctx).unwrap();
  assert_eq!(got, event());
  let two = value(&[&[2u8][..], &one[..], &one[..]].concat());
  let got: Vec<Event<'_, '_>> = read::<Groto, _>(&mut Groto::reader(&two), &ctx).unwrap();
  assert_eq!(got, [event(), event()]);
}

/// The caller picks each lifetime, and the input outlives both.
#[test]
fn an_input_that_lives_longer() {
  fn shorter<'a, 'b>() -> Event<'a, 'b> {
    event::decode(BODY, &groto::Context::default()).unwrap()
  }
  let note = String::from("m");
  let mut got: Event<'static, '_> = shorter();
  got.note = Some(&note);
  let topic: &'static str = got.topic;
  assert_eq!((topic, got.note), ("a", Some("m")));
}

/// Another flavor lends what it can: a text without an escape.
#[test]
fn a_text_flavor_lends_what_it_can() {
  let input = br#"["a","bc"]"#;
  let got: Vec<&str> = read::<Json, _>(&mut Json::reader(input), &()).unwrap();
  assert_eq!(got, ["a", "bc"]);
  let escaped = br#""a\n""#;
  let got: Result<&str, DecodeError> = read::<Json, _>(&mut Json::reader(escaped), &());
  assert_eq!(got, Err("an escape in a borrowed text"));
}

#[test]
fn a_notice_is_written() {
  let ctx = groto::Context::default();
  let to = comment(7, "x");
  let notice = Notice {
    event: event(),
    to: &to,
    copies: vec![&to, &to],
  };
  let one = value(&to.body(None, &ctx).unwrap());
  let copies = value(&[&[2u8][..], &one[..], &one[..]].concat());
  let want = [
    &[0x0a][..],
    &value(BODY)[..],
    &[0x12],
    &one[..],
    &[0x1b],
    &copies[..],
  ]
  .concat();
  assert_eq!(notice.body(None, &ctx).unwrap(), want);
  let part = NoticeSelector {
    event: Nested::new(EventSelector {
      id: true,
      ..EventSelector::NONE
    }),
    to: Nested::NONE,
    copies: Nested::new(CommentSelector {
      id: true,
      ..CommentSelector::NONE
    }),
  };
  assert_eq!(
    notice.body(Some(&part), &ctx).unwrap(),
    [0x0a, 3, 0x08, 0xac, 2, 0x1b, 7, 2, 2, 0x08, 7, 2, 0x08, 7]
  );
}
