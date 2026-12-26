//! What holds of the family besides its bytes: places and sizes of selectors, completing and narrowing
//! a part, what reading costs in levels and in memory, and what a type parameter asks.

use grost_proto::{
  codec::{Decode, Encode},
  context::{SizeCx, WriteCx},
  error::{CompleteError, DecodeErrorKind, NotNarrowedKind},
  groto::{Out, Reader},
  limits::{Budget, Limits},
  marker::{ListMarker, ObjectMarker},
  narrow::narrow,
  shape::{Complete, EncodeParam, Message, Param},
};

use super::*;
use crate::{
  Scope,
  comment::CommentIndex,
  event::EventIndex,
  page::PageIndex,
  sample::{Sample, SampleIndex, SampleSelector},
  scalars::ScalarsIndex,
  thread::ThreadIndex,
  tree::TreeIndex,
  user::UserIndex,
};

fn within(limits: Limits) -> Context {
  Context::default().with_common(Common::default().with_limits(limits))
}

fn memory(bytes: usize) -> Limits {
  Limits::DEFAULT.with_element_memory(bytes)
}

/// A comment that quotes one that quotes one, `count` of them in all.
fn chain(count: usize) -> Comment {
  let leaf = Comment {
    id: 1,
    text: "q".into(),
    marks: vec![],
    replies: vec![],
    quoted: None,
  };
  (1..count).fold(leaf.clone(), |quoted, _| Comment {
    quoted: Some(Box::new(quoted)),
    ..leaf.clone()
  })
}

/// A field's place is the rank of its tag, and the tag is the one that the field is written with. A tag
/// that is reserved has a place, and no field.
#[test]
fn places() {
  macro_rules! places {
    ($message:ty, $value:expr, $selector:ty, $index:ty, $reserved:expr) => {{
      let value = $value;
      let tags = <$message as Message>::TAGS;
      assert!(tags.is_sorted_by(|a, b| a < b));
      let mut reserved = Vec::new();
      for (place, tag) in (0..).zip(tags) {
        let Some(field) = <$index>::at(place) else {
          reserved.push(*tag);
          continue;
        };
        assert_eq!(u32::from(field), place);
        let one = <$selector>::of(&[field]);
        let written = bytes(&Projection::new(&value, &one), &Context::default());
        let key = Reader::new(&written).key().unwrap().expect("a record");
        assert_eq!(key.tag(), *tag, "place {place}");
      }
      assert_eq!(reserved, $reserved);
    }};
  }
  let none: [u32; 0] = [];
  places!(User, bob(), UserSelector, UserIndex, none);
  places!(Scalars, all_scalars(), ScalarsSelector, ScalarsIndex, [13]);
  let body = hex(
    "08 01 12 01 78 1b 01 00 22 01 61 2a 05 0a 01 61 10 01 33 05 01 01 00 00 00 \
    3a 01 00 40 01",
  );
  let sample: Sample = decode(&body, &Context::default()).unwrap();
  places!(Sample, sample, SampleSelector, SampleIndex, none);
  let thread = Thread {
    by_nick: Some([("a".into(), ada())].into()),
    ..thread_of_ada()
  };
  places!(Thread, thread, ThreadSelector, ThreadIndex, none);
  let comment = chain(2);
  places!(Comment, comment, CommentSelector, CommentIndex, none);
  let page = Page::<User> {
    items: vec![ada()],
    maybe: bob(),
    first: ada(),
    feed: vec![],
  };
  places!(
    Page<User>,
    page,
    PageSelector<UserSelector>,
    PageIndex,
    none
  );
  let leaf = Tree::<Option<u32>> {
    value: Box::new(Some(1)),
    kids: vec![],
    next: None,
  };
  let tree = Tree {
    next: Some(Box::new(leaf.clone())),
    ..leaf
  };
  places!(Tree<Option<u32>>, tree, TreeSelector<()>, TreeIndex, none);
  let event: Event<'_, '_> = Event {
    id: 1,
    topic: "a",
    data: &[1],
    labels: vec![],
    note: Some("n"),
  };
  places!(Event<'_, '_>, event, EventSelector, EventIndex, none);
}

