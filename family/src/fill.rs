//! ```text
//! type Fill @allocator { price: Price! = 1   note: string! = 2   tag: string = 3 }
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
  },
  limits::Budget,
  narrow::{complete_field, keep_field},
  shape::{Complete, IntoOwnedShape, Keep, Message, Never, OwnedShape, Selectable, ascending},
};
use packvec::Utf8Bytes;

use crate::price::{PartialPrice, PartialPriceRef, Price, PriceRef};

/// A fill at a price, with texts in the caller's allocator.
#[derive(Clone)]
pub struct Fill<A: Allocator = Global> {
  /// The execution price.
  pub price: Price,
  /// What came with the fill.
  pub note: Utf8Bytes<A>,
  /// An optional tag.
  pub tag: Option<Utf8Bytes<A>>,
}

impl<A: Allocator> fmt::Debug for Fill<A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Fill")
      .field("price", &self.price)
      .field("note", &self.note)
      .field("tag", &self.tag)
      .finish()
  }
}

impl<A: Allocator> PartialEq for Fill<A> {
  fn eq(&self, other: &Self) -> bool {
    self.price == other.price && self.note == other.note && self.tag == other.tag
  }
}

/// A part of a [`Fill`]. A field is `None` where it was not wanted, and where it was not there.
#[derive(Clone)]
pub struct PartialFill<A: Allocator = Global> {
  /// The execution price.
  pub price: Option<PartialPrice>,
  /// What came with the fill.
  pub note: Option<Utf8Bytes<A>>,
  /// An optional tag.
  pub tag: Option<Utf8Bytes<A>>,
}

impl<A: Allocator> fmt::Debug for PartialFill<A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("PartialFill")
      .field("price", &self.price)
      .field("note", &self.note)
      .field("tag", &self.tag)
      .finish()
  }
}

impl<A: Allocator> PartialEq for PartialFill<A> {
  fn eq(&self, other: &Self) -> bool {
    self.price == other.price && self.note == other.note && self.tag == other.tag
  }
}

/// A [`Fill`] that borrows from its input.
pub struct FillRef<'a, A: Allocator = Global> {
  price: PriceRef<'a>,
  note: &'a str,
  tag: Option<&'a str>,
  __meta: Meta<'a, A>,
}

/// A part of a [`Fill`] that borrows from its input.
pub struct PartialFillRef<'a, A: Allocator = Global> {
  price: Option<PartialPriceRef<'a>>,
  note: Option<&'a str>,
  tag: Option<&'a str>,
  __meta: Meta<'a, A>,
}

