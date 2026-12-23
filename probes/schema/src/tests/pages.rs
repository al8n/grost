//! The assertions on `Page<T>`.
use super::*;
use ids::UserId;
use ring::Ring;
use std::{
  collections::{BTreeMap, BTreeSet},
  rc::Rc,
  sync::Arc,
};

/// `Page<Option<u32>>` with a null in each list, and its bytes.
fn numbers() -> Page<Option<u32>> {
  Page::<Option<u32>> {
    items: vec![Some(300), None],
    maybe: Some(300),
    first: 7,
    feed: vec![Some(300), None, Some(1)],
  }
}
const NUMBERS: [u8; 25] = [
  0x0b, 10, 5, 0b01, 0x2c, 1, 0, 0, 0, 0, 0, 0, 0x10, 0xac, 2, 0x18, 7, 0x20, 0xac, 2, 0x27, 2, 0,
  0x20, 1,
];

/// Null elements in both deliveries, a null field, and the text flavor's own borrowed string.
#[test]
fn nullable_strings() {
  let some = |s: &str| Some(String::from(s));
  let p = Page::<Option<String>> {
    items: vec![some("a"), None],
    maybe: None,
    first: "q".into(),
    feed: vec![some("b"), None],
  };
  let wire = every_shape(p.clone(), which(true, true, false, true));
  assert_eq!(
    wire,
    [
      0x0b, 5, 5, 0b01, 1, b'a', 0, 0x1a, 1, b'q', 0x22, 1, b'b', 0x27, 2, 0
    ]
  );
  let mut text = String::new();
  <Page<Option<String>> as Encode<Json, _>>::encode(&p, &mut text, &mut WriteCx { ctx: &() })
    .unwrap();
  assert_eq!(
    text,
    r#"{"items":["a",null],"first":"q","feed":["b",null]}"#
  );
  let _: <Option<String> as Shape<Json>>::Ref<'_> = Some(JsonStr("a"));
}

/// Four bytes and a bitmap when packed, a varint behind an identifier. Both lists borrow as the
/// view.
#[test]
fn nullable_numbers() {
  let ctx = groto::Context::default();
  let p = numbers();
  let wire = every_shape(p.clone(), which(true, false, true, false));
  assert_eq!(wire, NUMBERS);
  let r = page_groto::decode::<Option<u32>>(&wire, &ctx).unwrap();
  assert_eq!(
    (r.items().get(0), r.items().get(1), r.items().get(2)),
    (Some(Some(300)), Some(None), None)
  );
  assert_eq!(
    (r.feed().get(0), r.feed().get(1), r.feed().get(3)),
    (Some(Some(300)), Some(None), None)
  );
  let (bitmap, dense) = r.items().parts().unwrap();
  assert_eq!(
    (
      bitmap,
      dense.get(0),
      dense.get(1),
      r.feed().parts().is_none()
    ),
    (Some(&[0b01u8][..]), Some(300), Some(0), true)
  );
}

/// A reader takes either delivery for either list, and a writer uses the schema's.
#[test]
fn either_delivery() {
  let ctx = groto::Context::default();
  let turned = [
    0x08, 0xac, 2, 0x0f, 2, 0, 0x10, 0xac, 2, 0x18, 7, 0x23, 14, 7, 0b101, 0x2c, 1, 0, 0, 0, 0, 0,
    0, 1, 0, 0, 0,
  ];
  let t = page_groto::decode::<Option<u32>>(&turned, &ctx).unwrap();
  assert_eq!(owned(&t, &ctx), numbers());
  assert_eq!(t.body(None, &ctx).unwrap(), NUMBERS);
}

