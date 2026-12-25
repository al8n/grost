//! ```text
//! type Trade @allocator {
//!   id: u32! = 1        fills: [Fill!]! = 2   marks: [u32!]! = 3
//!   tags: [string]! = 4  raw: bytes! = 5       next: Trade = 6
//! }
//! ```

use core::fmt;

use grost_proto::{
  alloc::{Allocator, DefaultIn, Global},
  context::DecodeCx,
  error::{CompleteError, DecodeError, Edited},
  groto::{
    Context, DecodeBody, Groto, Key, Meta, PartialDecodeBody, Pass, Reader, SingleOf, ValueOf,
    Whole, WriteFields,
    field::{Form, Head, finish_field, finish_field_ref, null_element, read_fields},
    stream::StreamIds,
  },
  limits::Budget,
  narrow::{complete_field, keep_field},
  numbers::Numbers,
  shape::{Complete, IntoOwnedShape, Keep, Message, Never, OwnedShape, Selectable, ascending},
};
use packvec::{Bytes, Utf8Bytes};

use crate::fill::{Fill, FillRef, PartialFill, PartialFillRef};

/// A trade with lists, bytes, and a recursive link, all in one allocator.
#[derive(Clone)]
pub struct Trade<A: Allocator = Global> {
  /// The number of the trade.
  pub id: u32,
  /// The fills in this trade.
  pub fills: Vec<Fill<A>, A>,
  /// Numeric marks.
  pub marks: Vec<u32, A>,
  /// Optional labels.
  pub tags: Vec<Option<Utf8Bytes<A>>, A>,
  /// Opaque payload bytes.
  pub raw: Bytes<A>,
  /// A chained trade.
  pub next: Option<Box<Trade<A>, A>>,
}

impl<A: Allocator> fmt::Debug for Trade<A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Trade")
      .field("id", &self.id)
      .field("fills", &self.fills)
      .field("marks", &self.marks)
      .field("tags", &self.tags)
      .field("raw", &self.raw)
      .field("next", &self.next)
      .finish()
  }
}

impl<A: Allocator> PartialEq for Trade<A> {
  fn eq(&self, other: &Self) -> bool {
    self.id == other.id
      && self.fills == other.fills
      && self.marks == other.marks
      && self.tags == other.tags
      && self.raw == other.raw
      && self.next == other.next
  }
}

/// A part of a [`Trade`]. A field is `None` where it was not wanted, and where it was not there.
#[derive(Clone)]
pub struct PartialTrade<A: Allocator = Global> {
  /// The number of the trade.
  pub id: Option<u32>,
  /// The fills in this trade.
  pub fills: Option<Vec<PartialFill<A>, A>>,
  /// Numeric marks.
  pub marks: Option<Vec<u32, A>>,
  /// Optional labels.
  pub tags: Option<Vec<Option<Utf8Bytes<A>>, A>>,
  /// Opaque payload bytes.
  pub raw: Option<Bytes<A>>,
  /// A chained trade.
  pub next: Option<Box<PartialTrade<A>, A>>,
}

impl<A: Allocator> fmt::Debug for PartialTrade<A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("PartialTrade")
      .field("id", &self.id)
      .field("fills", &self.fills)
      .field("marks", &self.marks)
      .field("tags", &self.tags)
      .field("raw", &self.raw)
      .field("next", &self.next)
      .finish()
  }
}

impl<A: Allocator> PartialEq for PartialTrade<A> {
  fn eq(&self, other: &Self) -> bool {
    self.id == other.id
      && self.fills == other.fills
      && self.marks == other.marks
      && self.tags == other.tags
      && self.raw == other.raw
      && self.next == other.next
  }
}

/// A [`Trade`] that borrows from its input.
pub struct TradeRef<'a, A: Allocator = Global> {
  id: u32,
  fills: Vec<FillRef<'a, A>, A>,
  marks: Numbers<'a, u32, A>,
  tags: Vec<Option<&'a str>, A>,
  raw: &'a [u8],
  next: Option<Box<TradeRef<'a, A>, A>>,
  __meta: Meta<'a, A>,
}

