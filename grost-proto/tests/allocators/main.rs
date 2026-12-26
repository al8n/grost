//! What is read takes its memory from the caller's allocator, and from nobody else. Where that one
//! has none to give, this is an answer.
#![cfg(any(feature = "std", feature = "alloc"))]

use core::{mem::MaybeUninit, num::NonZeroU32};
use std::rc::Rc;

use grost_proto::{
  alloc::{AllocError, Allocator, Global},
  codec::{Decode, Encode},
  context::{Common, DecodeCx, DuplicateFieldPolicy, SizeCx, WriteCx},
  enum_leaf,
  enumeration::Enum,
  error::{CompleteError, DecodeError, DecodeErrorKind, EncodeError},
  groto::{
    Body, Context, DecodeBody, Groto, Out, PartialDecodeBody, Projection, Reader, SingleOf, append,
    append_in, decode, decode_in, encode, encode_in, encode_to_in, encoded_len, encoding::Fixed128,
    partial_decode, partial_decode_in, selector, to_vec,
  },
  limits::{Budget, Limits},
  marker::{BytesMarker, ListMarker, MapMarker, ScalarMarker, SetMarker, StringMarker, Wire},
  narrow::narrow,
  numbers::Numbers,
  selector::{InPlace, Selector, Want},
  shape::{Complete, Encodable, IntoOwnedShape, Keep},
};
use packvec::{
  Bytes, BytesMut, Utf8Bytes, Utf8BytesMut, Utf8Vec, Utf8VecMut, WritableSize,
  typenum::{U0, U16, U24, U32, U64},
};

mod heap;
#[allow(
  dead_code,
  reason = "it has all that a derive writes, and not all of it is called"
)]
#[allow(
  single_use_lifetimes,
  reason = "one macro writes messages with and without a parameter"
)]
mod message;

use heap::{Arena, Lane, Wide, heap_granting, without_heap};
use message::{
  PartialPrice, PartialPriceRef, PartialTrade, PartialTradeRef, Price, PriceIndex, PriceRef,
  PriceSelector, Trade, TradeIndex, TradeRef, TradeSelector,
};

/// `{id, legs: {id}, parent: {legs: {id}}, price: {amount}}`.
const SEL_KNOWN: &[u8] = &[0x95, 0x0a, 0x0e, 0x02, 0x11, 0x01, 0x02, 0x02];

/// `SEL_KNOWN` with unknown place 10 and unknown place 11 carrying an own selector.
const SEL_WITH_UNKNOWN: &[u8] = &[
  0x95, 0x6a, 0x2e, 0x02, 0x11, 0x01, 0x02, 0x02, 0x45, 0x01, 0x02,
];

/// Expected unknown report for `SEL_WITH_UNKNOWN`.
const SEL_REPORT: &[u8] = &[0x81, 0x60, 0x02, 0x45, 0x01, 0x02];

/// `{id, legs, parent, price}` — strictly wider than `SEL_KNOWN`.
const SEL_WIDER: &[u8] = &[0x8a, 0x05];

/// Under Miri one length of forty is looked at.
const STEP: usize = if cfg!(miri) { 40 } else { 1 };

/// A text that stands in no handle.
const LONG: &str = "a text of more than thirty bytes, which takes a block";

const PRICE: Price = Price {
  amount: -5,
  scale: Some(2),
};

/// A trade that takes no memory.
fn empty() -> Trade {
  Trade {
    id: 7,
    note: None,
    legs: vec![],
    sizes: vec![],
    names: vec![],
    raw: Bytes::new(),
    parent: None,
    rows: vec![],
    price: PRICE,
  }
}

/// A trade with something in every field: a list of messages, one of numbers, one of texts that may
/// be null, bytes, a list of lists, and a box. It has no more containers than a writer keeps the
/// lengths of without memory.
fn trade() -> Trade {
  let leaf = Trade {
    sizes: vec![1, 300],
    names: vec![Some(LONG.into()), None, Some("short".into())],
    raw: Bytes::copy_from_slice(LONG.as_bytes()),
    ..empty()
  };
  Trade {
    note: Some(LONG.into()),
    legs: vec![leaf.clone(), leaf.clone()],
    parent: Some(Box::new(leaf.clone())),
    rows: vec![vec![1], vec![]],
    ..leaf
  }
}

fn bytes(value: &impl Body) -> Vec<u8> {
  to_vec(value, &Context::default()).expect("a message")
}

/// So much memory, and the records of one field add up.
fn within(memory: usize) -> Context {
  let common = Common::default()
    .with_limits(Limits::DEFAULT.with_element_memory(memory))
    .with_duplicates(DuplicateFieldPolicy::ProtobufMerge);
  Context::default().with_common(common)
}

fn merging() -> Context {
  within(Limits::DEFAULT.element_memory())
}

/// Every way that a message goes under an allocator, once: read in each shape, whole and in part,
/// and once more into what is there; copied, into the same allocator and into another one; to a
/// part of itself and back; and written into a buffer. `slot` is memory to write into.
fn every_way<A, B>(body: &[u8], alloc: &A, other: &B, slot: &mut [MaybeUninit<u8>])
where
  A: Allocator + Clone,
  B: Allocator + Clone,
{
  let (context, merging) = (Context::default(), merging());
  let all = TradeSelector::ALL;
  let some = TradeSelector::of(&[TradeIndex::Legs, TradeIndex::Sizes, TradeIndex::Names]);
  let mut is_the_body = |value: &dyn Written| {
    assert!(
      value.encode_in(slot, &context, alloc) == body,
      "it is another one"
    );
  };
  let whole = || decode_in::<Trade<A>, _>(body, &context, alloc.clone()).expect("a trade");
  let part = || -> PartialTrade<A> {
    partial_decode_in(body, &all, &context, alloc.clone()).expect("a part")
  };

  let lent: TradeRef<'_, A> = decode_in(body, &context, alloc.clone()).expect("a trade");
  let lent_part: PartialTradeRef<'_, A> =
    partial_decode_in(body, &all, &context, alloc.clone()).expect("a part");
  is_the_body(&whole());
  is_the_body(&part());
  is_the_body(&lent);
  is_the_body(&lent_part);

  let mut kept = part();
  kept.keep(&some).expect("nobody changed it");
  assert!(kept.legs.is_some() && kept.raw.is_none());

  let cx = &mut DecodeCx::<Groto, _>::new_in(&merging, alloc.clone());
  let twice = whole().merge_body(&mut Reader::new(body), cx);
  assert_eq!(twice.expect("two trades").legs.len(), 4);
  let twice = part().partial_merge_body(&mut Reader::new(body), &all, cx);
  assert_eq!(
    twice.expect("two parts").names.map(|names| names.len()),
    Some(6)
  );

  let same: Trade<A> = lent.to_owned_shape(cx).expect("a copy");
  is_the_body(&same);
  let cx = &mut DecodeCx::<Groto, _>::new_in(&context, other.clone());
  let copy: Trade<B> = lent.to_owned_shape(cx).expect("a copy");
  is_the_body(&copy);
  let copy: PartialTrade<B> = lent_part.to_owned_shape(cx).expect("a copy");
  is_the_body(&copy);

  let budget = &mut Budget::new_in(Limits::DEFAULT, alloc.clone());
  let there = Complete::into_partial(whole(), budget).expect("a part");
  let back: Trade<A> = Complete::complete(there, budget).expect("a trade");
  let there = Complete::into_partial_value(back, budget).expect("a part");
  let back: Trade<A> = Complete::complete_value(there.expect("no null"), budget).expect("a trade");
  is_the_body(&back);

  let mut buffer = Vec::new_in(alloc.clone());
  append_in(&back, &mut buffer, &context, alloc).expect("memory");
  append_in(&back, &mut buffer, &context, alloc).expect("memory");
  assert!(buffer.split_at(body.len()) == (body, body));
  let mut buffer = BytesMut::new_in(alloc.clone());
  append_in(&back, &mut buffer, &context, alloc).expect("memory");
  assert!(buffer.as_slice() == body);
}

/// A message in one of its shapes, for a function that takes each of them.
trait Written {
  fn encode<'s>(&self, slot: &'s mut [MaybeUninit<u8>], context: &Context) -> &'s [u8];

  fn encode_in<'s>(
    &self,
    slot: &'s mut [MaybeUninit<u8>],
    context: &Context,
    alloc: &dyn Allocator,
  ) -> &'s [u8];
}

impl<T: Body> Written for T {
  fn encode<'s>(&self, slot: &'s mut [MaybeUninit<u8>], context: &Context) -> &'s [u8] {
    encode(self, slot, context).expect("room")
  }

  fn encode_in<'s>(
    &self,
    slot: &'s mut [MaybeUninit<u8>],
    context: &Context,
    alloc: &dyn Allocator,
  ) -> &'s [u8] {
    encode_in(self, slot, context, alloc).expect("room")
  }
}

