//! ```text
//! type Page<T> {
//!   items: [T]! = 1   maybe: T = 2   first: T! = 3
//!   feed: [T]! = 4                                   # a stream
//! }
//! ```

use grost_proto::{
  context::DecodeCx,
  error::{CompleteError, DecodeError, Edited},
  groto::{
    DecodeBody, Groto, Key, Meta, PartialDecodeBody, Pass, Reader, SingleOf, ValueOf, Whole,
    WriteFields,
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

/// A page of a list, whatever stands in the list.
#[derive(Debug, Clone, PartialEq)]
pub struct Page<T: Nullness<Scope>> {
  /// What stands on the page.
  pub items: Vec<T>,
  /// One more, which can be null where `T` can.
  pub maybe: T,
  /// The first of all, which is never null.
  pub first: T::NonNull,
  /// What came since.
  pub feed: Vec<T>,
}

/// A part of a [`Page`]. A field is `None` where it was not wanted, and where it was not there.
#[derive(Debug, Clone, PartialEq)]
pub struct PartialPage<T: OwnedShape> {
  /// What stands on the page.
  pub items: Option<Vec<T::Partial>>,
  /// One more, which can be null where `T` can.
  pub maybe: Option<T::PartialValue>,
  /// The first of all, which is never null.
  pub first: Option<T::PartialValue>,
  /// What came since.
  pub feed: Option<Vec<T::Partial>>,
}

/// A [`Page`] that borrows from its input.
#[allow(explicit_outlives_requirements)]
pub struct PageRef<'a, T: Param<Scope, Groto> + 'a> {
  items: T::ListRef<'a>,
  maybe: T::Ref<'a>,
  first: <NonNull<T> as Shape<Groto>>::Ref<'a>,
  feed: T::ListRef<'a>,
  __meta: Meta<'a>,
}

/// A part of a [`Page`] that borrows from its input.
#[allow(explicit_outlives_requirements)]
pub struct PartialPageRef<'a, T: Param<Scope, Groto> + 'a> {
  items: Option<T::PartialListRef<'a>>,
  maybe: Option<T::PartialRefValue<'a>>,
  first: Option<T::PartialRefValue<'a>>,
  feed: Option<T::PartialListRef<'a>>,
  __meta: Meta<'a>,
}

grost_proto::borrowed_shape! {
  ['a, T: Param<Scope, Groto> + 'a] PageRef<'a, T> as "PageRef" {
    /// What stands on the page.
    items -> &T::ListRef<'a> = lend,
    /// One more, which can be null where `T` can.
    maybe -> &T::Ref<'a> = lend,
    /// The first of all, which is never null.
    first -> &<NonNull<T> as Shape<Groto>>::Ref<'a> = lend,
    /// What came since.
    feed -> &T::ListRef<'a> = lend,
  }
}

grost_proto::borrowed_shape! {
  ['a, T: Param<Scope, Groto> + 'a] PartialPageRef<'a, T> as "PartialPageRef" {
    /// What stands on the page. `None` where it was not wanted, and where it was not there.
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
  /// What is wanted of a [`Page`].
  tagged pub PageSelector [S; A] PageIndex 1 {
    items want_items set_items set_items_in: S = Items 0,
    maybe want_maybe set_maybe set_maybe_in: S = Maybe 1,
    first want_first set_first set_first_in: S = First 2,
    feed want_feed set_feed set_feed_in: S = Feed 3,
  }
}

impl<T: Arg<Scope>> Selectable for Page<T> {
  type Selector = PageSelector<T::Selector>;
  type Null = Never;
}

impl<T: Arg<Scope>> Message for Page<T> {
  type Index = PageIndex;
  const NAME: &'static str = "Page";
  const TAGS: &'static [u32] = ascending(&[1, 2, 3, 4]);

  fn selects(sel: &Self::Selector, field: PageIndex) -> bool {
    sel.contains(field)
  }
}

impl<T: OwnedArg<Scope>> OwnedShape for Page<T> {
  type Partial = PartialPage<T>;
  type PartialValue = PartialPage<T>;
}

impl<T: CompleteArg<Scope>> Complete for Page<T> {
  fn into_partial(self, budget: &mut Budget) -> Result<Self::Partial, CompleteError> {
    Ok(PartialPage {
      items: Complete::into_partial_value(self.items, budget)?,
      maybe: Complete::into_partial_value(self.maybe, budget)?,
      first: Complete::into_partial_value(self.first, budget)?,
      feed: Complete::into_partial_value(self.feed, budget)?,
    })
  }

  fn into_partial_value(
    self,
    budget: &mut Budget,
  ) -> Result<Option<Self::PartialValue>, CompleteError> {
    Complete::into_partial(self, budget).map(Some)
  }

  fn complete(partial: Self::Partial, budget: &mut Budget) -> Result<Self, CompleteError> {
    Ok(Self {
      items: complete_field::<Vec<T>, _>(partial.items, "Page.items", budget)?,
      maybe: complete_field::<T, _>(partial.maybe, "Page.maybe", budget)?,
      first: complete_field::<NonNull<T>, _>(partial.first, "Page.first", budget)?,
      feed: complete_field::<Vec<T>, _>(partial.feed, "Page.feed", budget)?,
    })
  }

  fn complete_value(
    partial: Self::PartialValue,
    budget: &mut Budget,
  ) -> Result<Self, CompleteError> {
    Self::complete(partial, budget)
  }
}

grost_proto::message_parts! {
  [T: CompleteArg<Scope>] Page<T>, PartialPage<T> {
    items, maybe, first, feed,
  }
}

impl<T: OwnedShape> Keep<PageSelector<T::Selector>> for PartialPage<T> {
  #[deny(unused_variables)]
  fn keep(&mut self, sel: &PageSelector<T::Selector>) -> Result<(), Edited> {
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

impl<'a, T: Param<Scope, Groto> + 'a> Keep<PageSelector<T::Selector>> for PartialPageRef<'a, T> {
  #[deny(unused_variables)]
  fn keep(&mut self, sel: &PageSelector<T::Selector>) -> Result<(), Edited> {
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
impl<T: EncodeParam<Scope, Groto>> Page<T> {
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
fn field_of<T: EncodeParam<Scope, Groto>>(key: Key) -> Option<(PageIndex, Form)> {
  let (field, form) = match key.tag() {
    1 => (PageIndex::Items, list_form::<SingleOf<T>>(key)),
    2 => (PageIndex::Maybe, value_form::<T>(key)),
    3 => (PageIndex::First, value_form::<NonNull<T>>(key)),
    4 => (PageIndex::Feed, list_form::<SingleOf<T>>(key)),
    _ => return None,
  };
  form.map(|form| (field, form))
}

impl<T: EncodeParam<Scope, Groto>> Whole for Page<T> {
  type Selector = PageSelector<T::Selector>;
}

impl<T: EncodeParam<Scope, Groto>> WriteFields<PageSelector<T::Selector>> for Page<T> {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(
    &self,
    sel: &PageSelector<T::Selector>,
    to: &mut P,
  ) -> Result<(), P::Stop> {
    let Self {
      items,
      maybe,
      first,
      feed,
    } = self;
    to.field::<SingleOf<Vec<T>>, _>(Page::<T>::__ITEMS.packed(), Some(items), sel.want_items())?;
    to.field::<SingleOf<T>, _>(&Page::<T>::__MAYBE, Some(maybe), sel.want_maybe())?;
    to.field::<SingleOf<NonNull<T>>, _>(&Page::<T>::__FIRST, Some(first), sel.want_first())?;
    to.list::<SingleOf<T>, _, _>(&Page::<T>::__FEED, Some(feed), sel.want_feed())?;
    Ok(())
  }
}

impl<T: Param<Scope, Groto>> Whole for PartialPage<T> {
  type Selector = PageSelector<T::Selector>;
}

impl<T: Param<Scope, Groto>> WriteFields<PageSelector<T::Selector>> for PartialPage<T> {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(
    &self,
    sel: &PageSelector<T::Selector>,
    to: &mut P,
  ) -> Result<(), P::Stop> {
    let Self {
      items,
      maybe,
      first,
      feed,
    } = self;
    to.field::<ValueOf<Vec<T>>, _>(
      Page::<T>::__ITEMS.packed(),
      items.as_ref(),
      sel.want_items(),
    )?;
    to.field::<ValueOf<T>, _>(&Page::<T>::__MAYBE, maybe.as_ref(), sel.want_maybe())?;
    to.field::<ValueOf<NonNull<T>>, _>(&Page::<T>::__FIRST, first.as_ref(), sel.want_first())?;
    to.list::<SingleOf<T>, _, _>(&Page::<T>::__FEED, feed.as_ref(), sel.want_feed())?;
    Ok(())
  }
}

impl<'a, T: Param<Scope, Groto> + 'a> Whole for PageRef<'a, T> {
  type Selector = PageSelector<T::Selector>;
}

impl<'a, T: Param<Scope, Groto> + 'a> WriteFields<PageSelector<T::Selector>> for PageRef<'a, T> {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(
    &self,
    sel: &PageSelector<T::Selector>,
    to: &mut P,
  ) -> Result<(), P::Stop> {
    let Self {
      items,
      maybe,
      first,
      feed,
      __meta: _,
    } = self;
    to.field::<SingleOf<Vec<T>>, _>(Page::<T>::__ITEMS.packed(), Some(items), sel.want_items())?;
    to.field::<SingleOf<T>, _>(&Page::<T>::__MAYBE, Some(maybe), sel.want_maybe())?;
    to.field::<SingleOf<NonNull<T>>, _>(&Page::<T>::__FIRST, Some(first), sel.want_first())?;
    to.list::<SingleOf<T>, _, _>(&Page::<T>::__FEED, Some(feed), sel.want_feed())?;
    Ok(())
  }
}

impl<'a, T: Param<Scope, Groto> + 'a> Whole for PartialPageRef<'a, T> {
  type Selector = PageSelector<T::Selector>;
}

impl<'a, T: Param<Scope, Groto> + 'a> WriteFields<PageSelector<T::Selector>>
  for PartialPageRef<'a, T>
{
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(
    &self,
    sel: &PageSelector<T::Selector>,
    to: &mut P,
  ) -> Result<(), P::Stop> {
    let Self {
      items,
      maybe,
      first,
      feed,
      __meta: _,
    } = self;
    to.field::<ValueOf<Vec<T>>, _>(
      Page::<T>::__ITEMS.packed(),
      items.as_ref(),
      sel.want_items(),
    )?;
    to.field::<ValueOf<T>, _>(&Page::<T>::__MAYBE, maybe.as_ref(), sel.want_maybe())?;
    to.field::<ValueOf<NonNull<T>>, _>(&Page::<T>::__FIRST, first.as_ref(), sel.want_first())?;
    to.list::<SingleOf<T>, _, _>(&Page::<T>::__FEED, feed.as_ref(), sel.want_feed())?;
    Ok(())
  }
}

impl<T: Param<Scope, Groto>> Page<T> {
  /// `old` is what an earlier body of the message gave.
  #[deny(unused_variables)]
  fn __read(
    old: Option<Self>,
    r: &mut Reader<'_>,
    cx: &mut DecodeCx<'_, Groto>,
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
      PageIndex::Items => {
        record.list::<SingleOf<Vec<T>>, SingleOf<T>, _, _>(&Page::<T>::__ITEMS, &mut items)
      }
      PageIndex::Maybe => record.value::<SingleOf<T>, _>(&mut maybe),
      PageIndex::First => record.value::<SingleOf<NonNull<T>>, _>(&mut first),
      PageIndex::Feed => {
        record.list::<SingleOf<Vec<T>>, SingleOf<T>, _, _>(&Page::<T>::__FEED, &mut feed)
      }
    })?;
    Ok(Self {
      items: finish_field::<SingleOf<Vec<T>>, _, _>(items, "Page.items", at, cx)?,
      maybe: finish_field::<SingleOf<T>, _, _>(maybe, "Page.maybe", at, cx)?,
      first: finish_field::<SingleOf<NonNull<T>>, _, _>(first, "Page.first", at, cx)?,
      feed: finish_field::<SingleOf<Vec<T>>, _, _>(feed, "Page.feed", at, cx)?,
    })
  }
}

