//! A message that contains itself, generic and derived, in every shape.
use super::*;
use comment::{Comment, CommentIndex, CommentSelector};
use tree::{Tree, TreeIndex, TreeSelector};

fn leaf(value: u32) -> Tree<u32> {
  Tree {
    value,
    kids: vec![],
    next: None,
  }
}
/// `value` here and in each of the `kids`. `next` nowhere.
fn values_and_kids() -> TreeSelector<()> {
  let mut both = TreeSelector::of(&[TreeIndex::Value]);
  both.set_kids(TreeSelector::of(&[TreeIndex::Value]));
  both
}

#[test]
fn a_generic_tree() {
  let parent = Tree {
    kids: vec![leaf(2)],
    ..leaf(1)
  };
  let body = [0x08, 1, 0x13, 7, 1, 5, 0x08, 2, 0x13, 1, 0];
  six_shapes(&parent, &body, &values_and_kids());
  six_shapes(&parent, &body, &TreeSelector::NONE);
  let chain = Tree {
    next: Some(Box::new(leaf(2))),
    ..leaf(1)
  };
  let body = [0x08, 1, 0x13, 1, 0, 0x1a, 5, 0x08, 2, 0x13, 1, 0];
  six_shapes(&chain, &body, &values_and_kids());
  six_shapes(&chain, &body, &TreeSelector::ALL);
  // The message is an argument too, of another one.
  let page = Page::<Option<Tree<u32>>> {
    items: vec![Some(parent), None],
    maybe: Some(chain),
    first: leaf(3),
    feed: vec![],
  };
  let body = page.body(None, &groto::Context::default()).unwrap();
  let (all, some) = (TreeSelector::ALL, values_and_kids());
  six_shapes(&page, &body, &sel(some.clone(), some, all.clone(), all));
}

#[test]
fn a_derived_tree() {
  let reply = Comment {
    id: 2,
    text: "b".into(),
    marks: vec![7],
    replies: vec![],
    quoted: None,
  };
  let top = Comment {
    id: 1,
    text: "a".into(),
    marks: vec![],
    replies: vec![reply.clone()],
    quoted: None,
  };
  let body = [
    &[0x08, 1, 0x12, 1, b'a', 0x1b, 1, 0][..],
    &[
      0x23, 17, 1, 15, 0x08, 2, 0x12, 1, b'b', 0x1b, 5, 1, 7, 0, 0, 0, 0x23, 1, 0,
    ],
  ]
  .concat();
  let text = CommentSelector::of(&[CommentIndex::Text]);
  let mut below = CommentSelector::of(&[CommentIndex::Text, CommentIndex::Quoted]);
  below.set_replies(text.clone());
  six_shapes(&top, &body, &below);
  six_shapes(&top, &body, &text);
  let quoting = Comment {
    quoted: Some(Box::new(top)),
    ..reply
  };
  let body = quoting.body(None, &groto::Context::default()).unwrap();
  six_shapes(&quoting, &body, &below);
  six_shapes(&quoting, &body, &CommentSelector::ALL);
}

/// A program in the middle changes a tree two levels down. What it does not know stays, at every
/// level.
#[test]
fn an_edited_tree_keeps_unknown_fields() {
  let ctx = groto::Context::default();
  let unknown = [0x4a, 1, b'u'];
  let last: Vec<u8> = [&[0x08, 3, 0x13, 1, 0][..], &unknown].concat();
  let holding = |head: [u8; 5], next: &[u8]| -> Vec<u8> {
    let next_field = [0x1a, next.len() as u8];
    [&head[..], &next_field, next, &unknown].concat()
  };
  let top = |middle: &[u8]| holding([0x08, 1, 0x13, 1, 0], middle);
  let middle = holding([0x08, 2, 0x13, 1, 0], &last);
  let body = top(&middle);
  let mut tree = tree::decode::<u32>(&body, &ctx).unwrap();
  assert_eq!(sent(&tree).unwrap(), body);
  let middle_of = tree.next_mut().as_mut().unwrap();
  *middle_of.next_mut() = None;
  let shorter: Vec<u8> = [&[0x08, 2, 0x13, 1, 0][..], &unknown].concat();
  assert_eq!(sent(&tree).unwrap(), top(&shorter));
}
