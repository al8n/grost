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
  codec::{Decode, PartialDecode, PartialEncode},
  context::{Common, DuplicateFieldPolicy},
  groto::{
    Key,
    encoding::Varint,
    field::{
      Fill, Form, Head, Seen, leaf_form, len_through, list_form, map_form, one_value, put_through,
    },
    read_entry,
    stream::{StreamIds, list_len_through, map_len_through, write_list_through, write_map_through},
  },
  limits::Limits,
  marker::{ListMarker, MapMarker, NullMarker, ScalarMarker, StringMarker},
  shape::{Never, Selectable},
};

crate::message_selector! {
  /// What is wanted of a [`Node`].
  tagged NodeSelector [] NodeIndex 1 {
    id want_id set_id: () = Id 0,
    kids want_kids set_kids: NodeSelector = Kids 1,
    named want_named set_named: NodeSelector = Named 2,
    next want_next set_next: NodeSelector = Next 3,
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
  const TAGS: &'static [u32] = &[1, 2, 3, 4];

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

/// What a shape holds, by reference.
struct Fields<'n, N> {
  id: Option<&'n u32>,
  kids: Option<&'n Vec<Option<N>>>,
  named: Option<&'n BTreeMap<String, N>>,
  next: Option<&'n N>,
}

impl<N: PartialEncode<Groto, Object>> Fields<'_, N> {
  fn len(&self, sel: &NodeSelector, cx: &mut SizeCx<'_, Groto>) -> usize {
    let mut len = len_through::<Number, u32>(&ID, self.id, sel.want_id(), cx);
    len += list_len_through::<Kid, Option<N>, _>(&KIDS, self.kids, sel.want_kids(), cx);
    let named = self.named.map(BTreeMap::iter);
    len +=
      map_len_through::<StringMarker, Object, String, N, _>(&NAMED, named, sel.want_named(), cx);
    len + len_through::<Object, N>(&NEXT, self.next, sel.want_next(), cx)
  }

  fn write(
    &self,
    sel: &NodeSelector,
    out: &mut Out<'_>,
    cx: &mut WriteCx<'_, Groto>,
  ) -> Result<(), EncodeError> {
    put_through::<Number, u32>(&ID, self.id, sel.want_id(), out, cx)?;
    write_list_through::<Kid, Option<N>, _>(&KIDS, self.kids, sel.want_kids(), out, cx)?;
    let named = self.named.map(BTreeMap::iter);
    write_map_through::<StringMarker, Object, String, N, _>(
      &NAMED,
      named,
      sel.want_named(),
      out,
      cx,
    )?;
    put_through::<Object, N>(&NEXT, self.next, sel.want_next(), out, cx)
  }
}

impl Node {
  fn fields(&self) -> Fields<'_, Self> {
    Fields {
      id: Some(&self.id),
      kids: Some(&self.kids),
      named: Some(&self.named),
      next: self.next.as_deref(),
    }
  }
}

impl PartialNode {
  fn fields(&self) -> Fields<'_, Self> {
    Fields {
      id: self.id.as_ref(),
      kids: self.kids.as_ref(),
      named: self.named.as_ref(),
      next: self.next.as_deref(),
    }
  }
}

macro_rules! bodies {
  ($($shape:ty),*) => {$(
    impl Body for $shape {
      fn body_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize {
        self.fields().len(&NodeSelector::ALL, cx)
      }

      fn encode_body(
        &self,
        out: &mut Out<'_>,
        cx: &mut WriteCx<'_, Groto>,
      ) -> Result<(), EncodeError> {
        self.fields().write(&NodeSelector::ALL, out, cx)
      }
    }

    impl PartialBody<NodeSelector> for $shape {
      fn partial_body_len(&self, sel: &NodeSelector, cx: &mut SizeCx<'_, Groto>) -> usize {
        self.fields().len(sel, cx)
      }

      fn partial_encode_body(
        &self,
        sel: &NodeSelector,
        out: &mut Out<'_>,
        cx: &mut WriteCx<'_, Groto>,
      ) -> Result<(), EncodeError> {
        self.fields().write(sel, out, cx)
      }
    }
  )*};
}
bodies!(Node, PartialNode);