impl<'de, T: Param<Scope, Groto>> DecodeBody<'de> for Page<T> {
  fn decode_body(r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    Self::__read(None, r, cx)
  }

  fn merge_body(
    self,
    r: &mut Reader<'de>,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    Self::__read(Some(self), r, cx)
  }
}

impl<'de, T: Param<Scope, Groto>> PartialDecodeBody<'de, PageSelector<T::Selector>>
  for PartialPage<T>
{
  fn partial_decode_body(
    r: &mut Reader<'de>,
    sel: &PageSelector<T::Selector>,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    Self::default().partial_merge_body(r, sel, cx)
  }

  fn partial_merge_body(
    mut self,
    r: &mut Reader<'de>,
    sel: &PageSelector<T::Selector>,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    let wanted = |key| field_of::<T>(key).filter(|(field, _)| sel.contains(*field));
    read_fields::<1, _, _>(r, cx, wanted, |field, record| match field {
      PageIndex::Items => record.list_through::<ValueOf<Vec<T>>, SingleOf<T>, _, _>(
        &Page::<T>::__ITEMS,
        &mut self.items,
        sel.want_items(),
      ),
      PageIndex::Maybe => record.value_through::<ValueOf<T>, _>(&mut self.maybe, sel.want_maybe()),
      PageIndex::First => {
        record.value_through::<ValueOf<NonNull<T>>, _>(&mut self.first, sel.want_first())
      }
      PageIndex::Feed => record.list_through::<ValueOf<Vec<T>>, SingleOf<T>, _, _>(
        &Page::<T>::__FEED,
        &mut self.feed,
        sel.want_feed(),
      ),
    })?;
    Ok(self)
  }
}