grost_proto::borrowed_shape! {
  ['a, A: Allocator] FillRef<'a, A> as "FillRef" {
    /// The execution price.
    price -> &PriceRef<'a> = lend,
    /// What came with the fill.
    note -> &'a str = copy,
    /// An optional tag.
    tag -> Option<&'a str> = copy,
  }
}

grost_proto::borrowed_shape! {
  ['a, A: Allocator] PartialFillRef<'a, A> as "PartialFillRef" {
    /// The execution price. `None` where it was not wanted, and where it was not there.
    price -> Option<&PartialPriceRef<'a>> = as_ref,
    /// What came with the fill. `None` where it was not wanted, and where it was not there.
    note -> Option<&'a str> = copy,
    /// An optional tag. `None` where it was not wanted, and where it was not there.
    tag -> Option<&'a str> = copy,
  }
}

grost_proto::message_selector! {
  /// What is wanted of a [`Fill`].
  tagged pub FillSelector [] FillIndex 1 {
    price want_price set_price: <Price as Selectable>::Selector = Price 0,
    note want_note set_note: <Utf8Bytes as Selectable>::Selector = Note 1,
    tag want_tag set_tag: <Option<Utf8Bytes> as Selectable>::Selector = Tag 2,
  }
}

impl<A: Allocator> Selectable for Fill<A> {
  type Selector = FillSelector;
  type Null = Never;
}

impl<A: Allocator> Message for Fill<A> {
  type Index = FillIndex;
  const NAME: &'static str = "Fill";
  const TAGS: &'static [u32] = ascending(&[1, 2, 3]);

  fn selects(sel: &Self::Selector, field: FillIndex) -> bool {
    sel.contains(field)
  }
}

impl<A: Allocator> OwnedShape for Fill<A> {
  type Partial = PartialFill<A>;
  type PartialValue = PartialFill<A>;
}

impl<A: Allocator + Clone> Complete<A> for Fill<A> {
  fn into_partial(self, budget: &mut Budget<A>) -> Result<Self::Partial, CompleteError> {
    Ok(PartialFill {
      price: Complete::into_partial_value(self.price, budget)?,
      note: Complete::into_partial_value(self.note, budget)?,
      tag: Complete::into_partial_value(self.tag, budget)?,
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
      price: complete_field::<Price, _>(partial.price, "Fill.price", budget)?,
      note: complete_field::<Utf8Bytes<A>, _>(partial.note, "Fill.note", budget)?,
      tag: complete_field::<Option<Utf8Bytes<A>>, _>(partial.tag, "Fill.tag", budget)?,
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
  [] Fill, PartialFill;
  [A: Allocator + Clone] in A: Fill<A>, PartialFill<A> {
    price, note, tag,
  }
}

impl<A: Allocator> Keep<FillSelector> for PartialFill<A> {
  #[deny(unused_variables)]
  fn keep(&mut self, sel: &FillSelector) -> Result<(), Edited> {
    let Self { price, note, tag } = self;
    keep_field(price, sel.want_price())?;
    keep_field(note, sel.want_note())?;
    keep_field(tag, sel.want_tag())?;
    Ok(())
  }
}

impl<A: Allocator> Keep<FillSelector> for PartialFillRef<'_, A> {
  #[deny(unused_variables)]
  fn keep(&mut self, sel: &FillSelector) -> Result<(), Edited> {
    let Self {
      price,
      note,
      tag,
      __meta: _,
    } = self;
    keep_field(price, sel.want_price())?;
    keep_field(note, sel.want_note())?;
    keep_field(tag, sel.want_tag())?;
    Ok(())
  }
}

const PRICE: Head = Head::field::<SingleOf<Price>>(1);
const NOTE: Head = Head::field::<SingleOf<Utf8Bytes>>(2);
const TAG: Head = Head::field::<SingleOf<Option<Utf8Bytes>>>(3);

/// Which field a record belongs to, and in which form. `None`: an unknown field.
#[inline(always)]
fn field_of(key: Key) -> Option<(FillIndex, Form)> {
  const PRICE_VALUE: u32 = PRICE.identifier();
  const NOTE_VALUE: u32 = NOTE.identifier();
  const TAG_VALUE: u32 = TAG.identifier();
  match key.identifier() {
    PRICE_VALUE => Some((FillIndex::Price, Form::Value)),
    NOTE_VALUE => Some((FillIndex::Note, Form::Value)),
    TAG_VALUE => Some((FillIndex::Tag, Form::Value)),
    _ => null_element(key, <Fill>::TAGS, FillIndex::at),
  }
}

impl<A: Allocator> Whole for Fill<A> {
  type Selector = FillSelector;
}

impl<A: Allocator> WriteFields<FillSelector> for Fill<A> {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &FillSelector, to: &mut P) -> Result<(), P::Stop> {
    let Self { price, note, tag } = self;
    to.field::<SingleOf<Price>, _>(&PRICE, Some(price), sel.want_price())?;
    to.field::<SingleOf<Utf8Bytes<A>>, _>(&NOTE, Some(note), sel.want_note())?;
    to.field::<SingleOf<Option<Utf8Bytes<A>>>, _>(&TAG, Some(tag), sel.want_tag())?;
    Ok(())
  }
}

impl<A: Allocator> Whole for PartialFill<A> {
  type Selector = FillSelector;
}

impl<A: Allocator> WriteFields<FillSelector> for PartialFill<A> {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &FillSelector, to: &mut P) -> Result<(), P::Stop> {
    let Self { price, note, tag } = self;
    to.field::<ValueOf<Price>, _>(&PRICE, price.as_ref(), sel.want_price())?;
    to.field::<ValueOf<Utf8Bytes<A>>, _>(&NOTE, note.as_ref(), sel.want_note())?;
    to.field::<ValueOf<Option<Utf8Bytes<A>>>, _>(&TAG, tag.as_ref(), sel.want_tag())?;
    Ok(())
  }
}

impl<A: Allocator> Whole for FillRef<'_, A> {
  type Selector = FillSelector;
}

impl<A: Allocator> WriteFields<FillSelector> for FillRef<'_, A> {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &FillSelector, to: &mut P) -> Result<(), P::Stop> {
    let Self {
      price,
      note,
      tag,
      __meta: _,
    } = self;
    to.field::<SingleOf<Price>, _>(&PRICE, Some(price), sel.want_price())?;
    to.field::<SingleOf<Utf8Bytes<A>>, _>(&NOTE, Some(note), sel.want_note())?;
    to.field::<SingleOf<Option<Utf8Bytes<A>>>, _>(&TAG, Some(tag), sel.want_tag())?;
    Ok(())
  }
}