/// A `Box`, a list of nullable numbers, a map with nullable values, a set, and a page of pages.
#[test]
fn every_argument() {
  every_shape(
    Page::<Box<u32>> {
      items: vec![Box::new(1)],
      maybe: Box::new(2),
      first: Box::new(3),
      feed: vec![Box::new(4)],
    },
    which(false, true, true, true),
  );
  let p = Page::<Vec<Option<u32>>> {
    items: vec![vec![Some(1), None], vec![]],
    maybe: vec![],
    first: vec![Some(2)],
    feed: vec![vec![Some(1)], vec![]],
  };
  let s = || which(true, true, false, true);
  // A row of a stream stands under `Len`, and an empty list is one packed record: `[[]]` is not
  // `[]`.
  assert!(every_shape(p.clone(), s()).ends_with(&[0x22, 5, 2, 1, 0, 0, 0, 0x22, 1, 0]));
  assert!(
    every_shape(
      Page {
        feed: vec![vec![]],
        ..p.clone()
      },
      s()
    )
    .ends_with(&[2, 0, 0, 0, 0x22, 1, 0])
  );
  assert!(every_shape(Page { feed: vec![], ..p }, s()).ends_with(&[2, 0, 0, 0, 0x23, 1, 0]));
  let m = |k: &str, v: Option<u32>| BTreeMap::from([(String::from(k), v)]);
  every_shape(
    Page::<Option<BTreeMap<String, Option<u32>>>> {
      items: vec![None, Some(m("k", None))],
      maybe: Some(m("j", Some(4))),
      first: BTreeMap::new(),
      feed: vec![Some(m("l", Some(5))), None],
    },
    which(true, true, true, true),
  );
  every_shape(
    Page::<Option<BTreeSet<u32>>> {
      items: vec![Some(BTreeSet::from([2, 1])), None],
      maybe: Some(BTreeSet::new()),
      first: BTreeSet::from([9]),
      feed: vec![None],
    },
    which(true, false, true, true),
  );
  let inner = || Page::<u32> {
    items: vec![1, 2],
    maybe: 3,
    first: 4,
    feed: vec![5],
  };
  every_shape(
    Page::<Option<Page<u32>>> {
      items: vec![Some(inner()), None],
      maybe: Some(inner()),
      first: inner(),
      feed: vec![None, Some(inner())],
    },
    sel(
      which(true, false, false, true),
      which(false, true, true, false),
      which(false, false, false, false),
      which(false, false, true, true),
    ),
  );
}

/// `Rc` and `Arc` are what a `Box` is, on the wire and as a borrow.
#[test]
fn shared_pointers() {
  let wire = every_shape(
    Page::<Rc<u32>> {
      items: vec![Rc::new(1)],
      maybe: Rc::new(2),
      first: Rc::new(3),
      feed: vec![Rc::new(4)],
    },
    which(false, true, true, true),
  );
  assert_eq!(wire, [0x0b, 5, 1, 1, 0, 0, 0, 0x10, 2, 0x18, 3, 0x20, 4]);
  let text = |s: &str| Arc::new(String::from(s));
  every_shape(
    Page::<Arc<String>> {
      items: vec![text("a")],
      maybe: text("b"),
      first: text("c"),
      feed: vec![],
    },
    which(true, false, true, true),
  );
  every_shape(
    Page::<Option<Arc<String>>> {
      items: vec![None, Some(text("a"))],
      maybe: None,
      first: text("c"),
      feed: vec![Some(text("d")), None],
    },
    which(true, true, true, false),
  );
}

/// A list container that this crate wrote, under both flavors. It has the bytes of a `Vec`.
#[test]
fn a_users_container() {
  let rows = || [vec![1, 2], vec![], vec![3], vec![4, 5]];
  let s = || which(true, true, false, true);
  let [a, b, c, d] = rows();
  let of_vecs = every_shape(
    Page::<Vec<u32>> {
      items: vec![a],
      maybe: b,
      first: c,
      feed: vec![d],
    },
    s(),
  );
  let [a, b, c, d] = rows().map(Ring::from);
  let of_rings = every_shape(
    Page::<Ring<u32>> {
      items: vec![a],
      maybe: b,
      first: c,
      feed: vec![d],
    },
    s(),
  );
  assert_eq!(of_rings, of_vecs);
}

