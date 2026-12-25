//! Tests for the five allocator-marked messages (`Price`, `Fill`, `Trade`, `Bookmark`, `Sheet`),
//! default-allocator inference, cross-allocator copies and selectors, `needs(Url)` bounds, and a
//! non-`Default` default allocator.

use core::any::TypeId;

use grost_proto::{
  alloc::{Allocator, Global},
  context::DecodeCx,
  groto::{
    Context, DecodeBody, Groto, Projection, Reader, decode, decode_in, partial_decode,
    partial_decode_in, selector, to_vec,
  },
  narrow::narrow,
  numbers::Numbers,
  selector::{InPlace, Selector},
  shape::{IntoOwnedShape, Keep, Message, Shape},
};
use packvec::{Bytes, Utf8Bytes};

use super::{bytes, under};
use crate::{
  Url,
  bookmark::{
    Bookmark, BookmarkIndex, BookmarkRef, BookmarkSelector, PartialBookmark, PartialBookmarkRef,
  },
  fill::{Fill, FillIndex, FillRef, FillSelector, PartialFill, PartialFillRef},
  price::{PartialPrice, PartialPriceRef, Price, PriceIndex, PriceRef, PriceSelector},
  sheet::{PartialSheet, PartialSheetRef, Sheet, SheetIndex, SheetRef, SheetSelector},
  trade::{PartialTrade, PartialTradeRef, Trade, TradeIndex, TradeRef, TradeSelector},
};

const LONG: &str = "a text longer than thirty bytes so it takes a heap block";

fn sample_price() -> Price {
  Price {
    mantissa: -1250,
    exponent: Some(2),
  }
}

fn sample_fill() -> Fill {
  Fill {
    price: sample_price(),
    note: Utf8Bytes::copy_from_str(LONG),
    tag: Some(Utf8Bytes::copy_from_str("short")),
  }
}

fn sample_trade() -> Trade {
  let inner = Trade {
    id: 99,
    fills: vec![],
    marks: vec![5, 11],
    tags: vec![None],
    raw: Bytes::new(),
    next: None,
  };
  Trade {
    id: 42,
    fills: vec![sample_fill()],
    marks: vec![1, 300, 7],
    tags: vec![
      Some(Utf8Bytes::copy_from_str(LONG)),
      None,
      Some(Utf8Bytes::copy_from_str("ok")),
    ],
    raw: Bytes::copy_from_slice(LONG.as_bytes()),
    next: Some(Box::new(inner)),
  }
}

fn sample_bookmark() -> Bookmark {
  Bookmark {
    id: 7,
    label: Utf8Bytes::copy_from_str(LONG),
    url: Url::new("https://example.com/grost"),
    tags: vec![
      Utf8Bytes::copy_from_str("rust"),
      Utf8Bytes::copy_from_str(LONG),
    ],
  }
}