/// A bit for each place, and a pointer for each field that holds a message.
#[test]
#[cfg(target_pointer_width = "64")]
fn sizes() {
  assert_eq!(size_of::<UserSelector>(), 1);
  assert_eq!(size_of::<ScalarsSelector>(), 2);
  assert_eq!(size_of::<CommentSelector>(), 24);
  assert_eq!(size_of::<ThreadSelector>(), 56);
  assert_eq!(size_of::<PageSelector<()>>(), 1);
  assert_eq!(size_of::<PageSelector<UserSelector>>(), 40);
}

/// A comment quotes one whose text is no UTF-8. It is found where the quoted comment is wanted.
#[test]
fn a_part_looks_at_what_it_selects() {
  let body = hex("08 09 2a 05 08 01 12 01 ff");
  let [_, _, part, lent_part] = comment(&body, &sel("02"), &Context::default());
  assert_eq!([part, lent_part], ["0809"; 2]);
  let [_, _, part, lent_part] = comment(&body, &sel("20"), &Context::default());
  assert_eq!([part, lent_part], ["InvalidUtf8@8"; 2]);
}

/// The selector of a `Comment` of a later version, which has one field more.
#[allow(dead_code)]
mod later {
  grost_proto::message_selector! {
    /// What is wanted of it.
    tagged pub LaterSelector [; A] LaterIndex 1 {
      id want_id set_id set_id_in: () = Id 0,
      text want_text set_text set_text_in: () = Text 1,
      marks want_marks set_marks set_marks_in: () = Marks 2,
      replies want_replies set_replies set_replies_in: LaterSelector<A> = Replies 3,
      quoted want_quoted set_quoted set_quoted_in: LaterSelector<A> = Quoted 4,
      later want_later set_later set_later_in: () = Later 5,
    }
  }
}

/// Whoever asked for a field that was not known reads the report with its own type.
#[test]
fn it_can_name_the_field() {
  let asked = hex("41 01 49 02 40");
  let context = Context::default();
  let (_, unknown) = selector::decode::<CommentSelector>(&asked, &context).unwrap();
  let (report, rest) =
    selector::decode::<later::LaterSelector>(unknown.as_bytes(), &context).unwrap();
  assert!(rest.is_none());
  assert_eq!(format!("{report:?}"), "{quoted: {quoted: {later}}}");
}

/// A part that was read with everything, narrowed to what another selector wants.
#[test]
fn narrowed() {
  let context = Context::default();
  let body = hex(THREAD);
  let read = || -> PartialThread {
    partial_decode(&body, &ThreadSelector::ALL, &context).expect("a thread")
  };

  let mut want = ThreadSelector::NONE;
  want.set_owner(UserSelector::of(&[UserIndex::Id])).unwrap();
  let narrowed = narrow(read(), &ThreadSelector::ALL, &want).expect("less is wanted");
  let direct: PartialThread = partial_decode(&body, &want, &context).unwrap();
  assert_eq!(bytes(&narrowed, &context), bytes(&direct, &context));

  // Of the owner a field that `User` has not: the owner is there, with nothing in it.
  let asked = hex("0d 02 20");
  let (nothing, _) = selector::decode::<ThreadSelector>(&asked, &context).unwrap();
  let narrowed = narrow(read(), &ThreadSelector::ALL, &nothing).expect("less is wanted");
  assert_eq!(narrowed.owner, Some(PartialUser::default()));

  let less = narrow(read(), &ThreadSelector::ALL, &want).unwrap();
  let refused = narrow(less.clone(), &want, &ThreadSelector::ALL).expect_err("more is wanted");
  assert_eq!(refused.kind(), NotNarrowedKind::MoreWanted);
  assert_eq!(refused.into_shape(), less);
}

/// From a part back to the whole.
#[test]
fn complete() {
  let mut part = PartialThread::try_from(thread_of_ada()).expect("no limit");
  assert_eq!(part.clone().complete().expect("complete"), thread_of_ada());
  assert_eq!(
    Thread::try_from(part.clone()).expect("complete"),
    thread_of_ada()
  );
  let whole = <Thread as Complete>::complete(part.clone(), &mut Budget::default());
  assert_eq!(whole.expect("complete"), thread_of_ada());

  part.owner.as_mut().expect("an owner").admin = None;
  match part.complete() {
    Err(CompleteError::Incomplete(missing)) => assert_eq!(missing.field(), "User.admin"),
    other => panic!("{other:?}"),
  }
}