/// A leaf that a crate without a schema made, in both flavors. Its own rule holds wherever it
/// stands.
#[test]
fn a_leaf_of_another_crate() {
  every_shape(
    Page::<UserId> {
      items: vec![UserId(1), UserId(300)],
      maybe: UserId(2),
      first: UserId(3),
      feed: vec![UserId(4)],
    },
    which(true, true, false, true),
  );
  let wire = every_shape(
    Page::<Option<UserId>> {
      items: vec![Some(UserId(300)), None],
      maybe: None,
      first: UserId(3),
      feed: vec![None, Some(UserId(300))],
    },
    which(true, true, true, false),
  );
  let packed: Vec<u8> = [&[0x0b, 18, 5, 0b01, 0x2c, 1][..], &[0; 14]].concat();
  assert_eq!(
    wire,
    [&packed[..], &[0x18, 3, 0x27, 2, 0, 0x20, 0xac, 2]].concat()
  );
  let boxed = |n| Box::new(UserId(n));
  every_shape(
    Page::<Box<UserId>> {
      items: vec![boxed(1)],
      maybe: boxed(2),
      first: boxed(3),
      feed: vec![boxed(4)],
    },
    which(false, true, true, true),
  );
  let ctx = groto::Context::default();
  let zero_in_a_field: [u8; 10] = [0x0b, 1, 0, 0x10, 0, 0x18, 7, 0x23, 1, 0];
  let zero_in_a_list: Vec<u8> =
    [&[0x0b, 9, 1][..], &[0; 8], &[0x10, 1, 0x18, 7, 0x23, 1, 0]].concat();
  for body in [&zero_in_a_field[..], &zero_in_a_list] {
    assert_eq!(
      page_groto::decode::<UserId>(body, &ctx).err(),
      Some("user id 0")
    );
  }
}

/// Tag 2 as LEN, tag 1 as an extension that nobody assigned, and tag 9.
const STRANGE: [&[u8]; 3] = [
  &[0x12, 2, b'z', b'z'],
  &[0x0f, 0x63, 1, b'e'],
  &[0x4a, 1, b'u'],
];
type P = ObjectMarker<Page<Option<u32>>>;
/// The body that goes out, without its length.
fn forwarded(f: &impl Forward<Groto, P>) -> Vec<u8> {
  groto::forward(f, &groto::Context::default())
    .unwrap()
    .split_off(1)
}

/// One classifier says what is unknown, when decoding and when forwarding.
#[test]
fn forwarding() {
  let ctx = groto::Context::default();
  let src = [&NUMBERS[..], &STRANGE.concat()[..]].concat();
  let mut r = page_groto::decode::<Option<u32>>(&src, &ctx).unwrap();
  assert_eq!(forwarded(&r), src);
  assert_eq!(r.unknown_fields(), STRANGE);
  r.set_first(8);
  assert_eq!(
    forwarded(&r),
    [&NUMBERS[..16], &[8][..], &src[17..]].concat()
  );
  let mut pr =
    page_groto::partial_decode::<Option<u32>>(&src, &which(false, true, false, false), &ctx)
      .unwrap();
  assert_eq!(forwarded(&pr), src);
  pr.set_maybe(Some(9));
  assert_eq!(
    forwarded(&pr),
    [&[0x10, 9][..], &NUMBERS[..12], &src[15..]].concat()
  ); // the other fields came along, both lists too
}

/// Other records may stand between two elements of a stream.
#[test]
fn records_between_two_elements() {
  let ctx = groto::Context::default();
  let mixed = [
    &[0x20, 0xac, 2][..],
    STRANGE[0],
    &[0x27, 2, 0],
    &[0x18, 7],
    STRANGE[2],
    &[0x20, 1],
    &[0x0b, 1, 0],
  ]
  .concat();
  let r = page_groto::decode::<Option<u32>>(&mixed, &ctx).unwrap();
  assert_eq!(
    r.feed().iter().collect::<Vec<_>>(),
    [Some(300), None, Some(1)]
  );
  assert_eq!(r.unknown_fields(), [STRANGE[0], STRANGE[2]]);
}

/// A null element is one under every tag that the message knows, so a list that has no nulls
/// refuses it. The code of a cleared field is another one, and here it is an unknown field.
#[test]
fn a_null_element_of_a_list_without_nulls() {
  let ctx = groto::Context::default();
  let with = |code: u8| [0x0f, code, 0, 0x0b, 1, 0, 0x10, 1, 0x18, 7, 0x23, 1, 0];
  assert_eq!(
    page_groto::decode::<u32>(&with(2), &ctx).err(),
    Some("null element")
  );
  let r = with(1);
  let r = page_groto::decode::<u32>(&r, &ctx).unwrap();
  assert_eq!(r.unknown_fields(), [&[0x0fu8, 1, 0][..]]);
}