/// Naming a type without an allocator compiles without turbofish and selects `Global`.
#[test]
fn default_allocator_inference() {
  let context = Context::default();

  // `Default` on partial shapes stands on the default allocator alone.
  let empty_price = PartialPrice::default();
  let empty_fill = PartialFill::default();
  let empty_trade = PartialTrade::default();
  let empty_bookmark = PartialBookmark::default();
  let empty_sheet = PartialSheet::<u32>::default();
  assert!(empty_price.mantissa.is_none());
  assert!(empty_fill.note.is_none());
  assert!(empty_trade.id.is_none());
  assert!(empty_bookmark.url.is_none());
  assert!(empty_sheet.items.is_none());

  // `Numbers::from_slice` and trait constants (`<Trade>::NAME`).
  let nums = Numbers::from_slice(&[1_u32, 2, 3]);
  assert_eq!(nums.len(), 3);
  assert_eq!(<Price>::NAME, "Price");
  assert_eq!(<Fill>::NAME, "Fill");
  assert_eq!(<Trade>::NAME, "Trade");
  assert_eq!(<Bookmark>::NAME, "Bookmark");
  assert_eq!(<Sheet<u32>>::NAME, "Sheet");

  // Inherent `decode`, `into_partial`, `complete`, and `TryFrom` infer `Global`.
  let price_body = bytes(&sample_price(), &context);
  let price = Price::decode(&price_body, &context).unwrap();
  assert_eq!(price, sample_price());
  assert_eq!(
    price.clone().into_partial().unwrap().complete().unwrap(),
    price
  );
  assert_eq!(
    Price::try_from(PartialPrice::try_from(price.clone()).unwrap()).unwrap(),
    price
  );

  let fill_body = bytes(&sample_fill(), &context);
  assert_eq!(
    Fill::decode(&fill_body, &context).unwrap().note.as_str(),
    LONG
  );
  let fill = Fill::decode(&fill_body, &context).unwrap();
  assert_eq!(fill, sample_fill());
  assert_eq!(
    fill.clone().into_partial().unwrap().complete().unwrap(),
    fill
  );
  assert_eq!(
    Fill::try_from(PartialFill::try_from(fill.clone()).unwrap()).unwrap(),
    fill
  );

  let trade_body = bytes(&sample_trade(), &context);
  assert_eq!(Trade::decode(&trade_body, &context).unwrap().id, 42);
  let trade = Trade::decode(&trade_body, &context).unwrap();
  assert_eq!(trade, sample_trade());
  assert_eq!(
    trade.clone().into_partial().unwrap().complete().unwrap(),
    trade
  );
  assert_eq!(
    Trade::try_from(PartialTrade::try_from(trade.clone()).unwrap()).unwrap(),
    trade
  );

  let bookmark_body = bytes(&sample_bookmark(), &context);
  assert_eq!(Bookmark::decode(&bookmark_body, &context).unwrap().id, 7);
  let bookmark = Bookmark::decode(&bookmark_body, &context).unwrap();
  assert_eq!(bookmark, sample_bookmark());
  assert_eq!(
    bookmark.clone().into_partial().unwrap().complete().unwrap(),
    bookmark
  );
  assert_eq!(
    Bookmark::try_from(PartialBookmark::try_from(bookmark.clone()).unwrap()).unwrap(),
    bookmark
  );

  let sheet_value = Sheet {
    items: vec![1_u32, 2],
    maybe: 3_u32,
    first: 4_u32,
    feed: vec![5_u32],
  };
  let sheet_body = bytes(&sheet_value, &context);
  assert_eq!(
    Sheet::<u32, _>::decode(&sheet_body, &context)
      .unwrap()
      .first,
    4
  );
  let sheet = Sheet::<u32>::decode(&sheet_body, &context).unwrap();
  assert_eq!(sheet, sheet_value);
  assert_eq!(
    sheet.clone().into_partial().unwrap().complete().unwrap(),
    sheet
  );
  assert_eq!(
    Sheet::try_from(PartialSheet::try_from(sheet.clone()).unwrap()).unwrap(),
    sheet
  );

  // Selector constants and setters over `Global` infer without naming an allocator.
  let mut trade_sel = TradeSelector::NONE;
  trade_sel
    .set_next(TradeSelector::of(&[TradeIndex::Id]))
    .unwrap();
  assert!(trade_sel.is_subset_of(&TradeSelector::ALL));
  assert!(SheetSelector::<()>::NONE.is_subset_of(&SheetSelector::<()>::ALL));
}

