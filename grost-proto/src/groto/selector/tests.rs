//! Every byte here comes from the reference, a script. These tests run without a heap too.

#[cfg(not(feature = "std"))]
extern crate std;

use std::format;

use super::*;
use crate::{context::Common, limits::Limits};

const HEAP: bool = cfg!(feature = "std") || cfg!(feature = "alloc");

crate::message_selector! {
  /// Of a message with three numbers.
  tagged InnerSelector [] InnerIndex 1 {
    one want_one set_one: () = One 0,
    two want_two set_two: () = Two 1,
    three want_three set_three: () = Three 2,
  }
}

crate::message_selector! {
  /// Of a message with nine fields, of which the fifth is a message.
  tagged NineSelector [] NineIndex 2 {
    a want_a set_a: () = A 0,
    b want_b set_b: () = B 1,
    c want_c set_c: () = C 2,
    d want_d set_d: () = D 3,
    inner want_inner set_inner: InnerSelector = Inner 4,
    f want_f set_f: () = F 5,
    g want_g set_g: () = G 6,
    h want_h set_h: () = H 7,
    i want_i set_i: () = I 8,
  }
}

crate::message_selector! {
  /// Of a message without fields.
  tagged EmptySelector [] EmptyIndex 1 {}
}

crate::message_selector! {
  /// Of a message with two messages. The tag between theirs is gone.
  tagged PairSelector [] PairIndex 1 {
    first want_first set_first: InnerSelector = First 0,
    second want_second set_second: InnerSelector = Second 2,
  }
}