/// A part of a [`Trade`] that borrows from its input.
pub struct PartialTradeRef<'a, A: Allocator = Global> {
  id: Option<u32>,
  fills: Option<Vec<PartialFillRef<'a, A>, A>>,
  marks: Option<Numbers<'a, u32, A>>,
  tags: Option<Vec<Option<&'a str>, A>>,
  raw: Option<&'a [u8]>,
  next: Option<Box<PartialTradeRef<'a, A>, A>>,
  __meta: Meta<'a, A>,
}

grost_proto::borrowed_shape! {
  ['a, A: Allocator + Clone] TradeRef<'a, A> as "TradeRef" {
    /// The number of the trade.
    id -> u32 = copy,
    /// The fills in this trade.
    fills -> &[FillRef<'a, A>] = lend,
    /// Numeric marks.
    marks -> &Numbers<'a, u32, A> = lend,
    /// Optional labels.
    tags -> &[Option<&'a str>] = lend,
    /// Opaque payload bytes.
    raw -> &'a [u8] = copy,
    /// A chained trade.
    next -> Option<&TradeRef<'a, A>> = as_deref,
  }
}

grost_proto::borrowed_shape! {
  ['a, A: Allocator + Clone] PartialTradeRef<'a, A> as "PartialTradeRef" {
    /// The number of the trade. `None` where it was not wanted, and where it was not there.
    id -> Option<u32> = copy,
    /// The fills in this trade. `None` where it was not wanted, and where it was not there.
    fills -> Option<&[PartialFillRef<'a, A>]> = as_deref,
    /// Numeric marks. `None` where it was not wanted, and where it was not there.
    marks -> Option<&Numbers<'a, u32, A>> = as_ref,
    /// Optional labels. `None` where it was not wanted, and where it was not there.
    tags -> Option<&[Option<&'a str>]> = as_deref,
    /// Opaque payload bytes. `None` where it was not wanted, and where it was not there.
    raw -> Option<&'a [u8]> = copy,
    /// A chained trade. `None` where it was not wanted, and where it was not there.
    next -> Option<&PartialTradeRef<'a, A>> = as_deref,
  }
}

grost_proto::message_selector! {
  /// What is wanted of a [`Trade`].
  tagged pub TradeSelector [; A] TradeIndex 1 {
    id want_id set_id set_id_in: <u32 as Selectable>::Selector = Id 0,
    fills want_fills set_fills set_fills_in: <Vec<Fill> as Selectable>::Selector = Fills 1,
    marks want_marks set_marks set_marks_in: <Vec<u32> as Selectable>::Selector = Marks 2,
    tags want_tags set_tags set_tags_in: <Vec<Option<Utf8Bytes>> as Selectable>::Selector = Tags 3,
    raw want_raw set_raw set_raw_in: <Bytes as Selectable>::Selector = Raw 4,
    next want_next set_next set_next_in: TradeSelector<A> = Next 5,
  }
}

impl<A: Allocator + Clone> Selectable for Trade<A> {
  type Selector = TradeSelector<A>;
  type Null = Never;
}

impl<A: Allocator + Clone> Message for Trade<A> {
  type Index = TradeIndex;
  const NAME: &'static str = "Trade";
  const TAGS: &'static [u32] = ascending(&[1, 2, 3, 4, 5, 6]);

  fn selects(sel: &Self::Selector, field: TradeIndex) -> bool {
    sel.contains(field)
  }
}

impl<A: Allocator + Clone> OwnedShape for Trade<A> {
  type Partial = PartialTrade<A>;
  type PartialValue = PartialTrade<A>;
}

impl<A: Allocator + Clone> Complete<A> for Trade<A> {
  fn into_partial(self, budget: &mut Budget<A>) -> Result<Self::Partial, CompleteError> {
    Ok(PartialTrade {
      id: Complete::into_partial_value(self.id, budget)?,
      fills: Complete::into_partial_value(self.fills, budget)?,
      marks: Complete::into_partial_value(self.marks, budget)?,
      tags: Complete::into_partial_value(self.tags, budget)?,
      raw: Complete::into_partial_value(self.raw, budget)?,
      next: Complete::into_partial_value(self.next, budget)?,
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
      id: complete_field::<u32, _>(partial.id, "Trade.id", budget)?,
      fills: complete_field::<Vec<Fill<A>, A>, _>(partial.fills, "Trade.fills", budget)?,
      marks: complete_field::<Vec<u32, A>, _>(partial.marks, "Trade.marks", budget)?,
      tags: complete_field::<Vec<Option<Utf8Bytes<A>>, A>, _>(partial.tags, "Trade.tags", budget)?,
      raw: complete_field::<Bytes<A>, _>(partial.raw, "Trade.raw", budget)?,
      next: complete_field::<Option<Box<Trade<A>, A>>, _>(partial.next, "Trade.next", budget)?,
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
  [] Trade, PartialTrade;
  [A: Allocator + Clone] in A: Trade<A>, PartialTrade<A> {
    id, fills, marks, tags, raw, next,
  }
}

impl<A: Allocator, __S: Allocator + Clone> Keep<TradeSelector<__S>> for PartialTrade<A> {
  #[deny(unused_variables)]
  fn keep(&mut self, sel: &TradeSelector<__S>) -> Result<(), Edited> {
    let Self {
      id,
      fills,
      marks,
      tags,
      raw,
      next,
    } = self;
    keep_field(id, sel.want_id())?;
    keep_field(fills, sel.want_fills())?;
    keep_field(marks, sel.want_marks())?;
    keep_field(tags, sel.want_tags())?;
    keep_field(raw, sel.want_raw())?;
    keep_field(next, sel.want_next())?;
    Ok(())
  }
}

impl<A: Allocator, __S: Allocator + Clone> Keep<TradeSelector<__S>> for PartialTradeRef<'_, A> {
  #[deny(unused_variables)]
  fn keep(&mut self, sel: &TradeSelector<__S>) -> Result<(), Edited> {
    let Self {
      id,
      fills,
      marks,
      tags,
      raw,
      next,
      __meta: _,
    } = self;
    keep_field(id, sel.want_id())?;
    keep_field(fills, sel.want_fills())?;
    keep_field(marks, sel.want_marks())?;
    keep_field(tags, sel.want_tags())?;
    keep_field(raw, sel.want_raw())?;
    keep_field(next, sel.want_next())?;
    Ok(())
  }
}

const ID: Head = Head::field::<SingleOf<u32>>(1);
const FILLS: StreamIds = StreamIds::list::<SingleOf<Fill>>(2);
const MARKS: StreamIds = StreamIds::list::<SingleOf<u32>>(3);
const TAGS: StreamIds = StreamIds::list::<SingleOf<Option<Utf8Bytes>>>(4);
const RAW: Head = Head::field::<SingleOf<Bytes>>(5);
const NEXT: Head = Head::field::<SingleOf<Option<Box<Trade>>>>(6);

/// Which field a record belongs to, and in which form. `None`: an unknown field.
#[inline(always)]
fn field_of(key: Key) -> Option<(TradeIndex, Form)> {
  const ID_VALUE: u32 = ID.identifier();
  const FILLS_PACKED: u32 = FILLS.packed().identifier();
  const FILLS_ELEMENT: u32 = FILLS.element().identifier();
  const MARKS_PACKED: u32 = MARKS.packed().identifier();
  const MARKS_ELEMENT: u32 = MARKS.element().identifier();
  const TAGS_PACKED: u32 = TAGS.packed().identifier();
  const TAGS_ELEMENT: u32 = TAGS.element().identifier();
  const RAW_VALUE: u32 = RAW.identifier();
  const NEXT_VALUE: u32 = NEXT.identifier();
  match key.identifier() {
    ID_VALUE => Some((TradeIndex::Id, Form::Value)),
    FILLS_PACKED => Some((TradeIndex::Fills, Form::Packed)),
    FILLS_ELEMENT => Some((TradeIndex::Fills, Form::Element)),
    MARKS_PACKED => Some((TradeIndex::Marks, Form::Packed)),
    MARKS_ELEMENT => Some((TradeIndex::Marks, Form::Element)),
    TAGS_PACKED => Some((TradeIndex::Tags, Form::Packed)),
    TAGS_ELEMENT => Some((TradeIndex::Tags, Form::Element)),
    RAW_VALUE => Some((TradeIndex::Raw, Form::Value)),
    NEXT_VALUE => Some((TradeIndex::Next, Form::Value)),
    _ => null_element(key, <Trade>::TAGS, TradeIndex::at),
  }
}

impl<A: Allocator + Clone> Whole for Trade<A> {
  type Selector = TradeSelector;
}

impl<A: Allocator + Clone, __S: Allocator + Clone> WriteFields<TradeSelector<__S>> for Trade<A> {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &TradeSelector<__S>, to: &mut P) -> Result<(), P::Stop> {
    let Self {
      id,
      fills,
      marks,
      tags,
      raw,
      next,
    } = self;
    to.field::<SingleOf<u32>, _>(&ID, Some(id), sel.want_id())?;
    to.field::<SingleOf<Vec<Fill<A>, A>>, _>(FILLS.packed(), Some(fills), sel.want_fills())?;
    to.field::<SingleOf<Vec<u32, A>>, _>(MARKS.packed(), Some(marks), sel.want_marks())?;
    to.field::<SingleOf<Vec<Option<Utf8Bytes<A>>, A>>, _>(
      TAGS.packed(),
      Some(tags),
      sel.want_tags(),
    )?;
    to.field::<SingleOf<Bytes<A>>, _>(&RAW, Some(raw), sel.want_raw())?;
    to.field::<SingleOf<Option<Box<Trade<__S>, __S>>>, _>(&NEXT, Some(next), sel.want_next())?;
    Ok(())
  }
}

impl<A: Allocator + Clone> Whole for PartialTrade<A> {
  type Selector = TradeSelector;
}

impl<A: Allocator + Clone, __S: Allocator + Clone> WriteFields<TradeSelector<__S>>
  for PartialTrade<A>
{
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &TradeSelector<__S>, to: &mut P) -> Result<(), P::Stop> {
    let Self {
      id,
      fills,
      marks,
      tags,
      raw,
      next,
    } = self;
    to.field::<ValueOf<u32>, _>(&ID, id.as_ref(), sel.want_id())?;
    to.field::<ValueOf<Vec<Fill<A>, A>>, _>(FILLS.packed(), fills.as_ref(), sel.want_fills())?;
    to.field::<ValueOf<Vec<u32, A>>, _>(MARKS.packed(), marks.as_ref(), sel.want_marks())?;
    to.field::<ValueOf<Vec<Option<Utf8Bytes<A>>, A>>, _>(
      TAGS.packed(),
      tags.as_ref(),
      sel.want_tags(),
    )?;
    to.field::<ValueOf<Bytes<A>>, _>(&RAW, raw.as_ref(), sel.want_raw())?;
    to.field::<ValueOf<Option<Box<Trade<__S>, __S>>>, _>(&NEXT, next.as_ref(), sel.want_next())?;
    Ok(())
  }
}

impl<A: Allocator + Clone> Whole for TradeRef<'_, A> {
  type Selector = TradeSelector;
}

impl<A: Allocator + Clone, __S: Allocator + Clone> WriteFields<TradeSelector<__S>>
  for TradeRef<'_, A>
{
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &TradeSelector<__S>, to: &mut P) -> Result<(), P::Stop> {
    let Self {
      id,
      fills,
      marks,
      tags,
      raw,
      next,
      __meta: _,
    } = self;
    to.field::<SingleOf<u32>, _>(&ID, Some(id), sel.want_id())?;
    to.field::<SingleOf<Vec<Fill<A>, A>>, _>(FILLS.packed(), Some(fills), sel.want_fills())?;
    to.field::<SingleOf<Vec<u32, A>>, _>(MARKS.packed(), Some(marks), sel.want_marks())?;
    to.field::<SingleOf<Vec<Option<Utf8Bytes<A>>, A>>, _>(
      TAGS.packed(),
      Some(tags),
      sel.want_tags(),
    )?;
    to.field::<SingleOf<Bytes<A>>, _>(&RAW, Some(raw), sel.want_raw())?;
    to.field::<SingleOf<Option<Box<Trade<__S>, __S>>>, _>(&NEXT, Some(next), sel.want_next())?;
    Ok(())
  }
}

impl<A: Allocator + Clone> Whole for PartialTradeRef<'_, A> {
  type Selector = TradeSelector;
}

impl<A: Allocator + Clone, __S: Allocator + Clone> WriteFields<TradeSelector<__S>>
  for PartialTradeRef<'_, A>
{
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &TradeSelector<__S>, to: &mut P) -> Result<(), P::Stop> {
    let Self {
      id,
      fills,
      marks,
      tags,
      raw,
      next,
      __meta: _,
    } = self;
    to.field::<ValueOf<u32>, _>(&ID, id.as_ref(), sel.want_id())?;
    to.field::<ValueOf<Vec<Fill<A>, A>>, _>(FILLS.packed(), fills.as_ref(), sel.want_fills())?;
    to.field::<ValueOf<Vec<u32, A>>, _>(MARKS.packed(), marks.as_ref(), sel.want_marks())?;
    to.field::<ValueOf<Vec<Option<Utf8Bytes<A>>, A>>, _>(
      TAGS.packed(),
      tags.as_ref(),
      sel.want_tags(),
    )?;
    to.field::<ValueOf<Bytes<A>>, _>(&RAW, raw.as_ref(), sel.want_raw())?;
    to.field::<ValueOf<Option<Box<Trade<__S>, __S>>>, _>(&NEXT, next.as_ref(), sel.want_next())?;
    Ok(())
  }
}

impl<A: Allocator + Clone> Trade<A> {
  /// `old` is what an earlier body of the message gave.
  #[deny(unused_variables)]
  fn __read(
    old: Option<Self>,
    r: &mut Reader<'_>,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<Self, DecodeError> {
    let at = r.offset();
    let mut id = None;
    let mut fills = None;
    let mut marks = None;
    let mut tags = None;
    let mut raw = None;
    let mut next = None;
    if let Some(Self {
      id: old_id,
      fills: old_fills,
      marks: old_marks,
      tags: old_tags,
      raw: old_raw,
      next: old_next,
    }) = old
    {
      id = Some(old_id);
      fills = Some(old_fills);
      marks = Some(old_marks);
      tags = Some(old_tags);
      raw = Some(old_raw);
      next = Some(old_next);
    }
    read_fields::<1, _, _>(r, cx, field_of, |field, record| match field {
      TradeIndex::Id => record.value::<SingleOf<u32>, _>(&mut id),
      TradeIndex::Fills => {
        record.list::<SingleOf<Vec<Fill<A>, A>>, SingleOf<Fill<A>>, _, _>(&FILLS, &mut fills)
      }
      TradeIndex::Marks => {
        record.list::<SingleOf<Vec<u32, A>>, SingleOf<u32>, _, _>(&MARKS, &mut marks)
      }
      TradeIndex::Tags => record
        .list::<SingleOf<Vec<Option<Utf8Bytes<A>>, A>>, SingleOf<Option<Utf8Bytes<A>>>, _, _>(
          &TAGS, &mut tags,
        ),
      TradeIndex::Raw => record.value::<SingleOf<Bytes<A>>, _>(&mut raw),
      TradeIndex::Next => record.value::<SingleOf<Option<Box<Trade<A>, A>>>, _>(&mut next),
    })?;
    Ok(Self {
      id: finish_field::<SingleOf<u32>, _, _>(id, "Trade.id", at, cx)?,
      fills: finish_field::<SingleOf<Vec<Fill<A>, A>>, _, _>(fills, "Trade.fills", at, cx)?,
      marks: finish_field::<SingleOf<Vec<u32, A>>, _, _>(marks, "Trade.marks", at, cx)?,
      tags: finish_field::<SingleOf<Vec<Option<Utf8Bytes<A>>, A>>, _, _>(
        tags,
        "Trade.tags",
        at,
        cx,
      )?,
      raw: finish_field::<SingleOf<Bytes<A>>, _, _>(raw, "Trade.raw", at, cx)?,
      next: finish_field::<SingleOf<Option<Box<Trade<A>, A>>>, _, _>(next, "Trade.next", at, cx)?,
    })
  }
}

impl<'de, A: Allocator + Clone> DecodeBody<'de, A> for Trade<A> {
  fn decode_body(
    r: &mut Reader<'de>,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<Self, DecodeError> {
    Self::__read(None, r, cx)
  }

  fn merge_body(
    self,
    r: &mut Reader<'de>,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<Self, DecodeError> {
    Self::__read(Some(self), r, cx)
  }
}

impl<'de, A: Allocator + Clone, __S: Allocator + Clone>
  PartialDecodeBody<'de, TradeSelector<__S>, A> for PartialTrade<A>
{
  fn partial_decode_body(
    r: &mut Reader<'de>,
    sel: &TradeSelector<__S>,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<Self, DecodeError> {
    Self {
      id: None,
      fills: None,
      marks: None,
      tags: None,
      raw: None,
      next: None,
    }
    .partial_merge_body(r, sel, cx)
  }

  fn partial_merge_body(
    mut self,
    r: &mut Reader<'de>,
    sel: &TradeSelector<__S>,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<Self, DecodeError> {
    let wanted = |key| field_of(key).filter(|(field, _)| sel.contains(*field));
    read_fields::<1, _, _>(r, cx, wanted, |field, record| {
      match field {
      TradeIndex::Id => record.value_through::<ValueOf<u32>, _>(&mut self.id, sel.want_id()),
      TradeIndex::Fills => record.list_through::<ValueOf<Vec<Fill<A>, A>>, SingleOf<Fill<A>>, _, _>(&FILLS, &mut self.fills, sel.want_fills()),
      TradeIndex::Marks => record.list_through::<ValueOf<Vec<u32, A>>, SingleOf<u32>, _, _>(&MARKS, &mut self.marks, sel.want_marks()),
      TradeIndex::Tags => record.list_through::<ValueOf<Vec<Option<Utf8Bytes<A>>, A>>, SingleOf<Option<Utf8Bytes<A>>>, _, _>(&TAGS, &mut self.tags, sel.want_tags()),
      TradeIndex::Raw => record.value_through::<ValueOf<Bytes<A>>, _>(&mut self.raw, sel.want_raw()),
      TradeIndex::Next => record.value_through::<ValueOf<Option<Box<Trade<__S>, __S>>>, _>(&mut self.next, sel.want_next()),
    }
    })?;
    Ok(self)
  }
}

impl<'a, A: Allocator + Clone + 'a> DecodeBody<'a, A> for TradeRef<'a, A> {
  fn decode_body(r: &mut Reader<'a>, cx: &mut DecodeCx<'_, Groto, A>) -> Result<Self, DecodeError> {
    let at = r.offset();
    let mut id = None;
    let mut fills = None;
    let mut marks = None;
    let mut tags = None;
    let mut raw = None;
    let mut next = None;
    read_fields::<1, _, _>(r, cx, field_of, |field, record| match field {
      TradeIndex::Id => record.value_ref::<u32>(&mut id),
      TradeIndex::Fills => record.list_ref::<Vec<Fill<A>, A>, Fill<A>>(&FILLS, &mut fills),
      TradeIndex::Marks => record.list_ref::<Vec<u32, A>, u32>(&MARKS, &mut marks),
      TradeIndex::Tags => {
        record.list_ref::<Vec<Option<Utf8Bytes<A>>, A>, Option<Utf8Bytes<A>>>(&TAGS, &mut tags)
      }
      TradeIndex::Raw => record.value_ref::<Bytes<A>>(&mut raw),
      TradeIndex::Next => record.value_ref::<Option<Box<Trade<A>, A>>>(&mut next),
    })?;
    Ok(Self {
      id: finish_field_ref::<u32, _>(id, "Trade.id", at, cx)?,
      fills: finish_field_ref::<Vec<Fill<A>, A>, _>(fills, "Trade.fills", at, cx)?,
      marks: finish_field_ref::<Vec<u32, A>, _>(marks, "Trade.marks", at, cx)?,
      tags: finish_field_ref::<Vec<Option<Utf8Bytes<A>>, A>, _>(tags, "Trade.tags", at, cx)?,
      raw: finish_field_ref::<Bytes<A>, _>(raw, "Trade.raw", at, cx)?,
      next: finish_field_ref::<Option<Box<Trade<A>, A>>, _>(next, "Trade.next", at, cx)?,
      __meta: Meta::new(),
    })
  }
}

impl<'a, A: Allocator + Clone + 'a, __S: Allocator + Clone>
  PartialDecodeBody<'a, TradeSelector<__S>, A> for PartialTradeRef<'a, A>
{
  fn partial_decode_body(
    r: &mut Reader<'a>,
    sel: &TradeSelector<__S>,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<Self, DecodeError> {
    let mut part = Self {
      id: None,
      fills: None,
      marks: None,
      tags: None,
      raw: None,
      next: None,
      __meta: Meta::new(),
    };
    let wanted = |key| field_of(key).filter(|(field, _)| sel.contains(*field));
    read_fields::<1, _, _>(r, cx, wanted, |field, record| match field {
      TradeIndex::Id => record.value_ref_through::<u32>(&mut part.id, sel.want_id()),
      TradeIndex::Fills => record.list_ref_through::<Vec<Fill<A>, A>, Fill<A>>(
        &FILLS,
        &mut part.fills,
        sel.want_fills(),
      ),
      TradeIndex::Marks => {
        record.list_ref_through::<Vec<u32, A>, u32>(&MARKS, &mut part.marks, sel.want_marks())
      }
      TradeIndex::Tags => record
        .list_ref_through::<Vec<Option<Utf8Bytes<A>>, A>, Option<Utf8Bytes<A>>>(
          &TAGS,
          &mut part.tags,
          sel.want_tags(),
        ),
      TradeIndex::Raw => record.value_ref_through::<Bytes<A>>(&mut part.raw, sel.want_raw()),
      TradeIndex::Next => record
        .value_ref_as::<ValueOf<Option<Box<Trade<__S>, __S>>>, _>(&mut part.next, sel.want_next()),
    })?;
    Ok(part)
  }
}

grost_proto::groto_codec! {
  message [A: Allocator + Clone,] Trade<A> as [__S: Allocator + Clone] Trade<__S>;
  shapes [A: Allocator + Clone,] in A: 'a
    Trade<A> = PartialTrade<A>, TradeRef<'a, A>, PartialTradeRef<'a, A>
    as [__S: Allocator + Clone] Trade<__S>;
  read_part ['a, A: Allocator + Clone + 'a, __S: Allocator + Clone] in A: 'a
    PartialTradeRef<'a, A> as Trade<__S>;
}

impl<A: Allocator + Clone> Trade<A> {
  /// Reads a [`Trade`] from `input`, taking its memory from `alloc`.
  ///
  /// # Errors
  ///
  /// Those of [`grost_proto::groto::decode_in`].
  pub fn decode_in(input: &[u8], context: &Context, alloc: A) -> Result<Self, DecodeError> {
    grost_proto::groto::decode_in(input, context, alloc)
  }
}

impl Trade<Global>
where
  for<'x> Global: DefaultIn<'x>,
{
  /// Reads a [`Trade`] from `input`, taking its memory from the default allocator.
  ///
  /// # Errors
  ///
  /// Those of [`grost_proto::groto::decode`].
  pub fn decode(input: &[u8], context: &Context) -> Result<Self, DecodeError> {
    Self::decode_in(input, context, Global)
  }
}

impl<A: Allocator, B: Allocator + Clone> IntoOwnedShape<Groto, Trade<B>, B> for TradeRef<'_, A> {
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto, B>) -> Result<Trade<B>, DecodeError> {
    Ok(Trade {
      id: IntoOwnedShape::to_owned_shape(&self.id, cx)?,
      fills: IntoOwnedShape::to_owned_shape(&self.fills, cx)?,
      marks: IntoOwnedShape::to_owned_shape(&self.marks, cx)?,
      tags: IntoOwnedShape::to_owned_shape(&self.tags, cx)?,
      raw: IntoOwnedShape::to_owned_shape(&self.raw, cx)?,
      next: IntoOwnedShape::to_owned_shape(&self.next, cx)?,
    })
  }
}

impl<A: Allocator, B: Allocator + Clone> IntoOwnedShape<Groto, PartialTrade<B>, B>
  for PartialTradeRef<'_, A>
{
  fn to_owned_shape(
    &self,
    cx: &mut DecodeCx<'_, Groto, B>,
  ) -> Result<PartialTrade<B>, DecodeError> {
    Ok(PartialTrade {
      id: IntoOwnedShape::to_owned_shape(&self.id, cx)?,
      fills: IntoOwnedShape::to_owned_shape(&self.fills, cx)?,
      marks: IntoOwnedShape::to_owned_shape(&self.marks, cx)?,
      tags: IntoOwnedShape::to_owned_shape(&self.tags, cx)?,
      raw: IntoOwnedShape::to_owned_shape(&self.raw, cx)?,
      next: IntoOwnedShape::to_owned_shape(&self.next, cx)?,
    })
  }
}
