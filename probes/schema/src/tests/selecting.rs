//! What is wanted of a message, in memory and on the wire. Every byte here comes from a reference
//! that knows nothing of this code.
use super::*;
use comment::{CommentIndex, CommentSelector};
use std::hash::{DefaultHasher, Hash, Hasher};
use traits::selector_bytes::{WireSelector, from_slice, to_vec};
use tree::{TreeIndex, TreeSelector};
use user::*;

/// Made when the program is compiled.
const NAME_AND_EMAIL: UserSelector = UserSelector::of(&[UserIndex::Name, UserIndex::Email]);
const EVERY_FIELD: UserSelector = UserSelector::of(&[
  UserIndex::Id,
  UserIndex::Name,
  UserIndex::Email,
  UserIndex::Admin,
  UserIndex::Address,
]);
const CITY: AddressSelector = AddressSelector::of(&[AddressIndex::City]);

fn name_email_and_city() -> UserSelector {
  let mut user = NAME_AND_EMAIL;
  user.set_address(CITY);
  user
}

/// One bit for each field, nothing beside it for a leaf, and a pointer for each field that holds a
/// message.
#[test]
fn sizes() {
  const POINTER: usize = size_of::<usize>();
  assert_eq!(size_of::<AddressSelector>(), 1);
  assert_eq!(size_of::<PageSelector<()>>(), 1);
  assert_eq!(size_of::<UserSelector>(), 2 * POINTER);
  assert_eq!(size_of::<CommentSelector>(), 3 * POINTER);
  assert_eq!(size_of::<PageSelector<AddressSelector>>(), 5 * POINTER);
  assert_eq!(
    size_of::<WideSelector>(),
    (17 + POINTER).next_multiple_of(POINTER)
  );
}

fn hash_of(value: &impl Hash) -> u64 {
  let mut hasher = DefaultHasher::new();
  value.hash(&mut hasher);
  hasher.finish()
}
/// One selection is one value, whichever way it was made. Nothing hides beside a bit that is not
/// set.
#[test]
fn one_selection_is_one_value() {
  let mut user = UserSelector::NONE;
  user.insert(UserIndex::Email);
  user.set_address(CITY);
  user.insert(UserIndex::Name);
  assert_eq!(user, name_email_and_city());
  assert_eq!(user.address(), Want::Part(&CITY));
  user.remove(UserIndex::Address);
  assert_eq!(
    (&user, hash_of(&user)),
    (&NAME_AND_EMAIL, hash_of(&NAME_AND_EMAIL))
  );
  assert!(user.address().is_nothing() && user.name().is_everything());
  user.set_address(CITY);
  user.set_address(AddressSelector::NONE);
  assert_eq!(user, NAME_AND_EMAIL);
  user.set_address(CITY);
  user.set_address(AddressSelector::ALL);
  assert!(user.address().is_everything());
  // The same where a message contains itself.
  let id = CommentSelector::of(&[CommentIndex::Id]);
  let mut comment = id.clone();
  comment.set_replies(id.clone());
  assert_eq!(comment.replies(), Want::Part(&id));
  comment.set_replies(CommentSelector::NONE);
  assert_eq!(comment, id);
}

/// Everything takes in what a later version adds. Every field by its name does not.
#[test]
fn everything_is_more_than_every_field() {
  let every = EVERY_FIELD;
  assert_ne!(every, UserSelector::ALL);
  assert!(!every.is_all() && UserSelector::ALL.is_all());
  assert!(every.is_subset_of(&UserSelector::ALL) && !UserSelector::ALL.is_subset_of(&every));
  let mut user = UserSelector::ALL;
  user.insert(UserIndex::Name);
  assert_eq!(user, UserSelector::ALL);
  // Without one field it is the others, each by its name.
  user.remove(UserIndex::Id);
  user.insert(UserIndex::Id);
  assert_eq!(user, every);
  let mut wide = WideSelector::ALL;
  wide.remove(WideIndex::F7);
  assert!(!wide.contains(WideIndex::F7) && wide.contains(WideIndex::F128));
}