/// A conversion that grows nothing takes nothing from a budget.
#[test]
fn completing_takes_what_grows() {
  #[track_caller]
  fn free<T: Complete + Clone + PartialEq + Debug>(whole: T) {
    // A part can be larger than its whole, so the way there may take what it needs.
    let part = whole
      .clone()
      .into_partial(&mut Budget::new(memory(usize::MAX)));
    let back = T::complete(part.expect("no limit"), &mut Budget::new(memory(0)));
    assert_eq!(back.expect("nothing grows"), whole);
  }
  free(ada());
  free(all_scalars());
  free(least_scalars());
  free(thread_of_ada());
  free(thread_by_nick());
  free(chain(3));
  free(Page::<Option<u32>> {
    items: vec![Some(300), None],
    maybe: Some(300),
    first: 7,
    feed: vec![None],
  });
  free(Page::<Option<String>> {
    items: vec![Some("a".into())],
    maybe: None,
    first: "q".into(),
    feed: vec![],
  });
  free(Page::<User> {
    items: vec![ada()],
    maybe: bob(),
    first: ada(),
    feed: vec![],
  });

  // Its value is a box of a `u32` in a part, and of an `Option<u32>` in the whole.
  let tree = Tree::<Option<u32>> {
    value: Box::new(Some(1)),
    kids: vec![],
    next: None,
  };
  let part = tree.into_partial().expect("no limit");
  let back = <Tree<Option<u32>> as Complete>::complete(part, &mut Budget::new(memory(0)));
  assert!(matches!(back, Err(CompleteError::MemoryLimit)), "{back:?}");
}

type Users = Tree<Option<User>>;
type PartialUsers = PartialTree<Option<User>>;

/// How many kids the two tests below give a tree. Fewer under Miri, which never hands out the address
/// of a local again.
const KIDS: usize = if cfg!(miri) { 100 } else { 1_000 };

/// A tree of `kids` kids, with no value in it or in any of them.
fn without_values(kids: usize) -> PartialUsers {
  let kid = PartialTree {
    value: None,
    kids: Some(vec![]),
    next: None,
  };
  PartialTree {
    value: None,
    kids: Some(vec![kid; kids]),
    next: None,
  }
}

/// A missing value that may be null takes memory, where it stands in a box. One budget spans a whole
/// conversion.
#[test]
fn what_completing_a_tree_costs() {
  let tree = without_values(KIDS);
  let needs = (KIDS + 1) * size_of::<Option<User>>();
  let complete =
    |bytes| <Users as Complete>::complete(tree.clone(), &mut Budget::new(memory(bytes)));
  assert_eq!(complete(needs).expect("enough").kids.len(), KIDS);
  assert!(matches!(
    complete(needs - 1),
    Err(CompleteError::MemoryLimit)
  ));

  // Under the default limits it takes a tree of about a million kids to be refused, and on a 32-bit
  // target Miri has no addresses for that walk. The refusal above is all that it sees.
  if cfg!(miri) {
    return;
  }
  let too_many = Limits::DEFAULT.element_memory() / size_of::<Option<User>>() + 1;
  let tree = without_values(too_many);
  assert!(matches!(
    tree.clone().complete(),
    Err(CompleteError::MemoryLimit)
  ));
  assert!(matches!(
    Users::try_from(tree),
    Err(CompleteError::MemoryLimit)
  ));
}

/// The same, where the tree is read from bytes: the places in the list of kids, and each missing value.
#[test]
fn what_a_field_that_did_not_come_costs() {
  let body = bytes(&without_values(KIDS), &Context::default());

  let places = KIDS * size_of::<Users>();
  let needs = places + (KIDS + 1) * size_of::<Option<User>>();
  let read = |bytes| decode::<Users>(&body, &within(memory(bytes)));
  assert!(read(needs).is_ok());
  let refused = read(needs - 1).expect_err("one byte less");
  assert_eq!(
    (refused.kind(), refused.offset()),
    (DecodeErrorKind::MemoryLimit, 0)
  );

  let places = KIDS * size_of::<TreeRef<'_, Option<User>>>();
  let needs = places + (KIDS + 1) * size_of::<Option<UserRef<'_>>>();
  let read = |bytes| decode::<TreeRef<'_, Option<User>>>(&body, &within(memory(bytes))).map(|_| ());
  assert!(read(needs).is_ok());
  let refused = read(needs - 1).expect_err("one byte less");
  assert_eq!(
    (refused.kind(), refused.offset()),
    (DecodeErrorKind::MemoryLimit, 0)
  );

  // In part a missing value takes nothing.
  let places = KIDS * size_of::<PartialUsers>();
  let all = TreeSelector::<UserSelector>::ALL;
  assert!(partial_decode::<PartialUsers, _>(&body, &all, &within(memory(places))).is_ok());
}