/// A list that fills a type parameter comes in one piece. Were its elements skipped, the `Option`
/// would hold a null, and nobody would know.
#[test]
fn a_stream_where_a_list_fills_a_parameter() {
  let strings = [0x0b, 1, 0, 0x12, 1, b'a', 0x1b, 1, 0, 0x23, 1, 0];
  refuse_a_stream::<Vec<String>>(&strings);
  refuse_a_stream::<Option<Vec<String>>>(&strings);
  refuse_a_stream::<Box<Vec<String>>>(&strings);
  refuse_a_stream::<Rc<Vec<String>>>(&strings);
  refuse_a_stream::<Arc<Vec<String>>>(&strings);
  refuse_a_stream::<Ring<String>>(&strings);
  refuse_a_stream::<BTreeSet<u32>>(&[0x0b, 1, 0, 0x10, 1, 0x1b, 1, 0, 0x23, 1, 0]);
  refuse_a_stream::<BTreeMap<String, u32>>(&[
    0x0b, 1, 0, 0x12, 5, 0x0a, 1, b'a', 0x10, 1, 0x1b, 1, 0, 0x23, 1, 0,
  ]);
}
/// Every decoder refuses it, and a lazy shape does when `maybe` is asked for.
fn refuse_a_stream<T: Param<Scope, Groto>>(body: &[u8]) {
  type G<T> = ObjectMarker<Page<T>>;
  const WHY: Option<&str> = Some("stream element");
  let ctx = groto::Context::default();
  let mut cx = DecodeCx::<Groto>::new(&ctx, 1 << 20);
  let all = PageSelector::<<T as Selectable>::Selector>::ALL;
  let value = [&[body.len() as u8][..], body].concat();
  let owned = <Page<T> as Decode<'_, Groto, G<T>>>::decode(&mut Groto::reader(&value), &mut cx);
  assert_eq!(owned.err(), WHY);
  let owned = <PartialPage<T> as PartialDecode<'_, Groto, G<T>>>::partial_decode(
    &mut Groto::reader(&value),
    &all,
    &mut cx,
  );
  assert_eq!(owned.err(), WHY);
  assert_eq!(page_groto::decode::<T>(body, &ctx).err(), WHY);
  assert_eq!(page_groto::partial_decode::<T>(body, &all, &ctx).err(), WHY);
  let lazy = <Page<T> as Shape<Groto>>::lazy(&value[..], Place::Single, &cx).unwrap();
  assert_eq!(lazy.maybe().err(), WHY);
  let lazy = <Page<T> as Shape<Groto>>::lazy_partial(&value[..], Place::Single, all, &cx).unwrap();
  assert_eq!(lazy.maybe().err(), WHY);
}

/// A later version could let such a list come as a stream, by functions of `Shape` that have a body.
/// `Ring` was written before them. It compiles as it stands, and refuses what a `Vec` reads.
#[cfg(feature = "later")]
#[test]
fn what_a_later_version_could_add() {
  let ctx = groto::Context::default();
  let mut cx = DecodeCx::<Groto>::new(&ctx, 1 << 20);
  // Two strings and a null under tag 2, and a record of tag 3 between them.
  let body = [0x18, 7, 0x12, 1, b'a', 0x18, 7, 0x12, 0, 0x17, 2, 0];
  let records = groto::Record {
    body: &body,
    start: 2,
    end: 5,
    tag: 2,
  };
  type Texts = Vec<Option<String>>;
  let texts = vec![Some(String::from("a")), Some(String::new()), None];
  let read = <Texts as Shape<Groto>>::decode_stream(records, &mut cx);
  assert_eq!(read, Ok(texts.clone()));
  let read = <Option<Texts> as Shape<Groto>>::decode_stream(records, &mut cx);
  assert_eq!(read, Ok(Some(texts)));
  let read = <Ring<Option<String>> as Shape<Groto>>::decode_stream(records, &mut cx);
  assert_eq!(read.err(), Some("stream element"));
}

/// The same four lists, all packed and all empty.
#[test]
fn the_same_packed() {
  let p = Page::<Vec<String>> {
    items: vec![],
    maybe: vec![],
    first: vec![],
    feed: vec![],
  };
  assert_eq!(
    every_shape(p, which(true, true, true, true)),
    [0x0b, 1, 0, 0x13, 1, 0, 0x1b, 1, 0, 0x23, 1, 0]
  );
}