/// The system's heap gives nothing, and nobody asks it: not while anything is read, refused,
/// copied, turned round, written or dropped. The allocator is an arena, a handle that has no size,
/// one that is larger than a pointer, and one that is counted, of which no clone is lost.
#[test]
fn nobody_asks_global() {
  let body = bytes(&trade());
  let (arena, other, lane) = (Arena::new(), Arena::new(), Lane::open());
  let (wide, counted) = (Wide(&other, [0; 3]), Rc::new(Arena::new()));
  let mut slot = vec![MaybeUninit::uninit(); body.len()];
  without_heap(|| {
    every_way(&body, &&arena, &lane, &mut slot);
    every_way(&body, &lane, &wide, &mut slot);
    every_way(&body, &wide, &counted, &mut slot);
    every_way(&body, &counted, &&arena, &mut slot);
  });
  for arena in [&arena, &other, &*counted] {
    assert!(arena.asked() > 0 && arena.is_even());
  }
  assert_eq!(Rc::strong_count(&counted), 1);

  // More than 16 containers: the list of lengths takes its memory from the caller's allocator, and
  // `encoded_len` asks nobody.
  let large = Trade {
    legs: vec![trade(); 4],
    ..trade()
  };
  let large_body = bytes(&large);
  let mut large_slot = vec![MaybeUninit::uninit(); large_body.len()];
  let mut out_bytes = vec![0_u8; large_body.len()];
  let lengths = Arena::new();
  let buf_arena = Arena::new();
  let context = Context::default();
  without_heap(|| {
    assert_eq!(encoded_len(&large, &context), large_body.len());
    let written = encode_in(&large, &mut large_slot, &context, &lengths).expect("room");
    assert_eq!(written, large_body.as_slice());

    let mut out_slice = &mut out_bytes[..];
    assert_eq!(
      encode_to_in(&large, &mut out_slice, &context, &lengths).expect("room"),
      large_body.len()
    );
    assert_eq!(out_bytes, large_body);

    let mut buffer = Vec::new_in(&buf_arena);
    append_in(&large, &mut buffer, &context, &lengths).expect("memory");
    assert_eq!(buffer.as_slice(), large_body.as_slice());
  });
  assert!(lengths.asked() > 0 && lengths.is_even());
  assert!(buf_arena.asked() > 0 && buf_arena.is_even());

  // Selectors and their reports take memory from the caller's allocator, and `is_subset_of`,
  // `merge` and `narrow` ask nobody.
  let (sel_arena, val_arena) = (Arena::new(), Arena::new());
  let mut global_sel = TradeSelector::NONE;
  global_sel
    .set_legs(TradeSelector::of(&[TradeIndex::Id]))
    .expect("box");
  let mut sel_slot = [MaybeUninit::uninit(); 32];
  let expected_part = {
    let (plain, _) = selector::decode::<TradeSelector>(SEL_KNOWN, &context).expect("selector");
    bytes(&Projection::new(&trade(), &plain))
  };
  without_heap(|| {
    let (sel, unknown) =
      selector::decode_in::<TradeSelector<&Arena>, _>(SEL_WITH_UNKNOWN, &context, &sel_arena)
        .expect("selector");
    assert_eq!(unknown.as_bytes(), SEL_REPORT);
    assert_eq!(
      selector::encode(&sel, &mut sel_slot).expect("room"),
      SEL_KNOWN
    );
    let mut sel_buf = Vec::new_in(&sel_arena);
    selector::append(&sel, &mut sel_buf).expect("memory");
    assert_eq!(sel_buf.as_slice(), SEL_KNOWN);

    let part: PartialTrade<&Arena> =
      partial_decode_in(&body, &sel, &context, &val_arena).expect("part");
    let lent_part: PartialTradeRef<'_, &Arena> =
      partial_decode_in(&body, &sel, &context, &val_arena).expect("lent part");
    let stored: Trade<&Arena> = decode_in(&body, &context, &val_arena).expect("trade");
    let proj = Projection::new(&stored, &sel);
    assert_eq!(
      encode_in(&proj, &mut slot, &context, &sel_arena).expect("room"),
      expected_part.as_slice()
    );
    assert_eq!(
      encode_in(&part, &mut slot, &context, &sel_arena).expect("room"),
      expected_part.as_slice()
    );
    assert_eq!(
      encode_in(&lent_part, &mut slot, &context, &sel_arena).expect("room"),
      expected_part.as_slice()
    );
    let mut proj_buf = Vec::new_in(&sel_arena);
    append_in(&proj, &mut proj_buf, &context, &sel_arena).expect("memory");
    assert_eq!(proj_buf.as_slice(), expected_part.as_slice());

    let (wider, _) =
      selector::decode_in::<TradeSelector<&Arena>, _>(SEL_WIDER, &context, &sel_arena)
        .expect("wider");
    let full: PartialTrade<&Arena> =
      partial_decode_in(&body, &wider, &context, &val_arena).expect("full");
    let full_global: PartialTrade<&Arena> =
      partial_decode_in(&body, &TradeSelector::ALL, &context, &val_arena).expect("full");

    let mut built = TradeSelector::<&Arena>::none();
    let mut child = TradeSelector::<&Arena>::none();
    child.insert(TradeIndex::Id);
    built.set_legs_in(child, &sel_arena).expect("box");
    built
      .set_price_in(PriceSelector::of(&[PriceIndex::Amount]), &sel_arena)
      .expect("in place");

    let before = sel_arena.asked();
    assert!(sel.is_subset_of(&wider));
    assert!(!wider.is_subset_of(&sel));
    assert!(sel.is_subset_of(&<TradeSelector<&Arena> as Selector>::ALL));
    let narrowed = narrow(full, &wider, &sel).expect("narrowed");
    assert_eq!(
      encode_in(&narrowed, &mut slot, &context, &val_arena).expect("room"),
      expected_part.as_slice()
    );
    // Narrowing with a `Global` selector that holds a box must not clone it either.
    let narrowed_global = narrow(full_global, &TradeSelector::ALL, &global_sel).expect("narrowed");
    assert!(narrowed_global.legs.is_some() && narrowed_global.id.is_none());
    let mut merged = built;
    merged.merge(sel);
    assert_eq!(sel_arena.asked(), before);
    assert!(merged.is_subset_of(&wider));
  });
  assert!(sel_arena.asked() > 0 && sel_arena.is_even());
  assert!(val_arena.asked() > 0 && val_arena.is_even());

  without_heap(|| {
    for end in (0..body.len()).step_by(STEP) {
      let cut = &body[..end];
      assert!(decode_in::<Trade<_>, _>(cut, &context, &arena).is_err());
      assert!(decode_in::<TradeRef<'_, _>, _>(cut, &context, &arena).is_err());
    }
  });
  assert!(arena.is_even());
}

/// One body is the same message under the default allocator, in an arena and through a handle
/// without a size, and so is each copy from one to the other.
#[test]
fn one_value_under_three() {
  let body = bytes(&trade());
  let (arena, lane) = (Arena::new(), Lane::open());
  let mut slot = vec![MaybeUninit::uninit(); body.len()];
  every_way(&body, &Global, &&arena, &mut slot);
  every_way(&body, &&arena, &lane, &mut slot);
  every_way(&body, &lane, &Global, &mut slot);

  // The ways that name no allocator are those of the default one.
  let part = trade().into_partial().expect("a part");
  assert_eq!(bytes(&part.complete().expect("a trade")), body);
}

/// A body with one byte that is wrong is the same message under each, or is refused for the same
/// reason.
#[test]
fn one_refusal_under_three() {
  let body = bytes(&trade());
  let (context, lane) = (Context::default(), Lane::open());
  let mut refused = 0;
  for at in (0..body.len()).step_by(STEP) {
    let (mut body, arena) = (body.clone(), Arena::new());
    body[at] ^= 0x55;
    let whole = decode::<Trade>(&body, &context).map(|trade| bytes(&trade));
    let in_an_arena = decode_in::<Trade<_>, _>(&body, &context, &arena);
    assert_eq!(in_an_arena.map(|trade| bytes(&trade)), whole);
    let in_a_lane = decode_in::<Trade<_>, _>(&body, &context, lane.clone());
    assert_eq!(in_a_lane.map(|trade| bytes(&trade)), whole);

    let lent = decode::<TradeRef<'_>>(&body, &context).map(|trade| bytes(&trade));
    let in_an_arena = decode_in::<TradeRef<'_, _>, _>(&body, &context, &arena);
    assert_eq!(in_an_arena.map(|trade| bytes(&trade)), lent);
    let in_a_lane = decode_in::<TradeRef<'_, _>, _>(&body, &context, lane.clone());
    assert_eq!(in_a_lane.map(|trade| bytes(&trade)), lent);
    refused += usize::from(whole.is_err());
  }
  assert!(refused > 0);
}

/// What takes the place of a list or a box lies where that one lay, and what is read lies in the
/// arena of who reads. Each arena gets back what it gave.
#[test]
fn two_arenas() {
  let (body, context) = (bytes(&trade()), merging());
  let (first, second) = (Arena::new(), Arena::new());
  let whole: Trade<_> = decode_in(&body, &context, &first).expect("a trade");
  let budget = &mut Budget::new_in(Limits::DEFAULT, &second);
  let part = Complete::into_partial(whole, budget).expect("a part");
  let whole: Trade<_> = Complete::complete(part, budget).expect("a trade");
  assert_eq!(bytes(&whole), body);
  assert_eq!(second.asked(), 0);

  let cx = &mut DecodeCx::<Groto, _>::new_in(&context, &second);
  let twice = whole.merge_body(&mut Reader::new(&body), cx);
  let twice = twice.expect("two trades");
  assert_eq!(twice.names.len(), 6);
  assert!(core::ptr::eq(*twice.names.allocator(), &first));
  assert!(second.asked() > 0);
  drop(twice);
  assert!(first.is_even() && second.is_even());
}

/// What is copied out of an arena stays when the arena goes, and so does the input.
#[test]
fn out_of_the_frame() {
  let body = bytes(&trade());
  let another = Arena::new();
  let (in_the_heap, in_another) = {
    let (context, input, frame) = (Context::default(), body.clone(), Arena::new());
    let lent: TradeRef<'_, _> = decode_in(&input, &context, &frame).expect("a trade");
    let in_the_heap: Trade = lent
      .to_owned_shape(&mut DecodeCx::<Groto>::new(&context))
      .expect("a copy");
    let in_another: Trade<_> = lent
      .to_owned_shape(&mut DecodeCx::<Groto, _>::new_in(&context, &another))
      .expect("a copy");
    (in_the_heap, in_another)
  };
  assert_eq!(bytes(&in_the_heap), body);
  assert_eq!(bytes(&in_another), body);
}

/// A message that owns no memory has no parameter, and is read under every allocator. It asks none
/// of them.
#[test]
fn a_message_without_memory() {
  let body = bytes(&PRICE);
  let (context, arena, all) = (Context::default(), Arena::granting(0), PriceSelector::ALL);
  let price: Price = decode_in(&body, &context, &arena).expect("a price");
  let lent: PriceRef<'_> = decode_in(&body, &context, &arena).expect("a price");
  let part: PartialPrice = partial_decode_in(&body, &all, &context, &arena).expect("a part");
  let lent_part: PartialPriceRef<'_> =
    partial_decode_in(&body, &all, &context, &arena).expect("a part");
  let budget = &mut Budget::new_in(Limits::DEFAULT, &arena);
  let back = <Price as Complete<_>>::complete(part.clone(), budget).expect("a price");
  assert_eq!(arena.asked(), 0);
  for written in [&price as &dyn Written, &lent, &part, &lent_part, &back] {
    assert_eq!(
      written.encode(&mut [MaybeUninit::uninit(); 16], &context),
      body
    );
  }
}

/// Why something was refused. A write only says that there is no room, whatever the reason is.
#[derive(Debug, PartialEq)]
enum Refused {
  NoMemory,
  Otherwise,
}

impl From<DecodeError> for Refused {
  fn from(error: DecodeError) -> Self {
    match error.kind() {
      DecodeErrorKind::OutOfMemory => Self::NoMemory,
      _ => Self::Otherwise,
    }
  }
}

impl From<CompleteError> for Refused {
  fn from(error: CompleteError) -> Self {
    match error {
      CompleteError::OutOfMemory => Self::NoMemory,
      _ => Self::Otherwise,
    }
  }
}

impl From<EncodeError> for Refused {
  fn from(error: EncodeError) -> Self {
    match error {
      EncodeError::NoRoom(_) => Self::NoMemory,
      _ => Self::Otherwise,
    }
  }
}

impl From<AllocError> for Refused {
  fn from(_: AllocError) -> Self {
    Self::NoMemory
  }
}

/// Does `$go` with an allocator that grants its first `n` requests, for each `n` until that is
/// enough, and then `$is` says whether it made what it should. Before that it has to say each time
/// that there is no memory. The allocator is an arena, which gets everything back each time while
/// nobody asks the system's heap, and it is the default one, over a system's heap that grants so
/// many. Both refuse equally often, and this gives how often.
macro_rules! refusals {
  ($what:expr, |$alloc:ident| $go:expr, |$made:ident| $is:expr) => {{
    let no_memory = |made: Result<bool, Refused>, n| match made {
      Ok(is) => {
        assert!(is, "{}, granting {n}", $what);
        false
      }
      Err(refused) => {
        assert_eq!(refused, Refused::NoMemory, "{}, granting {n}", $what);
        true
      }
    };
    let of_an_arena = (0..)
      .take_while(|&n| {
        let arena = Arena::granting(n);
        let $alloc = &arena;
        let made = without_heap(|| -> Result<_, Refused> { Ok($go) });
        let refused = no_memory(made.map(|$made| $is), n);
        assert!(arena.is_even(), "{}, granting {n}", $what);
        refused
      })
      .count();
    let of_the_heap = (0..)
      .take_while(|&n| {
        let $alloc = Global;
        let (made, _) = heap_granting(n, || -> Result<_, Refused> { Ok($go) });
        no_memory(made.map(|$made| $is), n)
      })
      .count();
    assert!(of_an_arena > 0, "{} takes no memory", $what);
    assert_eq!(of_an_arena, of_the_heap, "{}", $what);
    of_an_arena
  }};
}

/// Each request of each way is refused once, and each time that is an answer.
#[test]
fn every_refusal() {
  let trade = trade();
  let body = &bytes(&trade)[..];
  let twice = &[body, body].concat()[..];
  let (context, merging) = (Context::default(), merging());
  let all = TradeSelector::ALL;
  let lists = TradeSelector::of(&[
    TradeIndex::Legs,
    TradeIndex::Sizes,
    TradeIndex::Names,
    TradeIndex::Rows,
  ]);
  let lent: TradeRef<'_> = decode(body, &context).expect("a trade");
  let doubled = {
    let cx = &mut DecodeCx::<Groto>::new(&merging);
    bytes(
      &trade
        .clone()
        .merge_body(&mut Reader::new(body), cx)
        .expect("two trades"),
    )
  };
  let doubled_lists = {
    let cx = &mut DecodeCx::<Groto>::new(&merging);
    bytes(&PartialTrade::partial_decode_body(&mut Reader::new(twice), &lists, cx).expect("lists"))
  };

  let requests = refusals!(
    "whole",
    |alloc| decode_in::<Trade<_>, _>(body, &context, alloc)?,
    |made| bytes(&made) == body
  );
  // Each of the four trades has a list of numbers, one of names, a name and a string of bytes. The
  // outer one has a note, a list of legs, one of rows, a row of numbers, and a box.
  assert_eq!(requests, 4 * 4 + 5);
  refusals!(
    "borrowed",
    |alloc| decode_in::<TradeRef<'_, _>, _>(body, &context, alloc)?,
    |made| bytes(&made) == body
  );
  refusals!(
    "in part",
    |alloc| partial_decode_in::<PartialTrade<_>, _, _>(body, &all, &context, alloc)?,
    |made| bytes(&made) == body
  );
  refusals!(
    "borrowed, in part",
    |alloc| partial_decode_in::<PartialTradeRef<'_, _>, _, _>(body, &all, &context, alloc)?,
    |made| bytes(&made) == body
  );
  refusals!(
    "a second body",
    |alloc| {
      let cx = &mut DecodeCx::<Groto, _>::new_in(&merging, alloc);
      let first = Trade::decode_body(&mut Reader::new(body), cx)?;
      first.merge_body(&mut Reader::new(body), cx)?
    },
    |made| bytes(&made) == doubled
  );
  refusals!(
    "two bodies in one, borrowed",
    |alloc| partial_decode_in::<PartialTradeRef<'_, _>, _, _>(twice, &lists, &merging, alloc)?,
    |made| bytes(&made) == doubled_lists
  );
  refusals!(
    "a copy",
    |alloc| {
      let cx = &mut DecodeCx::<Groto, _>::new_in(&context, alloc);
      IntoOwnedShape::<Groto, Trade<_>, _>::to_owned_shape(&lent, cx)?
    },
    |made| bytes(&made) == body
  );
  refusals!(
    "a part and back",
    |alloc| {
      let whole = decode_in::<Trade<_>, _>(body, &context, alloc)?;
      let budget = &mut Budget::new_in(Limits::DEFAULT, alloc);
      let part = Complete::into_partial(whole, budget)?;
      <Trade<_> as Complete<_>>::complete(part, budget)?
    },
    |made| bytes(&made) == body
  );
  refusals!(
    "a buffer",
    |alloc| {
      let mut buffer = Vec::new_in(alloc);
      append(&trade, &mut buffer, &context)?;
      append(&trade, &mut buffer, &context)?;
      buffer
    },
    |made| made.split_at(body.len()) == (body, body)
  );
  refusals!(
    "a buffer of packvec's",
    |alloc| {
      let mut buffer = BytesMut::new_in(alloc);
      append(&trade, &mut buffer, &context)?;
      buffer
    },
    |made| made.as_slice() == body
  );
  refusals!(
    "a selector and its report",
    |alloc| selector::decode_in::<TradeSelector<_>, _>(SEL_WITH_UNKNOWN, &context, alloc)?,
    |made| {
      let (sel, unknown) = made;
      let mut out = [MaybeUninit::uninit(); 32];
      selector::encode(&sel, &mut out).is_ok_and(|b| b == SEL_KNOWN)
        && unknown.as_bytes() == SEL_REPORT
    }
  );
  refusals!(
    "a selector setter",
    |alloc| {
      let mut sel = TradeSelector::none();
      let mut child = TradeSelector::none();
      child.insert(TradeIndex::Id);
      sel.set_legs_in(child, alloc)?;
      let mut inner = TradeSelector::none();
      let mut leaf = TradeSelector::none();
      leaf.insert(TradeIndex::Id);
      inner.set_legs_in(leaf, alloc)?;
      sel.set_parent_in(inner, alloc)?;
      sel.insert(TradeIndex::Id);
      sel.set_price_in(PriceSelector::of(&[PriceIndex::Amount]), alloc)?;
      sel
    },
    |made| {
      let mut out = [MaybeUninit::uninit(); 32];
      selector::encode(&made, &mut out).is_ok_and(|b| b == SEL_KNOWN)
    }
  );
  let (plain_sel, _) = selector::decode::<TradeSelector>(SEL_KNOWN, &context).expect("selector");
  refusals!(
    "a selector buffer",
    |alloc| {
      let mut buffer = Vec::new_in(alloc);
      selector::append(&plain_sel, &mut buffer)?;
      buffer
    },
    |made| made.as_slice() == SEL_KNOWN
  );
}

/// A value stored in one allocator, projected, partially decoded and narrowed through a selector
/// in another allocator (such as a call arena).
#[test]
fn a_selector_in_the_call() {
  let context = Context::default();
  let body = bytes(&trade());
  let (plain_sel, plain_unknown) =
    selector::decode::<TradeSelector>(SEL_WITH_UNKNOWN, &context).expect("selector");
  assert_eq!(plain_unknown.as_bytes(), SEL_REPORT);
  let expected = bytes(&Projection::new(&trade(), &plain_sel));

  // What a server keeps lies in one allocator (`Lane`), and the call's selector in its own arena.
  let lane = Lane::open();
  let stored: Trade<Lane> = decode_in(&body, &context, lane.clone()).expect("stored trade");
  let stored_part: PartialTrade<Lane> =
    partial_decode_in(&body, &TradeSelector::ALL, &context, lane.clone()).expect("stored part");
  let stored_ref: TradeRef<'_, Lane> =
    decode_in(&body, &context, lane.clone()).expect("stored ref");
  let stored_ref_part: PartialTradeRef<'_, Lane> =
    partial_decode_in(&body, &TradeSelector::ALL, &context, lane.clone()).expect("stored ref part");

  let (call, empty) = (Arena::new(), Arena::granting(0));
  let mut slot = vec![MaybeUninit::uninit(); body.len()];
  without_heap(|| {
    let (sel, unknown) =
      selector::decode_in::<TradeSelector<&Arena>, _>(SEL_WITH_UNKNOWN, &context, &call)
        .expect("call selector");
    assert_eq!(unknown.as_bytes(), SEL_REPORT);
    assert_eq!(
      sel.want_price(),
      Want::Part(&PriceSelector::of(&[PriceIndex::Amount]))
    );

    // Project every stored shape through the call's selector.
    assert_eq!(
      encode_in(&Projection::new(&stored, &sel), &mut slot, &context, &call).expect("room"),
      expected.as_slice()
    );
    assert_eq!(
      encode_in(
        &Projection::new(&stored_part, &sel),
        &mut slot,
        &context,
        &call,
      )
      .expect("room"),
      expected.as_slice()
    );
    assert_eq!(
      encode_in(
        &Projection::new(&stored_ref, &sel),
        &mut slot,
        &context,
        &call,
      )
      .expect("room"),
      expected.as_slice()
    );
    assert_eq!(
      encode_in(
        &Projection::new(&stored_ref_part, &sel),
        &mut slot,
        &context,
        &call,
      )
      .expect("room"),
      expected.as_slice()
    );

    // Partially decode into `Lane` through the call's selector (both owned and borrowed).
    let read_part: PartialTrade<Lane> =
      partial_decode_in(&body, &sel, &context, lane.clone()).expect("part");
    assert_eq!(
      encode_in(&read_part, &mut slot, &context, &call).expect("room"),
      expected.as_slice()
    );
    let read_lent: PartialTradeRef<'_, Lane> =
      partial_decode_in(&body, &sel, &context, lane.clone()).expect("lent part");
    assert_eq!(
      encode_in(&read_lent, &mut slot, &context, &call).expect("room"),
      expected.as_slice()
    );

    // Narrow stored parts from `Selector::ALL` (in `&call`) to `&sel` (in `&call`) without
    // allocating in either allocator.
    let all_in_call = <TradeSelector<&Arena> as Selector>::ALL;
    let before = call.asked();
    let narrowed_part = narrow(stored_part, &all_in_call, &sel).expect("narrowed");
    let narrowed_ref = narrow(stored_ref_part, &all_in_call, &sel).expect("narrowed ref");
    assert_eq!(call.asked(), before);
    assert_eq!(
      encode_in(&narrowed_part, &mut slot, &context, &call).expect("room"),
      expected.as_slice()
    );
    assert_eq!(
      encode_in(&narrowed_ref, &mut slot, &context, &call).expect("room"),
      expected.as_slice()
    );

    // `PriceSelector` stands in place and asks no allocator; a refused boxed setter leaves the
    // selector unchanged.
    assert_eq!(size_of::<PriceSelector>(), 1);
    assert_eq!(size_of::<InPlace<PriceSelector>>(), 1);
    let mut in_empty = TradeSelector::<&Arena>::none();
    in_empty
      .set_price_in(PriceSelector::of(&[PriceIndex::Amount]), &empty)
      .expect("in place");
    let before_refusal = in_empty.clone();
    assert_eq!(empty.asked(), 0);
    let mut leg_part = TradeSelector::<&Arena>::none();
    leg_part.insert(TradeIndex::Id);
    assert!(in_empty.set_legs_in(leg_part, &empty).is_err());
    assert_eq!(empty.asked(), 1);
    assert_eq!(in_empty, before_refusal);
  });
  assert!(call.asked() > 0 && call.is_even());
  assert!(empty.is_even());

  // `TradeSelector::ALL` infers `Global` without a type annotation, and `partial_decode_in` into
  // an arena takes it.
  let sel = TradeSelector::ALL;
  let stored_arena = Arena::new();
  {
    let owned: PartialTrade<&Arena> =
      partial_decode_in(&body, &sel, &context, &stored_arena).expect("owned part");
    let lent: PartialTradeRef<'_, &Arena> =
      partial_decode_in(&body, &sel, &context, &stored_arena).expect("lent part");
    assert_eq!(bytes(&owned), body);
    assert_eq!(bytes(&lent), body);
  }
  assert!(stored_arena.asked() > 0 && stored_arena.is_even());
}

/// An enum of a user's.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Side {
  Buy,
  Sell,
}