crate::object_codec! {
  write [] Node as Node;
  read ['de] 'de Node as Node;
  write [] PartialNode as Node;
  read_part ['de] 'de PartialNode as Node;
}

/// How one shape reads what stands in a field that holds nodes. `sel` is what is wanted inside.
trait ReadNode<'de>: Sized {
  fn one(
    r: &mut Reader<'de>,
    sel: &NodeSelector,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError>;
  fn again(
    self,
    r: &mut Reader<'de>,
    sel: &NodeSelector,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError>;
  fn list(
    r: &mut Reader<'de>,
    sel: &NodeSelector,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Vec<Option<Self>>, DecodeError>;
  fn map(
    r: &mut Reader<'de>,
    sel: &NodeSelector,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<BTreeMap<String, Self>, DecodeError>;
}

type Kids = ListMarker<Kid>;
type Named = MapMarker<StringMarker, Object>;

impl<'de> ReadNode<'de> for Node {
  fn one(
    r: &mut Reader<'de>,
    _: &NodeSelector,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    <Self as Decode<'de, Groto, Object>>::decode(r, cx)
  }

  fn again(
    self,
    r: &mut Reader<'de>,
    _: &NodeSelector,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    <Self as Decode<'de, Groto, Object>>::merge(self, r, cx)
  }

  fn list(
    r: &mut Reader<'de>,
    _: &NodeSelector,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Vec<Option<Self>>, DecodeError> {
    <Vec<Option<Self>> as Decode<'de, Groto, Kids>>::decode(r, cx)
  }

  fn map(
    r: &mut Reader<'de>,
    _: &NodeSelector,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<BTreeMap<String, Self>, DecodeError> {
    <BTreeMap<String, Self> as Decode<'de, Groto, Named>>::decode(r, cx)
  }
}

impl<'de> ReadNode<'de> for PartialNode {
  fn one(
    r: &mut Reader<'de>,
    sel: &NodeSelector,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    <Self as PartialDecode<'de, Groto, Object>>::partial_decode(r, sel, cx)
  }

  fn again(
    self,
    r: &mut Reader<'de>,
    sel: &NodeSelector,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    <Self as PartialDecode<'de, Groto, Object>>::merge(self, r, sel, cx)
  }

  fn list(
    r: &mut Reader<'de>,
    sel: &NodeSelector,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Vec<Option<Self>>, DecodeError> {
    <Vec<Option<Self>> as PartialDecode<'de, Groto, Kids>>::partial_decode(r, sel, cx)
  }

  fn map(
    r: &mut Reader<'de>,
    sel: &NodeSelector,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<BTreeMap<String, Self>, DecodeError> {
    <BTreeMap<String, Self> as PartialDecode<'de, Groto, Named>>::partial_decode(r, sel, cx)
  }
}

/// What the loop has read of a node.
struct Reading<'de, N> {
  id: Option<u32>,
  kids: Fill<'de, Vec<Option<N>>>,
  named: Fill<'de, BTreeMap<String, N>>,
  next: Option<Box<N>>,
}

impl<N> Reading<'_, N> {
  fn new() -> Self {
    Self {
      id: None,
      kids: Fill::new(),
      named: Fill::new(),
      next: None,
    }
  }
}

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

/// The one loop, for both shapes.
fn read<'de, N: ReadNode<'de>>(
  mut node: Reading<'de, N>,
  r: &mut Reader<'de>,
  sel: &NodeSelector,
  cx: &mut DecodeCx<'_, Groto>,
) -> Result<Reading<'de, N>, DecodeError> {
  let mut seen = Seen::<1>::new();
  loop {
    let before = r.clone();
    let Some(key) = r.key()? else {
      return Ok(node);
    };
    let at = before.offset();
    let Some((field, form)) = field_of(key).filter(|(field, _)| sel.contains(*field)) else {
      r.skip(key)?;
      continue;
    };
    match field {
      NodeIndex::Id => {
        one_value(form, at)?;
        seen.once(0, at, cx)?;
        node.id = Some(<u32 as Decode<'de, Groto, Number>>::decode(r, cx)?);
      }
      NodeIndex::Kids => sel.want_kids().through(|kid| {
        node.kids.record(
          form,
          &KIDS,
          &before,
          r,
          cx,
          |r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>| N::list(r, kid, cx),
          |r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>| N::one(r, kid, cx).map(Some),
          |_, _| Ok(Some(None)),
        )
      })?,
      NodeIndex::Named => sel.want_named().through(|value| {
        node.named.record(
          form,
          &NAMED,
          &before,
          r,
          cx,
          |r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>| N::map(r, value, cx),
          |r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>| {
            read_entry::<StringMarker, Object, String, N>(
              r,
              cx,
              <String as Decode<'de, Groto, StringMarker>>::decode,
              |r, cx| N::one(r, value, cx),
              |_, _| Ok(None),
            )
          },
          |_, _| Ok(None),
        )
      })?,
      NodeIndex::Next => {
        one_value(form, at)?;
        seen.once(3, at, cx)?;
        let merge = cx.context().common().duplicates() == DuplicateFieldPolicy::ProtobufMerge;
        let old = node.next.take().filter(|_| merge);
        let next = sel.want_next().through(|next| match old {
          Some(old) => old.again(r, next, cx),
          None => N::one(r, next, cx),
        })?;
        node.next = Some(Box::new(next));
      }
    }
  }
}

impl Node {
  fn finish(node: Reading<'_, Self>, at: usize) -> Result<Self, DecodeError> {
    let missing = |name| DecodeError::new(DecodeErrorKind::MissingField(name), at);
    Ok(Self {
      id: node.id.ok_or(missing("Node.id"))?,
      kids: node.kids.finish().ok_or(missing("Node.kids"))?,
      named: node.named.finish().ok_or(missing("Node.named"))?,
      next: node.next,
    })
  }
}

impl<'de> DecodeBody<'de> for Node {
  fn decode_body(r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    let at = r.offset();
    Self::finish(read(Reading::new(), r, &NodeSelector::ALL, cx)?, at)
  }

  fn merge_body(
    self,
    r: &mut Reader<'de>,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    let at = r.offset();
    let old = Reading {
      id: Some(self.id),
      kids: Fill::resume(Some(self.kids)),
      named: Fill::resume(Some(self.named)),
      next: self.next,
    };
    Self::finish(read(old, r, &NodeSelector::ALL, cx)?, at)
  }
}

impl PartialNode {
  fn finish(node: Reading<'_, Self>) -> Self {
    Self {
      id: node.id,
      kids: node.kids.finish(),
      named: node.named.finish(),
      next: node.next,
    }
  }
}

impl<'de> PartialDecodeBody<'de, NodeSelector> for PartialNode {
  fn partial_decode_body(
    r: &mut Reader<'de>,
    sel: &NodeSelector,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    read(Reading::new(), r, sel, cx).map(Self::finish)
  }

  fn partial_merge_body(
    self,
    r: &mut Reader<'de>,
    sel: &NodeSelector,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    let old = Reading {
      id: self.id,
      kids: Fill::resume(self.kids),
      named: Fill::resume(self.named),
      next: self.next,
    };
    read(old, r, sel, cx).map(Self::finish)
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

fn sel(bytes: &[u8]) -> NodeSelector {
  let (sel, _) = crate::groto::selector::decode(bytes, &Context::default()).unwrap();
  sel
}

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
  // A selector, and the part.
  let parts: [(&[u8], &[u8]); 9] = [
    (&[0x00], &[]),
    (&[0x02], &[0x08, 0x01]),
    (
      &[0x09, 0x01, 0x02],
      &[0x12, 0x02, 0x08, 0x02, 0x17, 0x02, 0x00],
    ),
    (
      &[0x11, 0x01, 0x02],
      &[0x1a, 0x07, 0x0a, 0x01, 0x61, 0x12, 0x02, 0x08, 0x03],
    ),
    (&[0x21, 0x01, 0x02], &[0x22, 0x02, 0x08, 0x04]),
    (
      &[0x21, 0x01, 0x21, 0x01, 0x02],
      &[0x22, 0x04, 0x22, 0x02, 0x08, 0x05],
    ),
    (
      &[0x39, 0x03, 0x02, 0x04],
      &[
        0x12, 0x02, 0x08, 0x02, 0x17, 0x02, 0x00, 0x1a, 0x08, 0x0a, 0x01, 0x61, 0x12, 0x03, 0x13,
        0x01, 0x00, 0x22, 0x12, 0x08, 0x04, 0x13, 0x01, 0x00, 0x1b, 0x01, 0x00, 0x22, 0x08, 0x08,
        0x05, 0x13, 0x01, 0x00, 0x1b, 0x01, 0x00,
      ],
    ),
    (
      &[0x3d, 0x0e, 0x20, 0x20, 0x20],
      &[
        0x08, 0x01, 0x12, 0x00, 0x17, 0x02, 0x00, 0x1a, 0x05, 0x0a, 0x01, 0x61, 0x12, 0x00, 0x22,
        0x00,
      ],
    ),
    (
      &[0x21, 0x01, 0x25, 0x02, 0x20],
      &[0x22, 0x04, 0x08, 0x04, 0x22, 0x00],
    ),
  ];
  for (bytes, want) in parts {
    let sel = sel(bytes);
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

  crate::object_codec! {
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
  let again = <Kept<'_> as PartialDecode<'_, Groto, Object>>::merge(part, &mut r.clone(), all, cx);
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