/// What a conversion from a borrow copies is charged.
#[test]
fn what_a_conversion_charges() {
  let context = Context::default();
  let nothing = within(memory(0));
  let body = hex(THREAD);
  let lent: ThreadRef<'_> = decode(&body, &context).unwrap();
  let owned: Result<Thread, _> = lent.to_owned_shape(&mut DecodeCx::<Groto>::new(&nothing));
  assert_eq!(
    owned.expect_err("no memory").kind(),
    DecodeErrorKind::MemoryLimit
  );

  // Nothing but its bytes is copied into memory of its own, where they are too many for the handle.
  let long = [1; Bytes::INLINE_CAPACITY + 1];
  let one_copy = Scalars {
    blob: Bytes::copy_from_slice(&long),
    ..least_scalars()
  };
  let body = bytes(&one_copy, &context);
  let lent: ScalarsRef<'_> = decode(&body, &context).unwrap();
  let owned: Result<Scalars, _> = lent.to_owned_shape(&mut DecodeCx::<Groto>::new(&nothing));
  assert_eq!(
    owned.expect_err("no memory").kind(),
    DecodeErrorKind::MemoryLimit
  );
}

/// A chain of 101 comments is read, and one of 102 is not. So it is with selectors, and each level is
/// given back.
#[test]
fn depth() {
  // A debug build needs several times the stack of a release build.
  let read = || {
    let context = Context::default();
    let body = bytes(&chain(101), &context);
    let [whole, lent, part, lent_part] = comment(&body, &CommentSelector::ALL, &context);
    assert_eq!(
      [whole, lent, part, lent_part],
      [(); 4].map(|()| digits(&body))
    );

    let body = bytes(&chain(102), &context);
    let refused = [
      decode::<Comment>(&body, &context).map(|_| ()),
      decode::<CommentRef<'_>>(&body, &context).map(|_| ()),
      partial_decode::<PartialComment, _>(&body, &CommentSelector::ALL, &context).map(|_| ()),
      partial_decode::<PartialCommentRef<'_>, _>(&body, &CommentSelector::ALL, &context)
        .map(|_| ()),
    ];
    for read in refused {
      assert_eq!(
        read.expect_err("too deep").kind(),
        DecodeErrorKind::DepthLimit
      );
    }

    let mut selector = [0x41, 0x01].repeat(100);
    selector.push(0x02);
    assert!(selector::decode::<CommentSelector>(&selector, &context).is_ok());
    selector.splice(0..0, [0x41, 0x01]);
    let refused = selector::decode::<CommentSelector>(&selector, &context).expect_err("too deep");
    assert_eq!(
      (refused.kind(), refused.offset()),
      (DecodeErrorKind::DepthLimit, 202)
    );

    // Two messages beside each other are one level deep each.
    let one = within(Limits::DEFAULT.with_depth(1));
    assert!(selector::decode::<ThreadSelector>(&hex("89 01 03 02 08"), &one).is_ok());
    assert!(selector::decode::<ThreadSelector>(&hex("81 60 03 02 02"), &one).is_ok());
  };
  std::thread::Builder::new()
    .stack_size(64 << 20)
    .spawn(read)
    .expect("a thread")
    .join()
    .expect("it reads");
}

/// Under the default limits a release build needs no more than 1 MiB of stack, for a chain of comments
/// too, in each shape and with what is done with it.
#[test]
#[cfg_attr(debug_assertions, ignore = "a debug build needs more")]
fn the_stack_that_depth_needs() {
  let body = bytes(&chain(101), &Context::default());
  let read = move || {
    let context = Context::default();
    let cx = &mut DecodeCx::<Groto>::new(&context);
    let whole: Comment = decode(&body, &context).unwrap();
    let lent: CommentRef<'_> = decode(&body, &context).unwrap();
    let all = CommentSelector::ALL;
    let part: PartialComment = partial_decode(&body, &all, &context).unwrap();
    let lent_part: PartialCommentRef<'_> = partial_decode(&body, &all, &context).unwrap();
    assert_eq!(part.clone().complete().expect("complete"), whole.clone());
    let copied: Comment = lent.clone().to_owned_shape(cx).unwrap();
    assert_eq!(copied, whole);
    let copied: PartialComment = lent_part.clone().to_owned_shape(cx).unwrap();
    assert_eq!(copied, part);
  };
  std::thread::Builder::new()
    .stack_size(1 << 20)
    .spawn(read)
    .expect("a thread")
    .join()
    .expect("it reads");
}