impl Enum for Side {
  type Repr = u32;
  const NAME: &'static str = "Side";

  fn number(self) -> u32 {
    self as u32
  }

  fn from_number(number: u32) -> Option<Self> {
    [Self::Buy, Self::Sell]
      .into_iter()
      .find(|side| *side as u32 == number)
  }
}
enum_leaf!(Side: Groto);

/// The bytes of a value under `M`, in `slot`.
fn written<'s, M: Wire<Groto>>(
  value: &(impl Encode<Groto, M> + ?Sized),
  slot: &'s mut [MaybeUninit<u8>],
) -> &'s [u8] {
  let context = Context::default();
  let mut sizes = SizeCx::new(&context);
  let len = value.encoded_len(&mut sizes);
  let mut cx = WriteCx::after(sizes).expect("few lengths");
  let mut out = Out::uninit(&mut slot[..len]);
  value.encode(&mut out, &mut cx).expect("room");
  cx.finish().expect("each length was used");
  out.finish()
}

/// Reads `$value`, which is written under `$marker`, as each of the types, and writes it again.
/// Those in the first brackets ask nobody for memory. Those in the second ones ask their allocator,
/// and each request is refused once.
macro_rules! read_under_an_allocator {
  ($($marker:ty, $value:expr => [$($none:ty),*] [$($some:ty),*];)*) => {$({
    let (mut slot, mut again) = ([MaybeUninit::uninit(); 256], [MaybeUninit::uninit(); 256]);
    let bytes = written::<$marker>(&$value, &mut slot);
    let context = Context::default();
    $({
      let arena = Arena::granting(0);
      let read = without_heap(|| {
        let cx = &mut DecodeCx::<Groto, _>::new_in(&context, &arena);
        <$none as Decode<'_, Groto, $marker, _>>::decode(&mut Reader::new(bytes), cx)
      });
      let value = read.expect(stringify!($none));
      assert_eq!(written::<$marker>(&value, &mut again), bytes, stringify!($none));
      assert_eq!(arena.asked(), 0, stringify!($none));
    })*
    $(refusals!(
      stringify!($some),
      |alloc| {
        let cx = &mut DecodeCx::<Groto, _>::new_in(&context, alloc);
        <$some as Decode<'_, Groto, $marker, _>>::decode(&mut Reader::new(bytes), cx)?
      },
      |made| written::<$marker>(&made, &mut again) == bytes
    );)*
  })*};
}

