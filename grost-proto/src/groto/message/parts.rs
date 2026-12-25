//! A message that contains itself, whole and in part, written by hand. Its bytes come from the
//! reference, a script.
//!
//! ```text
//! type Node {
//!   id: u32! = 1                        kids: [Node]! = 2            # a stream
//!   named: BTreeMap<string, Node!>! = 3 # a stream
//!   next: Node = 4
//! }
//! ```

use std::{boxed::Box, collections::BTreeMap, string::String, vec, vec::Vec};

use super::*;
use crate::{
  codec::{Decode, PartialDecode},
  context::{Common, DuplicateFieldPolicy},
  groto::{
    Key,
    encoding::Varint,
    field::{Form, Head, finish_field, leaf_form, list_form, map_form, read_fields},
    selector,
    stream::StreamIds,
  },
  limits::Limits,
  marker::{ListMarker, MapMarker, NullMarker, ScalarMarker, StringMarker},
  shape::{Never, Selectable, ascending},
};

crate::message_selector! {
  /// What is wanted of a [`Node`].
  tagged NodeSelector [; A] NodeIndex 1 {
    id want_id set_id set_id_in: () = Id 0,
    kids want_kids set_kids set_kids_in: NodeSelector<A> = Kids 1,
    named want_named set_named set_named_in: NodeSelector<A> = Named 2,
    next want_next set_next set_next_in: NodeSelector<A> = Next 3,
  }
}

#[derive(Debug, Clone, PartialEq)]
struct Node {
  id: u32,
  kids: Vec<Option<Node>>,
  named: BTreeMap<String, Node>,
  next: Option<Box<Node>>,
}

#[derive(Debug, Clone, PartialEq)]
struct PartialNode {
  id: Option<u32>,
  kids: Option<Vec<Option<PartialNode>>>,
  named: Option<BTreeMap<String, PartialNode>>,
  next: Option<Box<PartialNode>>,
}

impl Selectable for Node {
  type Selector = NodeSelector;
  type Null = Never;
}

impl Message for Node {
  type Index = NodeIndex;
  const NAME: &'static str = "Node";
  const TAGS: &'static [u32] = ascending(&[1, 2, 3, 4]);

  fn selects(sel: &NodeSelector, field: NodeIndex) -> bool {
    sel.contains(field)
  }
}

type Number = ScalarMarker<u32, Varint>;
type Object = ObjectMarker<Node>;
type Kid = NullMarker<Object>;

const ID: Head = Head::field::<Number>(1);
const KIDS: StreamIds = StreamIds::list::<Kid>(2);
const NAMED: StreamIds = StreamIds::map(3);
const NEXT: Head = Head::field::<Object>(4);

impl Whole for Node {
  type Selector = NodeSelector;
}

impl WriteFields<NodeSelector> for Node {
  fn write_fields<P: Pass>(&self, sel: &NodeSelector, to: &mut P) -> Result<(), P::Stop> {
    to.field::<Number, _>(&ID, Some(&self.id), sel.want_id())?;
    to.list::<Kid, _, _>(&KIDS, Some(&self.kids), sel.want_kids())?;
    to.map::<StringMarker, Object, _, _, _>(&NAMED, Some(&self.named), sel.want_named())?;
    to.field::<Object, _>(&NEXT, self.next.as_ref(), sel.want_next())
  }
}

impl Whole for PartialNode {
  type Selector = NodeSelector;
}

impl WriteFields<NodeSelector> for PartialNode {
  fn write_fields<P: Pass>(&self, sel: &NodeSelector, to: &mut P) -> Result<(), P::Stop> {
    to.field::<Number, _>(&ID, self.id.as_ref(), sel.want_id())?;
    to.list::<Kid, _, _>(&KIDS, self.kids.as_ref(), sel.want_kids())?;
    to.map::<StringMarker, Object, _, _, _>(&NAMED, self.named.as_ref(), sel.want_named())?;
    to.field::<Object, _>(&NEXT, self.next.as_ref(), sel.want_next())
  }
}