/// One bound on a type parameter writes a page, and one more reads it and converts it.
#[test]
fn one_bound() {
  fn writes<T: EncodeParam<Scope, Groto>>(page: &Page<T>) {
    let context = Context::default();
    let whole = bytes(page, &context);
    let all = PageSelector::<T::Selector>::ALL;
    assert_eq!(bytes(&Projection::new(page, &all), &context), whole);
  }

  fn reads<'a, T: Param<Scope, Groto> + 'a>(body: &'a [u8]) {
    let context = Context::default();
    let cx = &mut DecodeCx::<Groto>::new(&context);
    let all = PageSelector::<T::Selector>::ALL;
    let whole: Page<T> = decode(body, &context).unwrap();
    let lent: PageRef<'a, T> = decode(body, &context).unwrap();
    let part: PartialPage<T> = partial_decode(body, &all, &context).unwrap();
    let lent_part: PartialPageRef<'a, T> = partial_decode(body, &all, &context).unwrap();
    assert_eq!(bytes(&whole, &context), body);
    assert_eq!(bytes(&lent, &context), body);
    assert_eq!(bytes(&part, &context), body);
    assert_eq!(bytes(&lent_part, &context), body);
    let owned: Page<T> = lent.to_owned_shape(cx).unwrap();
    assert_eq!(bytes(&owned, &context), body);
    let owned: PartialPage<T> = lent_part.to_owned_shape(cx).unwrap();
    assert_eq!(bytes(&owned, &context), body);
    let part = whole.into_partial().expect("no limit");
    let back = <Page<T> as Complete>::complete(part, &mut Budget::default());
    assert_eq!(bytes(&back.expect("complete"), &context), body);
  }

  writes::<Option<u32>>(&Page {
    items: vec![],
    maybe: None,
    first: 1,
    feed: vec![],
  });
  writes::<Option<String>>(&Page {
    items: vec![],
    maybe: None,
    first: "q".into(),
    feed: vec![],
  });
  let (ada, bob) = (ada(), bob());
  writes::<User>(&Page {
    items: vec![],
    maybe: bob.clone(),
    first: ada.clone(),
    feed: vec![],
  });
  writes::<Option<Vec<Option<String>>>>(&Page {
    items: vec![],
    maybe: None,
    first: vec![],
    feed: vec![],
  });
  writes::<&str>(&Page {
    items: vec![],
    maybe: "b",
    first: "q",
    feed: vec![],
  });
  writes::<&User>(&Page {
    items: vec![],
    maybe: &bob,
    first: &ada,
    feed: vec![],
  });

  reads::<Option<u32>>(&hex(NUMBERS));
  reads::<Option<String>>(&hex(TEXTS));
  reads::<User>(&hex(PAGE));
  reads::<Option<Vec<Option<String>>>>(&hex("0b 01 00 1b 01 00 23 01 00"));
}

/// What an event borrows stands in its input, which may live longer than the event. A list of events is
/// written and read back.
#[test]
fn what_an_event_borrows() {
  static BODY: &[u8] = &[
    0x08, 0xac, 0x02, 0x12, 0x01, 0x61, 0x1a, 0x03, 0x01, 0x02, 0x03, 0x23, 0x05, 0x02, 0x02, 0x62,
    0x63, 0x00, 0x2a, 0x01, 0x6e,
  ];
  assert_eq!(BODY, hex(EVENT));

  fn within_the_life_of<'a>(_: &'a str) -> Event<'a, 'a> {
    decode(BODY, &Context::default()).expect("an event")
  }
  let local = String::from("short");
  let event = within_the_life_of(&local);
  let input = BODY.as_ptr_range();
  assert!(input.contains(&event.topic.as_ptr()));
  assert!(input.contains(&event.data.as_ptr()));
  assert!(input.contains(&event.labels[0].as_ptr()));
  assert!(input.contains(&event.note.expect("a note").as_ptr()));

  type Events<'a> = ListMarker<ObjectMarker<Event<'a, 'a>>>;
  let context = Context::default();
  let events = vec![event.clone(), event];
  let mut sizes = SizeCx::<Groto>::new(&context);
  let mut memory = vec![0; Encode::<Groto, Events<'_>>::encoded_len(&events, &mut sizes)];
  let mut cx = WriteCx::after(sizes).expect("short enough");
  Encode::<Groto, Events<'_>>::encode(&events, &mut Out::new(&mut memory), &mut cx).expect("room");
  cx.finish().expect("as measured");

  let mut r = Reader::new(&memory);
  let cx = &mut DecodeCx::<Groto>::new(&context);
  let read: Vec<Event<'_, '_>> =
    Decode::<Groto, Events<'_>>::decode(&mut r, cx).expect("two events");
  assert_eq!(read.len(), 2);
  assert_eq!(read[0].labels, ["bc", ""]);
}