#[test]
fn merged() {
  let mut user = name_email_and_city();
  let mut other = UserSelector::of(&[UserIndex::Id]);
  other.set_address(AddressSelector::of(&[AddressIndex::Code]));
  assert!(!other.is_subset_of(&user));
  user.merge(&other);
  assert!(other.is_subset_of(&user) && NAME_AND_EMAIL.is_subset_of(&user));
  let both = AddressSelector::of(&[AddressIndex::City, AddressIndex::Code]);
  assert_eq!(user.address(), Want::Part(&both));
  assert!(user.contains(UserIndex::Id) && !user.contains(UserIndex::Admin));
  user.merge(&UserSelector::of(&[UserIndex::Address]));
  assert!(user.address().is_everything());
  user.merge(&UserSelector::ALL);
  assert_eq!(user, UserSelector::ALL);
  // Two levels down.
  let only = |field| TreeSelector::<()>::of(&[field]);
  let kid = |inside| {
    let mut tree = TreeSelector::NONE;
    tree.set_kids(inside);
    tree
  };
  let mut tree = kid(kid(only(TreeIndex::Value)));
  tree.merge(&kid(only(TreeIndex::Next)));
  let mut inside = kid(only(TreeIndex::Value));
  inside.insert(TreeIndex::Next);
  assert_eq!(tree, kid(inside));
}

fn both_ways<S: WireSelector>(sel: S, bytes: &[u8]) {
  assert_eq!(to_vec(&sel), bytes);
  assert_eq!(from_slice(bytes), Ok(sel));
}
#[test]
fn on_the_wire() {
  both_ways(UserSelector::NONE, &[0]);
  both_ways(UserSelector::ALL, &[1]);
  both_ways(NAME_AND_EMAIL, &[0x0c]);
  both_ways(name_email_and_city(), &[0x59, 4, 2]);
  let mut code = UserSelector::NONE;
  code.set_address(AddressSelector::of(&[AddressIndex::Code]));
  both_ways(code, &[0x41, 1, 8]);
  both_ways(EVERY_FIELD, &[0x3e]);
  let mut each = EVERY_FIELD;
  each.set_address(AddressSelector::of(&[
    AddressIndex::City,
    AddressIndex::Street,
    AddressIndex::Code,
  ]));
  both_ways(each, &[0x7d, 0x10, 0x0e]);
  // A type parameter, filled with a leaf and with a message.
  both_ways(which::<()>(true, false, false, true), &[0x12]);
  let mut name_and_city = UserSelector::of(&[UserIndex::Name]);
  name_and_city.set_address(CITY);
  let none = UserSelector::NONE;
  both_ways(
    sel(UserSelector::ALL, none.clone(), name_and_city, none),
    &[0x15, 2, 0x49, 2, 2],
  );
  // Messages that contain themselves.
  let mut tree = TreeSelector::<()>::of(&[TreeIndex::Value]);
  tree.set_kids(TreeSelector::of(&[TreeIndex::Value]));
  both_ways(tree, &[0x0d, 2, 2]);
  let text = CommentSelector::of(&[CommentIndex::Text]);
  let (mut top, mut reply) = (text.clone(), text);
  reply.set_replies(CommentSelector::of(&[CommentIndex::Id]));
  top.set_replies(reply);
  both_ways(top, &[0x29, 2, 0x29, 2, 2]);
}

/// 130 places need 19 bytes for the last of them, and one for the first six.
#[test]
fn a_wide_message_on_the_wire() {
  let gap = |first: u8, middle: u8, last: &[u8]| [&[first][..], &[middle; 17], last].concat();
  both_ways(WideSelector::of(&[WideIndex::F0, WideIndex::F5]), &[0x42]);
  both_ways(
    WideSelector::of(&[WideIndex::Address]),
    &gap(0x80, 0x80, &[0x10]),
  );
  let mut city = WideSelector::of(&[WideIndex::F0]);
  city.set_address(CITY);
  both_ways(city, &gap(0x85, 0x80, &[0x20, 2, 2]));
  let mut every = WideSelector::ALL;
  every.remove(WideIndex::F0);
  every.insert(WideIndex::F0);
  both_ways(every, &gap(0xee, 0xff, &[0x1f]));
}

/// A caller of a newer version names a field that this one does not have, whole or in part. The
/// rest is as it was asked. What has a selector of its own can be an interface, by type.
#[test]
fn what_a_newer_caller_asks() {
  let old = |bytes: &[u8]| from_slice::<OldUserSelector>(bytes).unwrap();
  let known = OldUserSelector::of(&[OldUserIndex::Name, OldUserIndex::Email]);
  assert_eq!(old(&[0x59, 4, 2]), known);
  assert_eq!(old(&[0x41, 1, 8]), OldUserSelector::NONE);
  assert_eq!(old(&[1]), OldUserSelector::ALL);
  // Every field that the caller named is not everything.
  assert!(!old(&[0x3e]).is_all() && old(&[0x3e]).contains(OldUserIndex::Id));
  let user = |bytes: &[u8]| from_slice::<UserSelector>(bytes).unwrap();
  let id = UserSelector::of(&[UserIndex::Id]);
  assert_eq!(user(&[0x85, 1, 2, 0x45, 1, 2]), id);
  assert_eq!(user(&[0x81, 1, 1, 7, 5, 2, 4]), UserSelector::NONE);
  // One field of the address is known, and one is not.
  assert_eq!(user(&[0x59, 4, 0x12]), name_email_and_city());
  // Place 3 of the wide message is reserved, and an older caller still names it.
  let wide = |bytes: &[u8]| from_slice::<WideSelector>(bytes).unwrap();
  assert_eq!(wide(&[0x10]), WideSelector::NONE);
  assert_eq!(wide(&[0x31, 2, 2]), WideSelector::of(&[WideIndex::F2]));
}