impl<'a, T: Param<Scope, Groto> + 'a> DecodeBody<'a> for PageRef<'a, T> {
  fn decode_body(r: &mut Reader<'a>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    let at = r.offset();
    let mut items = None;
    let mut maybe = None;
    let mut first = None;
    let mut feed = None;
    read_fields::<1, _, _>(r, cx, field_of::<T>, |field, record| match field {
      PageIndex::Items => record.list_ref::<Vec<T>, T>(&Page::<T>::__ITEMS, &mut items),
      PageIndex::Maybe => record.value_ref::<T>(&mut maybe),
      PageIndex::First => record.value_ref::<NonNull<T>>(&mut first),
      PageIndex::Feed => record.list_ref::<Vec<T>, T>(&Page::<T>::__FEED, &mut feed),
    })?;
    Ok(Self {
      items: finish_field_ref::<Vec<T>, _>(items, "Page.items", at, cx)?,
      maybe: finish_field_ref::<T, _>(maybe, "Page.maybe", at, cx)?,
      first: finish_field_ref::<NonNull<T>, _>(first, "Page.first", at, cx)?,
      feed: finish_field_ref::<Vec<T>, _>(feed, "Page.feed", at, cx)?,
      __meta: Meta::new(),
    })
  }
}

impl<'a, T: Param<Scope, Groto> + 'a> PartialDecodeBody<'a, PageSelector<T::Selector>>
  for PartialPageRef<'a, T>
{
  fn partial_decode_body(
    r: &mut Reader<'a>,
    sel: &PageSelector<T::Selector>,
    cx: &mut DecodeCx<'_, Groto>,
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
      PageIndex::Items => {
        record.list_ref_through::<Vec<T>, T>(&Page::<T>::__ITEMS, &mut part.items, sel.want_items())
      }
      PageIndex::Maybe => record.value_ref_through::<T>(&mut part.maybe, sel.want_maybe()),
      PageIndex::First => record.value_ref_through::<T>(&mut part.first, sel.want_first()),
      PageIndex::Feed => {
        record.list_ref_through::<Vec<T>, T>(&Page::<T>::__FEED, &mut part.feed, sel.want_feed())
      }
    })?;
    Ok(part)
  }
}