/// What the docs of the module `alloc` say is read under every allocator, and what is read under
/// its own.
#[test]
fn what_is_read_under_an_allocator() {
  type Number = SingleOf<u32>;
  type Packed = <u32 as Encodable<Groto>>::Element;
  let numbers = vec![1_u32, 2, 300, 4, 5];
  let nullable = vec![Some(1_u32), None, Some(300)];
  let entries = vec![("one", 1_u32), (LONG, 2)];
  read_under_an_allocator! {
    Number, 300_u32 => [u32, NonZeroU32] [Box<u32, _>, Box<NonZeroU32, _>];
    SingleOf<bool>, true => [bool] [];
    SingleOf<char>, 'x' => [char] [];
    SingleOf<f64>, 1.5 => [f64] [];
    SingleOf<Side>, Side::Sell => [Side] [Box<Side, _>];
    ScalarMarker<[u8; 16], Fixed128>, [7_u8; 16] => [[u8; 16]] [];
    SingleOf<Option<u32>>, Some(7_u32) => [Option<u32>] [Option<Box<u32, _>>];

    StringMarker, *LONG => [&str, Utf8Vec<U64, _>, Utf8VecMut<U64, _>]
      [Utf8Bytes<_>, Utf8BytesMut<_>, Utf8Vec<U0, _>, Box<&str, _>, Box<Utf8Bytes<_>, _>];
    BytesMarker, *LONG.as_bytes() => [&[u8], packvec::Vec<u8, U64, _>, packvec::VecMut<u8, U64, _>]
      [Vec<u8, _>, Bytes<_>, BytesMut<_>, packvec::Vec<u8, U0, _>, Box<&[u8], _>];

    ListMarker<Packed>, numbers => [Numbers<'_, u32, _>]
      [Vec<u32, _>, Vec<Box<u32, _>, _>, Box<Vec<u32, _>, _>, Box<Numbers<'_, u32, _>, _>];
    SetMarker<Packed>, numbers => [Numbers<'_, u32, _>] [Vec<u32, _>];
    SingleOf<Vec<Option<u32>>>, nullable => [Numbers<'_, Option<u32>, _>] [Vec<Option<u32>, _>];
    ListMarker<StringMarker>, vec![LONG, "short"] => [] [Vec<&str, _>, Vec<Utf8Bytes<_>, _>];
    MapMarker<StringMarker, Packed>, entries => []
      [Vec<(&str, u32), _>, Vec<(Utf8Bytes<_>, u32), _>, Vec<(&str, Box<u32, _>), _>];
  }
}

/// A box that comes again, as `ProtobufMerge` allows, stays the one that it was.
#[test]
fn a_box_that_comes_again() {
  let parent = empty().into_partial().expect("a part");
  let part = PartialTrade {
    parent: Some(Box::new(parent)),
    ..PartialTrade::default()
  };
  let body = bytes(&part).repeat(100);
  let (context, arena, all) = (merging(), Arena::new(), TradeSelector::ALL);
  let part: PartialTrade<_> = partial_decode_in(&body, &all, &context, &arena).expect("a part");
  assert_eq!(part.parent.and_then(|parent| parent.id), Some(7));
  assert_eq!(arena.asked(), 1);
  assert!(arena.is_even());
}

/// What `f` takes from the limit, of `memory` bytes, and what it takes from an arena. It can be
/// refused.
fn costs<T, E>(
  memory: usize,
  f: impl for<'x> FnOnce(&mut DecodeCx<'_, Groto, &'x Arena>) -> Result<T, E>,
) -> (usize, usize) {
  let (context, arena) = (within(memory), Arena::new());
  let mut cx = DecodeCx::new_in(&context, &arena);
  let _ = f(&mut cx);
  // Nobody says what is left. So this takes it, each power of two at most once.
  let left: usize = (0..usize::BITS)
    .rev()
    .map(|bit| 1 << bit)
    .filter(|&bytes| cx.budget().charge_elements(bytes, 1, 0).is_ok())
    .sum();
  (memory - left, arena.given())
}

/// An arena takes nothing back, so it gives more than the limit counts. How much more is said at
/// `Limits::with_element_memory`.
#[test]
fn what_an_arena_gives() {
  let all = TradeSelector::ALL;
  let read = |memory: usize, body: &[u8]| {
    costs(memory, |cx| {
      PartialTrade::partial_decode_body(&mut Reader::new(body), &all, cx).map(drop)
    })
  };

  // As much, for what comes in one record, and for a copy.
  let one_record_each = PartialTrade {
    note: Some(LONG.into()),
    sizes: Some(vec![7; 100]),
    raw: Some(Bytes::copy_from_slice(&[7; 100])),
    parent: Some(Box::default()),
    ..PartialTrade::default()
  };
  let (counted, given) = read(1 << 16, &bytes(&one_record_each));
  assert!(0 < given && given <= counted, "{given} for {counted}");
  let body = bytes(&trade());
  let lent: TradeRef<'_> = decode(&body, &Context::default()).expect("a trade");
  let (counted, given) = costs(1 << 16, |cx| {
    IntoOwnedShape::<Groto, Trade<_>, _>::to_owned_shape(&lent, cx).map(drop)
  });
  assert!(0 < given && given <= counted, "{given} for {counted}");

  // Less than three times as much, where a list comes one element at a time. It comes near to that
  // where the last room is as large as the limit still allows, which is one element more than the
  // one before.
  let name = size_of::<Option<Utf8Bytes<&Arena>>>();
  let names = PartialTrade {
    names: Some(vec![None; 100]),
    ..PartialTrade::default()
  };
  let names = bytes(&names);
  for count in (1..=100).step_by(STEP) {
    let (counted, given) = read(count * name, &names);
    assert_eq!(counted, count * name);
    assert!(given < 3 * counted, "{given} for {counted}");
  }
  let (counted, given) = read(65 * name, &names);
  assert_eq!(
    (counted, given),
    (65 * name, (4 + 8 + 16 + 32 + 64 + 65) * name)
  );

  // Less than four times as much, where lists are added to each other, for each of them was given
  // too. It comes near to that where each fills the room of those before it, and the last one goes
  // to the limit.
  let read_lists = |count: usize, lens: &[usize]| {
    let list = |&len| {
      bytes(&PartialTrade {
        sizes: Some(vec![7; len]),
        ..PartialTrade::default()
      })
    };
    let body: Vec<u8> = lens.iter().flat_map(list).collect();
    read(count * size_of::<u32>(), &body)
  };
  for count in (1..=130).step_by(STEP) {
    for lens in [
      &[4, 4, 8, 16, 32, 1, 1][..],
      &[1; 100],
      &[0, 3, 1, 4, 1, 5, 9, 2, 6, 5, 3, 5, 8, 9, 7, 9],
    ] {
      let (counted, given) = read_lists(count, lens);
      assert!(given == 0 || given < 4 * counted, "{given} for {counted}");
    }
  }
  let (counted, given) = read_lists(65, &[4, 4, 8, 16, 32, 1]);
  let rooms = 8 + 16 + 32 + 64 + 65;
  assert_eq!((counted, given), (65 * 4, (65 + rooms) * 4));
}

/// A value that goes to a part of itself, or back, takes a list of messages once more, and leaves a
/// list of numbers, a text and a string of bytes where they are.
#[test]
fn what_a_part_takes() {
  let whole = Trade {
    note: Some(LONG.into()),
    legs: vec![empty(); 3],
    sizes: vec![7; 100],
    raw: Bytes::copy_from_slice(&[7; 100]),
    ..empty()
  };
  let (body, context, arena) = (bytes(&whole), Context::default(), Arena::new());
  let whole: Trade<_> = decode_in(&body, &context, &arena).expect("a trade");
  let budget = &mut Budget::new_in(Limits::DEFAULT, &arena);
  let before = (arena.asked(), arena.given());
  let part = Complete::into_partial(whole, budget).expect("a part");
  let there = (arena.asked(), arena.given());
  let parts = 3 * size_of::<PartialTrade<&Arena>>();
  assert_eq!(there, (before.0 + 1, before.1 + parts));
  let whole: Trade<_> = Complete::complete(part, budget).expect("a trade");
  let wholes = 3 * size_of::<Trade<&Arena>>();
  assert_eq!(
    (arena.asked(), arena.given()),
    (there.0 + 1, there.1 + wholes)
  );
  assert_eq!(bytes(&whole), body);
}

/// Where the limit allows nothing it says so before anybody asks the allocator.
#[test]
fn the_limit_is_asked_first() {
  let (body, context, arena) = (bytes(&trade()), within(0), Arena::granting(0));
  let is_the_limit = |error: Option<DecodeError>, what: &dyn core::fmt::Debug| {
    let kind = error.map(|error| error.kind());
    assert_eq!(kind, Some(DecodeErrorKind::MemoryLimit), "{what:?}");
  };
  for (field, borrows) in [
    (TradeIndex::Note, true),
    (TradeIndex::Legs, false),
    (TradeIndex::Sizes, true),
    (TradeIndex::Names, false),
    (TradeIndex::Raw, true),
    (TradeIndex::Parent, false),
    (TradeIndex::Rows, false),
  ] {
    let sel = TradeSelector::of(&[field]);
    let part = partial_decode_in::<PartialTrade<_>, _, _>(&body, &sel, &context, &arena);
    is_the_limit(part.err(), &field);
    let lent = partial_decode_in::<PartialTradeRef<'_, _>, _, _>(&body, &sel, &context, &arena);
    if borrows {
      assert!(lent.is_ok(), "{field:?}");
    } else {
      is_the_limit(lent.err(), &field);
    }

    let lent: PartialTradeRef<'_> =
      partial_decode(&body, &sel, &Context::default()).expect("a part");
    let cx = &mut DecodeCx::<Groto, _>::new_in(&context, &arena);
    let copy: Result<PartialTrade<_>, _> = lent.to_owned_shape(cx);
    is_the_limit(copy.err(), &field);
  }
  assert_eq!(arena.asked(), 0);
}

/// Reads texts and strings of bytes of many lengths as a `T`, from `alloc`. What it takes, which
/// `given` says, the limit has allowed first. Nothing is taken for up to `inline` bytes, which
/// stand in the handle.
fn a_handle_pays<M, T, A>(alloc: &A, given: &dyn Fn() -> usize, inline: usize)
where
  M: Wire<Groto>,
  T: for<'de> Decode<'de, Groto, M, A>,
  A: Allocator + Clone,
{
  let mut slot = [MaybeUninit::uninit(); 256];
  for len in (0..=200).step_by(STEP) {
    let what = format!("{}, {len} bytes", core::any::type_name::<T>());
    // The two are the same on the wire.
    let bytes = written::<BytesMarker>(&[b'a'; 200][..len], &mut slot);
    let read = |context: &Context| {
      let before = given();
      let cx = &mut DecodeCx::new_in(context, alloc.clone());
      let refused = T::decode(&mut Reader::new(bytes), cx).err();
      (refused.map(|error| error.kind()), given() - before)
    };
    let (refused, taken) = read(&Context::default());
    assert_eq!(refused, None, "{what}");
    assert_eq!(taken == 0, len <= inline, "{what}");
    if taken > 0 {
      let limit = Some(DecodeErrorKind::MemoryLimit);
      assert_eq!(
        read(&within(taken - 1)),
        (limit, 0),
        "{what}: it takes {taken}"
      );
    }
    assert_eq!(
      read(&within(2 * taken)),
      (None, taken),
      "{what}: it takes {taken}"
    );
  }
}

/// A handle keeps its allocator beside its bytes, and the limit counts it, however large it is.
#[test]
fn what_a_handle_pays() {
  fn handles_pay<S: WritableSize<u8>, A: Allocator + Clone>(alloc: A, given: &dyn Fn() -> usize) {
    let inline = Utf8Vec::<S>::INLINE_CAPACITY;
    a_handle_pays::<StringMarker, Utf8Vec<S, A>, A>(&alloc, given, inline);
    a_handle_pays::<StringMarker, Utf8VecMut<S, A>, A>(&alloc, given, inline);
    a_handle_pays::<BytesMarker, packvec::Vec<u8, S, A>, A>(&alloc, given, inline);
    a_handle_pays::<BytesMarker, packvec::VecMut<u8, S, A>, A>(&alloc, given, inline);
  }
  fn each_budget<A: Allocator + Clone>(alloc: &A, given: &dyn Fn() -> usize) {
    handles_pay::<U0, A>(alloc.clone(), given);
    handles_pay::<U16, A>(alloc.clone(), given);
    handles_pay::<U24, A>(alloc.clone(), given);
    handles_pay::<U32, A>(alloc.clone(), given);
    handles_pay::<U64, A>(alloc.clone(), given);
  }
  let arena = Arena::with_room(1 << 24, usize::MAX);
  let given = || arena.given();
  each_budget(&Lane::open(), &Lane::given);
  each_budget(&&arena, &given);
  each_budget(&Wide(&arena, [0; 1]), &given);
  each_budget(&Wide(&arena, [0; 3]), &given);
}

/// A deterministic generator for random test messages.
struct Rng(u64);

impl Rng {
  fn next(&mut self) -> u64 {
    let mut x = self.0;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    self.0 = x;
    x
  }

  fn below(&mut self, bound: usize) -> usize {
    (self.next() as usize) % bound
  }
}

/// How many length-delimited containers `trade` writes.
fn containers(trade: &PartialTrade) -> usize {
  let mut count = 0;
  if trade.sizes.is_some() {
    count += 1;
  }
  if trade.price.is_some() {
    count += 1;
  }
  if let Some(rows) = &trade.rows {
    count += rows.len();
  }
  if let Some(parent) = &trade.parent {
    count += 1 + containers(parent);
  }
  if let Some(legs) = &trade.legs {
    for leg in legs {
      count += 1 + containers(leg);
    }
  }
  count
}

/// Builds a random partial trade that consumes up to `*left` containers, and at most `depth` levels
/// deep. At the root (`depth == 10`) it consumes all of `*left`.
fn random_trade(rng: &mut Rng, left: &mut usize, depth: usize) -> PartialTrade {
  let mut part = PartialTrade::default();
  if rng.below(2) == 0 {
    part.id = Some(rng.next() as u32);
  }
  // Occasionally put a long payload so enclosing container lengths cross 128 bytes.
  if rng.below(16) == 0 {
    let len = 128 + rng.below(64);
    part.raw = Some(Bytes::copy_from_slice(&[b'x'; 192][..len]));
  } else if rng.below(3) == 0 {
    let len = rng.below(12);
    part.raw = Some(Bytes::copy_from_slice(&[b'a'; 12][..len]));
  }
  if *left > 0 && rng.below(3) == 0 {
    *left -= 1;
    let count = rng.below(5);
    part.sizes = Some((0..count).map(|i| i as u32 + 1).collect());
  }
  if *left > 0 && rng.below(3) == 0 {
    *left -= 1;
    part.price = Some(PartialPrice {
      amount: Some(-7),
      scale: (rng.below(2) == 0).then_some(2),
    });
  }
  if *left > 0 && rng.below(3) == 0 {
    let take = (rng.below(6) + 1).min(*left);
    *left -= take;
    let rows = (0..take)
      .map(|_| (0..rng.below(4)).map(|i| i as u32).collect())
      .collect();
    part.rows = Some(rows);
  }
  if *left > 0 && depth > 0 && rng.below(3) == 0 {
    *left -= 1;
    let mut sub = if *left == 0 {
      0
    } else {
      rng.below((*left).min(12) + 1)
    };
    *left -= sub;
    let child = random_trade(rng, &mut sub, depth - 1);
    *left += sub;
    part.parent = Some(Box::new(child));
  }
  if *left > 0 && depth > 0 {
    let mut legs = Vec::new();
    while *left > 0 && (depth == 10 || rng.below(4) != 0) {
      *left -= 1;
      let mut sub = if *left == 0 {
        0
      } else {
        rng.below((*left).min(16) + 1)
      };
      *left -= sub;
      let leg = random_trade(rng, &mut sub, depth - 1);
      *left += sub;
      legs.push(leg);
    }
    if !legs.is_empty() {
      part.legs = Some(legs);
    }
  }
  part
}

/// 10,000 random messages with up to 200 containers: the bytes are the same under `Global`, under
/// an arena, and when the `n`-th request for the list of lengths is refused, for each `n`.
#[test]
fn a_list_that_ends() {
  // Under Miri fewer messages run so each target finishes in time.
  const MESSAGES: usize = if cfg!(miri) { 40 } else { 10_000 };
  const BOUNDARIES: [usize; 14] = [0, 1, 15, 16, 17, 18, 20, 21, 24, 25, 32, 33, 48, 200];

  let context = Context::default();
  let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
  let mut slot = Vec::<MaybeUninit<u8>>::new();
  let mut saw_refusal = false;

  for i in 0..MESSAGES {
    let target = BOUNDARIES.get(i).copied().unwrap_or_else(|| rng.below(201));
    let mut left = target;
    let message = random_trade(&mut rng, &mut left, 10);
    assert_eq!(left, 0);
    assert_eq!(containers(&message), target);

    let expected = to_vec(&message, &context).expect("encoded");
    let len = without_heap(|| encoded_len(&message, &context));
    assert_eq!(len, expected.len());
    if slot.len() < expected.len() {
      slot.resize(expected.len(), MaybeUninit::uninit());
    }

    let arena = Arena::with_room(1 << 13, usize::MAX);
    let same = without_heap(|| {
      let written = encode_in(&message, &mut slot, &context, &arena)?;
      Ok::<bool, EncodeError>(written == expected.as_slice())
    });
    assert_eq!(same, Ok(true), "case {i}");
    assert!(arena.is_even());
    assert!(
      arena.given() <= 16 * target.saturating_sub(16),
      "{} bytes for {target} containers",
      arena.given()
    );
    let requests = arena.asked();
    assert_eq!(requests > 0, target > 16);

    for n in 0..=requests {
      let room = if n == 0 { 64 } else { 1 << 13 };
      let limited = Arena::with_room(room, n);
      let same = without_heap(|| {
        let written = encode_in(&message, &mut slot, &context, &limited)?;
        Ok::<bool, EncodeError>(written == expected.as_slice())
      });
      assert_eq!(same, Ok(true), "case {i}, granting {n}");
      assert!(limited.is_even(), "case {i}, granting {n}");
      if n < requests {
        saw_refusal = true;
        // Once a length finds no room, the list ends and asks no more.
        assert_eq!(limited.asked(), n + 1, "case {i}, granting {n}");
      } else {
        assert_eq!(limited.asked(), requests, "case {i}, granting {n}");
      }
    }

    // Under `Global` too, refusing a length leaves the bytes the same.
    if i < 64 || i.is_multiple_of(32) {
      for n in 0..=requests {
        let (same, asked) = heap_granting(n, || {
          let written = encode(&message, &mut slot, &context)?;
          Ok::<bool, EncodeError>(written == expected.as_slice())
        });
        assert_eq!(same, Ok(true), "Global case {i}, granting {n}");
        if n < requests {
          assert_eq!(asked, n + 1, "Global case {i}, granting {n}");
        }
      }
    }

    // `encode_to_in` and `append_in` with both unlimited and refusing length allocators.
    if i < BOUNDARIES.len() || i.is_multiple_of(64) {
      let mut raw_out = vec![0_u8; expected.len() + 8];
      let zero = Arena::with_room(64, 0);
      let count = without_heap(|| {
        let mut out_slice = &mut raw_out[..];
        encode_to_in(&message, &mut out_slice, &context, &zero)
      });
      assert_eq!(count, Ok(expected.len()), "encode_to_in case {i}");
      assert_eq!(&raw_out[..expected.len()], expected.as_slice());
      assert!(zero.is_even());

      let buf_arena = Arena::with_room(expected.len().max(64) * 4 + 512, usize::MAX);
      let mut vec_buf = Vec::new_in(&buf_arena);
      let half = Arena::with_room(1 << 13, requests / 2);
      let appended = without_heap(|| append_in(&message, &mut vec_buf, &context, &half));
      assert_eq!(appended, Ok(()), "append_in Vec case {i}");
      assert_eq!(vec_buf.as_slice(), expected.as_slice());
      assert!(half.is_even());
      drop(vec_buf);
      assert!(buf_arena.is_even());

      let mut bytes_buf = BytesMut::new_in(&buf_arena);
      let zero = Arena::with_room(64, 0);
      let appended = without_heap(|| append_in(&message, &mut bytes_buf, &context, &zero));
      assert_eq!(appended, Ok(()), "append_in BytesMut case {i}");
      assert_eq!(bytes_buf.as_slice(), expected.as_slice());
      assert!(zero.is_even());
      drop(bytes_buf);
      assert!(buf_arena.is_even());
    }
  }
  assert!(saw_refusal);
}

#[cfg(any(target_has_atomic = "ptr", feature = "bytes_1"))]
#[derive(Clone, Copy)]
struct At<const N: u32>;

#[cfg(any(target_has_atomic = "ptr", feature = "bytes_1"))]
impl<const N: u32> From<At<N>> for u32 {
  fn from(_: At<N>) -> Self {
    N
  }
}

#[cfg(any(target_has_atomic = "ptr", feature = "bytes_1"))]
impl<const N: u32> grost_proto::selector::Place for At<N> {
  const PLACES: u32 = N + 1;
}

#[cfg(target_has_atomic = "ptr")]
#[test]
fn packvec_list_in_allocators() {
  use grost_proto::{
    codec::PartialDecode,
    groto::{
      field::{list_form, read_fields},
      stream::{StreamIds, list_len, write_list},
    },
    marker::NullMarker,
    shape::OwnedShape,
  };

  type PackedU32 = <u32 as Encodable<Groto>>::Element;
  type FixedU32 = ListMarker<PackedU32>;
  type NullU32 = ListMarker<NullMarker<PackedU32>>;
  type Texts = ListMarker<StringMarker>;

  let numbers = vec![1_u32, 2, 300, 4, 5];
  let nullable = vec![Some(1_u32), None, Some(300)];
  let mut num_slot = [MaybeUninit::uninit(); 256];
  let mut null_slot = [MaybeUninit::uninit(); 256];
  let mut text_slot = [MaybeUninit::uninit(); 256];
  let mut again = [MaybeUninit::uninit(); 256];
  let num_bytes = written::<FixedU32>(&numbers, &mut num_slot);
  let null_bytes = written::<NullU32>(&nullable, &mut null_slot);
  let text_bytes = written::<Texts>(&vec![LONG, "short"], &mut text_slot);
  let context = Context::default();

  // Room for the header is charged and asked for with the elements, once, and cloning asks nobody.
  let requests = refusals!(
    "packvec::Vec<u32, U32>",
    |alloc| {
      let cx = &mut DecodeCx::<Groto, _>::new_in(&context, alloc);
      let list = <packvec::Vec<u32, U32, _> as Decode<'_, Groto, FixedU32, _>>::decode(
        &mut Reader::new(num_bytes),
        cx,
      )?;
      let cloned = list.clone();
      drop(cloned);
      list
    },
    |made| written::<FixedU32>(&made, &mut again) == num_bytes
  );
  assert_eq!(requests, 1);

  let requests_two = refusals!(
    "packvec::Vec<u32, U16>",
    |alloc| {
      let cx = &mut DecodeCx::<Groto, _>::new_in(&context, alloc);
      let list = <packvec::Vec<u32, U16, _> as Decode<'_, Groto, FixedU32, _>>::decode(
        &mut Reader::new(num_bytes),
        cx,
      )?;
      let cloned = list.clone();
      drop(cloned);
      list
    },
    |made| written::<FixedU32>(&made, &mut again) == num_bytes
  );
  assert_eq!(requests_two, 1);

  refusals!(
    "packvec::Vec<Option<u32>, U32>",
    |alloc| {
      let cx = &mut DecodeCx::<Groto, _>::new_in(&context, alloc);
      <packvec::Vec<Option<u32>, U32, _> as Decode<'_, Groto, NullU32, _>>::decode(
        &mut Reader::new(null_bytes),
        cx,
      )?
    },
    |made| written::<NullU32>(&made, &mut again) == null_bytes
  );

  // `packvec::Vec<T, S, A>` requires `T: Send + Sync`, so `Utf8Bytes<A>` needs a `Send + Sync`
  // allocator (`Global` and `&Global`; `Arena` is single-threaded).
  for &(label, use_ref) in &[
    ("packvec::Vec<Utf8Bytes<Global>, U32>", false),
    ("packvec::Vec<Utf8Bytes<&Global>, U32>", true),
  ] {
    let requests = (0..)
      .take_while(|&n| {
        let checked = if use_ref {
          let (made, _) = heap_granting(n, || -> Result<_, Refused> {
            let cx = &mut DecodeCx::<Groto, _>::new_in(&context, &Global);
            Ok(
              <packvec::Vec<Utf8Bytes<&Global>, U32, &Global> as Decode<
                '_,
                Groto,
                Texts,
                &Global,
              >>::decode(&mut Reader::new(text_bytes), cx)?,
            )
          });
          made.map(|made| written::<Texts>(&made, &mut again) == text_bytes)
        } else {
          let (made, _) = heap_granting(n, || -> Result<_, Refused> {
            let cx = &mut DecodeCx::<Groto, _>::new_in(&context, Global);
            Ok(<packvec::Vec<Utf8Bytes<Global>, U32, Global> as Decode<
              '_,
              Groto,
              Texts,
              Global,
            >>::decode(&mut Reader::new(text_bytes), cx)?)
          });
          made.map(|made| written::<Texts>(&made, &mut again) == text_bytes)
        };
        match checked {
          Ok(is) => {
            assert!(is, "{label}, granting {n}");
            false
          }
          Err(refused) => {
            assert_eq!(refused, Refused::NoMemory, "{label}, granting {n}");
            true
          }
        }
      })
      .count();
    assert!(requests > 0, "{label} takes no memory");
  }

  // Zero-sized elements have no buffer tail, so `try_from_shared_vec` allocates the header block
  // itself; refusing that allocation returns `OutOfMemory` rather than aborting.
  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  struct Unit;
  impl Encode<Groto, SingleOf<u8>> for Unit {
    fn encoded_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize {
      <u8 as Encode<Groto, SingleOf<u8>>>::encoded_len(&0_u8, cx)
    }
    fn encode(&self, out: &mut Out<'_>, cx: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
      <u8 as Encode<Groto, SingleOf<u8>>>::encode(&0_u8, out, cx)
    }
  }
  impl<'de, A> Decode<'de, Groto, SingleOf<u8>, A> for Unit {
    fn decode(r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto, A>) -> Result<Self, DecodeError> {
      let _ = <u8 as Decode<'de, Groto, SingleOf<u8>, A>>::decode(r, cx)?;
      Ok(Self)
    }
  }
  type UnitList = ListMarker<SingleOf<u8>>;
  let mut unit_slot = [MaybeUninit::uninit(); 32];
  let unit_bytes = written::<UnitList>(&vec![Unit, Unit, Unit], &mut unit_slot);
  let unit_requests = refusals!(
    "packvec::Vec<Unit, U32>",
    |alloc| {
      let cx = &mut DecodeCx::<Groto, _>::new_in(&context, alloc);
      <packvec::Vec<Unit, U32, _> as Decode<'_, Groto, UnitList, _>>::decode(
        &mut Reader::new(unit_bytes),
        cx,
      )?
    },
    |made| made.len() == 3
  );
  assert_eq!(unit_requests, 1);

  // `merge`, `partial_merge`, streamed `Grow`, and cross-allocator `IntoOwnedShape`.
  let doubled_nums = [1_u32, 2, 300, 4, 5, 1, 2, 300, 4, 5];
  refusals!(
    "packvec::Vec merge",
    |alloc| {
      let cx = &mut DecodeCx::<Groto, _>::new_in(&context, alloc);
      let first = <packvec::Vec<u32, U32, _> as Decode<'_, Groto, FixedU32, _>>::decode(
        &mut Reader::new(num_bytes),
        cx,
      )?;
      <packvec::Vec<u32, U32, _> as Decode<'_, Groto, FixedU32, _>>::merge(
        first,
        &mut Reader::new(num_bytes),
        cx,
      )?
    },
    |made| made.as_slice() == doubled_nums
  );

  let ids = StreamIds::list::<SingleOf<u32>>(3);
  let streamed = {
    let mut sizes = SizeCx::new(&context);
    let len =
      list_len::<SingleOf<u32>, u32, _, _>(&ids, &numbers, &grost_proto::codec::Whole, &mut sizes);
    let mut out_bytes = vec![0_u8; len];
    let mut cx = WriteCx::after(sizes).expect("sizes");
    let mut out = Out::new(&mut out_bytes);
    write_list::<SingleOf<u32>, u32, _, _>(
      &ids,
      &numbers,
      &grost_proto::codec::Whole,
      &mut out,
      &mut cx,
    )
    .expect("write");
    cx.finish().expect("finish");
    assert_eq!(out.finish().len(), len);
    out_bytes
  };
  let merging = merging();
  let twice_streamed = [streamed.as_slice(), streamed.as_slice()].concat();
  refusals!(
    "packvec::Vec stream grow",
    |alloc| {
      let cx = &mut DecodeCx::<Groto, _>::new_in(&merging, alloc);
      let mut slot: Option<packvec::Vec<u32, U32, _>> = None;
      read_fields::<1, _, _>(
        &mut Reader::new(&twice_streamed),
        cx,
        |key| {
          list_form::<SingleOf<u32>>(key)
            .filter(|_| key.tag() == 3)
            .map(|form| (At::<0>, form))
        },
        |_, record| record.list::<FixedU32, SingleOf<u32>, _, _>(&ids, &mut slot),
      )?;
      slot.expect("streamed")
    },
    |made| made.as_slice() == doubled_nums
  );
  let packed_twice = [
    ids.packed().as_bytes(),
    num_bytes,
    ids.packed().as_bytes(),
    num_bytes,
  ]
  .concat();
  refusals!(
    "packvec::Vec packed join",
    |alloc| {
      let cx = &mut DecodeCx::<Groto, _>::new_in(&merging, alloc);
      let mut slot: Option<packvec::Vec<u32, U32, _>> = None;
      read_fields::<1, _, _>(
        &mut Reader::new(&packed_twice),
        cx,
        |key| {
          list_form::<SingleOf<u32>>(key)
            .filter(|_| key.tag() == 3)
            .map(|form| (At::<0>, form))
        },
        |_, record| record.list::<FixedU32, SingleOf<u32>, _, _>(&ids, &mut slot),
      )?;
      slot.expect("joined")
    },
    |made| made.as_slice() == doubled_nums
  );

  let source_arena = Arena::new();
  let lent_numbers = Numbers::from_slice(&numbers);
  let mut lent_texts: Vec<&str, &Arena> = Vec::new_in(&source_arena);
  lent_texts.push(LONG);
  lent_texts.push("short");
  refusals!(
    "packvec::Vec from Numbers",
    |alloc| {
      let cx = &mut DecodeCx::<Groto, _>::new_in(&context, alloc);
      IntoOwnedShape::<Groto, packvec::Vec<u32, U32, _>, _>::to_owned_shape(&lent_numbers, cx)?
    },
    |made| made.as_slice() == numbers.as_slice()
  );
  for &(label, use_ref) in &[
    ("packvec::Vec<Utf8Bytes<Global>> from Vec", false),
    ("packvec::Vec<Utf8Bytes<&Global>> from Vec", true),
  ] {
    let requests = (0..)
      .take_while(|&n| {
        let checked = if use_ref {
          let (made, _) = heap_granting(n, || -> Result<_, Refused> {
            let cx = &mut DecodeCx::<Groto, _>::new_in(&context, &Global);
            Ok(IntoOwnedShape::<
              Groto,
              packvec::Vec<Utf8Bytes<&Global>, U32, &Global>,
              &Global,
            >::to_owned_shape(&lent_texts, cx)?)
          });
          made.map(|made| written::<Texts>(&made, &mut again) == text_bytes)
        } else {
          let (made, _) = heap_granting(n, || -> Result<_, Refused> {
            let cx = &mut DecodeCx::<Groto, _>::new_in(&context, Global);
            Ok(IntoOwnedShape::<
              Groto,
              packvec::Vec<Utf8Bytes<Global>, U32, Global>,
              Global,
            >::to_owned_shape(&lent_texts, cx)?)
          });
          made.map(|made| written::<Texts>(&made, &mut again) == text_bytes)
        };
        match checked {
          Ok(is) => {
            assert!(is, "{label}, granting {n}");
            false
          }
          Err(refused) => {
            assert_eq!(refused, Refused::NoMemory, "{label}, granting {n}");
            true
          }
        }
      })
      .count();
    assert!(requests > 0, "{label} takes no memory");
  }

  // `Budget` refuses `MemoryLimit` before asking the allocator, and `without_heap` passes.
  let arena = Arena::new();
  let before = arena.given();
  let taken = {
    let cx = &mut DecodeCx::<Groto, _>::new_in(&context, &arena);
    let list = <packvec::Vec<u32, U32, _> as Decode<'_, Groto, FixedU32, _>>::decode(
      &mut Reader::new(num_bytes),
      cx,
    )
    .expect("decoded");
    assert_eq!(list.as_slice(), numbers.as_slice());
    arena.given() - before
  };
  assert!(taken > numbers.len() * size_of::<u32>());
  let empty_arena = Arena::granting(0);
  let refused = <packvec::Vec<u32, U32, _> as Decode<'_, Groto, FixedU32, _>>::decode(
    &mut Reader::new(num_bytes),
    &mut DecodeCx::new_in(&within(taken - 1), &empty_arena),
  )
  .err();
  assert_eq!(
    refused.map(|error| error.kind()),
    Some(DecodeErrorKind::MemoryLimit)
  );
  assert_eq!(empty_arena.asked(), 0);

  // Leaf `OwnedShape`, `Complete`, `Keep`, and `PartialDecode` ask no global heap.
  let lane = Lane::open();
  without_heap(|| {
    let cx = &mut DecodeCx::<Groto, _>::new_in(&context, lane.clone());
    let mut part: <packvec::Vec<u32, U32, Lane> as OwnedShape>::Partial =
      <packvec::Vec<u32, U32, Lane> as PartialDecode<'_, Groto, FixedU32, _>>::partial_decode(
        &mut Reader::new(num_bytes),
        &(),
        cx,
      )
      .expect("part");
    part.keep(&()).expect("keep");
    let budget = &mut Budget::new_in(Limits::DEFAULT, lane.clone());
    let whole: packvec::Vec<u32, U32, Lane> = Complete::complete(part, budget).expect("whole");
    let back = Complete::into_partial(whole, budget).expect("back");
    assert_eq!(back.as_slice(), numbers.as_slice());
  });
  drop(lent_texts);
  assert!(source_arena.is_even() && arena.is_even());
}