/// All five marked messages round-trip in owned, borrowed, and partial shapes across allocators,
/// with in-place selectors for `Price`, cross-allocator selectors for `Trade` and `Sheet`, and
/// cross-allocator `IntoOwnedShape` copies.
#[test]
fn marked_five_round_trip_and_cross_allocator() {
  let context = Context::default();
  let merging = under(grost_proto::context::DuplicateFieldPolicy::ProtobufMerge);
  let a1: &Global = &Global;
  let a2: &&Global = &a1;

  // 1. `Price`: owns no memory, selector held in place, read under any allocator.
  assert_eq!(
    TypeId::of::<<PriceSelector as Selector>::Held<Global>>(),
    TypeId::of::<InPlace<PriceSelector>>()
  );
  assert_eq!(
    size_of::<<PriceSelector as Selector>::Held<Global>>(),
    size_of::<PriceSelector>()
  );
  assert_eq!(
    size_of::<<PriceSelector as Selector>::Held<&Global>>(),
    size_of::<PriceSelector>()
  );
  let price = sample_price();
  let price_body = bytes(&price, &context);
  let price_in = Price::decode_in(&price_body, &context, a1).unwrap();
  assert_eq!(price_in, price);
  let price_ref: PriceRef<'_> = decode_in(&price_body, &context, a1).unwrap();
  assert_eq!(
    (price_ref.mantissa(), price_ref.exponent()),
    (-1250, Some(2))
  );
  let price_part: PartialPrice = partial_decode_in(
    &price_body,
    &PriceSelector::of(&[PriceIndex::Mantissa]),
    &context,
    a1,
  )
  .unwrap();
  let price_pref: PartialPriceRef<'_> = partial_decode_in(
    &price_body,
    &PriceSelector::of(&[PriceIndex::Mantissa]),
    &context,
    a1,
  )
  .unwrap();
  assert_eq!(price_part.exponent, None);
  assert_eq!(price_pref.mantissa(), Some(-1250));
  assert_eq!(
    price_in
      .into_partial_in(a1)
      .unwrap()
      .complete_in(a1)
      .unwrap(),
    price
  );
  let price_copy: Price = price_ref
    .to_owned_shape(&mut DecodeCx::<Groto, _>::new_in(&context, a2))
    .unwrap();
  assert_eq!(price_copy, price);

  // 2. `Fill<A>`: text in `A`, selector has no allocator parameter and holds `PriceSelector` in place.
  let fill = sample_fill();
  let fill_body = bytes(&fill, &context);
  let fill_a1: Fill<&Global> = Fill::decode_in(&fill_body, &context, a1).unwrap();
  assert_eq!(bytes(&fill_a1, &context), fill_body);
  let fill_ref: FillRef<'_, &Global> = decode_in(&fill_body, &context, a1).unwrap();
  assert_eq!((fill_ref.note(), fill_ref.tag()), (LONG, Some("short")));
  let mut fill_sel = FillSelector::of(&[FillIndex::Note]);
  fill_sel
    .set_price(PriceSelector::of(&[PriceIndex::Mantissa]))
    .unwrap();
  let fill_sel_wire = selector::to_vec(&fill_sel).unwrap();
  let (decoded_fill_sel, unknown) =
    selector::decode_in::<FillSelector, _>(&fill_sel_wire, &context, a2).unwrap();
  assert!(unknown.is_none());
  assert_eq!(decoded_fill_sel, fill_sel);
  let fill_part: PartialFill<&Global> =
    partial_decode_in(&fill_body, &decoded_fill_sel, &context, a1).unwrap();
  let fill_pref: PartialFillRef<'_, &Global> =
    partial_decode_in(&fill_body, &decoded_fill_sel, &context, a1).unwrap();
  assert_eq!(
    bytes(&fill_part, &context),
    bytes(&Projection::new(&fill_a1, &decoded_fill_sel), &context)
  );
  assert_eq!(bytes(&fill_pref, &context), bytes(&fill_part, &context));
  let fill_copy: Fill<&&Global> = fill_ref
    .to_owned_shape(&mut DecodeCx::<Groto, _>::new_in(&context, a2))
    .unwrap();
  assert_eq!(bytes(&fill_copy, &context), fill_body);
  let fill_part_copy: PartialFill<Global> = fill_pref
    .to_owned_shape(&mut DecodeCx::<Groto>::new(&context))
    .unwrap();
  assert_eq!(
    bytes(&fill_part_copy, &context),
    bytes(&fill_part, &context)
  );
  assert_eq!(
    bytes(
      &fill_a1
        .into_partial_in(a1)
        .unwrap()
        .complete_in(a1)
        .unwrap(),
      &context
    ),
    fill_body
  );

  // 3. `Trade<A>`: lists, bytes, recursive box, cross-allocator selector, copy, and merge.
  let trade = sample_trade();
  let trade_body = bytes(&trade, &context);
  let trade_a1: Trade<&Global> = Trade::decode_in(&trade_body, &context, a1).unwrap();
  assert_eq!(bytes(&trade_a1, &context), trade_body);
  let trade_ref: TradeRef<'_, &Global> = decode_in(&trade_body, &context, a1).unwrap();
  assert_eq!(trade_ref.id(), 42);
  assert_eq!(trade_ref.raw(), LONG.as_bytes());
  assert_eq!(trade_ref.marks().len(), 3);
  assert_eq!(trade_ref.next().unwrap().id(), 99);

  let mut trade_sel_g = TradeSelector::of(&[TradeIndex::Id, TradeIndex::Marks]);
  trade_sel_g
    .set_fills(FillSelector::of(&[FillIndex::Note]))
    .unwrap();
  trade_sel_g
    .set_next(TradeSelector::of(&[TradeIndex::Id]))
    .unwrap();
  let trade_sel_wire = selector::to_vec(&trade_sel_g).unwrap();
  let (trade_sel_a2, unknown) =
    selector::decode_in::<TradeSelector<&&Global>, _>(&trade_sel_wire, &context, a2).unwrap();
  assert!(unknown.is_none());

  // Value in `a1` projected, partially decoded, and narrowed through selector in `a2`.
  let projected = bytes(&Projection::new(&trade_a1, &trade_sel_a2), &context);
  let trade_part_a1: PartialTrade<&Global> =
    partial_decode_in(&trade_body, &trade_sel_a2, &context, a1).unwrap();
  let trade_pref_a1: PartialTradeRef<'_, &Global> =
    partial_decode_in(&trade_body, &trade_sel_a2, &context, a1).unwrap();
  assert_eq!(bytes(&trade_part_a1, &context), projected);
  assert_eq!(bytes(&trade_pref_a1, &context), projected);
  let all_a2 = <TradeSelector<&&Global> as Selector>::ALL;
  let full_part_a1: PartialTrade<&Global> =
    partial_decode_in(&trade_body, &all_a2, &context, a1).unwrap();
  let narrowed = narrow(full_part_a1, &all_a2, &trade_sel_a2).unwrap();
  assert_eq!(bytes(&narrowed, &context), projected);
  let mut kept_pref: PartialTradeRef<'_, &Global> =
    partial_decode_in(&trade_body, &all_a2, &context, a1).unwrap();
  kept_pref.keep(&trade_sel_a2).unwrap();
  assert_eq!(bytes(&kept_pref, &context), projected);

  // Cross-allocator copies (`&Global -> &&Global` and `&Global -> Global`).
  let trade_copy_a2: Trade<&&Global> = trade_ref
    .to_owned_shape(&mut DecodeCx::<Groto, _>::new_in(&context, a2))
    .unwrap();
  assert_eq!(bytes(&trade_copy_a2, &context), trade_body);
  let trade_copy_g: Trade = trade_ref
    .to_owned_shape(&mut DecodeCx::<Groto>::new(&context))
    .unwrap();
  assert_eq!(trade_copy_g, trade);
  let trade_part_copy: PartialTrade<&&Global> = trade_pref_a1
    .to_owned_shape(&mut DecodeCx::<Groto, _>::new_in(&context, a2))
    .unwrap();
  assert_eq!(bytes(&trade_part_copy, &context), projected);

  // `into_partial_in`, `complete_in`, and `merge_body` in `&Global`.
  let merged = trade_a1
    .clone()
    .merge_body(
      &mut Reader::new(&trade_body),
      &mut DecodeCx::<Groto, _>::new_in(&merging, a1),
    )
    .unwrap();
  assert_eq!(merged.fills.len(), 2);
  assert_eq!(merged.marks.len(), 6);
  assert_eq!(
    bytes(
      &trade_a1
        .into_partial_in(a1)
        .unwrap()
        .complete_in(a1)
        .unwrap(),
      &context
    ),
    trade_body
  );

  // 4. `Bookmark<A>`: `Global`-only `Url` decodes under `Global`, while `Bookmark<&Global>` can
  // still be constructed and encoded.
  let bookmark = sample_bookmark();
  let bookmark_body = bytes(&bookmark, &context);
  let bm_g = Bookmark::decode_in(&bookmark_body, &context, Global).unwrap();
  assert_eq!(bm_g, bookmark);
  let bm_ref: BookmarkRef<'_> = decode(&bookmark_body, &context).unwrap();
  assert_eq!(*bm_ref.url(), bookmark.url.as_str());
  assert_eq!(bm_ref.label(), LONG);
  let bm_sel = BookmarkSelector::of(&[BookmarkIndex::Url, BookmarkIndex::Tags]);
  let bm_part: PartialBookmark = partial_decode(&bookmark_body, &bm_sel, &context).unwrap();
  let bm_pref: PartialBookmarkRef<'_> = partial_decode(&bookmark_body, &bm_sel, &context).unwrap();
  assert_eq!(
    bytes(&bm_part, &context),
    bytes(&Projection::new(&bookmark, &bm_sel), &context)
  );
  assert_eq!(bytes(&bm_pref, &context), bytes(&bm_part, &context));
  let bm_copy: Bookmark = bm_ref
    .to_owned_shape(&mut DecodeCx::<Groto>::new(&context))
    .unwrap();
  assert_eq!(bm_copy, bookmark);
  let bm_part_copy: PartialBookmark = bm_pref
    .to_owned_shape(&mut DecodeCx::<Groto>::new(&context))
    .unwrap();
  assert_eq!(bm_part_copy, bm_part);
  assert_eq!(
    bm_g
      .into_partial_in(Global)
      .unwrap()
      .complete_in(Global)
      .unwrap(),
    bookmark
  );
  let mut bm_tags_a1 = Vec::new_in(a1);
  bm_tags_a1.push(Utf8Bytes::copy_from_str_in("rust", a1));
  bm_tags_a1.push(Utf8Bytes::copy_from_str_in(LONG, a1));
  let bm_in_a1 = Bookmark {
    id: 7,
    label: Utf8Bytes::copy_from_str_in(LONG, a1),
    url: Url::new("https://example.com/grost"),
    tags: bm_tags_a1,
  };
  assert_eq!(bytes(&bm_in_a1, &context), bookmark_body);

  // 5. `Sheet<T, A>`: generic marked message with `NonNull<T>`, stream field, and cross-allocator
  // cross-type `IntoOwnedShape` (`SheetRef<'a, Option<Trade<&Global>>, &Global> -> Sheet<Option<Trade>, Global>`).
  let sheet_opt_trade: Sheet<Option<Trade>> = Sheet {
    items: vec![Some(trade.clone()), None],
    maybe: None,
    first: trade.clone(),
    feed: vec![None, Some(trade)],
  };
  let sheet_body = bytes(&sheet_opt_trade, &context);
  let sheet_a1: Sheet<Option<Trade<&Global>>, &Global> =
    Sheet::decode_in(&sheet_body, &context, a1).unwrap();
  assert_eq!(bytes(&sheet_a1, &context), sheet_body);
  let sheet_ref: SheetRef<'_, Option<Trade<&Global>>, &Global> =
    decode_in(&sheet_body, &context, a1).unwrap();
  assert_eq!(sheet_ref.items().len(), 2);
  assert!(sheet_ref.maybe().is_none());
  assert_eq!(sheet_ref.first().id(), 42);
  assert_eq!(sheet_ref.feed().len(), 2);

  let mut sheet_sel_a2: SheetSelector<TradeSelector<&Global>, &&Global> = SheetSelector::none();
  let mut inner_sel = TradeSelector::<&Global>::none();
  inner_sel.insert(TradeIndex::Id);
  sheet_sel_a2.set_items_in(inner_sel.clone(), a2).unwrap();
  sheet_sel_a2.set_first_in(inner_sel, a2).unwrap();
  let sheet_proj = bytes(&Projection::new(&sheet_a1, &sheet_sel_a2), &context);
  let sheet_part_a1: PartialSheet<Option<Trade<&Global>>, &Global> =
    partial_decode_in(&sheet_body, &sheet_sel_a2, &context, a1).unwrap();
  let sheet_pref_a1: PartialSheetRef<'_, Option<Trade<&Global>>, &Global> =
    partial_decode_in(&sheet_body, &sheet_sel_a2, &context, a1).unwrap();
  assert_eq!(bytes(&sheet_part_a1, &context), sheet_proj);
  assert_eq!(bytes(&sheet_pref_a1, &context), sheet_proj);

  let sheet_copy_g: Sheet<Option<Trade>, Global> = sheet_ref
    .to_owned_shape(&mut DecodeCx::<Groto>::new(&context))
    .unwrap();
  assert_eq!(sheet_copy_g, sheet_opt_trade);
  let sheet_part_copy_g: PartialSheet<Option<Trade>, Global> = sheet_pref_a1
    .to_owned_shape(&mut DecodeCx::<Groto>::new(&context))
    .unwrap();
  assert_eq!(bytes(&sheet_part_copy_g, &context), sheet_proj);
  assert_eq!(
    bytes(
      &sheet_a1
        .into_partial_in(a1)
        .unwrap()
        .complete_in(a1)
        .unwrap(),
      &context
    ),
    sheet_body
  );

  // Also test `Sheet<Option<Utf8Bytes<A>>, A>` and `Sheet<Price, A>`.
  let text_sheet = Sheet {
    items: vec![Some(Utf8Bytes::copy_from_str(LONG)), None],
    maybe: Some(Utf8Bytes::copy_from_str("hi")),
    first: Utf8Bytes::copy_from_str("first"),
    feed: vec![Some(Utf8Bytes::copy_from_str("streamed"))],
  };
  let text_sheet_body = bytes(&text_sheet, &context);
  let text_sheet_a1: Sheet<Option<Utf8Bytes<&Global>>, &Global> =
    Sheet::decode_in(&text_sheet_body, &context, a1).unwrap();
  assert_eq!(bytes(&text_sheet_a1, &context), text_sheet_body);
  let text_sheet_ref: SheetRef<'_, Option<Utf8Bytes<&Global>>, &Global> =
    decode_in(&text_sheet_body, &context, a1).unwrap();
  let text_sheet_copy: Sheet<Option<Utf8Bytes>, Global> = text_sheet_ref
    .to_owned_shape(&mut DecodeCx::<Groto>::new(&context))
    .unwrap();
  assert_eq!(text_sheet_copy, text_sheet);

  let price_sheet = Sheet {
    items: vec![price.clone()],
    maybe: price.clone(),
    first: price.clone(),
    feed: vec![price],
  };
  let price_sheet_body = bytes(&price_sheet, &context);
  let price_sheet_a1: Sheet<Price, &Global> =
    Sheet::decode_in(&price_sheet_body, &context, a1).unwrap();
  assert_eq!(bytes(&price_sheet_a1, &context), price_sheet_body);
  let mut price_sheet_sel: SheetSelector<PriceSelector, &Global> = SheetSelector::none();
  price_sheet_sel.insert(SheetIndex::First);
  let price_sheet_part: PartialSheet<Price, &Global> =
    partial_decode_in(&price_sheet_body, &price_sheet_sel, &context, a1).unwrap();
  assert!(price_sheet_part.first.is_some() && price_sheet_part.items.is_none());
}

