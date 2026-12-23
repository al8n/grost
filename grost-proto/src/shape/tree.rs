//! What a B-tree takes from the allocator.
//!
//! `BTreeMap` and `BTreeSet` allocate whole nodes. A node has room for 11 entries. A full one is
//! split when one more comes, and each half then holds 5 at least. std promises none of this, so a
//! test compares it with what an allocator is asked for.

use core::{mem::MaybeUninit, ptr::NonNull};

/// The entries that a node has room for.
const FULL: usize = 11;
/// The entries that a node holds at least, when it is not the root and nothing was taken out of the
/// tree.
const HALF: usize = 5;

/// As large as a node of the tree that has no children. std's own type is private.
#[allow(dead_code, reason = "only its size is asked for")]
struct Leaf<K, V> {
  parent: Option<NonNull<()>>,
  place: MaybeUninit<u16>,
  len: u16,
  keys: [MaybeUninit<K>; FULL],
  values: [MaybeUninit<V>; FULL],
}

/// As large as a node that has children.
#[allow(dead_code, reason = "only its size is asked for")]
#[repr(C)]
struct Inner<K, V> {
  leaf: Leaf<K, V>,
  children: [MaybeUninit<NonNull<()>>; FULL + 1],
}

/// The most that a tree of `count` entries takes, if it was filled one entry at a time and nothing
/// was taken out of it. A set is a tree whose values are `()`.
pub(crate) const fn memory<K, V>(count: usize) -> usize {
  if count == 0 {
    return 0;
  }
  if count <= FULL {
    return size_of::<Leaf<K, V>>();
  }
  // The root holds one entry at least.
  let nodes = 1 + (count - 1) / HALF;
  // The root has two children at least, and each other node with children one more than it has
  // entries.
  let inner = (nodes + 3) / (HALF + 1);
  let leaves = (nodes - inner).saturating_mul(size_of::<Leaf<K, V>>());
  leaves.saturating_add(inner.saturating_mul(size_of::<Inner<K, V>>()))
}

/// What the tree can take more when a new entry comes to `count` others. For most of them it is
/// nothing.
pub(crate) const fn growth<K, V>(count: usize) -> usize {
  memory::<K, V>(count + 1) - memory::<K, V>(count)
}