#[cfg(feature = "bytes_1")]
#[test]
fn bytes_crate_under_global_refusals() {
  use bytes_1::Bytes as ByteBuf;
  use grost_proto::groto::{
    encoding::Fixed8,
    field::{list_form, read_fields},
    stream::{StreamIds, list_len, write_list},
  };

  type FixedU8 = ListMarker<ScalarMarker<u8, Fixed8>>;

  let payload = [7_u8; 64];
  let list_payload = [1_u8, 2, 3, 4, 5];
  let mut bytes_slot = [MaybeUninit::uninit(); 128];
  let mut list_slot = [MaybeUninit::uninit(); 64];
  let wire_bytes = written::<BytesMarker>(&payload[..], &mut bytes_slot);
  let wire_list = written::<FixedU8>(&list_payload[..], &mut list_slot);
  let context = Context::default();

  macro_rules! global_refusals {
    ($what:expr, $go:expr, |$made:ident| $is:expr) => {{
      let count = (0..)
        .take_while(|&n| {
          let (made, _) = heap_granting(n, || -> Result<_, Refused> { Ok($go) });
          match made.map(|$made| $is) {
            Ok(is) => {
              assert!(is, "{}, granting {n}", $what);
              false
            }
            Err(refused) => {
              assert_eq!(refused, Refused::NoMemory, "{}, granting {n}", $what);
              true
            }
          }
        })
        .count();
      assert!(count > 0, "{} takes no memory", $what);
      count
    }};
  }

  // `BytesMarker` decode: exactly 1 allocation, no `Box::new(Shared)` abort.
  let requests = global_refusals!(
    "bytes::Bytes as BytesMarker",
    <ByteBuf as Decode<'_, Groto, BytesMarker>>::decode(
      &mut Reader::new(wire_bytes),
      &mut DecodeCx::new(&context),
    )?,
    |made| made.as_ref() == payload
  );
  assert_eq!(requests, 1);

  // `ListMarker` decode and merge.
  let requests = global_refusals!(
    "bytes::Bytes as ListMarker",
    <ByteBuf as Decode<'_, Groto, FixedU8>>::decode(
      &mut Reader::new(wire_list),
      &mut DecodeCx::new(&context),
    )?,
    |made| made.as_ref() == list_payload
  );
  assert_eq!(requests, 1);

  global_refusals!(
    "bytes::Bytes list merge",
    {
      let cx = &mut DecodeCx::new(&context);
      let first = <ByteBuf as Decode<'_, Groto, FixedU8>>::decode(&mut Reader::new(wire_list), cx)?;
      <ByteBuf as Decode<'_, Groto, FixedU8>>::merge(first, &mut Reader::new(wire_list), cx)?
    },
    |made| made.as_ref() == [1, 2, 3, 4, 5, 1, 2, 3, 4, 5]
  );

  // Streamed `Grow::grow` and `Grow::join`.
  let ids = StreamIds::list::<SingleOf<u8>>(3);
  let streamed = {
    let mut sizes = SizeCx::new(&context);
    let len = list_len::<SingleOf<u8>, u8, _, _>(
      &ids,
      &list_payload[..],
      &grost_proto::codec::Whole,
      &mut sizes,
    );
    let mut out_bytes = vec![0_u8; len];
    let mut cx = WriteCx::after(sizes).expect("sizes");
    let mut out = Out::new(&mut out_bytes);
    write_list::<SingleOf<u8>, u8, _, _>(
      &ids,
      &list_payload[..],
      &grost_proto::codec::Whole,
      &mut out,
      &mut cx,
    )
    .expect("write");
    cx.finish().expect("finish");
    assert_eq!(out.finish().len(), len);
    out_bytes
  };
  let merging = merging();
  let twice = [streamed.as_slice(), streamed.as_slice()].concat();
  global_refusals!(
    "bytes::Bytes stream grow",
    {
      let cx = &mut DecodeCx::new(&merging);
      let mut slot: Option<ByteBuf> = None;
      read_fields::<1, _, _>(
        &mut Reader::new(&twice),
        cx,
        |key| {
          list_form::<SingleOf<u8>>(key)
            .filter(|_| key.tag() == 3)
            .map(|form| (At::<0>, form))
        },
        |_, record| record.list::<FixedU8, SingleOf<u8>, _, _>(&ids, &mut slot),
      )?;
      slot.expect("streamed")
    },
    |made| made.as_ref() == [1, 2, 3, 4, 5, 1, 2, 3, 4, 5]
  );
  let packed_twice = [
    ids.packed().as_bytes(),
    wire_list,
    ids.packed().as_bytes(),
    wire_list,
  ]
  .concat();
  global_refusals!(
    "bytes::Bytes packed join",
    {
      let cx = &mut DecodeCx::new(&merging);
      let mut slot: Option<ByteBuf> = None;
      read_fields::<1, _, _>(
        &mut Reader::new(&packed_twice),
        cx,
        |key| {
          list_form::<SingleOf<u8>>(key)
            .filter(|_| key.tag() == 3)
            .map(|form| (At::<0>, form))
        },
        |_, record| record.list::<FixedU8, SingleOf<u8>, _, _>(&ids, &mut slot),
      )?;
      slot.expect("joined")
    },
    |made| made.as_ref() == [1, 2, 3, 4, 5, 1, 2, 3, 4, 5]
  );

  // `IntoOwnedShape` from `&[u8]`, `Numbers<'_, u8>`, and an arena `Vec<u8, &Arena>`.
  let arena = Arena::new();
  let mut in_arena: Vec<u8, &Arena> = Vec::new_in(&arena);
  in_arena.extend_from_slice(&list_payload);
  let view = Numbers::from_slice(&list_payload);
  global_refusals!(
    "bytes::Bytes from &[u8]",
    IntoOwnedShape::<Groto, ByteBuf>::to_owned_shape(&&payload[..], &mut DecodeCx::new(&context),)?,
    |made| made.as_ref() == payload
  );
  global_refusals!(
    "bytes::Bytes from Numbers",
    IntoOwnedShape::<Groto, ByteBuf>::to_owned_shape(&view, &mut DecodeCx::new(&context))?,
    |made| made.as_ref() == list_payload
  );
  global_refusals!(
    "bytes::Bytes from arena Vec",
    IntoOwnedShape::<Groto, ByteBuf>::to_owned_shape(&in_arena, &mut DecodeCx::new(&context))?,
    |made| made.as_ref() == list_payload
  );
  drop(in_arena);
  assert!(arena.is_even());

  // `MemoryLimit` refuses before asking `Global`.
  let (refused, asked) = heap_granting(0, || {
    <ByteBuf as Decode<'_, Groto, BytesMarker>>::decode(
      &mut Reader::new(wire_bytes),
      &mut DecodeCx::new(&within(payload.len() - 1)),
    )
  });
  assert_eq!(
    refused.err().map(|error| error.kind()),
    Some(DecodeErrorKind::MemoryLimit)
  );
  assert_eq!(asked, 0);
}