/// `Debug` and `PartialEq` on marked messages ask `A: Allocator` alone — never `A: Debug`,
/// `A: PartialEq`, `A: Clone`, or `A: Default`.
#[test]
fn allocator_only_debug_and_partial_eq() {
  fn check_one<T: core::fmt::Debug + PartialEq>(a: &T, b: &T) {
    assert!(!format!("{a:?}").is_empty() && a == b);
  }

  fn check_fill<A: Allocator>(whole: &Fill<A>, part: &PartialFill<A>) {
    check_one(whole, whole);
    check_one(part, part);
  }

  fn check_trade<A: Allocator>(whole: &Trade<A>, part: &PartialTrade<A>) {
    check_one(whole, whole);
    check_one(part, part);
  }

  fn check_bookmark<A: Allocator>(whole: &Bookmark<A>, part: &PartialBookmark<A>) {
    check_one(whole, whole);
    check_one(part, part);
  }

  fn check_sheet<A: Allocator>(whole: &Sheet<u32, A>, part: &PartialSheet<u32, A>) {
    check_one(whole, whole);
    check_one(part, part);
  }

  let fill = sample_fill();
  let part_fill = fill.clone().into_partial().unwrap();
  let trade = sample_trade();
  let part_trade = trade.clone().into_partial().unwrap();
  let bookmark = sample_bookmark();
  let part_bookmark = bookmark.clone().into_partial().unwrap();
  let sheet = Sheet {
    items: vec![1_u32],
    maybe: 2_u32,
    first: 3_u32,
    feed: vec![4_u32],
  };
  let part_sheet = sheet.clone().into_partial().unwrap();
  check_fill(&fill, &part_fill);
  check_trade(&trade, &part_trade);
  check_bookmark(&bookmark, &part_bookmark);
  check_sheet(&sheet, &part_sheet);
}

