//! ```text
//! type Bookmark @allocator { id: u32! = 1   label: string! = 2   url: Url! = 3   tags: [string!]! = 4 }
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
  shape::{
    Complete, IntoOwnedShape, Keep, Message, Never, OwnedShape, Selectable, Shape, ascending,
  },
};
use packvec::Utf8Bytes;

use crate::Url;

/// A bookmark holding a `Global`-only `Url` beside allocator-backed texts.
#[derive(Clone)]
pub struct Bookmark<A: Allocator = Global> {
  /// The number of the bookmark.
  pub id: u32,
  /// The label.
  pub label: Utf8Bytes<A>,
  /// The target URL, read under `Global` alone.
  pub url: Url,
  /// Its tags.
  pub tags: Vec<Utf8Bytes<A>, A>,
}

impl<A: Allocator> fmt::Debug for Bookmark<A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Bookmark")
      .field("id", &self.id)
      .field("label", &self.label)
      .field("url", &self.url)
      .field("tags", &self.tags)
      .finish()
  }
}

impl<A: Allocator> PartialEq for Bookmark<A> {
  fn eq(&self, other: &Self) -> bool {
    self.id == other.id
      && self.label == other.label
      && self.url == other.url
      && self.tags == other.tags
  }
}

/// A part of a [`Bookmark`]. A field is `None` where it was not wanted, and where it was not there.
#[derive(Clone)]
pub struct PartialBookmark<A: Allocator = Global> {
  /// The number of the bookmark.
  pub id: Option<u32>,
  /// The label.
  pub label: Option<Utf8Bytes<A>>,
  /// The target URL, read under `Global` alone.
  pub url: Option<Url>,
  /// Its tags.
  pub tags: Option<Vec<Utf8Bytes<A>, A>>,
}

impl<A: Allocator> fmt::Debug for PartialBookmark<A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("PartialBookmark")
      .field("id", &self.id)
      .field("label", &self.label)
      .field("url", &self.url)
      .field("tags", &self.tags)
      .finish()
  }
}

impl<A: Allocator> PartialEq for PartialBookmark<A> {
  fn eq(&self, other: &Self) -> bool {
    self.id == other.id
      && self.label == other.label
      && self.url == other.url
      && self.tags == other.tags
  }
}

/// A [`Bookmark`] that borrows from its input.
pub struct BookmarkRef<'a, A: Allocator = Global>
where
  Url: Shape<Groto, A>,
{
  id: u32,
  label: &'a str,
  url: <Url as Shape<Groto, A>>::Ref<'a>,
  tags: Vec<&'a str, A>,
  __meta: Meta<'a, A>,
}

/// A part of a [`Bookmark`] that borrows from its input.
pub struct PartialBookmarkRef<'a, A: Allocator = Global>
where
  Url: Shape<Groto, A>,
{
  id: Option<u32>,
  label: Option<&'a str>,
  url: Option<<Url as Shape<Groto, A>>::PartialRefValue<'a>>,
  tags: Option<Vec<&'a str, A>>,
  __meta: Meta<'a, A>,
}