#[cfg(feature = "cower_0_1")]
#[test]
fn cower_under_policy_allocator() {
  use core::marker::PhantomData;
  use cower_0_1::{Cow as CowerCow, CowRepr, ToOwned as CowerToOwned};

  struct PackedPolicy<A>(PhantomData<A>);
  impl<A: Allocator> CowerToOwned<PackedPolicy<A>> for str {
    type Owned = Utf8Bytes<A>;
    type Storage<'a> = CowRepr<'a, Self, PackedPolicy<A>>;
  }
  impl<A: Allocator> CowerToOwned<PackedPolicy<A>> for [u8] {
    type Owned = Bytes<A>;
    type Storage<'a> = CowRepr<'a, Self, PackedPolicy<A>>;
  }

  let mut text_slot = [MaybeUninit::uninit(); 128];
  let mut bytes_slot = [MaybeUninit::uninit(); 128];
  let text_wire = written::<StringMarker>(LONG, &mut text_slot);
  let bytes_wire = written::<BytesMarker>(LONG.as_bytes(), &mut bytes_slot);
  let context = Context::default();

  // Policy owning `packvec` handles reads under that handle's allocator with zero global heap use.
  refusals!(
    "cower::Cow<str, PackedPolicy>",
    |alloc| {
      let cx = &mut DecodeCx::<Groto, _>::new_in(&context, alloc);
      <CowerCow<'static, str, PackedPolicy<_>> as Decode<'_, Groto, StringMarker, _>>::decode(
        &mut Reader::new(text_wire),
        cx,
      )?
    },
    |made| made.is_owned() && made.as_ref() == LONG
  );
  refusals!(
    "cower::Cow<[u8], PackedPolicy>",
    |alloc| {
      let cx = &mut DecodeCx::<Groto, _>::new_in(&context, alloc);
      <CowerCow<'static, [u8], PackedPolicy<_>> as Decode<'_, Groto, BytesMarker, _>>::decode(
        &mut Reader::new(bytes_wire),
        cx,
      )?
    },
    |made| made.is_owned() && made.as_ref() == LONG.as_bytes()
  );
  refusals!(
    "cower::Cow<str, PackedPolicy> copy",
    |alloc| {
      let cx = &mut DecodeCx::<Groto, _>::new_in(&context, alloc);
      IntoOwnedShape::<Groto, CowerCow<'static, str, PackedPolicy<_>>, _>::to_owned_shape(
        &LONG, cx,
      )?
    },
    |made| made.is_owned() && made.as_ref() == LONG
  );
  refusals!(
    "cower::Cow<[u8], PackedPolicy> copy",
    |alloc| {
      let cx = &mut DecodeCx::<Groto, _>::new_in(&context, alloc);
      IntoOwnedShape::<Groto, CowerCow<'static, [u8], PackedPolicy<_>>, _>::to_owned_shape(
        &LONG.as_bytes(),
        cx,
      )?
    },
    |made| made.is_owned() && made.as_ref() == LONG.as_bytes()
  );

  // Default policy (`String` / `Vec<u8>`) reads under `Global` and answers `OutOfMemory`.
  for n in 0..=1 {
    let (made, _) = heap_granting(n, || {
      <CowerCow<'static, str> as Decode<'_, Groto, StringMarker>>::decode(
        &mut Reader::new(text_wire),
        &mut DecodeCx::new(&context),
      )
    });
    if n == 0 {
      assert_eq!(
        made.err().map(|error| error.kind()),
        Some(DecodeErrorKind::OutOfMemory)
      );
    } else {
      let value = made.expect("decoded");
      assert!(value.is_owned() && value.as_ref() == LONG);
    }

    let (made, _) = heap_granting(n, || {
      <CowerCow<'static, [u8]> as Decode<'_, Groto, BytesMarker>>::decode(
        &mut Reader::new(bytes_wire),
        &mut DecodeCx::new(&context),
      )
    });
    if n == 0 {
      assert_eq!(
        made.err().map(|error| error.kind()),
        Some(DecodeErrorKind::OutOfMemory)
      );
    } else {
      let value = made.expect("decoded");
      assert!(value.is_owned() && value.as_ref() == LONG.as_bytes());
    }
  }
}