/// An edited message refuses to be narrowed, and stays as it was. Narrowed first, it still forwards
/// what it let go.
#[test]
fn an_edited_message_is_not_narrowed() {
  let ctx = groto::Context::default();
  let read = || page_groto::partial_decode::<Option<u32>>(&NUMBERS, &PageSelector::ALL, &ctx);
  let fewer = which(true, false, false, false);
  let mut pr = read().unwrap();
  pr.set_maybe(Some(9));
  let before = pr.body(None, &ctx).unwrap();
  assert_eq!(Keep::keep(&mut pr, &fewer), Err(Edited));
  assert_eq!(pr.body(None, &ctx).unwrap(), before);
  let mut pr = read().unwrap();
  assert_eq!(Keep::keep(&mut pr, &fewer), Ok(()));
  assert_eq!(pr.body(None, &ctx).unwrap(), NUMBERS[..12]);
  assert_eq!(forwarded(&pr), NUMBERS);
}

/// `ProtobufMerge`: every record of a list adds, in the view and in a container.
#[test]
fn protobuf_merge() {
  let merge = groto::Context {
    pass_unvalidated: false,
    merge: true,
  };
  let parts = [
    0x0b, 5, 2, 1, 0, 0, 0, 0x08, 2, 0x0b, 10, 5, 0b01, 3, 0, 0, 0, 0, 0, 0, 0, 0x18, 7, 0x23, 1, 0,
  ];
  let r = page_groto::decode::<Option<u32>>(&parts, &merge).unwrap();
  assert_eq!(
    r.items().iter().collect::<Vec<_>>(),
    [Some(1), Some(2), Some(3), None]
  );
  assert_eq!(
    (r.items().get(2), owned(&r, &merge).items),
    (Some(Some(3)), vec![Some(1), Some(2), Some(3), None])
  );
  let parts = [
    0x0b, 3, 2, 1, b'a', 0x0a, 1, b'b', 0x0b, 3, 2, 1, b'c', 0x1a, 1, b'q', 0x23, 1, 0,
  ];
  let r = page_groto::decode::<Option<String>>(&parts, &merge).unwrap();
  assert_eq!(*r.items(), [Some("a"), Some("b"), Some("c")]);
}

/// `Block`: what was skipped at decode is checked before it goes on, in either delivery.
#[test]
fn block() {
  let ctx = groto::Context::default();
  let skipped: [(&[u8], &str); 2] = [
    (
      &[0x0b, 6, 3, 0b1, 1, 0, 0, 0, 0x10, 5, 0x18, 7][..],
      "bitmap without a null",
    ),
    (
      &[
        0x0b, 1, 0, 0x10, 5, 0x18, 7, 0x20, 0xff, 0xff, 0xff, 0xff, 0x7f,
      ][..],
      "varint overflow",
    ),
  ];
  for (broken, why) in skipped {
    let pr =
      page_groto::partial_decode::<Option<u32>>(broken, &which(false, true, false, false), &ctx)
        .unwrap();
    assert_eq!(groto::forward::<_, P>(&pr, &ctx), Err(why));
    assert_eq!(
      groto::forward::<_, P>(
        &pr,
        &groto::Context {
          pass_unvalidated: true,
          merge: false
        }
      )
      .unwrap()[1..],
      *broken
    );
  }
}

/// Strictness, each with its own reason.
#[test]
fn refusals() {
  let ctx = groto::Context::default();
  let refused: [(&[u8], &str); 8] = [
    (
      &[0x0b, 10, 5, 0b01, 1, 0, 0, 0, 9, 0, 0, 0][..],
      "null slot is not zero",
    ),
    (&[0x0b, 6, 3, 0b1, 1, 0, 0, 0][..], "bitmap without a null"),
    (&[0x0b, 6, 3, 0b10, 0, 0, 0, 0][..], "bitmap padding"),
    (&[0x0b, 5, 4, 1, 0, 0, 0][..], "count"),
    (&[0x0b, 1, 0, 0x0b, 1, 0][..], "a second packed record"),
    (&[0x0b, 1, 0, 0x08, 1][..], "a mix of packed and stream"),
    (&[0x08, 1, 0x0b, 1, 0][..], "a mix of packed and stream"),
    (&[0x0f, 2, 1, 0][..], "bytes after the value"),
  ];
  for (bad, why) in refused {
    let body = [bad, &[0x18, 7, 0x23, 1, 0]].concat();
    assert_eq!(
      page_groto::decode::<Option<u32>>(&body, &ctx).err(),
      Some(why)
    );
  }
}