grost_proto::borrowed_shape! {
  ['a, A: Allocator + Clone] BookmarkRef<'a, A> as "BookmarkRef" where [Url: Shape<Groto, A>] {
    /// The number of the bookmark.
    id -> u32 = copy,
    /// The label.
    label -> &'a str = copy,
    /// The target URL, read under `Global` alone.
    url -> &<Url as Shape<Groto, A>>::Ref<'a> = lend,
    /// Its tags.
    tags -> &[&'a str] = lend,
  }
}

grost_proto::borrowed_shape! {
  ['a, A: Allocator + Clone] PartialBookmarkRef<'a, A> as "PartialBookmarkRef" where [Url: Shape<Groto, A>] {
    /// The number of the bookmark. `None` where it was not wanted, and where it was not there.
    id -> Option<u32> = copy,
    /// The label. `None` where it was not wanted, and where it was not there.
    label -> Option<&'a str> = copy,
    /// The target URL, read under `Global` alone. `None` where it was not wanted, and where it was not there.
    url -> Option<&<Url as Shape<Groto, A>>::PartialRefValue<'a>> = as_ref,
    /// Its tags. `None` where it was not wanted, and where it was not there.
    tags -> Option<&[&'a str]> = as_deref,
  }
}

grost_proto::message_selector! {
  /// What is wanted of a [`Bookmark`].
  tagged pub BookmarkSelector [] BookmarkIndex 1 {
    id want_id set_id: <u32 as Selectable>::Selector = Id 0,
    label want_label set_label: <Utf8Bytes as Selectable>::Selector = Label 1,
    url want_url set_url: <Url as Selectable>::Selector = Url 2,
    tags want_tags set_tags: <Vec<Utf8Bytes> as Selectable>::Selector = Tags 3,
  }
}

impl<A: Allocator> Selectable for Bookmark<A> {
  type Selector = BookmarkSelector;
  type Null = Never;
}

impl<A: Allocator> Message for Bookmark<A> {
  type Index = BookmarkIndex;
  const NAME: &'static str = "Bookmark";
  const TAGS: &'static [u32] = ascending(&[1, 2, 3, 4]);

  fn selects(sel: &Self::Selector, field: BookmarkIndex) -> bool {
    sel.contains(field)
  }
}

impl<A: Allocator> OwnedShape for Bookmark<A> {
  type Partial = PartialBookmark<A>;
  type PartialValue = PartialBookmark<A>;
}

impl<A: Allocator + Clone> Complete<A> for Bookmark<A>
where
  Url: Complete<A>,
{
  fn into_partial(self, budget: &mut Budget<A>) -> Result<Self::Partial, CompleteError> {
    Ok(PartialBookmark {
      id: Complete::into_partial_value(self.id, budget)?,
      label: Complete::into_partial_value(self.label, budget)?,
      url: Complete::into_partial_value(self.url, budget)?,
      tags: Complete::into_partial_value(self.tags, budget)?,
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
      id: complete_field::<u32, _>(partial.id, "Bookmark.id", budget)?,
      label: complete_field::<Utf8Bytes<A>, _>(partial.label, "Bookmark.label", budget)?,
      url: complete_field::<Url, _>(partial.url, "Bookmark.url", budget)?,
      tags: complete_field::<Vec<Utf8Bytes<A>, A>, _>(partial.tags, "Bookmark.tags", budget)?,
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
  [] Bookmark, PartialBookmark;
  [A: Allocator + Clone] in A: Bookmark<A>, PartialBookmark<A> where [Url: Complete<A>] {
    id, label, url, tags,
  }
}

impl<A: Allocator> Keep<BookmarkSelector> for PartialBookmark<A> {
  #[deny(unused_variables)]
  fn keep(&mut self, sel: &BookmarkSelector) -> Result<(), Edited> {
    let Self {
      id,
      label,
      url,
      tags,
    } = self;
    keep_field(id, sel.want_id())?;
    keep_field(label, sel.want_label())?;
    keep_field(url, sel.want_url())?;
    keep_field(tags, sel.want_tags())?;
    Ok(())
  }
}

impl<A: Allocator> Keep<BookmarkSelector> for PartialBookmarkRef<'_, A>
where
  Url: Shape<Groto, A>,
{
  #[deny(unused_variables)]
  fn keep(&mut self, sel: &BookmarkSelector) -> Result<(), Edited> {
    let Self {
      id,
      label,
      url,
      tags,
      __meta: _,
    } = self;
    keep_field(id, sel.want_id())?;
    keep_field(label, sel.want_label())?;
    keep_field(url, sel.want_url())?;
    keep_field(tags, sel.want_tags())?;
    Ok(())
  }
}

const ID: Head = Head::field::<SingleOf<u32>>(1);
const LABEL: Head = Head::field::<SingleOf<Utf8Bytes>>(2);
const URL: Head = Head::field::<SingleOf<Url>>(3);
const TAGS: StreamIds = StreamIds::list::<SingleOf<Utf8Bytes>>(4);

/// Which field a record belongs to, and in which form. `None`: an unknown field.
#[inline(always)]
fn field_of(key: Key) -> Option<(BookmarkIndex, Form)> {
  const ID_VALUE: u32 = ID.identifier();
  const LABEL_VALUE: u32 = LABEL.identifier();
  const URL_VALUE: u32 = URL.identifier();
  const TAGS_PACKED: u32 = TAGS.packed().identifier();
  const TAGS_ELEMENT: u32 = TAGS.element().identifier();
  match key.identifier() {
    ID_VALUE => Some((BookmarkIndex::Id, Form::Value)),
    LABEL_VALUE => Some((BookmarkIndex::Label, Form::Value)),
    URL_VALUE => Some((BookmarkIndex::Url, Form::Value)),
    TAGS_PACKED => Some((BookmarkIndex::Tags, Form::Packed)),
    TAGS_ELEMENT => Some((BookmarkIndex::Tags, Form::Element)),
    _ => null_element(key, <Bookmark>::TAGS, BookmarkIndex::at),
  }
}

impl<A: Allocator> Whole for Bookmark<A> {
  type Selector = BookmarkSelector;
}

impl<A: Allocator> WriteFields<BookmarkSelector> for Bookmark<A> {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &BookmarkSelector, to: &mut P) -> Result<(), P::Stop> {
    let Self {
      id,
      label,
      url,
      tags,
    } = self;
    to.field::<SingleOf<u32>, _>(&ID, Some(id), sel.want_id())?;
    to.field::<SingleOf<Utf8Bytes<A>>, _>(&LABEL, Some(label), sel.want_label())?;
    to.field::<SingleOf<Url>, _>(&URL, Some(url), sel.want_url())?;
    to.field::<SingleOf<Vec<Utf8Bytes<A>, A>>, _>(TAGS.packed(), Some(tags), sel.want_tags())?;
    Ok(())
  }
}

impl<A: Allocator> Whole for PartialBookmark<A> {
  type Selector = BookmarkSelector;
}

impl<A: Allocator> WriteFields<BookmarkSelector> for PartialBookmark<A> {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &BookmarkSelector, to: &mut P) -> Result<(), P::Stop> {
    let Self {
      id,
      label,
      url,
      tags,
    } = self;
    to.field::<ValueOf<u32>, _>(&ID, id.as_ref(), sel.want_id())?;
    to.field::<ValueOf<Utf8Bytes<A>>, _>(&LABEL, label.as_ref(), sel.want_label())?;
    to.field::<ValueOf<Url>, _>(&URL, url.as_ref(), sel.want_url())?;
    to.field::<ValueOf<Vec<Utf8Bytes<A>, A>>, _>(TAGS.packed(), tags.as_ref(), sel.want_tags())?;
    Ok(())
  }
}

impl<A: Allocator> Whole for BookmarkRef<'_, A>
where
  Url: Shape<Groto, A>,
{
  type Selector = BookmarkSelector;
}

impl<A: Allocator> WriteFields<BookmarkSelector> for BookmarkRef<'_, A>
where
  Url: Shape<Groto, A>,
{
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &BookmarkSelector, to: &mut P) -> Result<(), P::Stop> {
    let Self {
      id,
      label,
      url,
      tags,
      __meta: _,
    } = self;
    to.field::<SingleOf<u32>, _>(&ID, Some(id), sel.want_id())?;
    to.field::<SingleOf<Utf8Bytes<A>>, _>(&LABEL, Some(label), sel.want_label())?;
    to.field::<SingleOf<Url>, _>(&URL, Some(url), sel.want_url())?;
    to.field::<SingleOf<Vec<Utf8Bytes<A>, A>>, _>(TAGS.packed(), Some(tags), sel.want_tags())?;
    Ok(())
  }
}

impl<A: Allocator> Whole for PartialBookmarkRef<'_, A>
where
  Url: Shape<Groto, A>,
{
  type Selector = BookmarkSelector;
}

impl<A: Allocator> WriteFields<BookmarkSelector> for PartialBookmarkRef<'_, A>
where
  Url: Shape<Groto, A>,
{
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &BookmarkSelector, to: &mut P) -> Result<(), P::Stop> {
    let Self {
      id,
      label,
      url,
      tags,
      __meta: _,
    } = self;
    to.field::<ValueOf<u32>, _>(&ID, id.as_ref(), sel.want_id())?;
    to.field::<ValueOf<Utf8Bytes<A>>, _>(&LABEL, label.as_ref(), sel.want_label())?;
    to.field::<ValueOf<Url>, _>(&URL, url.as_ref(), sel.want_url())?;
    to.field::<ValueOf<Vec<Utf8Bytes<A>, A>>, _>(TAGS.packed(), tags.as_ref(), sel.want_tags())?;
    Ok(())
  }
}

impl<A: Allocator + Clone> Bookmark<A>
where
  Url: Shape<Groto, A>,
{
  /// `old` is what an earlier body of the message gave.
  #[deny(unused_variables)]
  fn __read(
    old: Option<Self>,
    r: &mut Reader<'_>,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<Self, DecodeError> {
    let at = r.offset();
    let mut id = None;
    let mut label = None;
    let mut url = None;
    let mut tags = None;
    if let Some(Self {
      id: old_id,
      label: old_label,
      url: old_url,
      tags: old_tags,
    }) = old
    {
      id = Some(old_id);
      label = Some(old_label);
      url = Some(old_url);
      tags = Some(old_tags);
    }
    read_fields::<1, _, _>(r, cx, field_of, |field, record| match field {
      BookmarkIndex::Id => record.value::<SingleOf<u32>, _>(&mut id),
      BookmarkIndex::Label => record.value::<SingleOf<Utf8Bytes<A>>, _>(&mut label),
      BookmarkIndex::Url => record.value::<SingleOf<Url>, _>(&mut url),
      BookmarkIndex::Tags => record
        .list::<SingleOf<Vec<Utf8Bytes<A>, A>>, SingleOf<Utf8Bytes<A>>, _, _>(&TAGS, &mut tags),
    })?;
    Ok(Self {
      id: finish_field::<SingleOf<u32>, _, _>(id, "Bookmark.id", at, cx)?,
      label: finish_field::<SingleOf<Utf8Bytes<A>>, _, _>(label, "Bookmark.label", at, cx)?,
      url: finish_field::<SingleOf<Url>, _, _>(url, "Bookmark.url", at, cx)?,
      tags: finish_field::<SingleOf<Vec<Utf8Bytes<A>, A>>, _, _>(tags, "Bookmark.tags", at, cx)?,
    })
  }
}

impl<'de, A: Allocator + Clone> DecodeBody<'de, A> for Bookmark<A>
where
  Url: Shape<Groto, A>,
{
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

impl<'de, A: Allocator + Clone> PartialDecodeBody<'de, BookmarkSelector, A> for PartialBookmark<A>
where
  Url: Shape<Groto, A>,
{
  fn partial_decode_body(
    r: &mut Reader<'de>,
    sel: &BookmarkSelector,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<Self, DecodeError> {
    Self {
      id: None,
      label: None,
      url: None,
      tags: None,
    }
    .partial_merge_body(r, sel, cx)
  }

  fn partial_merge_body(
    mut self,
    r: &mut Reader<'de>,
    sel: &BookmarkSelector,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<Self, DecodeError> {
    let wanted = |key| field_of(key).filter(|(field, _)| sel.contains(*field));
    read_fields::<1, _, _>(r, cx, wanted, |field, record| match field {
      BookmarkIndex::Id => record.value_through::<ValueOf<u32>, _>(&mut self.id, sel.want_id()),
      BookmarkIndex::Label => {
        record.value_through::<ValueOf<Utf8Bytes<A>>, _>(&mut self.label, sel.want_label())
      }
      BookmarkIndex::Url => record.value_through::<ValueOf<Url>, _>(&mut self.url, sel.want_url()),
      BookmarkIndex::Tags => record
        .list_through::<ValueOf<Vec<Utf8Bytes<A>, A>>, SingleOf<Utf8Bytes<A>>, _, _>(
          &TAGS,
          &mut self.tags,
          sel.want_tags(),
        ),
    })?;
    Ok(self)
  }
}

impl<'a, A: Allocator + Clone + 'a> DecodeBody<'a, A> for BookmarkRef<'a, A>
where
  Url: Shape<Groto, A>,
{
  fn decode_body(r: &mut Reader<'a>, cx: &mut DecodeCx<'_, Groto, A>) -> Result<Self, DecodeError> {
    let at = r.offset();
    let mut id = None;
    let mut label = None;
    let mut url = None;
    let mut tags = None;
    read_fields::<1, _, _>(r, cx, field_of, |field, record| match field {
      BookmarkIndex::Id => record.value_ref::<u32>(&mut id),
      BookmarkIndex::Label => record.value_ref::<Utf8Bytes<A>>(&mut label),
      BookmarkIndex::Url => record.value_ref::<Url>(&mut url),
      BookmarkIndex::Tags => {
        record.list_ref::<Vec<Utf8Bytes<A>, A>, Utf8Bytes<A>>(&TAGS, &mut tags)
      }
    })?;
    Ok(Self {
      id: finish_field_ref::<u32, _>(id, "Bookmark.id", at, cx)?,
      label: finish_field_ref::<Utf8Bytes<A>, _>(label, "Bookmark.label", at, cx)?,
      url: finish_field_ref::<Url, _>(url, "Bookmark.url", at, cx)?,
      tags: finish_field_ref::<Vec<Utf8Bytes<A>, A>, _>(tags, "Bookmark.tags", at, cx)?,
      __meta: Meta::new(),
    })
  }
}

impl<'a, A: Allocator + Clone + 'a> PartialDecodeBody<'a, BookmarkSelector, A>
  for PartialBookmarkRef<'a, A>
where
  Url: Shape<Groto, A>,
{
  fn partial_decode_body(
    r: &mut Reader<'a>,
    sel: &BookmarkSelector,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<Self, DecodeError> {
    let mut part = Self {
      id: None,
      label: None,
      url: None,
      tags: None,
      __meta: Meta::new(),
    };
    let wanted = |key| field_of(key).filter(|(field, _)| sel.contains(*field));
    read_fields::<1, _, _>(r, cx, wanted, |field, record| match field {
      BookmarkIndex::Id => record.value_ref_through::<u32>(&mut part.id, sel.want_id()),
      BookmarkIndex::Label => {
        record.value_ref_through::<Utf8Bytes<A>>(&mut part.label, sel.want_label())
      }
      BookmarkIndex::Url => record.value_ref_through::<Url>(&mut part.url, sel.want_url()),
      BookmarkIndex::Tags => record.list_ref_through::<Vec<Utf8Bytes<A>, A>, Utf8Bytes<A>>(
        &TAGS,
        &mut part.tags,
        sel.want_tags(),
      ),
    })?;
    Ok(part)
  }
}

grost_proto::groto_codec! {
  message [A: Allocator] Bookmark<A>;
  shapes [A: Allocator + Clone] in A: 'a
    Bookmark<A> = PartialBookmark<A>, BookmarkRef<'a, A>, PartialBookmarkRef<'a, A> where [Url: Shape<Groto, A>];
}

impl<A: Allocator + Clone> Bookmark<A>
where
  Url: Shape<Groto, A>,
{
  /// Reads a [`Bookmark`] from `input`, taking its memory from `alloc`.
  ///
  /// # Errors
  ///
  /// Those of [`grost_proto::groto::decode_in`].
  pub fn decode_in(input: &[u8], context: &Context, alloc: A) -> Result<Self, DecodeError> {
    grost_proto::groto::decode_in(input, context, alloc)
  }
}

impl Bookmark<Global>
where
  for<'x> Global: DefaultIn<'x>,
{
  /// Reads a [`Bookmark`] from `input`, taking its memory from the default allocator.
  ///
  /// # Errors
  ///
  /// Those of [`grost_proto::groto::decode`].
  pub fn decode(input: &[u8], context: &Context) -> Result<Self, DecodeError> {
    Self::decode_in(input, context, Global)
  }
}

impl<'a, A: Allocator, B: Allocator + Clone> IntoOwnedShape<Groto, Bookmark<B>, B>
  for BookmarkRef<'a, A>
where
  Url: Shape<Groto, A>,
  <Url as Shape<Groto, A>>::Ref<'a>: IntoOwnedShape<Groto, Url, B>,
{
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto, B>) -> Result<Bookmark<B>, DecodeError> {
    Ok(Bookmark {
      id: IntoOwnedShape::to_owned_shape(&self.id, cx)?,
      label: IntoOwnedShape::to_owned_shape(&self.label, cx)?,
      url: IntoOwnedShape::to_owned_shape(&self.url, cx)?,
      tags: IntoOwnedShape::to_owned_shape(&self.tags, cx)?,
    })
  }
}

impl<'a, A: Allocator, B: Allocator + Clone> IntoOwnedShape<Groto, PartialBookmark<B>, B>
  for PartialBookmarkRef<'a, A>
where
  Url: Shape<Groto, A>,
  <Url as Shape<Groto, A>>::PartialRefValue<'a>: IntoOwnedShape<Groto, Url, B>,
{
  fn to_owned_shape(
    &self,
    cx: &mut DecodeCx<'_, Groto, B>,
  ) -> Result<PartialBookmark<B>, DecodeError> {
    Ok(PartialBookmark {
      id: IntoOwnedShape::to_owned_shape(&self.id, cx)?,
      label: IntoOwnedShape::to_owned_shape(&self.label, cx)?,
      url: IntoOwnedShape::to_owned_shape(&self.url, cx)?,
      tags: IntoOwnedShape::to_owned_shape(&self.tags, cx)?,
    })
  }
}