/// Decoding a `packvec::Vec<T, S, A>` list makes exactly one allocation request across element
/// alignments and lengths, guarding the `header_room` tail-capacity estimate against private
/// header growth in newer `packvec` releases.
#[cfg(target_has_atomic = "ptr")]
#[test]
fn packvec_header_room_one_request_per_alignment() {
  #[repr(C)]
  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  struct Odd3([u8; 3]);

  #[repr(C, align(8))]
  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  struct Align8(u8);

  #[repr(C, align(16))]
  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  struct Align16(u8);

  #[repr(C, align(32))]
  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  struct Align32(u8);

  macro_rules! byte_element {
    ($ty:ty, |$v:ident| $to:expr, |$b:ident| $from:expr) => {
      impl Encode<Groto, SingleOf<u8>> for $ty {
        fn encoded_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize {
          let $v = self;
          let byte: u8 = $to;
          <u8 as Encode<Groto, SingleOf<u8>>>::encoded_len(&byte, cx)
        }

        fn encode(
          &self,
          out: &mut Out<'_>,
          cx: &mut WriteCx<'_, Groto>,
        ) -> Result<(), EncodeError> {
          let $v = self;
          let byte: u8 = $to;
          <u8 as Encode<Groto, SingleOf<u8>>>::encode(&byte, out, cx)
        }
      }

      impl<'de, A> Decode<'de, Groto, SingleOf<u8>, A> for $ty {
        fn decode(
          r: &mut Reader<'de>,
          cx: &mut DecodeCx<'_, Groto, A>,
        ) -> Result<Self, DecodeError> {
          let $b = <u8 as Decode<'de, Groto, SingleOf<u8>, A>>::decode(r, cx)?;
          Ok($from)
        }
      }
    };
  }

  byte_element!(Odd3, |v| v.0[0], |b| Odd3([
    b,
    b.wrapping_add(1),
    b.wrapping_add(2)
  ]));
  byte_element!(Align8, |v| v.0, |b| Align8(b));
  byte_element!(Align16, |v| v.0, |b| Align16(b));
  byte_element!(Align32, |v| v.0, |b| Align32(b));

  const {
    assert!(align_of::<u8>() == 1 && size_of::<u8>() == 1);
    assert!(align_of::<Odd3>() == 1 && size_of::<Odd3>() == 3);
    assert!(align_of::<u16>() == 2 && size_of::<u16>() == 2);
    assert!(align_of::<u32>() == 4 && size_of::<u32>() == 4);
    assert!(align_of::<Align8>() == 8);
    assert!(align_of::<Align16>() == 16);
    assert!(align_of::<Align32>() == 32);
  }

  fn check_one<T, M, S>(sample: T)
  where
    T: Copy + core::fmt::Debug + PartialEq + Send + Sync + Encode<Groto, M>,
    T: for<'de> Decode<'de, Groto, M, Global>,
    T: for<'de, 'a> Decode<'de, Groto, M, &'a Arena>,
    T: for<'de, 'a> Decode<'de, Groto, M, Wide<'a, 3>>,
    M: Wire<Groto>,
    S: packvec::InlineSize,
  {
    let context = Context::default();
    let lengths: &[usize] = if cfg!(miri) {
      &[1, 2, 3, 5, 7, 16]
    } else {
      &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17]
    };
    let mut slot = [MaybeUninit::uninit(); 512];
    for &len in lengths {
      let expected = vec![sample; len];
      let wire = written::<ListMarker<M>>(&expected, &mut slot);

      let arena = Arena::granting(1);
      without_heap(|| {
        let cx = &mut DecodeCx::<Groto, _>::new_in(&context, &arena);
        let list = <packvec::Vec<T, S, &Arena> as Decode<'_, Groto, ListMarker<M>, _>>::decode(
          &mut Reader::new(wire),
          cx,
        )
        .expect("one request in &Arena");
        assert_eq!(list.as_slice(), expected.as_slice());
        let cloned = list.clone();
        drop(cloned);
        drop(list);
      });
      assert_eq!(arena.asked(), 1);
      assert!(arena.is_even());

      let wide_arena = Arena::granting(1);
      without_heap(|| {
        let cx = &mut DecodeCx::<Groto, _>::new_in(&context, Wide(&wide_arena, [0; 3]));
        let list =
          <packvec::Vec<T, S, Wide<'_, 3>> as Decode<'_, Groto, ListMarker<M>, _>>::decode(
            &mut Reader::new(wire),
            cx,
          )
          .expect("one request in Wide");
        assert_eq!(list.as_slice(), expected.as_slice());
        let cloned = list.clone();
        drop(cloned);
        drop(list);
      });
      assert_eq!(wide_arena.asked(), 1);
      assert!(wide_arena.is_even());

      let (made, asked) = heap_granting(1, || {
        <packvec::Vec<T, S> as Decode<'_, Groto, ListMarker<M>>>::decode(
          &mut Reader::new(wire),
          &mut DecodeCx::new(&context),
        )
      });
      let list = made.expect("one request in Global");
      assert_eq!(asked, 1);
      assert_eq!(list.as_slice(), expected.as_slice());
    }
  }

  macro_rules! check_type {
    ($ty:ty, $marker:ty, $sample:expr) => {
      check_one::<$ty, $marker, U32>($sample);
      check_one::<$ty, $marker, U16>($sample);
    };
  }

  check_type!(u8, <u8 as Encodable<Groto>>::Element, 7_u8);
  check_type!(Odd3, SingleOf<u8>, Odd3([7, 8, 9]));
  check_type!(u16, <u16 as Encodable<Groto>>::Element, 7_u16);
  check_type!(u32, <u32 as Encodable<Groto>>::Element, 7_u32);
  check_type!(u64, <u64 as Encodable<Groto>>::Element, 7_u64);
  check_type!(Align8, SingleOf<u8>, Align8(7));
  check_type!(Align16, SingleOf<u8>, Align16(7));
  check_type!(Align32, SingleOf<u8>, Align32(7));
}

/// New containers: core-only types allocate nothing under any allocator; `Box<[T], A>` lives in
/// its arena and refuses every `n`-th allocation cleanly; fallible `Global` containers answer
/// `OutOfMemory` on every `n`-th refusal.
#[test]
fn new_containers_in_arena_and_oom_sweeps() {
  use grost_proto::groto::encoding::Fixed32;

  type U32List = ListMarker<ScalarMarker<u32, Fixed32>>;
  type StrList = ListMarker<StringMarker>;

  let context = Context::default();
  let mut slot = [MaybeUninit::uninit(); 512];

  // Zero-allocation types under `&Arena` with 0 grants and no Global heap access.
  let u32_four = written::<U32List>(&[1_u32, 2, 3, 4], &mut slot).to_vec();
  let bytes_four = written::<BytesMarker>(b"abcd", &mut slot).to_vec();
  let empty_arena = Arena::granting(0);
  without_heap(|| {
    let cx = &mut DecodeCx::<Groto, _>::new_in(&context, &empty_arena);
    let arr = <[u32; 4] as Decode<'_, Groto, U32List, _>>::decode(&mut Reader::new(&u32_four), cx)
      .expect("[u32; 4]");
    assert_eq!(arr, [1, 2, 3, 4]);
    let raw =
      <[u8; 4] as Decode<'_, Groto, BytesMarker, _>>::decode(&mut Reader::new(&bytes_four), cx)
        .expect("[u8; 4]");
    assert_eq!(raw, *b"abcd");

    #[cfg(feature = "arrayvec_0_7")]
    {
      use arrayvec_0_7::ArrayVec;

      let av = <ArrayVec<u32, 4> as Decode<'_, Groto, U32List, _>>::decode(
        &mut Reader::new(&u32_four),
        cx,
      )
      .expect("ArrayVec<u32, 4>");
      assert_eq!(av.as_slice(), &[1, 2, 3, 4]);
      let avb = <ArrayVec<u8, 4> as Decode<'_, Groto, BytesMarker, _>>::decode(
        &mut Reader::new(&bytes_four),
        cx,
      )
      .expect("ArrayVec<u8, 4>");
      assert_eq!(avb.as_slice(), b"abcd");
    }

    #[cfg(feature = "half_2")]
    {
      use half_2::f16;

      let h =
        <f16 as Decode<'_, Groto, SingleOf<f16>, _>>::decode(&mut Reader::new(&[0x80, 0x7c]), cx)
          .expect("f16");
      assert_eq!(h.to_bits(), f16::from_f32(1.5).to_bits());
    }

    #[cfg(feature = "uuid_1")]
    {
      use uuid_1::Uuid;

      let raw_uuid = [
        0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee,
        0xff,
      ];
      let u =
        <Uuid as Decode<'_, Groto, SingleOf<Uuid>, _>>::decode(&mut Reader::new(&raw_uuid), cx)
          .expect("Uuid");
      assert_eq!(u, Uuid::from_bytes(raw_uuid));
    }
  });
  assert_eq!(empty_arena.asked(), 0);

  // `Box<[T], &Arena>`: decode, merge, bytes, cross-allocator copy, and n-th refusal sweep.
  let strings_wire = written::<StrList>(&[LONG, LONG, LONG], &mut slot).to_vec();
  let bytes_long = written::<BytesMarker>(LONG.as_bytes(), &mut slot).to_vec();
  let arena = Arena::new();
  without_heap(|| {
    let cx = &mut DecodeCx::<Groto, _>::new_in(&context, &arena);
    let boxed = <Box<[Utf8Bytes<&Arena>], &Arena> as Decode<'_, Groto, StrList, _>>::decode(
      &mut Reader::new(&strings_wire),
      cx,
    )
    .expect("Box<[Utf8Bytes], &Arena>");
    assert_eq!(boxed.len(), 3);
    assert!(boxed.iter().all(|s| s.as_str() == LONG));

    let merged = <Box<[Utf8Bytes<&Arena>], &Arena> as Decode<'_, Groto, StrList, _>>::merge(
      boxed,
      &mut Reader::new(&strings_wire),
      cx,
    )
    .expect("merged Box<[Utf8Bytes], &Arena>");
    assert_eq!(merged.len(), 6);

    let boxed_bytes = <Box<[u8], &Arena> as Decode<'_, Groto, BytesMarker, _>>::decode(
      &mut Reader::new(&bytes_long),
      cx,
    )
    .expect("Box<[u8], &Arena>");
    assert_eq!(boxed_bytes.as_ref(), LONG.as_bytes());
  });
  assert!(arena.asked() > 0 && arena.is_even());

  // Sweep every n-th refusal for `Box<[Utf8Bytes<&Arena>], &Arena>` decode and merge.
  let total_box = {
    let probe = Arena::new();
    without_heap(|| {
      let cx = &mut DecodeCx::<Groto, _>::new_in(&context, &probe);
      let first = <Box<[Utf8Bytes<&Arena>], &Arena> as Decode<'_, Groto, StrList, _>>::decode(
        &mut Reader::new(&strings_wire),
        cx,
      )
      .expect("probe decode");
      let _ = <Box<[Utf8Bytes<&Arena>], &Arena> as Decode<'_, Groto, StrList, _>>::merge(
        first,
        &mut Reader::new(&strings_wire),
        cx,
      )
      .expect("probe merge");
    });
    assert!(probe.is_even());
    probe.asked()
  };
  for grants in 0..total_box {
    let a = Arena::granting(grants);
    let err = without_heap(|| {
      let cx = &mut DecodeCx::<Groto, _>::new_in(&context, &a);
      let first = <Box<[Utf8Bytes<&Arena>], &Arena> as Decode<'_, Groto, StrList, _>>::decode(
        &mut Reader::new(&strings_wire),
        cx,
      )?;
      <Box<[Utf8Bytes<&Arena>], &Arena> as Decode<'_, Groto, StrList, _>>::merge(
        first,
        &mut Reader::new(&strings_wire),
        cx,
      )
    })
    .unwrap_err();
    assert_eq!(err.kind(), DecodeErrorKind::OutOfMemory);
    assert!(a.is_even());
  }

  // Helper to sweep every n-th Global heap refusal until success.
  fn sweep_global<T>(mut op: impl FnMut() -> Result<T, DecodeError>) -> T {
    for grants in 0..256 {
      let (res, _) = heap_granting(grants, &mut op);
      match res {
        Ok(value) => return value,
        Err(err) => assert_eq!(
          err.kind(),
          DecodeErrorKind::OutOfMemory,
          "grant {grants} returned {err:?}"
        ),
      }
    }
    panic!("operation needed more than 256 allocations");
  }

  // Fallible `Global` OOM sweep for `Box<[String]>` (available in every heap build).
  let boxed_global = sweep_global(|| {
    let mut cx = DecodeCx::new(&context);
    let first = <Box<[String]> as Decode<'_, Groto, StrList>>::decode(
      &mut Reader::new(&strings_wire),
      &mut cx,
    )?;
    <Box<[String]> as Decode<'_, Groto, StrList>>::merge(
      first,
      &mut Reader::new(&strings_wire),
      &mut cx,
    )
  });
  assert_eq!(boxed_global.len(), 6);

  // Fallible `Global` OOM sweeps: `HashMap`, `HashSet`.
  #[cfg(feature = "std")]
  {
    use std::collections::{HashMap, HashSet};

    type StrU32Map = MapMarker<StringMarker, ScalarMarker<u32, Fixed32>>;
    type StrSet = SetMarker<StringMarker>;

    let map_entries = vec![
      (String::from("k1_long_key_for_heap"), 1_u32),
      (String::from("k2_long_key_for_heap"), 2),
      (String::from("k3_long_key_for_heap"), 3),
    ];
    let map_wire = written::<StrU32Map>(&map_entries, &mut slot).to_vec();
    let map_entries2 = vec![(String::from("k4_long_key_for_heap"), 4_u32)];
    let map_wire2 = written::<StrU32Map>(&map_entries2, &mut slot).to_vec();

    let hmap = sweep_global(|| {
      let mut cx = DecodeCx::new(&context);
      let m = <HashMap<String, u32> as Decode<'_, Groto, StrU32Map>>::decode(
        &mut Reader::new(&map_wire),
        &mut cx,
      )?;
      <HashMap<String, u32> as Decode<'_, Groto, StrU32Map>>::merge(
        m,
        &mut Reader::new(&map_wire2),
        &mut cx,
      )
    });
    assert_eq!(hmap.len(), 4);

    let set_items = vec![
      String::from("s1_long_elem"),
      String::from("s2_long_elem"),
      String::from("s3_long_elem"),
    ];
    let set_wire = written::<StrSet>(&set_items, &mut slot).to_vec();
    let hset = sweep_global(|| {
      <HashSet<String> as Decode<'_, Groto, StrSet>>::decode(
        &mut Reader::new(&set_wire),
        &mut DecodeCx::new(&context),
      )
    });
    assert_eq!(hset.len(), 3);
  }

  // Fallible `Global` OOM sweeps: `SmallVec` (spilled list + spilled bytes).
  #[cfg(feature = "smallvec_1")]
  {
    use smallvec_1::SmallVec;

    let sv = sweep_global(|| {
      let mut cx = DecodeCx::new(&context);
      let first = <SmallVec<[String; 2]> as Decode<'_, Groto, StrList>>::decode(
        &mut Reader::new(&strings_wire),
        &mut cx,
      )?;
      <SmallVec<[String; 2]> as Decode<'_, Groto, StrList>>::merge(
        first,
        &mut Reader::new(&strings_wire),
        &mut cx,
      )
    });
    assert_eq!(sv.len(), 6);

    let sv_bytes = sweep_global(|| {
      <SmallVec<[u8; 4]> as Decode<'_, Groto, BytesMarker>>::decode(
        &mut Reader::new(&bytes_long),
        &mut DecodeCx::new(&context),
      )
    });
    assert_eq!(sv_bytes.as_slice(), LONG.as_bytes());
  }

  // Fallible `Global` OOM sweeps: `IndexMap` and `IndexSet`.
  #[cfg(all(feature = "indexmap_2", feature = "std"))]
  {
    use indexmap_2::{IndexMap, IndexSet};

    type StrU32Map = MapMarker<StringMarker, ScalarMarker<u32, Fixed32>>;
    type StrSet = SetMarker<StringMarker>;

    let map_entries = vec![
      (String::from("k1_long_key_for_heap"), 1_u32),
      (String::from("k2_long_key_for_heap"), 2),
      (String::from("k3_long_key_for_heap"), 3),
    ];
    let map_wire = written::<StrU32Map>(&map_entries, &mut slot).to_vec();
    let map_entries2 = vec![(String::from("k4_long_key_for_heap"), 4_u32)];
    let map_wire2 = written::<StrU32Map>(&map_entries2, &mut slot).to_vec();

    let imap = sweep_global(|| {
      let mut cx = DecodeCx::new(&context);
      let m = <IndexMap<String, u32> as Decode<'_, Groto, StrU32Map>>::decode(
        &mut Reader::new(&map_wire),
        &mut cx,
      )?;
      <IndexMap<String, u32> as Decode<'_, Groto, StrU32Map>>::merge(
        m,
        &mut Reader::new(&map_wire2),
        &mut cx,
      )
    });
    assert_eq!(imap.len(), 4);

    let set_items = vec![
      String::from("s1_long_elem"),
      String::from("s2_long_elem"),
      String::from("s3_long_elem"),
    ];
    let set_wire = written::<StrSet>(&set_items, &mut slot).to_vec();
    let iset = sweep_global(|| {
      <IndexSet<String> as Decode<'_, Groto, StrSet>>::decode(
        &mut Reader::new(&set_wire),
        &mut DecodeCx::new(&context),
      )
    });
    assert_eq!(iset.len(), 3);
  }

  // Fallible `Global` OOM sweeps: `triomphe::Arc<T>`, `Arc<str>`, `Arc<[T]>`, `Arc<[u8]>`.
  #[cfg(all(feature = "triomphe_0_1", target_has_atomic = "ptr"))]
  {
    use triomphe_0_1::Arc as TriompheArc;

    let text_wire = written::<StringMarker>(LONG, &mut slot).to_vec();

    let arc_str = sweep_global(|| {
      <TriompheArc<str> as Decode<'_, Groto, StringMarker>>::decode(
        &mut Reader::new(&text_wire),
        &mut DecodeCx::new(&context),
      )
    });
    assert_eq!(&*arc_str, LONG);

    let arc_string = sweep_global(|| {
      <TriompheArc<String> as Decode<'_, Groto, StringMarker>>::decode(
        &mut Reader::new(&text_wire),
        &mut DecodeCx::new(&context),
      )
    });
    assert_eq!(arc_string.as_str(), LONG);

    let arc_bytes = sweep_global(|| {
      <TriompheArc<[u8]> as Decode<'_, Groto, BytesMarker>>::decode(
        &mut Reader::new(&bytes_long),
        &mut DecodeCx::new(&context),
      )
    });
    assert_eq!(&*arc_bytes, LONG.as_bytes());

    let arc_slice = sweep_global(|| {
      <TriompheArc<[String]> as Decode<'_, Groto, StrList>>::decode(
        &mut Reader::new(&strings_wire),
        &mut DecodeCx::new(&context),
      )
    });
    assert_eq!(arc_slice.len(), 3);

    let arc_u32_merged = sweep_global(|| {
      let mut cx = DecodeCx::new(&context);
      let first = <TriompheArc<[u32]> as Decode<'_, Groto, U32List>>::decode(
        &mut Reader::new(&u32_four),
        &mut cx,
      )?;
      <TriompheArc<[u32]> as Decode<'_, Groto, U32List>>::merge(
        first,
        &mut Reader::new(&u32_four),
        &mut cx,
      )
    });
    assert_eq!(&*arc_u32_merged, &[1, 2, 3, 4, 1, 2, 3, 4]);
  }
}