#[test]
fn what_is_refused() {
  const OWN: &str = "which fields have a selector of their own";
  const PART: &str = "a part that is nothing or everything";
  let refused: [(&[u8], &str); 24] = [
    (&[], "end of input"),
    (&[0x59, 4], "end of input"),
    (&[0x0c, 0], "bytes after the value"),
    (&[0x8c, 0], "overlong varint"),
    (&[0x59, 0x84, 0, 2], "overlong varint"),
    (&[5, 0], OWN),
    (&[5, 2, 2], OWN),
    (&[0x59, 8, 2], OWN),
    (&[0x59, 4, 0], PART),
    (&[0x59, 4, 1], PART),
    (&[5, 1, 2], "a leaf has no parts"),
    (&[3], "by type, and no type"),
    (&[7, 5, 2, 4], "a message goes by no type"),
    (&[0x59, 4, 7, 5, 2, 4], "a message goes by no type"),
    // Under a place that no field has here, the form is the same.
    (&[0x81, 1, 1, 1], PART),
    (&[0x81, 1, 1, 5, 0], OWN),
    (&[0x81, 1, 1, 3], "by type, and no type"),
    (&[0x81, 1, 1, 7, 5], "end of input"),
    (&[0x81, 1, 1, 7, 0, 2, 4], "a type that comes twice"),
    (
      &[0x81, 1, 1, 0x0b, 5, 0, 2, 4, 6],
      "a type that comes twice",
    ),
    (
      &[0x81, 1, 1, 0x0b, 1, 0xff, 0xff, 0xff, 0xff, 0x0f, 2, 4, 6],
      "a type's id",
    ),
    (&[0x81, 1, 1, 7, 5, 7, 6, 2, 4, 2], "by type, of one type"),
    (
      &[0x81, 1, 1, 7, 5, 1, 1],
      "a type that is wanted as every other",
    ),
    (
      &[0x81, 1, 1, 7, 5, 0, 0],
      "a type that is wanted as every other",
    ),
  ];
  for (bytes, why) in refused {
    assert_eq!(from_slice::<UserSelector>(bytes), Err(why), "{bytes:02x?}");
  }
}

/// A selector inside a selector counts, of a field that is known and of one that is not.
#[test]
fn too_deep() {
  let deep = |level: &[u8], n: usize| [&level.repeat(n)[..], &[2]].concat();
  assert!(from_slice::<CommentSelector>(&deep(&[0x21, 1], 100)).is_ok());
  let deeper = from_slice::<CommentSelector>(&deep(&[0x21, 1], 101));
  assert_eq!(deeper, Err("nested too deep"));
  assert!(from_slice::<UserSelector>(&deep(&[0x81, 1, 1], 100)).is_ok());
  let deeper = from_slice::<UserSelector>(&deep(&[0x81, 1, 1], 101));
  assert_eq!(deeper, Err("nested too deep"));
}

/// Every input of up to two bytes, and many of three. The reference takes as many of them, and has
/// the same to say of each.
#[test]
#[cfg_attr(miri, ignore)]
fn as_the_reference_reads_it() {
  let (mut taken, mut said) = (0u32, 0xcbf2_9ce4_8422_2325u64);
  let mut read = |input: &[u8]| {
    let Ok(sel) = from_slice::<UserSelector>(input) else {
      return;
    };
    taken += 1;
    for byte in to_vec(&sel).into_iter().chain([0xff]) {
      said = (said ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
  };
  read(&[]);
  (0..=255).for_each(|a| read(&[a]));
  for a in 0..=255 {
    (0..=255).for_each(|b| read(&[a, b]));
  }
  for x in (1..=255).step_by(4) {
    for own in 0..32 {
      (0..=255).for_each(|part| read(&[x, own, part]));
    }
  }
  assert_eq!((taken, said), (9201, 0x45eb_6524_6514_3131));
}