/// Golden for a message whose default allocator does not implement `Default`: the `for<'x> D:
/// DefaultIn<'x>` bound lets the impl block compile on every toolchain while leaving `decode`
/// unavailable and `decode_in` / `into_partial_in` / `complete_in` callable.
#[allow(
  dead_code,
  reason = "default-allocator methods gated on DefaultIn cannot be called on a non-Default allocator"
)]
mod non_default_golden {
  use core::fmt;

  use grost_proto::{
    alloc::{Allocator, DefaultIn, Global},
    context::DecodeCx,
    error::{CompleteError, DecodeError, Edited},
    groto::{
      Context, DecodeBody, Groto, Key, Meta, PartialDecodeBody, Pass, Reader, SingleOf, ValueOf,
      Whole, WriteFields,
      field::{Form, finish_field, finish_field_ref, null_element, read_fields},
      stream::StreamIds,
    },
    limits::Budget,
    narrow::{complete_field, keep_field},
    numbers::Numbers,
    shape::{Complete, IntoOwnedShape, Keep, Message, Never, OwnedShape, Selectable, ascending},
  };

  pub type Named = &'static Global;

  #[derive(Clone)]
  pub struct Ledger<A: Allocator = Named> {
    pub ids: Vec<u32, A>,
  }

  impl<A: Allocator> fmt::Debug for Ledger<A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
      f.debug_struct("Ledger").field("ids", &self.ids).finish()
    }
  }

  impl<A: Allocator> PartialEq for Ledger<A> {
    fn eq(&self, other: &Self) -> bool {
      self.ids == other.ids
    }
  }

  #[derive(Clone)]
  pub struct PartialLedger<A: Allocator = Named> {
    pub ids: Option<Vec<u32, A>>,
  }

  pub struct LedgerRef<'a, A: Allocator = Named> {
    ids: Numbers<'a, u32, A>,
    __meta: Meta<'a, A>,
  }

  pub struct PartialLedgerRef<'a, A: Allocator = Named> {
    ids: Option<Numbers<'a, u32, A>>,
    __meta: Meta<'a, A>,
  }

  grost_proto::borrowed_shape! {
    ['a, A: Allocator + Clone] LedgerRef<'a, A> as "LedgerRef" {
      ids -> &Numbers<'a, u32, A> = lend,
    }
  }

  grost_proto::borrowed_shape! {
    ['a, A: Allocator + Clone] PartialLedgerRef<'a, A> as "PartialLedgerRef" {
      ids -> Option<&Numbers<'a, u32, A>> = as_ref,
    }
  }

  grost_proto::message_selector! {
    /// Selector for [`Ledger`].
    tagged pub LedgerSelector [] LedgerIndex 1 {
      ids want_ids set_ids: <Vec<u32> as Selectable>::Selector = Ids 0,
    }
  }

  impl<A: Allocator> Selectable for Ledger<A> {
    type Selector = LedgerSelector;
    type Null = Never;
  }

  impl<A: Allocator> Message for Ledger<A> {
    type Index = LedgerIndex;
    const NAME: &'static str = "Ledger";
    const TAGS: &'static [u32] = ascending(&[1]);

    fn selects(sel: &Self::Selector, field: LedgerIndex) -> bool {
      sel.contains(field)
    }
  }

  impl<A: Allocator> OwnedShape for Ledger<A> {
    type Partial = PartialLedger<A>;
    type PartialValue = PartialLedger<A>;
  }

  impl<A: Allocator + Clone> Complete<A> for Ledger<A> {
    fn into_partial(self, budget: &mut Budget<A>) -> Result<Self::Partial, CompleteError> {
      Ok(PartialLedger {
        ids: Complete::into_partial_value(self.ids, budget)?,
      })
    }

    fn into_partial_value(
      self,
      budget: &mut Budget<A>,
    ) -> Result<Option<Self::PartialValue>, CompleteError> {
      Complete::into_partial(self, budget).map(Some)
    }

    fn complete(partial: Self::Partial, budget: &mut Budget<A>) -> Result<Self, CompleteError> {
      Ok(Self {
        ids: complete_field::<Vec<u32, A>, _>(partial.ids, "Ledger.ids", budget)?,
      })
    }

    fn complete_value(
      partial: Self::PartialValue,
      budget: &mut Budget<A>,
    ) -> Result<Self, CompleteError> {
      Self::complete(partial, budget)
    }
  }

  grost_proto::message_parts! {
    [] in Named: Ledger<Named>, PartialLedger<Named>;
    [A: Allocator + Clone] in A: Ledger<A>, PartialLedger<A> {
      ids,
    }
  }

  impl<A: Allocator> Keep<LedgerSelector> for PartialLedger<A> {
    fn keep(&mut self, sel: &LedgerSelector) -> Result<(), Edited> {
      keep_field(&mut self.ids, sel.want_ids())
    }
  }

  impl<A: Allocator> Keep<LedgerSelector> for PartialLedgerRef<'_, A> {
    fn keep(&mut self, sel: &LedgerSelector) -> Result<(), Edited> {
      keep_field(&mut self.ids, sel.want_ids())
    }
  }

  const IDS: StreamIds = StreamIds::list::<SingleOf<u32>>(1);

  fn field_of(key: Key) -> Option<(LedgerIndex, Form)> {
    const IDS_PACKED: u32 = IDS.packed().identifier();
    const IDS_ELEMENT: u32 = IDS.element().identifier();
    match key.identifier() {
      IDS_PACKED => Some((LedgerIndex::Ids, Form::Packed)),
      IDS_ELEMENT => Some((LedgerIndex::Ids, Form::Element)),
      _ => null_element(key, <Ledger>::TAGS, LedgerIndex::at),
    }
  }

  impl<A: Allocator> Whole for Ledger<A> {
    type Selector = LedgerSelector;
  }

  impl<A: Allocator> WriteFields<LedgerSelector> for Ledger<A> {
    fn write_fields<P: Pass>(&self, sel: &LedgerSelector, to: &mut P) -> Result<(), P::Stop> {
      to.field::<SingleOf<Vec<u32, A>>, _>(IDS.packed(), Some(&self.ids), sel.want_ids())
    }
  }

  impl<A: Allocator> Whole for PartialLedger<A> {
    type Selector = LedgerSelector;
  }

  impl<A: Allocator> WriteFields<LedgerSelector> for PartialLedger<A> {
    fn write_fields<P: Pass>(&self, sel: &LedgerSelector, to: &mut P) -> Result<(), P::Stop> {
      to.field::<ValueOf<Vec<u32, A>>, _>(IDS.packed(), self.ids.as_ref(), sel.want_ids())
    }
  }

  impl<A: Allocator> Whole for LedgerRef<'_, A> {
    type Selector = LedgerSelector;
  }

  impl<A: Allocator> WriteFields<LedgerSelector> for LedgerRef<'_, A> {
    fn write_fields<P: Pass>(&self, sel: &LedgerSelector, to: &mut P) -> Result<(), P::Stop> {
      to.field::<SingleOf<Vec<u32, A>>, _>(IDS.packed(), Some(&self.ids), sel.want_ids())
    }
  }

  impl<A: Allocator> Whole for PartialLedgerRef<'_, A> {
    type Selector = LedgerSelector;
  }

  impl<A: Allocator> WriteFields<LedgerSelector> for PartialLedgerRef<'_, A> {
    fn write_fields<P: Pass>(&self, sel: &LedgerSelector, to: &mut P) -> Result<(), P::Stop> {
      to.field::<ValueOf<Vec<u32, A>>, _>(IDS.packed(), self.ids.as_ref(), sel.want_ids())
    }
  }

  impl<'de, A: Allocator + Clone> DecodeBody<'de, A> for Ledger<A> {
    fn decode_body(
      r: &mut Reader<'de>,
      cx: &mut DecodeCx<'_, Groto, A>,
    ) -> Result<Self, DecodeError> {
      let at = r.offset();
      let mut ids = None;
      read_fields::<1, _, _>(r, cx, field_of, |field, record| match field {
        LedgerIndex::Ids => {
          record.list::<SingleOf<Vec<u32, A>>, SingleOf<u32>, _, _>(&IDS, &mut ids)
        }
      })?;
      Ok(Self {
        ids: finish_field::<SingleOf<Vec<u32, A>>, _, _>(ids, "Ledger.ids", at, cx)?,
      })
    }
  }

  impl<'de, A: Allocator + Clone> PartialDecodeBody<'de, LedgerSelector, A> for PartialLedger<A> {
    fn partial_decode_body(
      r: &mut Reader<'de>,
      sel: &LedgerSelector,
      cx: &mut DecodeCx<'_, Groto, A>,
    ) -> Result<Self, DecodeError> {
      let mut part = Self { ids: None };
      let wanted = |key| field_of(key).filter(|(field, _)| sel.contains(*field));
      read_fields::<1, _, _>(r, cx, wanted, |field, record| match field {
        LedgerIndex::Ids => record.list_through::<ValueOf<Vec<u32, A>>, SingleOf<u32>, _, _>(
          &IDS,
          &mut part.ids,
          sel.want_ids(),
        ),
      })?;
      Ok(part)
    }
  }

  impl<'a, A: Allocator + Clone + 'a> DecodeBody<'a, A> for LedgerRef<'a, A> {
    fn decode_body(
      r: &mut Reader<'a>,
      cx: &mut DecodeCx<'_, Groto, A>,
    ) -> Result<Self, DecodeError> {
      let at = r.offset();
      let mut ids = None;
      read_fields::<1, _, _>(r, cx, field_of, |field, record| match field {
        LedgerIndex::Ids => record.list_ref::<Vec<u32, A>, u32>(&IDS, &mut ids),
      })?;
      Ok(Self {
        ids: finish_field_ref::<Vec<u32, A>, _>(ids, "Ledger.ids", at, cx)?,
        __meta: Meta::new(),
      })
    }
  }

  impl<'a, A: Allocator + Clone + 'a> PartialDecodeBody<'a, LedgerSelector, A>
    for PartialLedgerRef<'a, A>
  {
    fn partial_decode_body(
      r: &mut Reader<'a>,
      sel: &LedgerSelector,
      cx: &mut DecodeCx<'_, Groto, A>,
    ) -> Result<Self, DecodeError> {
      let mut part = Self {
        ids: None,
        __meta: Meta::new(),
      };
      let wanted = |key| field_of(key).filter(|(field, _)| sel.contains(*field));
      read_fields::<1, _, _>(r, cx, wanted, |field, record| match field {
        LedgerIndex::Ids => {
          record.list_ref_through::<Vec<u32, A>, u32>(&IDS, &mut part.ids, sel.want_ids())
        }
      })?;
      Ok(part)
    }
  }

  grost_proto::groto_codec! {
    message [A: Allocator] Ledger<A>;
    shapes [A: Allocator + Clone] in A: 'a
      Ledger<A> = PartialLedger<A>, LedgerRef<'a, A>, PartialLedgerRef<'a, A>;
  }

  impl<A: Allocator + Clone> Ledger<A> {
    pub fn decode_in(input: &[u8], context: &Context, alloc: A) -> Result<Self, DecodeError> {
      grost_proto::groto::decode_in(input, context, alloc)
    }
  }

  impl Ledger<Named>
  where
    for<'x> Named: DefaultIn<'x>,
  {
    pub fn decode(input: &[u8], context: &Context) -> Result<Self, DecodeError> {
      Self::decode_in(input, context, <Named as Default>::default())
    }
  }

  impl<A: Allocator, B: Allocator + Clone> IntoOwnedShape<Groto, Ledger<B>, B> for LedgerRef<'_, A> {
    fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto, B>) -> Result<Ledger<B>, DecodeError> {
      Ok(Ledger {
        ids: IntoOwnedShape::to_owned_shape(&self.ids, cx)?,
      })
    }
  }

  impl<A: Allocator, B: Allocator + Clone> IntoOwnedShape<Groto, PartialLedger<B>, B>
    for PartialLedgerRef<'_, A>
  {
    fn to_owned_shape(
      &self,
      cx: &mut DecodeCx<'_, Groto, B>,
    ) -> Result<PartialLedger<B>, DecodeError> {
      Ok(PartialLedger {
        ids: IntoOwnedShape::to_owned_shape(&self.ids, cx)?,
      })
    }
  }
}

#[test]
fn non_default_allocator_default_golden() {
  use non_default_golden::{Ledger, PartialLedger};

  let context = Context::default();
  let empty = PartialLedger::default();
  assert!(empty.ids.is_none());

  let mut ids = Vec::new_in(&Global);
  ids.push(7);
  ids.push(42);
  let ledger: Ledger = Ledger { ids };
  let wire = to_vec(&ledger, &context).unwrap();

  let back: Ledger = Ledger::decode_in(&wire, &context, &Global).unwrap();
  assert_eq!(back, ledger);
  let in_global: Ledger<Global> = Ledger::decode_in(&wire, &context, Global).unwrap();
  assert_eq!(in_global.ids.as_slice(), [7, 42]);
  let round = back
    .into_partial_in(&Global)
    .unwrap()
    .complete_in(&Global)
    .unwrap();
  assert_eq!(round, ledger);
}

/// Checks that `Bookmark` implements `Shape<Groto, Global>` and not `Shape<Groto, &Global>` (the
/// negative half is pinned in `refusals.rs`).
#[test]
fn bookmark_shape_under_global() {
  fn is_shape<T: Shape<Groto, Global>>() {}
  is_shape::<Bookmark>();
  is_shape::<Bookmark<Global>>();
}