/// Three-state `vitrina::Presence` fields take zero heap memory for `Absent` and `Null`, and take
/// their allocator's memory for `Value`, answering `OutOfMemory` on every refused allocation.
#[test]
fn presence_under_an_allocator() {
  use grost_proto::{
    groto::{
      Key,
      field::{Form, Head, leaf_form, list_form, read_fields, with_null},
      stream::StreamIds,
    },
    marker::NullMarker,
    selector::Place,
  };
  use vitrina::Presence;

  #[derive(Clone, Copy)]
  enum Field {
    Bio,
    Marks,
  }
  impl From<Field> for u32 {
    fn from(f: Field) -> Self {
      match f {
        Field::Bio => 0,
        Field::Marks => 1,
      }
    }
  }
  impl Place for Field {
    const PLACES: u32 = 2;
  }

  type NullU32 = NullMarker<SingleOf<u32>>;
  type MarksPacked = ListMarker<NullMarker<<u32 as Encodable<Groto>>::Element>>;
  const BIO_HEAD: Head = Head::field::<StringMarker>(2);
  const MARKS_IDS: StreamIds = StreamIds::list::<NullU32>(7);

  let field_of = |key: Key| -> Option<(Field, Form)> {
    match key.tag() {
      2 => with_null(key, leaf_form::<StringMarker>(key)).map(|f| (Field::Bio, f)),
      7 => with_null(key, list_form::<NullU32>(key)).map(|f| (Field::Marks, f)),
      _ => None,
    }
  };

  let context = Context::default();

  // `Absent` and `Null` ask neither the arena nor the global heap for any byte.
  for wire in [&[][..], &[0x17, 0x01, 0x00, 0x3f, 0x01, 0x00]] {
    let arena = Arena::granting(0);
    let (bio, marks) = without_heap(|| {
      let mut bio = Presence::<Utf8Bytes<&Arena>>::Absent;
      let mut marks = Presence::<Vec<Option<u32>, &Arena>>::Absent;
      read_fields::<1, _, _>(
        &mut Reader::new(wire),
        &mut DecodeCx::<Groto, _>::new_in(&context, &arena),
        field_of,
        |field, record| match field {
          Field::Bio => record.presence_value::<StringMarker, _>(&mut bio),
          Field::Marks => {
            record.presence_list::<MarksPacked, NullU32, _, _>(&MARKS_IDS, &mut marks)
          }
        },
      )
      .expect("absent or null");
      (bio, marks)
    });
    assert_eq!(arena.asked(), 0);
    if wire.is_empty() {
      assert!(bio.is_absent() && marks.is_absent());
    } else {
      assert!(bio.is_null() && marks.is_null());
    }
  }

  // `Value` with a heap-backed text (>30 bytes) and a streamed list of nullable `u32`s: every
  // refused allocation returns `OutOfMemory` cleanly without touching the global heap.
  let mut wire = Vec::new();
  wire.extend_from_slice(BIO_HEAD.as_bytes());
  wire.push(LONG.len() as u8);
  wire.extend_from_slice(LONG.as_bytes());
  // Tag 7 streamed: `[Some(1), None, Some(300)]`.
  wire.extend_from_slice(&[0x38, 0x01, 0x3f, 0x02, 0x00, 0x38, 0xac, 0x02]);

  refusals!(
    "presence_bio_and_marks",
    |alloc| {
      let mut bio = Presence::<Utf8Bytes<_>>::Absent;
      let mut marks = Presence::<Vec<Option<u32>, _>>::Absent;
      read_fields::<1, _, _>(
        &mut Reader::new(&wire),
        &mut DecodeCx::<Groto, _>::new_in(&context, alloc),
        field_of,
        |field, record| match field {
          Field::Bio => record.presence_value::<StringMarker, _>(&mut bio),
          Field::Marks => {
            record.presence_list::<MarksPacked, NullU32, _, _>(&MARKS_IDS, &mut marks)
          }
        },
      )?;
      (bio, marks)
    },
    |made| {
      let (bio, marks) = made;
      matches!(bio, Presence::Value(ref s) if s.as_str() == LONG)
        && matches!(marks, Presence::Value(ref v) if v.as_slice() == [Some(1), None, Some(300)])
    }
  );
}

/// Foreign types via `Proxy`/`Via`/`ListOf`/`ViaItem` and local newtypes via `leaf!`:
/// number proxies ask no allocator, allocator-backed proxies and nested lists take memory from
/// the caller's allocator alone, and every refused allocation answers `OutOfMemory`.
#[test]
fn foreign_proxy_and_leaf_under_an_allocator() {
  use core::time::Duration;

  use grost_proto::{
    codec::ItemWriter,
    error::Rejected,
    groto::encoding::{Fixed64, Varint},
    marker::{Repacked, WithPacked, WithWire},
    proxy::{ListOf, Proxy, Via, ViaItem, sinks},
  };

  struct Nanos;
  impl Proxy for Nanos {
    type For = Duration;
    type Repr = i64;
    fn to_repr(value: &Duration) -> i64 {
      i64::try_from(value.as_nanos()).expect("fits i64")
    }
    fn from_repr(repr: i64) -> Result<Duration, Rejected> {
      u64::try_from(repr)
        .map(Duration::from_nanos)
        .map_err(|_| Rejected::new("negative duration"))
    }
  }

  /// A foreign wrapper around a heap-allocated `Utf8Bytes<A>` text in the caller's allocator.
  #[derive(Debug, PartialEq, Eq)]
  struct Tag<A: Allocator>(Utf8Bytes<A>);

  struct AsTag<A>(core::marker::PhantomData<fn() -> A>);
  impl<A: Allocator + Clone> Proxy for AsTag<A> {
    type For = Tag<A>;
    type Repr = Utf8Bytes<A>;
    fn to_repr(value: &Tag<A>) -> Utf8Bytes<A> {
      value.0.clone()
    }
    fn from_repr(repr: Utf8Bytes<A>) -> Result<Tag<A>, Rejected> {
      if repr.is_empty() {
        Err(Rejected::new("empty tag"))
      } else {
        Ok(Tag(repr))
      }
    }
  }

  #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
  struct StampId(u64);
  impl Proxy for StampId {
    type For = Self;
    type Repr = u64;
    const EVERY_PATTERN: bool = true;
    fn to_repr(value: &Self) -> u64 {
      value.0
    }
    fn from_repr(repr: u64) -> Result<Self, Rejected> {
      Ok(Self(repr))
    }
  }
  grost_proto::leaf!(StampId: Groto);

  let context = Context::default();
  type I64Single = SingleOf<i64>;
  type I64Fixed = <I64Single as WithWire<Fixed64>>::Out;
  type I64VarintElem = <<i64 as Encodable<Groto>>::Element as WithPacked<Varint>>::Out;
  type StampListVarint = <<Vec<StampId> as Encodable<Groto>>::Single as Repacked<Varint>>::Out;

  // 1. Number-backed `Via<Nanos, Duration>` and `leaf!(StampId: Groto)` ask zero memory under an
  //    empty arena and never touch the global heap.
  let empty = Arena::granting(0);
  without_heap(|| {
    let cx = &mut DecodeCx::<Groto, _>::new_in(&context, &empty);
    let d: Via<Nanos, Duration> =
      Decode::<Groto, I64Fixed, _>::decode(&mut Reader::new(&7_i64.to_le_bytes()), cx).unwrap();
    assert_eq!(d.into_inner(), Duration::from_nanos(7));

    let id: StampId = Decode::<Groto, <SingleOf<StampId> as WithWire<Fixed64>>::Out, _>::decode(
      &mut Reader::new(&300_u64.to_le_bytes()),
      cx,
    )
    .unwrap();
    assert_eq!(id, StampId(300));
  });
  assert_eq!(empty.asked(), 0);

  // 2. `Vec<StampId, A>` under `Repacked<Varint>` takes its memory from `A` and refuses every n-th
  //    allocation cleanly with `OutOfMemory`.
  let stamp_wire = [0x04, 0x02, 0x01, 0xac, 0x02];
  refusals!(
    "Vec<StampId, A> repacked varint",
    |alloc| {
      <Vec<StampId, _> as Decode<'_, Groto, StampListVarint, _>>::decode(
        &mut Reader::new(&stamp_wire),
        &mut DecodeCx::<Groto, _>::new_in(&context, alloc),
      )?
    },
    |made| made.as_slice() == [StampId(1), StampId(300)]
  );

  // 3. Nested `Vec<Vec<Duration, A>, A>` via `ListOf<_, ListOf<_, ViaItem<Nanos>>>` and
  //    `sinks::decode_vec`: every n-th allocation refusal returns `OutOfMemory` without touching
  //    the global heap.
  let nested_wire = {
    let nested = vec![
      vec![Duration::from_nanos(1), Duration::from_nanos(2)],
      vec![Duration::from_nanos(3)],
    ];
    let writer = ListOf::<ListMarker<I64VarintElem>, _>::new(ListOf::<I64VarintElem, _>::new(
      ViaItem::<Nanos>::new(),
    ));
    let mut sizes = SizeCx::new(&context);
    let len = writer.len(&nested, &mut sizes);
    let mut buf = vec![0_u8; len];
    let mut wcx = WriteCx::after(sizes).unwrap();
    let mut out = Out::new(&mut buf);
    writer.write(&nested, &mut out, &mut wcx).unwrap();
    wcx.finish().unwrap();
    buf
  };
  refusals!(
    "nested list(list(as = Nanos))",
    |alloc| {
      sinks::decode_vec::<Groto, ListMarker<I64VarintElem>, _, _>(
        &mut Reader::new(&nested_wire),
        &mut DecodeCx::<Groto, _>::new_in(&context, alloc),
        sinks::no_null,
        |r, cx| {
          sinks::decode_vec::<Groto, I64VarintElem, _, _>(
            r,
            cx,
            sinks::no_null,
            sinks::decode_via::<Groto, I64VarintElem, Nanos, _>,
          )
        },
      )?
    },
    |made| {
      made.len() == 2
        && made[0].as_slice() == [Duration::from_nanos(1), Duration::from_nanos(2)]
        && made[1].as_slice() == [Duration::from_nanos(3)]
    }
  );

  // 4. Allocator-backed proxy `Via<AsTag<A>, Tag<A>>` over a long (>30 byte) `Utf8Bytes<A>`:
  //    takes memory from `A` alone and answers `OutOfMemory` on refusal.
  let mut tag_slot = [MaybeUninit::uninit(); 128];
  let tag_wire = written::<StringMarker>(LONG, &mut tag_slot).to_vec();
  refusals!(
    "Via<AsTag<A>, Tag<A>>",
    |alloc| {
      let via: Via<AsTag<_>, Tag<_>> = Decode::<Groto, StringMarker, _>::decode(
        &mut Reader::new(&tag_wire),
        &mut DecodeCx::<Groto, _>::new_in(&context, alloc),
      )?;
      via.into_inner()
    },
    |made| made.0.as_str() == LONG
  );
}