impl<A: Allocator> Whole for PartialFillRef<'_, A> {
  type Selector = FillSelector;
}

impl<A: Allocator> WriteFields<FillSelector> for PartialFillRef<'_, A> {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &FillSelector, to: &mut P) -> Result<(), P::Stop> {
    let Self {
      price,
      note,
      tag,
      __meta: _,
    } = self;
    to.field::<ValueOf<Price>, _>(&PRICE, price.as_ref(), sel.want_price())?;
    to.field::<ValueOf<Utf8Bytes<A>>, _>(&NOTE, note.as_ref(), sel.want_note())?;
    to.field::<ValueOf<Option<Utf8Bytes<A>>>, _>(&TAG, tag.as_ref(), sel.want_tag())?;
    Ok(())
  }
}

impl<A: Allocator + Clone> Fill<A> {
  /// `old` is what an earlier body of the message gave.
  #[deny(unused_variables)]
  fn __read(
    old: Option<Self>,
    r: &mut Reader<'_>,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<Self, DecodeError> {
    let at = r.offset();
    let mut price = None;
    let mut note = None;
    let mut tag = None;
    if let Some(Self {
      price: old_price,
      note: old_note,
      tag: old_tag,
    }) = old
    {
      price = Some(old_price);
      note = Some(old_note);
      tag = Some(old_tag);
    }
    read_fields::<1, _, _>(r, cx, field_of, |field, record| match field {
      FillIndex::Price => record.value::<SingleOf<Price>, _>(&mut price),
      FillIndex::Note => record.value::<SingleOf<Utf8Bytes<A>>, _>(&mut note),
      FillIndex::Tag => record.value::<SingleOf<Option<Utf8Bytes<A>>>, _>(&mut tag),
    })?;
    Ok(Self {
      price: finish_field::<SingleOf<Price>, _, _>(price, "Fill.price", at, cx)?,
      note: finish_field::<SingleOf<Utf8Bytes<A>>, _, _>(note, "Fill.note", at, cx)?,
      tag: finish_field::<SingleOf<Option<Utf8Bytes<A>>>, _, _>(tag, "Fill.tag", at, cx)?,
    })
  }
}