/// Nested Global-only selectors decode at arbitrary depth, including wrappers around `ThreadSelector`,
/// recursive selectors, and generic callers over `PageSelector` and `TreeSelector`.
#[test]
fn nested_global_selectors() {
  use grost_proto::groto::selector::ReadSelector;

  use crate::{
    comment::CommentIndex,
    page::PageSelector,
    tree::{TreeIndex, TreeSelector},
  };

  #[allow(dead_code)]
  mod nested {
    use crate::thread::ThreadSelector;

    grost_proto::message_selector! {
      /// Wraps `ThreadSelector` directly without repeating its children's bounds.
      tagged pub OuterSelector [] OuterIndex 1 {
        thread want_thread set_thread: ThreadSelector = Thread 0,
      }
    }

    grost_proto::message_selector! {
      /// Two levels above `ThreadSelector`.
      tagged pub Outer2Selector [] Outer2Index 1 {
        outer want_outer set_outer: OuterSelector = Outer 0,
      }
    }
  }

  fn decode_page<S: ReadSelector>(input: &[u8], context: &Context) -> PageSelector<S> {
    selector::decode::<PageSelector<S>>(input, context)
      .expect("page selector")
      .0
  }

  fn decode_tree<S: ReadSelector>(input: &[u8], context: &Context) -> TreeSelector<S> {
    selector::decode::<TreeSelector<S>>(input, context)
      .expect("tree selector")
      .0
  }

  let context = Context::default();

  // `OuterSelector` -> `ThreadSelector` -> `comments` (`CommentSelector` -> `quoted` -> `id`).
  let mut comment = CommentSelector::NONE;
  comment
    .set_quoted(CommentSelector::of(&[CommentIndex::Id]))
    .unwrap();
  let mut thread = ThreadSelector::NONE;
  thread.set_comments(comment.clone()).unwrap();
  let mut outer = nested::OuterSelector::NONE;
  outer.set_thread(thread.clone()).unwrap();
  let mut outer2 = nested::Outer2Selector::NONE;
  outer2.set_outer(outer.clone()).unwrap();

  let outer_bytes = selector::to_vec(&outer).unwrap();
  let (decoded_outer, unknown) =
    selector::decode::<nested::OuterSelector>(&outer_bytes, &context).unwrap();
  assert!(unknown.is_none());
  assert_eq!(decoded_outer, outer);

  let outer2_bytes = selector::to_vec(&outer2).unwrap();
  let (decoded_outer2, unknown) =
    selector::decode::<nested::Outer2Selector>(&outer2_bytes, &context).unwrap();
  assert!(unknown.is_none());
  assert_eq!(decoded_outer2, outer2);

  // Recursive `CommentSelector` and generic `PageSelector<S>` / `TreeSelector<S>` through
  // generic `S: ReadSelector` callers.
  let comment_bytes = selector::to_vec(&comment).unwrap();
  let (decoded_comment, unknown) =
    selector::decode::<CommentSelector>(&comment_bytes, &context).unwrap();
  assert!(unknown.is_none());
  assert_eq!(decoded_comment, comment);

  let mut page = PageSelector::<ThreadSelector>::NONE;
  page.set_items(thread).unwrap();
  let page_bytes = selector::to_vec(&page).unwrap();
  assert_eq!(decode_page::<ThreadSelector>(&page_bytes, &context), page);

  let mut tree = TreeSelector::<ThreadSelector>::NONE;
  tree
    .set_kids(TreeSelector::<ThreadSelector>::of(&[TreeIndex::Value]))
    .unwrap();
  let tree_bytes = selector::to_vec(&tree).unwrap();
  assert_eq!(decode_tree::<ThreadSelector>(&tree_bytes, &context), tree);
}