crate::groto_codec! {
  write [] Node as Node;
  read ['de] 'de Node as Node;
  write [] PartialNode as Node;
  read_part ['de] 'de PartialNode as Node;
}

type Kids = ListMarker<Kid>;
type Named = MapMarker<StringMarker, Object>;

fn field_of(key: Key) -> Option<(NodeIndex, Form)> {
  let (field, form) = match key.tag() {
    1 => (NodeIndex::Id, leaf_form::<Number>(key)),
    2 => (NodeIndex::Kids, list_form::<Kid>(key)),
    3 => (NodeIndex::Named, map_form(key)),
    4 => (NodeIndex::Next, leaf_form::<Object>(key)),
    _ => return None,
  };
  form.map(|form| (field, form))
}

impl Node {
  /// `old` is what an earlier body of the message gave.
  fn read(
    old: Option<Self>,
    r: &mut Reader<'_>,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    let at = r.offset();
    let (mut id, mut kids, mut named, mut next) = (None, None, None, None);
    if let Some(old) = old {
      id = Some(old.id);
      kids = Some(old.kids);
      named = Some(old.named);
      next = old.next;
    }
    read_fields::<1, _, _>(r, cx, field_of, |field, record| match field {
      NodeIndex::Id => record.value::<Number, _>(&mut id),
      NodeIndex::Kids => record.list::<Kids, Kid, _, _>(&KIDS, &mut kids),
      NodeIndex::Named => record.map::<Named, StringMarker, Object, _, _, _>(&NAMED, &mut named),
      NodeIndex::Next => record.value::<Object, _>(&mut next),
    })?;
    Ok(Self {
      id: finish_field::<Number, _, _>(id, "Node.id", at, cx)?,
      kids: finish_field::<Kids, _, _>(kids, "Node.kids", at, cx)?,
      named: finish_field::<Named, _, _>(named, "Node.named", at, cx)?,
      next,
    })
  }
}

impl<'de> DecodeBody<'de> for Node {
  fn decode_body(r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    Self::read(None, r, cx)
  }

  fn merge_body(
    self,
    r: &mut Reader<'de>,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    Self::read(Some(self), r, cx)
  }
}

impl<'de> PartialDecodeBody<'de, NodeSelector> for PartialNode {
  fn partial_decode_body(
    r: &mut Reader<'de>,
    sel: &NodeSelector,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    let nothing = Self {
      id: None,
      kids: None,
      named: None,
      next: None,
    };
    nothing.partial_merge_body(r, sel, cx)
  }

  fn partial_merge_body(
    mut self,
    r: &mut Reader<'de>,
    sel: &NodeSelector,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    let wanted = |key| field_of(key).filter(|(field, _)| sel.contains(*field));
    read_fields::<1, _, _>(r, cx, wanted, |field, record| match field {
      NodeIndex::Id => record.value_through::<Number, _>(&mut self.id, sel.want_id()),
      NodeIndex::Kids => {
        record.list_through::<Kids, Kid, _, _>(&KIDS, &mut self.kids, sel.want_kids())
      }
      NodeIndex::Named => record.map_through::<Named, StringMarker, Object, _, _, _>(
        &NAMED,
        &mut self.named,
        sel.want_named(),
      ),
      NodeIndex::Next => record.value_through::<Object, _>(&mut self.next, sel.want_next()),
    })?;
    Ok(self)
  }
}

fn node(id: u32) -> Node {
  Node {
    id,
    kids: Vec::new(),
    named: BTreeMap::new(),
    next: None,
  }
}

/// 1, with the kids 2 and a null, 3 under "a", and 4 behind it, which has 5 behind it.
fn whole() -> Node {
  let mut next = node(4);
  next.next = Some(Box::new(node(5)));
  Node {
    id: 1,
    kids: vec![Some(node(2)), None],
    named: BTreeMap::from([(String::from("a"), node(3))]),
    next: Some(Box::new(next)),
  }
}

const WHOLE: &[u8] = &[
  0x08, 0x01, 0x12, 0x08, 0x08, 0x02, 0x13, 0x01, 0x00, 0x1b, 0x01, 0x00, 0x17, 0x02, 0x00, 0x1a,
  0x0d, 0x0a, 0x01, 0x61, 0x12, 0x08, 0x08, 0x03, 0x13, 0x01, 0x00, 0x1b, 0x01, 0x00, 0x22, 0x12,
  0x08, 0x04, 0x13, 0x01, 0x00, 0x1b, 0x01, 0x00, 0x22, 0x08, 0x08, 0x05, 0x13, 0x01, 0x00, 0x1b,
  0x01, 0x00,
];

fn under(policy: DuplicateFieldPolicy) -> Context {
  Context::default().with_common(Common::default().with_duplicates(policy))
}

/// Reads `body` through the selector, and writes what was read.
fn part(body: &[u8], sel: &NodeSelector, context: &Context) -> Result<Vec<u8>, DecodeError> {
  let part: PartialNode = partial_decode(body, sel, context)?;
  let bytes = to_vec(&part, context).unwrap();
  // Nothing that was not wanted is there, so the selector takes nothing away.
  assert_eq!(
    to_vec(&Projection::new(&part, sel), context).as_deref(),
    Ok(&bytes[..])
  );
  Ok(bytes)
}

#[test]
fn a_whole_message() {
  let context = Context::default();
  assert_eq!(to_vec(&whole(), &context).unwrap(), WHOLE);
  assert_eq!(decode::<Node>(WHOLE, &context), Ok(whole()));
  let all = &NodeSelector::ALL;
  assert_eq!(part(WHOLE, all, &context).unwrap(), WHOLE);
  assert_eq!(
    to_vec(&Projection::new(&whole(), all), &context).unwrap(),
    WHOLE
  );
}

/// What is read through a selector, and what a projection of the whole writes.
#[test]
fn a_part_of_a_message() {
  let context = Context::default();
  // A selector, what is not known of it, and the part.
  type Row = (&'static [u8], &'static [u8], &'static [u8]);
  let parts: [Row; 9] = [
    (&[0x00], &[0x00], &[]),
    (&[0x02], &[0x00], &[0x08, 0x01]),
    (
      &[0x09, 0x01, 0x02],
      &[0x00],
      &[0x12, 0x02, 0x08, 0x02, 0x17, 0x02, 0x00],
    ),
    (
      &[0x11, 0x01, 0x02],
      &[0x00],
      &[0x1a, 0x07, 0x0a, 0x01, 0x61, 0x12, 0x02, 0x08, 0x03],
    ),
    (&[0x21, 0x01, 0x02], &[0x00], &[0x22, 0x02, 0x08, 0x04]),
    (
      &[0x21, 0x01, 0x21, 0x01, 0x02],
      &[0x00],
      &[0x22, 0x04, 0x22, 0x02, 0x08, 0x05],
    ),
    (
      &[0x39, 0x03, 0x02, 0x04],
      &[0x00],
      &[
        0x12, 0x02, 0x08, 0x02, 0x17, 0x02, 0x00, 0x1a, 0x08, 0x0a, 0x01, 0x61, 0x12, 0x03, 0x13,
        0x01, 0x00, 0x22, 0x12, 0x08, 0x04, 0x13, 0x01, 0x00, 0x1b, 0x01, 0x00, 0x22, 0x08, 0x08,
        0x05, 0x13, 0x01, 0x00, 0x1b, 0x01, 0x00,
      ],
    ),
    (
      &[0x3d, 0x0e, 0x20, 0x20, 0x20],
      &[0x39, 0x07, 0x20, 0x20, 0x20],
      &[
        0x08, 0x01, 0x12, 0x00, 0x17, 0x02, 0x00, 0x1a, 0x05, 0x0a, 0x01, 0x61, 0x12, 0x00, 0x22,
        0x00,
      ],
    ),
    (
      &[0x21, 0x01, 0x25, 0x02, 0x20],
      &[0x21, 0x01, 0x21, 0x01, 0x20],
      &[0x22, 0x04, 0x08, 0x04, 0x22, 0x00],
    ),
  ];
  for (bytes, report, want) in parts {
    let (sel, unknown) = selector::decode::<NodeSelector>(bytes, &context).unwrap();
    assert_eq!(unknown.as_bytes(), report, "{sel:?}");
    assert_eq!(part(WHOLE, &sel, &context).unwrap(), want, "{sel:?}");
    let whole = whole();
    let projection = Projection::new(&whole, &sel);
    assert_eq!(to_vec(&projection, &context).unwrap(), want, "{sel:?}");
    assert_eq!(encoded_len(&projection, &context), want.len());
  }
}

/// A field that is not wanted is passed over, whatever is wrong inside it.
#[test]
fn a_part_looks_at_what_it_selects() {
  // Behind the id a node whose id is overlong.
  let body = [0x08, 0x09, 0x22, 0x03, 0x08, 0x81, 0x00];
  let context = Context::default();
  let id = NodeSelector::of(&[NodeIndex::Id]);
  assert_eq!(part(&body, &id, &context).unwrap(), body[..2]);
  let next = NodeSelector::of(&[NodeIndex::Next]);
  assert_eq!(
    part(&body, &next, &context),
    Err(DecodeError::new(DecodeErrorKind::OverlongVarint, 5))
  );
}

/// Two records of `next`, the second with a kid and no id. One record may lack nothing, the first of
/// two neither, and the second one is completed by the first.
#[test]
fn a_message_that_comes_twice() {
  use DecodeErrorKind::{DuplicateField, MissingField};
  use DuplicateFieldPolicy::{LastWins, ProtobufMerge, Refuse};
  const TWICE: &[u8] = &[
    0x08, 0x01, 0x13, 0x01, 0x00, 0x1b, 0x01, 0x00, 0x22, 0x08, 0x08, 0x04, 0x13, 0x01, 0x00, 0x1b,
    0x01, 0x00, 0x22, 0x0a, 0x12, 0x08, 0x08, 0x07, 0x13, 0x01, 0x00, 0x1b, 0x01, 0x00,
  ];
  const MERGED: &[u8] = &[
    0x08, 0x01, 0x13, 0x01, 0x00, 0x1b, 0x01, 0x00, 0x22, 0x0f, 0x08, 0x04, 0x12, 0x08, 0x08, 0x07,
    0x13, 0x01, 0x00, 0x1b, 0x01, 0x00, 0x1b, 0x01, 0x00,
  ];
  let read = |policy| {
    let context = under(policy);
    let whole = decode::<Node>(TWICE, &context).map(|node| to_vec(&node, &context).unwrap());
    (whole, part(TWICE, &NodeSelector::ALL, &context))
  };
  let refused = Err(DecodeError::new(DuplicateField, 18));
  assert_eq!(read(Refuse), (refused.clone(), refused));
  let missing = DecodeError::new(MissingField("Node.id"), 20);
  assert_eq!(
    read(LastWins),
    (
      Err(missing),
      Ok(
        [
          0x08, 0x01, 0x13, 0x01, 0x00, 0x1b, 0x01, 0x00, 0x22, 0x0a, 0x12, 0x08, 0x08, 0x07, 0x13,
          0x01, 0x00, 0x1b, 0x01, 0x00
        ]
        .into()
      )
    )
  );
  assert_eq!(read(ProtobufMerge), (Ok(MERGED.into()), Ok(MERGED.into())));
}

/// A shape that has no way to take a second body refuses it.
#[test]
fn a_shape_that_keeps_its_body() {
  #[derive(Debug, PartialEq)]
  struct Kept<'de>(&'de [u8]);

  impl<'de> DecodeBody<'de> for Kept<'de> {
    fn decode_body(r: &mut Reader<'de>, _: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
      let body = r.rest();
      r.take(body.len()).map(Self)
    }
  }

  impl<'de> PartialDecodeBody<'de, NodeSelector> for Kept<'de> {
    fn partial_decode_body(
      r: &mut Reader<'de>,
      _: &NodeSelector,
      cx: &mut DecodeCx<'_, Groto>,
    ) -> Result<Self, DecodeError> {
      Self::decode_body(r, cx)
    }
  }

  crate::groto_codec! {
    read ['de] 'de Kept<'de> as Node;
    read_part ['de] 'de Kept<'de> as Node;
  }

  let context = Context::default();
  let cx = &mut DecodeCx::new(&context);
  let r = &mut Reader::new(&[1, 0x08, 1, 0x08]);
  let kept = <Kept<'_> as Decode<'_, Groto, Object>>::decode(r, cx).unwrap();
  assert_eq!(kept, Kept(&[0x08]));
  let refused = Err(DecodeError::new(DecodeErrorKind::DuplicateField, 3));
  let all = &NodeSelector::ALL;
  let part = Kept(kept.0);
  let again =
    <Kept<'_> as PartialDecode<'_, Groto, Object>>::partial_merge(part, &mut r.clone(), all, cx);
  assert_eq!(again, refused);
  let again = <Kept<'_> as Decode<'_, Groto, Object>>::merge(kept, r, cx);
  assert_eq!(again, refused);
}

/// The outermost message is no level. The two records of one field are one level each.
#[test]
fn depth() {
  let chain = |levels: usize| {
    let mut outer = node(0);
    for _ in 0..levels {
      let inner = core::mem::replace(&mut outer, node(0));
      outer.next = Some(Box::new(inner));
    }
    outer
  };
  let limits = Limits::DEFAULT.with_depth(3);
  let common = Common::default().with_limits(limits);
  let context = Context::default().with_common(common);
  let next = NodeSelector::of(&[NodeIndex::Next]);
  let body = to_vec(&chain(3), &context).unwrap();
  assert_eq!(decode(&body, &context), Ok(chain(3)));
  assert!(part(&body, &next, &context).is_ok());
  let body = to_vec(&chain(4), &context).unwrap();
  let error = decode::<Node>(&body, &context).unwrap_err();
  assert_eq!(error.kind(), DecodeErrorKind::DepthLimit);
  assert_eq!(part(&body, &next, &context), Err(error));

  let merge = common.with_duplicates(DuplicateFieldPolicy::ProtobufMerge);
  let context = Context::default().with_common(merge.with_limits(limits.with_depth(1)));
  assert!(
    decode::<Node>(
      &[
        0x08, 0x01, 0x13, 0x01, 0x00, 0x1b, 0x01, 0x00, 0x22, 0x08, 0x08, 0x04, 0x13, 0x01, 0x00,
        0x1b, 0x01, 0x00, 0x22, 0x08, 0x08, 0x04, 0x13, 0x01, 0x00, 0x1b, 0x01, 0x00
      ],
      &context
    )
    .is_ok()
  );
}
