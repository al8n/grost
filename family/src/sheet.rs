//! ```text
//! type Sheet<T> @allocator {
//!   items: [T]! = 1   maybe: T = 2   first: T! = 3
//!   feed: [T]! = 4                                   # a stream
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
    field::{Form, Head, finish_field, finish_field_ref, list_form, read_fields, value_form},
    stream::StreamIds,
  },
  limits::Budget,
  narrow::{complete_field, keep_field},
  shape::{
    Arg, Complete, CompleteArg, EncodeParam, IntoOwnedShape, Keep, Message, Never, OwnedArg,
    OwnedShape, Param, Selectable, Shape, ascending,
  },
};
use vitrina::Nullness;

use crate::{NonNull, Scope};

/// A generic sheet of items in the caller's allocator.
#[derive(Clone)]
pub struct Sheet<T: Nullness<Scope>, A: Allocator = Global> {
  /// What stands on the sheet.
  pub items: Vec<T, A>,
  /// One more, which can be null where `T` can.
  pub maybe: T,
  /// The first of all, which is never null.
  pub first: T::NonNull,
  /// What came since.
  pub feed: Vec<T, A>,
}

impl<T: Nullness<Scope> + fmt::Debug, A: Allocator> fmt::Debug for Sheet<T, A>
where
  T::NonNull: fmt::Debug,
{
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Sheet")
      .field("items", &self.items)
      .field("maybe", &self.maybe)
      .field("first", &self.first)
      .field("feed", &self.feed)
      .finish()
  }
}

impl<T: Nullness<Scope> + PartialEq, A: Allocator> PartialEq for Sheet<T, A>
where
  T::NonNull: PartialEq,
{
  fn eq(&self, other: &Self) -> bool {
    self.items == other.items
      && self.maybe == other.maybe
      && self.first == other.first
      && self.feed == other.feed
  }
}

/// A part of a [`Sheet`]. A field is `None` where it was not wanted, and where it was not there.
#[derive(Clone)]
pub struct PartialSheet<T: OwnedShape, A: Allocator = Global> {
  /// What stands on the sheet.
  pub items: Option<Vec<T::Partial, A>>,
  /// One more, which can be null where `T` can.
  pub maybe: Option<T::PartialValue>,
  /// The first of all, which is never null.
  pub first: Option<T::PartialValue>,
  /// What came since.
  pub feed: Option<Vec<T::Partial, A>>,
}

impl<T: OwnedShape, A: Allocator> fmt::Debug for PartialSheet<T, A>
where
  T::Partial: fmt::Debug,
  T::PartialValue: fmt::Debug,
{
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("PartialSheet")
      .field("items", &self.items)
      .field("maybe", &self.maybe)
      .field("first", &self.first)
      .field("feed", &self.feed)
      .finish()
  }
}

impl<T: OwnedShape, A: Allocator> PartialEq for PartialSheet<T, A>
where
  T::Partial: PartialEq,
  T::PartialValue: PartialEq,
{
  fn eq(&self, other: &Self) -> bool {
    self.items == other.items
      && self.maybe == other.maybe
      && self.first == other.first
      && self.feed == other.feed
  }
}

/// A [`Sheet`] that borrows from its input.
#[allow(explicit_outlives_requirements)]
pub struct SheetRef<'a, T: Param<Scope, Groto, A> + 'a, A: Allocator + Clone + 'a = Global> {
  items: T::ListRef<'a>,
  maybe: T::Ref<'a>,
  first: <NonNull<T> as Shape<Groto, A>>::Ref<'a>,
  feed: T::ListRef<'a>,
  __meta: Meta<'a, A>,
}

/// A part of a [`Sheet`] that borrows from its input.
#[allow(explicit_outlives_requirements)]
pub struct PartialSheetRef<'a, T: Param<Scope, Groto, A> + 'a, A: Allocator + Clone + 'a = Global> {
  items: Option<T::PartialListRef<'a>>,
  maybe: Option<T::PartialRefValue<'a>>,
  first: Option<T::PartialRefValue<'a>>,
  feed: Option<T::PartialListRef<'a>>,
  __meta: Meta<'a, A>,
}