grost_proto::groto_codec! {
  message [T: EncodeParam<Scope, Groto>] Page<T>;
  shapes [T: Param<Scope, Groto>] 'a Page<T> = PartialPage<T>, PageRef<'a, T>, PartialPageRef<'a, T>;
}

impl<'a, T: Param<Scope, Groto> + 'a> IntoOwnedShape<Groto, Page<T>> for PageRef<'a, T> {
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto>) -> Result<Page<T>, DecodeError> {
    Ok(Page {
      items: IntoOwnedShape::to_owned_shape(&self.items, cx)?,
      maybe: IntoOwnedShape::to_owned_shape(&self.maybe, cx)?,
      first: IntoOwnedShape::to_owned_shape(&self.first, cx)?,
      feed: IntoOwnedShape::to_owned_shape(&self.feed, cx)?,
    })
  }
}

impl<'a, T: Param<Scope, Groto> + 'a> IntoOwnedShape<Groto, PartialPage<T>>
  for PartialPageRef<'a, T>
{
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto>) -> Result<PartialPage<T>, DecodeError> {
    Ok(PartialPage {
      items: IntoOwnedShape::to_owned_shape(&self.items, cx)?,
      maybe: IntoOwnedShape::to_owned_shape(&self.maybe, cx)?,
      first: IntoOwnedShape::to_owned_shape(&self.first, cx)?,
      feed: IntoOwnedShape::to_owned_shape(&self.feed, cx)?,
    })
  }
}