crate::message_selector! {
  /// Of a message with a type parameter.
  tagged PageSelector [S] PageIndex 1 {
    items want_items set_items: S = Items 0,
    first want_first set_first: S = First 1,
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
crate::message_selector! {
  /// `InnerSelector` in a later version.
  tagged LaterInnerSelector [] LaterInnerIndex 1 {
    one want_one set_one: () = One 0,
    two want_two set_two: () = Two 1,
    three want_three set_three: () = Three 2,
    four want_four set_four: () = Four 3,
    five want_five set_five: () = Five 4,
    six want_six set_six: () = Six 5,
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
crate::message_selector! {
  /// `NineSelector` in a later version.
  tagged LaterSelector [] LaterIndex 2 {
    a want_a set_a: () = A 0,
    b want_b set_b: () = B 1,
    c want_c set_c: () = C 2,
    d want_d set_d: () = D 3,
    inner want_inner set_inner: LaterInnerSelector = Inner 4,
    f want_f set_f: () = F 5,
    g want_g set_g: () = G 6,
    h want_h set_h: () = H 7,
    i want_i set_i: () = I 8,
    j want_j set_j: () = J 9,
    k want_k set_k: () = K 10,
    l want_l set_l: () = L 11,
    m want_m set_m: () = M 12,
  }
}

const TWO: InnerSelector = InnerSelector::of(&[InnerIndex::Two]);
const EVERY_FIELD: NineSelector = NineSelector::of(&[
  NineIndex::A,
  NineIndex::B,
  NineIndex::C,
  NineIndex::D,
  NineIndex::Inner,
  NineIndex::F,
  NineIndex::G,
  NineIndex::H,
  NineIndex::I,
]);

/// Writes a selector to the front of `memory`.
fn write<'b, S: WireSelector>(sel: &S, memory: &'b mut [u8; 64]) -> &'b [u8] {
  let len = sel.encoded_len();
  let mut out = Out::new(&mut memory[..len]);
  sel.write(&mut out).unwrap();
  assert_eq!(out.mark(), len);
  assert_eq!(sel.says_nothing(), *out.finish() == [0]);
  &memory[..len]
}

#[track_caller]
fn written<S: WireSelector>(sel: &S, bytes: &[u8]) {
  assert_eq!(write(sel, &mut [0xaa; 64]), bytes, "{sel:?}");
}

type Refusal = (DecodeErrorKind, usize);

fn with(limits: Limits) -> Context {
  Context::default().with_common(Common::default().with_limits(limits))
}

fn within(memory: usize) -> Context {
  with(Limits::DEFAULT.with_element_memory(memory))
}

fn read_with<S: ReadSelector>(
  bytes: &[u8],
  context: &Context,
) -> Result<(S, UnknownPart), Refusal> {
  decode(bytes, context).map_err(|error| (error.kind(), error.offset()))
}

fn read<S: ReadSelector>(bytes: &[u8]) -> Result<(S, UnknownPart), Refusal> {
  read_with(bytes, &Context::default())
}

/// The bytes of what is not known. Without a heap nobody can tell them.
#[track_caller]
fn reports(unknown: &UnknownPart, bytes: &[u8]) {
  assert_eq!(unknown.is_none(), bytes == [0]);
  #[cfg(any(feature = "std", feature = "alloc"))]
  assert_eq!(unknown.as_bytes(), bytes);
}

/// `sel` and `bytes` are the same.
#[track_caller]
fn same<S: ReadSelector>(sel: S, bytes: &[u8]) {
  written(&sel, bytes);
  let (read, unknown) = read::<S>(bytes).unwrap();
  assert_eq!(read, sel);
  reports(&unknown, &[0]);
}

#[test]
fn on_the_wire() {
  same(NineSelector::NONE, &[0x00]);
  same(NineSelector::ALL, &[0x01]);
  same(NineSelector::of(&[NineIndex::A, NineIndex::B]), &[0x06]);
  let mut sel = NineSelector::ALL;
  sel.remove(NineIndex::Inner);
  same(sel, &[0xde, 0x07]);
  let mut sel = NineSelector::of(&[NineIndex::A]);
  sel.set_inner(TWO).unwrap();
  same(sel, &[0x45, 0x02, 0x04]);
  let mut sel = NineSelector::NONE;
  sel.set_inner(TWO).unwrap();
  same(sel, &[0x41, 0x01, 0x04]);
  let mut sel = NineSelector::ALL;
  sel.set_inner(TWO).unwrap();
  same(sel, &[0xfd, 0x0f, 0x10, 0x04]);
  same(EVERY_FIELD, &[0xfe, 0x07]);
}

/// What a caller asks who knows more fields than this program.
#[test]
fn from_a_newer_caller() {
  let a = NineSelector::of(&[NineIndex::A]);
  let mut a_and_two = a.clone();
  a_and_two.set_inner(TWO).unwrap();
  // What is taken from it, and then the bytes: what came, what is written again, and the report.
  let cases: [(&NineSelector, [&[u8]; 3]); 4] = [
    (&a, [&[0x82, 0x10], &[0x02], &[0x80, 0x10]]),
    (
      &a,
      [
        &[0x85, 0x20, 0x02, 0x45, 0x01, 0x02],
        &[0x02],
        &[0x81, 0x20, 0x01, 0x45, 0x01, 0x02],
      ],
    ),
    (
      &a,
      [
        &[0x85, 0x20, 0x02, 0x07, 0x05, 0x02, 0x04],
        &[0x02],
        &[0x81, 0x20, 0x01, 0x07, 0x05, 0x02, 0x04],
      ],
    ),
    (
      &a_and_two,
      [
        &[0x45, 0x02, 0x14],
        &[0x45, 0x02, 0x04],
        &[0x41, 0x01, 0x10],
      ],
    ),
  ];
  for (sel, [bytes, again, report]) in cases {
    let (read, unknown) = read::<NineSelector>(bytes).unwrap();
    assert_eq!(&read, sel, "{bytes:02x?}");
    written(&read, again);
    reports(&unknown, report);
  }
}

/// A field that is known stays wanted, though nothing is known of what is wanted inside. It has no
/// bytes.
#[test]
fn a_field_with_nothing_known_inside() {
  let bytes = [0x41, 0x01, 0x10];
  let (read, unknown) = read::<NineSelector>(&bytes).unwrap();
  reports(&unknown, &bytes);
  assert!(read.contains(NineIndex::Inner));
  assert_eq!(read.want_inner(), Want::Part(&InnerSelector::NONE));
  assert_eq!(format!("{read:?}"), "{inner: {}}");
  assert_ne!(read, NineSelector::NONE);
  assert!(!read.is_none() && read.says_nothing());
  written(&read, &[0x00]);

  // Together with a part it is that part, on either side.
  let mut two = NineSelector::NONE;
  two.set_inner(TWO).unwrap();
  let (mut one, mut other) = (read.clone(), two.clone());
  one.merge(two.clone());
  other.merge(read.clone());
  assert_eq!((&one, &other), (&two, &two));

  // Its flip wants each field inside by its name.
  let mut flipped = read.clone();
  flipped.flip();
  let every = InnerSelector::of(&[InnerIndex::One, InnerIndex::Two, InnerIndex::Three]);
  assert_eq!(flipped.want_inner(), Want::Part(&every));

  // Beside another field it leaves no trace.
  let mut a = read.clone();
  a.insert(NineIndex::A);
  a.insert(NineIndex::I);
  written(&a, &[0x82, 0x04]);
}

#[test]
fn what_is_refused() {
  use DecodeErrorKind::{IntegerOverflow, InvalidSelector, OverlongVarint, UnexpectedEnd};
  let refused: [(&[u8], Refusal); 28] = [
    (&[0x05, 0x00], (InvalidSelector, 1)),
    (&[0x05, 0x02], (InvalidSelector, 1)),
    (&[0x41, 0x01, 0x00], (InvalidSelector, 2)),
    (&[0x41, 0x01, 0x01], (InvalidSelector, 2)),
    (&[0x05, 0x01, 0x02], (InvalidSelector, 2)),
    (&[0x05, 0x01], (InvalidSelector, 2)),
    (&[0x07, 0x05, 0x02, 0x04], (InvalidSelector, 0)),
    (&[0x06, 0x00], (InvalidSelector, 1)),
    (&[0x86, 0x00], (OverlongVarint, 0)),
    (&[0x45, 0x82, 0x00, 0x04], (OverlongVarint, 1)),
    (&[0x45, 0x02], (UnexpectedEnd, 2)),
    (&[], (UnexpectedEnd, 0)),
    (&[0x45, 0x82], (UnexpectedEnd, 1)),
    // Under a place that no field has, the rules are the same.
    (&[0x85, 0x20, 0x02, 0x41, 0x01, 0x01], (InvalidSelector, 5)),
    (&[0x85, 0x20, 0x02, 0x00], (InvalidSelector, 3)),
    (&[0x85, 0x20, 0x02, 0x05, 0x02], (InvalidSelector, 4)),
    (
      &[0x85, 0x20, 0x02, 0x07, 0x00, 0x02, 0x04],
      (InvalidSelector, 4),
    ),
    (
      &[0x85, 0x20, 0x02, 0x0b, 0x05, 0x00, 0x02, 0x04, 0x06],
      (InvalidSelector, 5),
    ),
    (&[0x85, 0x20, 0x02, 0x03, 0x02], (InvalidSelector, 3)),
    (
      &[0x85, 0x20, 0x02, 0x07, 0x05, 0x07, 0x06, 0x02, 0x04, 0x02],
      (InvalidSelector, 5),
    ),
    (
      &[0x85, 0x20, 0x02, 0x07, 0x05, 0x02, 0x07, 0x06, 0x02, 0x04],
      (InvalidSelector, 6),
    ),
    (
      &[0x85, 0x20, 0x02, 0x07, 0x05, 0x01, 0x01],
      (InvalidSelector, 6),
    ),
    (
      &[0x85, 0x20, 0x02, 0x07, 0x05, 0x00, 0x00],
      (InvalidSelector, 6),
    ),
    (
      &[
        0x85, 0x20, 0x02, 0x0b, 0x01, 0xff, 0xff, 0xff, 0xff, 0x0f, 0x02, 0x04, 0x06,
      ],
      (IntegerOverflow, 5),
    ),
    // 2^32 types, in five bytes and in six.
    (
      &[0x85, 0x20, 0x02, 0x83, 0x80, 0x80, 0x80, 0x40],
      (IntegerOverflow, 3),
    ),
    (
      &[0x85, 0x20, 0x02, 0x83, 0x80, 0x80, 0x80, 0x80, 0x01],
      (IntegerOverflow, 3),
    ),
    // As many as there can be, and none of them follows.
    (
      &[0x85, 0x20, 0x02, 0xff, 0xff, 0xff, 0xff, 0x3f],
      (UnexpectedEnd, 8),
    ),
    (&[0x85, 0x20, 0x02, 0x07, 0x85, 0x00], (OverlongVarint, 4)),
  ];
  for (bytes, refusal) in refused {
    let read = read::<NineSelector>(bytes).map(|(sel, _)| sel);
    assert_eq!(read, Err(refusal), "{bytes:02x?}");
  }
}

#[test]
fn a_leaf_by_itself() {
  same((), &[0x01]);
  for (bytes, kind) in [
    (&[0x00][..], DecodeErrorKind::InvalidSelector),
    (&[0x02], DecodeErrorKind::InvalidSelector),
    // One row, and nothing is said of a second one.
    (&[0x05], DecodeErrorKind::InvalidSelector),
    (&[0x45, 0x82], DecodeErrorKind::InvalidSelector),
    (&[0x07], DecodeErrorKind::InvalidSelector),
    (&[0x81, 0x00], DecodeErrorKind::OverlongVarint),
    (&[], DecodeErrorKind::UnexpectedEnd),
  ] {
    assert_eq!(read::<()>(bytes), Err((kind, 0)), "{bytes:02x?}");
  }
}

#[test]
fn a_message_without_fields() {
  same(EmptySelector::NONE, &[0x00]);
  same(EmptySelector::ALL, &[0x01]);
  let (sel, unknown) = read::<EmptySelector>(&[0x02]).unwrap();
  assert_eq!(sel, EmptySelector::NONE);
  reports(&unknown, &[0x02]);
}

/// The place between two messages is reserved.
#[test]
fn a_gap_between_two_messages() {
  let mut sel = PairSelector::NONE;
  sel
    .set_second(InnerSelector::of(&[InnerIndex::Three]))
    .unwrap();
  sel.set_first(TWO).unwrap();
  same(sel.clone(), &[0x15, 0x03, 0x04, 0x08]);
  sel.insert(PairIndex::First);
  same(sel, &[0x15, 0x02, 0x08]);

  // Who still asks for what stood between them is told so.
  for (bytes, report) in [
    (&[0x06][..], &[0x04][..]),
    (&[0x0d, 0x02, 0x04], &[0x09, 0x01, 0x04]),
  ] {
    let (sel, unknown) = read::<PairSelector>(bytes).unwrap();
    assert_eq!(sel, PairSelector::of(&[PairIndex::First]));
    written(&sel, &[0x02]);
    reports(&unknown, report);
  }
}

/// A type parameter, filled with a leaf and with a message.
#[test]
fn a_type_parameter() {
  same(PageSelector::<()>::of(&[PageIndex::First]), &[0x04]);
  let mut sel = PageSelector::<InnerSelector>::of(&[PageIndex::Items]);
  sel.set_first(TWO).unwrap();
  same(sel, &[0x0d, 0x02, 0x04]);
  let leaf = read::<PageSelector<()>>(&[0x0d, 0x02, 0x04]);
  assert_eq!(leaf.err(), Some((DecodeErrorKind::InvalidSelector, 2)));
}

/// Every input of up to two bytes, and many of three. The reference takes as many of them, and has the
/// same to say of each.
#[test]
#[cfg_attr(miri, ignore)]
fn every_small_selector() {
  let (mut inputs, mut taken, mut whole) = (0_u32, 0_u32, 0_u32);
  #[cfg(any(feature = "std", feature = "alloc"))]
  let mut hash = 0xcbf2_9ce4_8422_2325_u64;
  every_small(|input| {
    inputs += 1;
    let Ok((sel, unknown)) = read::<NineSelector>(input) else {
      return;
    };
    let mut memory = [0; 64];
    let again = write(&sel, &mut memory);
    taken += 1;
    whole += u32::from(unknown.is_none());
    assert_eq!(unknown.is_none(), again == input, "{input:02x?}");
    #[cfg(any(feature = "std", feature = "alloc"))]
    for byte in [again, &[0xff], unknown.as_bytes(), &[0xff]].concat() {
      hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
  });
  assert_eq!((inputs, taken, whole), (590_081, 9_201, 625));
  #[cfg(any(feature = "std", feature = "alloc"))]
  assert_eq!(hash, 0xafd2_accb_4587_2bcc);
}

fn every_small(mut f: impl FnMut(&[u8])) {
  f(&[]);
  (0..=0xff).for_each(|a| f(&[a]));
  for a in 0..=0xff {
    (0..=0xff).for_each(|b| f(&[a, b]));
  }
  for a in (1..=0xff).step_by(4) {
    for b in 0..32 {
      (0..=0xff).for_each(|c| f(&[a, b, c]));
    }
  }
}

/// What a program takes from a selector, and what it reports, are together what came.
#[test]
#[cfg_attr(miri, ignore)]
#[cfg(any(feature = "std", feature = "alloc"))]
fn nothing_is_lost() {
  let mut both_read = 0_u32;
  every_small(|input| {
    let Ok((sel, unknown)) = read::<NineSelector>(input) else {
      return;
    };
    assert!(unknown.as_bytes().len() <= input.len(), "{input:02x?}");
    // A place past the fields of the later version too can hold what the later one refuses as a part
    // of a leaf.
    let Ok((later, _)) = read::<LaterSelector>(input) else {
      return;
    };
    both_read += 1;
    let mut memory = [0; 64];
    let (mut together, rest) = read::<LaterSelector>(write(&sel, &mut memory)).unwrap();
    assert!(rest.is_none(), "{input:02x?}");
    let (report, _) = read::<LaterSelector>(unknown.as_bytes()).unwrap();
    together.merge(report);
    assert_eq!(together, later, "{input:02x?}");
  });
  assert!(both_read > 1_000);
}

/// What a selector wanted before it is read into does not stay, at any level.
#[test]
fn read_in_place_of_another_one() {
  let context = Context::default();
  for bytes in [&[0x00][..], &[0x01], &[0x02], &[0x45, 0x02, 0x04]] {
    let (want, _) = read::<NineSelector>(bytes).unwrap();
    let mut sel = EVERY_FIELD;
    sel
      .set_inner(InnerSelector::of(&[InnerIndex::One, InnerIndex::Three]))
      .unwrap();
    let mut unknown = UnknownPart::default();
    sel
      .read(
        &mut Reader::new(bytes),
        &mut unknown,
        &mut DecodeCx::new(&context),
      )
      .unwrap();
    assert_eq!(sel, want, "{bytes:02x?}");
  }
}

/// What is left of a selector that somebody keeps after an error is one that a program could have made:
/// nothing stands beside a bit that is not set.
#[test]
#[cfg_attr(miri, ignore)]
fn what_a_failed_read_leaves() {
  let context = Context::default();
  let left = |input: &[u8]| {
    let mut sel = PairSelector::of(&[PairIndex::Second]);
    let mut unknown = UnknownPart::default();
    let read = sel.read(
      &mut Reader::new(input),
      &mut unknown,
      &mut DecodeCx::new(&context),
    );
    read.err().map(|error| (error.kind(), error.offset(), sel))
  };
  let cut = (DecodeErrorKind::UnexpectedEnd, 3, PairSelector::NONE);
  assert_eq!(left(&[0x05, 0x01, 0x05]), Some(cut));

  let mut refused = 0_u32;
  every_small(|input| {
    if let Some((_, _, sel)) = left(input) {
      refused += 1;
      let mut wanted = PairSelector::NONE;
      wanted.merge(sel.clone());
      assert_eq!(wanted, sel, "{input:02x?}");
    }
  });
  assert!(refused > 100_000);
}

/// Each level that a selector goes down costs one, and is given back.
#[test]
fn depth() {
  let limit = |depth| with(Limits::DEFAULT.with_depth(depth));
  // A field that is known, and two that are not.
  let known = [0x41, 0x01, 0x04];
  assert!(read_with::<NineSelector>(&known, &limit(1)).is_ok());
  assert_eq!(
    read_with::<NineSelector>(&known, &limit(0)).err(),
    Some((DecodeErrorKind::DepthLimit, 2))
  );
  let two = [0x81, 0x60, 0x03, 0x02, 0x02];
  assert!(read_with::<NineSelector>(&two, &limit(1)).is_ok());

  // Under the place 10, by type and then by a field.
  let by_type = [0x81, 0x20, 0x01, 0x07, 0x05, 0x45, 0x01, 0x02, 0x04];
  assert!(read_with::<NineSelector>(&by_type, &limit(3)).is_ok());
  for (depth, at) in [(0, 3), (1, 5), (2, 7)] {
    assert_eq!(
      read_with::<NineSelector>(&by_type, &limit(depth)).err(),
      Some((DecodeErrorKind::DepthLimit, at))
    );
  }

  let chain = |levels: usize| {
    let mut bytes = [0; 210];
    bytes[..3].copy_from_slice(&[0x81, 0x20, 0x01]);
    for level in bytes[3..3 + 2 * levels].as_chunks_mut::<2>().0 {
      *level = [0x41, 0x01];
    }
    bytes[3 + 2 * levels] = 0x02;
    read::<NineSelector>(&bytes[..4 + 2 * levels]).err()
  };
  assert_eq!(chain(99), None);
  assert_eq!(chain(100), Some((DecodeErrorKind::DepthLimit, 203)));
}

/// A selector inside another one costs its size in memory, and a report its length.
#[test]
fn what_a_selector_costs() {
  let known = [0x45, 0x02, 0x04];
  let size = size_of::<InnerSelector>();
  assert!(read_with::<NineSelector>(&known, &within(size)).is_ok());
  assert_eq!(
    read_with::<NineSelector>(&known, &within(size - 1)).err(),
    Some((DecodeErrorKind::MemoryLimit, 2))
  );

  let passed_over = [0x85, 0x20, 0x02, 0x45, 0x01, 0x02];
  let report = if HEAP { 6 } else { 0 };
  assert!(read_with::<NineSelector>(&passed_over, &within(report)).is_ok());
  if HEAP {
    // First the selector is copied, and then its rows go in front of it.
    for (memory, at) in [(2, 3), (3, 0), (5, 0)] {
      assert_eq!(
        read_with::<NineSelector>(&passed_over, &within(memory)).err(),
        Some((DecodeErrorKind::MemoryLimit, at))
      );
    }
  }
}

/// The rows of a level go in front of what the levels below it reported.
#[test]
fn a_report_of_many_levels() {
  // Of the fifth field its first field, and of the place 3 a part. Of the place 9 two parts.
  let bytes = [0xc1, 0x10, 0x03, 0x25, 0x02, 0x04, 0x0d, 0x03, 0x04, 0x08];
  let (sel, unknown) = read::<NineSelector>(&bytes).unwrap();
  let one = InnerSelector::of(&[InnerIndex::One]);
  assert_eq!(sel.want_inner(), Want::Part(&one));
  let report = [0xc1, 0x10, 0x03, 0x21, 0x01, 0x04, 0x0d, 0x03, 0x04, 0x08];
  reports(&unknown, &report);
}

/// The entry points compare what was written with what was said.
#[test]
fn entry_points() {
  let mut sel = NineSelector::of(&[NineIndex::A]);
  sel.set_inner(TWO).unwrap();
  let mut memory = [MaybeUninit::uninit(); 4];
  assert_eq!(encode(&sel, &mut memory).unwrap(), &[0x45, 0x02, 0x04]);
  assert_eq!(
    encode(&sel, &mut memory[..2]).err(),
    Some(NoRoom::new(3, 2).into())
  );
  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    let mut buffer = std::vec![7];
    append(&sel, &mut buffer).unwrap();
    assert_eq!(buffer, [7, 0x45, 0x02, 0x04]);
    assert_eq!(to_vec(&sel).unwrap(), [0x45, 0x02, 0x04]);
  }
}