grost_proto::borrowed_shape! {
  ['a, T: Param<Scope, Groto, A> + 'a, A: Allocator + Clone + 'a] SheetRef<'a, T, A> as "SheetRef" {
    /// What stands on the sheet.
    items -> &T::ListRef<'a> = lend,
    /// One more, which can be null where `T` can.
    maybe -> &T::Ref<'a> = lend,
    /// The first of all, which is never null.
    first -> &<NonNull<T> as Shape<Groto, A>>::Ref<'a> = lend,
    /// What came since.
    feed -> &T::ListRef<'a> = lend,
  }
}

grost_proto::borrowed_shape! {
  ['a, T: Param<Scope, Groto, A> + 'a, A: Allocator + Clone + 'a] PartialSheetRef<'a, T, A> as "PartialSheetRef" {
    /// What stands on the sheet. `None` where it was not wanted, and where it was not there.
    items -> Option<&T::PartialListRef<'a>> = as_ref,
    /// One more, which can be null where `T` can. `None` where it was not wanted, and where it was not there.
    maybe -> Option<&T::PartialRefValue<'a>> = as_ref,
    /// The first of all, which is never null. `None` where it was not wanted, and where it was not there.
    first -> Option<&T::PartialRefValue<'a>> = as_ref,
    /// What came since. `None` where it was not wanted, and where it was not there.
    feed -> Option<&T::PartialListRef<'a>> = as_ref,
  }
}

grost_proto::message_selector! {
  /// What is wanted of a [`Sheet`].
  tagged pub SheetSelector [S; A] SheetIndex 1 {
    items want_items set_items set_items_in: S = Items 0,
    maybe want_maybe set_maybe set_maybe_in: S = Maybe 1,
    first want_first set_first set_first_in: S = First 2,
    feed want_feed set_feed set_feed_in: S = Feed 3,
  }
}

impl<T: Arg<Scope>, A: Allocator + Clone> Selectable for Sheet<T, A> {
  type Selector = SheetSelector<T::Selector, A>;
  type Null = Never;
}

impl<T: Arg<Scope>, A: Allocator + Clone> Message for Sheet<T, A> {
  type Index = SheetIndex;
  const NAME: &'static str = "Sheet";
  const TAGS: &'static [u32] = ascending(&[1, 2, 3, 4]);

  fn selects(sel: &Self::Selector, field: SheetIndex) -> bool {
    sel.contains(field)
  }
}

impl<T: OwnedArg<Scope>, A: Allocator + Clone> OwnedShape for Sheet<T, A> {
  type Partial = PartialSheet<T, A>;
  type PartialValue = PartialSheet<T, A>;
}

impl<T: CompleteArg<Scope, A>, A: Allocator + Clone> Complete<A> for Sheet<T, A> {
  fn into_partial(self, budget: &mut Budget<A>) -> Result<Self::Partial, CompleteError> {
    Ok(PartialSheet {
      items: Complete::into_partial_value(self.items, budget)?,
      maybe: Complete::into_partial_value(self.maybe, budget)?,
      first: Complete::into_partial_value(self.first, budget)?,
      feed: Complete::into_partial_value(self.feed, budget)?,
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
      items: complete_field::<Vec<T, A>, _>(partial.items, "Sheet.items", budget)?,
      maybe: complete_field::<T, _>(partial.maybe, "Sheet.maybe", budget)?,
      first: complete_field::<NonNull<T>, _>(partial.first, "Sheet.first", budget)?,
      feed: complete_field::<Vec<T, A>, _>(partial.feed, "Sheet.feed", budget)?,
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
  [T: CompleteArg<Scope>] Sheet<T>, PartialSheet<T>;
  [T: CompleteArg<Scope, A>, A: Allocator + Clone] in A: Sheet<T, A>, PartialSheet<T, A> {
    items, maybe, first, feed,
  }
}

impl<T: OwnedShape, A: Allocator, __S: Allocator + Clone> Keep<SheetSelector<T::Selector, __S>>
  for PartialSheet<T, A>
{
  #[deny(unused_variables)]
  fn keep(&mut self, sel: &SheetSelector<T::Selector, __S>) -> Result<(), Edited> {
    let Self {
      items,
      maybe,
      first,
      feed,
    } = self;
    keep_field(items, sel.want_items())?;
    keep_field(maybe, sel.want_maybe())?;
    keep_field(first, sel.want_first())?;
    keep_field(feed, sel.want_feed())?;
    Ok(())
  }
}

impl<T: Param<Scope, Groto, A>, A: Allocator + Clone, __S: Allocator + Clone>
  Keep<SheetSelector<T::Selector, __S>> for PartialSheetRef<'_, T, A>
{
  #[deny(unused_variables)]
  fn keep(&mut self, sel: &SheetSelector<T::Selector, __S>) -> Result<(), Edited> {
    let Self {
      items,
      maybe,
      first,
      feed,
      __meta: _,
    } = self;
    keep_field(items, sel.want_items())?;
    keep_field(maybe, sel.want_maybe())?;
    keep_field(first, sel.want_first())?;
    keep_field(feed, sel.want_feed())?;
    Ok(())
  }
}

// They depend on `T`, so they are no constants of the module.
impl<T: EncodeParam<Scope, Groto>> Sheet<T> {
  const __ITEMS: StreamIds = StreamIds::list::<SingleOf<T>>(1);
  const __MAYBE: Head = Head::field::<SingleOf<T>>(2);
  const __FIRST: Head = Head::field::<SingleOf<NonNull<T>>>(3);
  const __FEED: StreamIds = StreamIds::list::<SingleOf<T>>(4);
}

/// Which field a record belongs to, and in which form. `None`: an unknown field.
///
/// It matches the tag, and then compares the wire type: that of a type parameter is no constant that a
/// pattern can hold.
#[inline(always)]
fn field_of<T: EncodeParam<Scope, Groto>>(key: Key) -> Option<(SheetIndex, Form)> {
  let (field, form) = match key.tag() {
    1 => (SheetIndex::Items, list_form::<SingleOf<T>>(key)),
    2 => (SheetIndex::Maybe, value_form::<T>(key)),
    3 => (SheetIndex::First, value_form::<NonNull<T>>(key)),
    4 => (SheetIndex::Feed, list_form::<SingleOf<T>>(key)),
    _ => return None,
  };
  form.map(|form| (field, form))
}

impl<T: EncodeParam<Scope, Groto>, A: Allocator + Clone> Whole for Sheet<T, A> {
  type Selector = SheetSelector<T::Selector>;
}

impl<T: EncodeParam<Scope, Groto>, A: Allocator + Clone, __S: Allocator + Clone>
  WriteFields<SheetSelector<T::Selector, __S>> for Sheet<T, A>
{
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(
    &self,
    sel: &SheetSelector<T::Selector, __S>,
    to: &mut P,
  ) -> Result<(), P::Stop> {
    let Self {
      items,
      maybe,
      first,
      feed,
    } = self;
    to.field::<SingleOf<Vec<T, A>>, _>(
      Sheet::<T>::__ITEMS.packed(),
      Some(items),
      sel.want_items(),
    )?;
    to.field::<SingleOf<T>, _>(&Sheet::<T>::__MAYBE, Some(maybe), sel.want_maybe())?;
    to.field::<SingleOf<NonNull<T>>, _>(&Sheet::<T>::__FIRST, Some(first), sel.want_first())?;
    to.list::<SingleOf<T>, _, _>(&Sheet::<T>::__FEED, Some(feed), sel.want_feed())?;
    Ok(())
  }
}

impl<T: Param<Scope, Groto, A>, A: Allocator + Clone> Whole for PartialSheet<T, A> {
  type Selector = SheetSelector<T::Selector>;
}

impl<T: Param<Scope, Groto, A>, A: Allocator + Clone, __S: Allocator + Clone>
  WriteFields<SheetSelector<T::Selector, __S>> for PartialSheet<T, A>
{
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(
    &self,
    sel: &SheetSelector<T::Selector, __S>,
    to: &mut P,
  ) -> Result<(), P::Stop> {
    let Self {
      items,
      maybe,
      first,
      feed,
    } = self;
    to.field::<ValueOf<Vec<T, A>>, _>(
      Sheet::<T>::__ITEMS.packed(),
      items.as_ref(),
      sel.want_items(),
    )?;
    to.field::<ValueOf<T>, _>(&Sheet::<T>::__MAYBE, maybe.as_ref(), sel.want_maybe())?;
    to.field::<ValueOf<NonNull<T>>, _>(&Sheet::<T>::__FIRST, first.as_ref(), sel.want_first())?;
    to.list::<SingleOf<T>, _, _>(&Sheet::<T>::__FEED, feed.as_ref(), sel.want_feed())?;
    Ok(())
  }
}

impl<T: Param<Scope, Groto, A>, A: Allocator + Clone> Whole for SheetRef<'_, T, A> {
  type Selector = SheetSelector<T::Selector>;
}

impl<T: Param<Scope, Groto, A>, A: Allocator + Clone, __S: Allocator + Clone>
  WriteFields<SheetSelector<T::Selector, __S>> for SheetRef<'_, T, A>
{
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(
    &self,
    sel: &SheetSelector<T::Selector, __S>,
    to: &mut P,
  ) -> Result<(), P::Stop> {
    let Self {
      items,
      maybe,
      first,
      feed,
      __meta: _,
    } = self;
    to.field::<SingleOf<Vec<T, A>>, _>(
      Sheet::<T>::__ITEMS.packed(),
      Some(items),
      sel.want_items(),
    )?;
    to.field::<SingleOf<T>, _>(&Sheet::<T>::__MAYBE, Some(maybe), sel.want_maybe())?;
    to.field::<SingleOf<NonNull<T>>, _>(&Sheet::<T>::__FIRST, Some(first), sel.want_first())?;
    to.list::<SingleOf<T>, _, _>(&Sheet::<T>::__FEED, Some(feed), sel.want_feed())?;
    Ok(())
  }
}

impl<T: Param<Scope, Groto, A>, A: Allocator + Clone> Whole for PartialSheetRef<'_, T, A> {
  type Selector = SheetSelector<T::Selector>;
}

impl<T: Param<Scope, Groto, A>, A: Allocator + Clone, __S: Allocator + Clone>
  WriteFields<SheetSelector<T::Selector, __S>> for PartialSheetRef<'_, T, A>
{
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(
    &self,
    sel: &SheetSelector<T::Selector, __S>,
    to: &mut P,
  ) -> Result<(), P::Stop> {
    let Self {
      items,
      maybe,
      first,
      feed,
      __meta: _,
    } = self;
    to.field::<ValueOf<Vec<T, A>>, _>(
      Sheet::<T>::__ITEMS.packed(),
      items.as_ref(),
      sel.want_items(),
    )?;
    to.field::<ValueOf<T>, _>(&Sheet::<T>::__MAYBE, maybe.as_ref(), sel.want_maybe())?;
    to.field::<ValueOf<NonNull<T>>, _>(&Sheet::<T>::__FIRST, first.as_ref(), sel.want_first())?;
    to.list::<SingleOf<T>, _, _>(&Sheet::<T>::__FEED, feed.as_ref(), sel.want_feed())?;
    Ok(())
  }
}

impl<T: Param<Scope, Groto, A>, A: Allocator + Clone> Sheet<T, A> {
  /// `old` is what an earlier body of the message gave.
  #[deny(unused_variables)]
  fn __read(
    old: Option<Self>,
    r: &mut Reader<'_>,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<Self, DecodeError> {
    let at = r.offset();
    let mut items = None;
    let mut maybe = None;
    let mut first = None;
    let mut feed = None;
    if let Some(Self {
      items: old_items,
      maybe: old_maybe,
      first: old_first,
      feed: old_feed,
    }) = old
    {
      items = Some(old_items);
      maybe = Some(old_maybe);
      first = Some(old_first);
      feed = Some(old_feed);
    }
    read_fields::<1, _, _>(r, cx, field_of::<T>, |field, record| match field {
      SheetIndex::Items => {
        record.list::<SingleOf<Vec<T, A>>, SingleOf<T>, _, _>(&Sheet::<T>::__ITEMS, &mut items)
      }
      SheetIndex::Maybe => record.value::<SingleOf<T>, _>(&mut maybe),
      SheetIndex::First => record.value::<SingleOf<NonNull<T>>, _>(&mut first),
      SheetIndex::Feed => {
        record.list::<SingleOf<Vec<T, A>>, SingleOf<T>, _, _>(&Sheet::<T>::__FEED, &mut feed)
      }
    })?;
    Ok(Self {
      items: finish_field::<SingleOf<Vec<T, A>>, _, _>(items, "Sheet.items", at, cx)?,
      maybe: finish_field::<SingleOf<T>, _, _>(maybe, "Sheet.maybe", at, cx)?,
      first: finish_field::<SingleOf<NonNull<T>>, _, _>(first, "Sheet.first", at, cx)?,
      feed: finish_field::<SingleOf<Vec<T, A>>, _, _>(feed, "Sheet.feed", at, cx)?,
    })
  }
}

impl<'de, T: Param<Scope, Groto, A>, A: Allocator + Clone> DecodeBody<'de, A> for Sheet<T, A> {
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

impl<'de, T: Param<Scope, Groto, A>, A: Allocator + Clone, __S: Allocator + Clone>
  PartialDecodeBody<'de, SheetSelector<T::Selector, __S>, A> for PartialSheet<T, A>
{
  fn partial_decode_body(
    r: &mut Reader<'de>,
    sel: &SheetSelector<T::Selector, __S>,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<Self, DecodeError> {
    Self {
      items: None,
      maybe: None,
      first: None,
      feed: None,
    }
    .partial_merge_body(r, sel, cx)
  }

  fn partial_merge_body(
    mut self,
    r: &mut Reader<'de>,
    sel: &SheetSelector<T::Selector, __S>,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<Self, DecodeError> {
    let wanted = |key| field_of::<T>(key).filter(|(field, _)| sel.contains(*field));
    read_fields::<1, _, _>(r, cx, wanted, |field, record| match field {
      SheetIndex::Items => record.list_through::<ValueOf<Vec<T, A>>, SingleOf<T>, _, _>(
        &Sheet::<T>::__ITEMS,
        &mut self.items,
        sel.want_items(),
      ),
      SheetIndex::Maybe => record.value_through::<ValueOf<T>, _>(&mut self.maybe, sel.want_maybe()),
      SheetIndex::First => {
        record.value_through::<ValueOf<NonNull<T>>, _>(&mut self.first, sel.want_first())
      }
      SheetIndex::Feed => record.list_through::<ValueOf<Vec<T, A>>, SingleOf<T>, _, _>(
        &Sheet::<T>::__FEED,
        &mut self.feed,
        sel.want_feed(),
      ),
    })?;
    Ok(self)
  }
}

impl<'a, T: Param<Scope, Groto, A> + 'a, A: Allocator + Clone + 'a> DecodeBody<'a, A>
  for SheetRef<'a, T, A>
{
  fn decode_body(r: &mut Reader<'a>, cx: &mut DecodeCx<'_, Groto, A>) -> Result<Self, DecodeError> {
    let at = r.offset();
    let mut items = None;
    let mut maybe = None;
    let mut first = None;
    let mut feed = None;
    read_fields::<1, _, _>(r, cx, field_of::<T>, |field, record| match field {
      SheetIndex::Items => record.list_ref::<Vec<T, A>, T>(&Sheet::<T>::__ITEMS, &mut items),
      SheetIndex::Maybe => record.value_ref::<T>(&mut maybe),
      SheetIndex::First => record.value_ref::<NonNull<T>>(&mut first),
      SheetIndex::Feed => record.list_ref::<Vec<T, A>, T>(&Sheet::<T>::__FEED, &mut feed),
    })?;
    Ok(Self {
      items: finish_field_ref::<Vec<T, A>, _>(items, "Sheet.items", at, cx)?,
      maybe: finish_field_ref::<T, _>(maybe, "Sheet.maybe", at, cx)?,
      first: finish_field_ref::<NonNull<T>, _>(first, "Sheet.first", at, cx)?,
      feed: finish_field_ref::<Vec<T, A>, _>(feed, "Sheet.feed", at, cx)?,
      __meta: Meta::new(),
    })
  }
}

impl<'a, T: Param<Scope, Groto, A> + 'a, A: Allocator + Clone + 'a, __S: Allocator + Clone>
  PartialDecodeBody<'a, SheetSelector<T::Selector, __S>, A> for PartialSheetRef<'a, T, A>
{
  fn partial_decode_body(
    r: &mut Reader<'a>,
    sel: &SheetSelector<T::Selector, __S>,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<Self, DecodeError> {
    let mut part = Self {
      items: None,
      maybe: None,
      first: None,
      feed: None,
      __meta: Meta::new(),
    };
    let wanted = |key| field_of::<T>(key).filter(|(field, _)| sel.contains(*field));
    read_fields::<1, _, _>(r, cx, wanted, |field, record| match field {
      SheetIndex::Items => record.list_ref_through::<Vec<T, A>, T>(
        &Sheet::<T>::__ITEMS,
        &mut part.items,
        sel.want_items(),
      ),
      SheetIndex::Maybe => record.value_ref_through::<T>(&mut part.maybe, sel.want_maybe()),
      SheetIndex::First => record.value_ref_through::<T>(&mut part.first, sel.want_first()),
      SheetIndex::Feed => record.list_ref_through::<Vec<T, A>, T>(
        &Sheet::<T>::__FEED,
        &mut part.feed,
        sel.want_feed(),
      ),
    })?;
    Ok(part)
  }
}

grost_proto::groto_codec! {
  message [T: EncodeParam<Scope, Groto>, A: Allocator + Clone,] Sheet<T, A> as [__S: Allocator + Clone] Sheet<T, __S>;
  shapes [T: Param<Scope, Groto, A>, A: Allocator + Clone,] in A: 'a
    Sheet<T, A> = PartialSheet<T, A>, SheetRef<'a, T, A>, PartialSheetRef<'a, T, A>
    as [__S: Allocator + Clone] Sheet<T, __S>;
  read_part ['a, T: Param<Scope, Groto, A> + 'a, A: Allocator + Clone + 'a, __S: Allocator + Clone] in A: 'a
    PartialSheetRef<'a, T, A> as Sheet<T, __S>;
}

impl<T: Param<Scope, Groto, A>, A: Allocator + Clone> Sheet<T, A> {
  /// Reads a [`Sheet`] from `input`, taking its memory from `alloc`.
  ///
  /// # Errors
  ///
  /// Those of [`grost_proto::groto::decode_in`].
  pub fn decode_in(input: &[u8], context: &Context, alloc: A) -> Result<Self, DecodeError> {
    grost_proto::groto::decode_in(input, context, alloc)
  }
}

impl<T: Param<Scope, Groto>> Sheet<T, Global>
where
  for<'x> Global: DefaultIn<'x>,
{
  /// Reads a [`Sheet`] from `input`, taking its memory from the default allocator.
  ///
  /// # Errors
  ///
  /// Those of [`grost_proto::groto::decode`].
  pub fn decode(input: &[u8], context: &Context) -> Result<Self, DecodeError> {
    Self::decode_in(input, context, Global)
  }
}

impl<'a, T, A, U, B> IntoOwnedShape<Groto, Sheet<U, B>, B> for SheetRef<'a, T, A>
where
  T: Param<Scope, Groto, A> + 'a,
  A: Allocator + Clone + 'a,
  U: Nullness<Scope>,
  B: Allocator + Clone,
  T::ListRef<'a>: IntoOwnedShape<Groto, Vec<U, B>, B>,
  T::Ref<'a>: IntoOwnedShape<Groto, U, B>,
  <NonNull<T> as Shape<Groto, A>>::Ref<'a>: IntoOwnedShape<Groto, NonNull<U>, B>,
{
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto, B>) -> Result<Sheet<U, B>, DecodeError> {
    Ok(Sheet {
      items: IntoOwnedShape::to_owned_shape(&self.items, cx)?,
      maybe: IntoOwnedShape::to_owned_shape(&self.maybe, cx)?,
      first: IntoOwnedShape::to_owned_shape(&self.first, cx)?,
      feed: IntoOwnedShape::to_owned_shape(&self.feed, cx)?,
    })
  }
}

impl<'a, T, A, U, B> IntoOwnedShape<Groto, PartialSheet<U, B>, B> for PartialSheetRef<'a, T, A>
where
  T: Param<Scope, Groto, A> + 'a,
  A: Allocator + Clone + 'a,
  U: OwnedShape,
  B: Allocator + Clone,
  T::PartialListRef<'a>: IntoOwnedShape<Groto, Vec<U::Partial, B>, B>,
  T::PartialRefValue<'a>: IntoOwnedShape<Groto, U::PartialValue, B>,
{
  fn to_owned_shape(
    &self,
    cx: &mut DecodeCx<'_, Groto, B>,
  ) -> Result<PartialSheet<U, B>, DecodeError> {
    Ok(PartialSheet {
      items: IntoOwnedShape::to_owned_shape(&self.items, cx)?,
      maybe: IntoOwnedShape::to_owned_shape(&self.maybe, cx)?,
      first: IntoOwnedShape::to_owned_shape(&self.first, cx)?,
      feed: IntoOwnedShape::to_owned_shape(&self.feed, cx)?,
    })
  }
}