impl<'de, A: Allocator + Clone> DecodeBody<'de, A> for Fill<A> {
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

impl<'de, A: Allocator + Clone> PartialDecodeBody<'de, FillSelector, A> for PartialFill<A> {
  fn partial_decode_body(
    r: &mut Reader<'de>,
    sel: &FillSelector,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<Self, DecodeError> {
    Self {
      price: None,
      note: None,
      tag: None,
    }
    .partial_merge_body(r, sel, cx)
  }

  fn partial_merge_body(
    mut self,
    r: &mut Reader<'de>,
    sel: &FillSelector,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<Self, DecodeError> {
    let wanted = |key| field_of(key).filter(|(field, _)| sel.contains(*field));
    read_fields::<1, _, _>(r, cx, wanted, |field, record| match field {
      FillIndex::Price => {
        record.value_through::<ValueOf<Price>, _>(&mut self.price, sel.want_price())
      }
      FillIndex::Note => {
        record.value_through::<ValueOf<Utf8Bytes<A>>, _>(&mut self.note, sel.want_note())
      }
      FillIndex::Tag => {
        record.value_through::<ValueOf<Option<Utf8Bytes<A>>>, _>(&mut self.tag, sel.want_tag())
      }
    })?;
    Ok(self)
  }
}

impl<'a, A: Allocator + Clone + 'a> DecodeBody<'a, A> for FillRef<'a, A> {
  fn decode_body(r: &mut Reader<'a>, cx: &mut DecodeCx<'_, Groto, A>) -> Result<Self, DecodeError> {
    let at = r.offset();
    let mut price = None;
    let mut note = None;
    let mut tag = None;
    read_fields::<1, _, _>(r, cx, field_of, |field, record| match field {
      FillIndex::Price => record.value_ref::<Price>(&mut price),
      FillIndex::Note => record.value_ref::<Utf8Bytes<A>>(&mut note),
      FillIndex::Tag => record.value_ref::<Option<Utf8Bytes<A>>>(&mut tag),
    })?;
    Ok(Self {
      price: finish_field_ref::<Price, _>(price, "Fill.price", at, cx)?,
      note: finish_field_ref::<Utf8Bytes<A>, _>(note, "Fill.note", at, cx)?,
      tag: finish_field_ref::<Option<Utf8Bytes<A>>, _>(tag, "Fill.tag", at, cx)?,
      __meta: Meta::new(),
    })
  }
}

impl<'a, A: Allocator + Clone + 'a> PartialDecodeBody<'a, FillSelector, A>
  for PartialFillRef<'a, A>
{
  fn partial_decode_body(
    r: &mut Reader<'a>,
    sel: &FillSelector,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<Self, DecodeError> {
    let mut part = Self {
      price: None,
      note: None,
      tag: None,
      __meta: Meta::new(),
    };
    let wanted = |key| field_of(key).filter(|(field, _)| sel.contains(*field));
    read_fields::<1, _, _>(r, cx, wanted, |field, record| match field {
      FillIndex::Price => record.value_ref_through::<Price>(&mut part.price, sel.want_price()),
      FillIndex::Note => record.value_ref_through::<Utf8Bytes<A>>(&mut part.note, sel.want_note()),
      FillIndex::Tag => {
        record.value_ref_through::<Option<Utf8Bytes<A>>>(&mut part.tag, sel.want_tag())
      }
    })?;
    Ok(part)
  }
}

grost_proto::groto_codec! {
  message [A: Allocator] Fill<A>;
  shapes [A: Allocator + Clone] in A: 'a
    Fill<A> = PartialFill<A>, FillRef<'a, A>, PartialFillRef<'a, A>;
}

impl<A: Allocator + Clone> Fill<A> {
  /// Reads a [`Fill`] from `input`, taking its memory from `alloc`.
  ///
  /// # Errors
  ///
  /// Those of [`grost_proto::groto::decode_in`].
  pub fn decode_in(input: &[u8], context: &Context, alloc: A) -> Result<Self, DecodeError> {
    grost_proto::groto::decode_in(input, context, alloc)
  }
}

impl Fill<Global>
where
  for<'x> Global: DefaultIn<'x>,
{
  /// Reads a [`Fill`] from `input`, taking its memory from the default allocator.
  ///
  /// # Errors
  ///
  /// Those of [`grost_proto::groto::decode`].
  pub fn decode(input: &[u8], context: &Context) -> Result<Self, DecodeError> {
    Self::decode_in(input, context, Global)
  }
}

impl<A: Allocator, B: Allocator + Clone> IntoOwnedShape<Groto, Fill<B>, B> for FillRef<'_, A> {
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto, B>) -> Result<Fill<B>, DecodeError> {
    Ok(Fill {
      price: IntoOwnedShape::to_owned_shape(&self.price, cx)?,
      note: IntoOwnedShape::to_owned_shape(&self.note, cx)?,
      tag: IntoOwnedShape::to_owned_shape(&self.tag, cx)?,
    })
  }
}

impl<A: Allocator, B: Allocator + Clone> IntoOwnedShape<Groto, PartialFill<B>, B>
  for PartialFillRef<'_, A>
{
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto, B>) -> Result<PartialFill<B>, DecodeError> {
    Ok(PartialFill {
      price: IntoOwnedShape::to_owned_shape(&self.price, cx)?,
      note: IntoOwnedShape::to_owned_shape(&self.note, cx)?,
      tag: IntoOwnedShape::to_owned_shape(&self.tag, cx)?,
    })
  }
}
