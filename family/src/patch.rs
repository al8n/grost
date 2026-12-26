//! ```text
//! input Patch @allocator {
//!   count: u32 = 1                  # presence
//!   bio: string = 2                 # presence
//!   plain: u32 = 3                  # plain nullable (Null record is unknown)
//!   price: Price = 4                # presence
//!   marks: [u32] = 7                # presence, stream
//! }
//! ```

use core::fmt;

use grost_proto::{
  alloc::{Allocator, DefaultIn, Global},
  context::DecodeCx,
  error::{CompleteError, DecodeError, Edited},
  groto::{
    Context, DecodeBody, Groto, Key, Meta, NULL, PartialDecodeBody, Pass, Reader, SingleOf,
    ValueOf, Whole, WriteFields,
    field::{Form, Head, finish_field, finish_field_ref, null_element, read_fields},
    stream::StreamIds,
  },
  limits::Budget,
  narrow::{complete_field, complete_presence, into_partial_presence, keep_field, keep_presence},
  numbers::Numbers,
  shape::{Complete, IntoOwnedShape, Keep, Message, Never, OwnedShape, Selectable, ascending},
};
use packvec::Utf8Bytes;
use vitrina::Presence;

use crate::price::{PartialPrice, PartialPriceRef, Price, PriceRef};

/// An input message with three-state [`Presence`] fields beside a plain nullable field.
#[derive(Clone)]
pub struct Patch<A: Allocator = Global> {
  /// A three-state scalar.
  pub count: Presence<u32>,
  /// A three-state text in the message's allocator.
  pub bio: Presence<Utf8Bytes<A>>,
  /// A plain nullable scalar: a `Null` record under tag 3 is unknown and skipped.
  pub plain: Option<u32>,
  /// A three-state nested message.
  pub price: Presence<Price>,
  /// A three-state streamed list whose elements may be null.
  pub marks: Presence<Vec<Option<u32>, A>>,
}

impl<A: Allocator> fmt::Debug for Patch<A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Patch")
      .field("count", &self.count)
      .field("bio", &self.bio)
      .field("plain", &self.plain)
      .field("price", &self.price)
      .field("marks", &self.marks)
      .finish()
  }
}

impl<A: Allocator> PartialEq for Patch<A> {
  fn eq(&self, other: &Self) -> bool {
    self.count == other.count
      && self.bio == other.bio
      && self.plain == other.plain
      && self.price == other.price
      && self.marks == other.marks
  }
}

/// A part of a [`Patch`]. In a partial shape, `Presence::Absent` also stands for an unselected
/// field.
#[derive(Clone)]
pub struct PartialPatch<A: Allocator = Global> {
  /// A three-state scalar.
  pub count: Presence<u32>,
  /// A three-state text.
  pub bio: Presence<Utf8Bytes<A>>,
  /// A plain nullable scalar.
  pub plain: Option<u32>,
  /// A three-state nested message.
  pub price: Presence<PartialPrice>,
  /// A three-state streamed list whose elements may be null.
  pub marks: Presence<Vec<Option<u32>, A>>,
}

impl<A: Allocator> fmt::Debug for PartialPatch<A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("PartialPatch")
      .field("count", &self.count)
      .field("bio", &self.bio)
      .field("plain", &self.plain)
      .field("price", &self.price)
      .field("marks", &self.marks)
      .finish()
  }
}

impl<A: Allocator> PartialEq for PartialPatch<A> {
  fn eq(&self, other: &Self) -> bool {
    self.count == other.count
      && self.bio == other.bio
      && self.plain == other.plain
      && self.price == other.price
      && self.marks == other.marks
  }
}

/// A [`Patch`] that borrows from its input.
pub struct PatchRef<'a, A: Allocator = Global> {
  count: Presence<u32>,
  bio: Presence<&'a str>,
  plain: Option<u32>,
  price: Presence<PriceRef<'a>>,
  marks: Presence<Numbers<'a, Option<u32>, A>>,
  __meta: Meta<'a, A>,
}

/// A part of a [`Patch`] that borrows from its input.
pub struct PartialPatchRef<'a, A: Allocator = Global> {
  count: Presence<u32>,
  bio: Presence<&'a str>,
  plain: Option<u32>,
  price: Presence<PartialPriceRef<'a>>,
  marks: Presence<Numbers<'a, Option<u32>, A>>,
  __meta: Meta<'a, A>,
}

grost_proto::borrowed_shape! {
  ['a, A: Allocator + Clone] PatchRef<'a, A> as "PatchRef" {
    /// A three-state scalar.
    count -> Presence<u32> = copy,
    /// A three-state text.
    bio -> Presence<&'a str> = copy,
    /// A plain nullable scalar.
    plain -> Option<u32> = copy,
    /// A three-state nested message.
    price -> Presence<&PriceRef<'a>> = as_ref,
    /// A three-state streamed list whose elements may be null.
    marks -> Presence<&Numbers<'a, Option<u32>, A>> = as_ref,
  }
}

grost_proto::borrowed_shape! {
  ['a, A: Allocator + Clone] PartialPatchRef<'a, A> as "PartialPatchRef" {
    /// A three-state scalar.
    count -> Presence<u32> = copy,
    /// A three-state text.
    bio -> Presence<&'a str> = copy,
    /// A plain nullable scalar.
    plain -> Option<u32> = copy,
    /// A three-state nested message.
    price -> Presence<&PartialPriceRef<'a>> = as_ref,
    /// A three-state streamed list whose elements may be null.
    marks -> Presence<&Numbers<'a, Option<u32>, A>> = as_ref,
  }
}

grost_proto::message_selector! {
  /// What is wanted of a [`Patch`].
  tagged pub PatchSelector [] PatchIndex 1 {
    count want_count set_count: <u32 as Selectable>::Selector = Count 0,
    bio want_bio set_bio: <Utf8Bytes as Selectable>::Selector = Bio 1,
    plain want_plain set_plain: <Option<u32> as Selectable>::Selector = Plain 2,
    price want_price set_price: <Price as Selectable>::Selector = Price 3,
    marks want_marks set_marks: <Vec<Option<u32>> as Selectable>::Selector = Marks 4,
  }
}

impl<A: Allocator + Clone> Selectable for Patch<A> {
  type Selector = PatchSelector;
  type Null = Never;
}

impl<A: Allocator + Clone> Message for Patch<A> {
  type Index = PatchIndex;
  const NAME: &'static str = "Patch";
  const TAGS: &'static [u32] = ascending(&[1, 2, 3, 4, 7]);

  fn selects(sel: &Self::Selector, field: PatchIndex) -> bool {
    sel.contains(field)
  }
}

impl<A: Allocator + Clone> OwnedShape for Patch<A> {
  type Partial = PartialPatch<A>;
  type PartialValue = PartialPatch<A>;
}

impl<A: Allocator + Clone> Complete<A> for Patch<A> {
  fn into_partial(self, budget: &mut Budget<A>) -> Result<Self::Partial, CompleteError> {
    Ok(PartialPatch {
      count: into_partial_presence(self.count, budget)?,
      bio: into_partial_presence(self.bio, budget)?,
      plain: Complete::into_partial_value(self.plain, budget)?,
      price: into_partial_presence(self.price, budget)?,
      marks: into_partial_presence(self.marks, budget)?,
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
      count: complete_presence(partial.count, budget)?,
      bio: complete_presence(partial.bio, budget)?,
      plain: complete_field::<Option<u32>, _>(partial.plain, "Patch.plain", budget)?,
      price: complete_presence(partial.price, budget)?,
      marks: complete_presence(partial.marks, budget)?,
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
  [] in Global: Patch<Global>, PartialPatch<Global>;
  [A: Allocator + Clone] in A: Patch<A>, PartialPatch<A> {
    count, bio, plain, price, marks,
  }
}

impl<A: Allocator> Keep<PatchSelector> for PartialPatch<A> {
  #[deny(unused_variables)]
  fn keep(&mut self, sel: &PatchSelector) -> Result<(), Edited> {
    let Self {
      count,
      bio,
      plain,
      price,
      marks,
    } = self;
    keep_presence(count, sel.want_count())?;
    keep_presence(bio, sel.want_bio())?;
    keep_field(plain, sel.want_plain())?;
    keep_presence(price, sel.want_price())?;
    keep_presence(marks, sel.want_marks())?;
    Ok(())
  }
}

impl<A: Allocator> Keep<PatchSelector> for PartialPatchRef<'_, A> {
  #[deny(unused_variables)]
  fn keep(&mut self, sel: &PatchSelector) -> Result<(), Edited> {
    let Self {
      count,
      bio,
      plain,
      price,
      marks,
      __meta: _,
    } = self;
    keep_presence(count, sel.want_count())?;
    keep_presence(bio, sel.want_bio())?;
    keep_field(plain, sel.want_plain())?;
    keep_presence(price, sel.want_price())?;
    keep_presence(marks, sel.want_marks())?;
    Ok(())
  }
}

const COUNT: Head = Head::field::<SingleOf<u32>>(1);
const COUNT_NULL: Head = Head::null(1);
const BIO: Head = Head::field::<SingleOf<Utf8Bytes>>(2);
const BIO_NULL: Head = Head::null(2);
const PLAIN: Head = Head::field::<SingleOf<Option<u32>>>(3);
const PRICE: Head = Head::field::<SingleOf<Price>>(4);
const PRICE_NULL: Head = Head::null(4);
const MARKS: StreamIds = StreamIds::list::<SingleOf<Option<u32>>>(7);
const MARKS_NULL: Head = Head::null(7);

/// Which field a record belongs to, and in which form. `None`: an unknown field.
#[inline(always)]
fn field_of(key: Key) -> Option<(PatchIndex, Form)> {
  const COUNT_VALUE: u32 = COUNT.identifier();
  const COUNT_CLEAR: u32 = COUNT_NULL.identifier();
  const BIO_VALUE: u32 = BIO.identifier();
  const BIO_CLEAR: u32 = BIO_NULL.identifier();
  const PLAIN_VALUE: u32 = PLAIN.identifier();
  const PRICE_VALUE: u32 = PRICE.identifier();
  const PRICE_CLEAR: u32 = PRICE_NULL.identifier();
  const MARKS_PACKED: u32 = MARKS.packed().identifier();
  const MARKS_ELEMENT: u32 = MARKS.element().identifier();
  const MARKS_CLEAR: u32 = MARKS_NULL.identifier();
  match key.identifier() {
    COUNT_VALUE => Some((PatchIndex::Count, Form::Value)),
    COUNT_CLEAR if key.code() == NULL => Some((PatchIndex::Count, Form::Null)),
    BIO_VALUE => Some((PatchIndex::Bio, Form::Value)),
    BIO_CLEAR if key.code() == NULL => Some((PatchIndex::Bio, Form::Null)),
    PLAIN_VALUE => Some((PatchIndex::Plain, Form::Value)),
    PRICE_VALUE => Some((PatchIndex::Price, Form::Value)),
    PRICE_CLEAR if key.code() == NULL => Some((PatchIndex::Price, Form::Null)),
    MARKS_PACKED => Some((PatchIndex::Marks, Form::Packed)),
    MARKS_ELEMENT => Some((PatchIndex::Marks, Form::Element)),
    MARKS_CLEAR if key.code() == NULL => Some((PatchIndex::Marks, Form::Null)),
    _ => null_element(key, Patch::<Global>::TAGS, PatchIndex::at),
  }
}

impl<A: Allocator> Whole for Patch<A> {
  type Selector = PatchSelector;
}

impl<A: Allocator> WriteFields<PatchSelector> for Patch<A> {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &PatchSelector, to: &mut P) -> Result<(), P::Stop> {
    let Self {
      count,
      bio,
      plain,
      price,
      marks,
    } = self;
    to.presence_field::<SingleOf<u32>, _>(&COUNT, &COUNT_NULL, count.as_ref(), sel.want_count())?;
    to.presence_field::<SingleOf<Utf8Bytes<A>>, _>(&BIO, &BIO_NULL, bio.as_ref(), sel.want_bio())?;
    to.field::<SingleOf<Option<u32>>, _>(&PLAIN, Some(plain), sel.want_plain())?;
    to.presence_field::<SingleOf<Price>, _>(&PRICE, &PRICE_NULL, price.as_ref(), sel.want_price())?;
    to.presence_list::<SingleOf<Option<u32>>, _, _>(
      &MARKS,
      &MARKS_NULL,
      marks.as_ref(),
      sel.want_marks(),
    )?;
    Ok(())
  }
}

impl<A: Allocator> Whole for PartialPatch<A> {
  type Selector = PatchSelector;
}

impl<A: Allocator> WriteFields<PatchSelector> for PartialPatch<A> {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &PatchSelector, to: &mut P) -> Result<(), P::Stop> {
    let Self {
      count,
      bio,
      plain,
      price,
      marks,
    } = self;
    to.presence_field::<ValueOf<u32>, _>(&COUNT, &COUNT_NULL, count.as_ref(), sel.want_count())?;
    to.presence_field::<ValueOf<Utf8Bytes<A>>, _>(&BIO, &BIO_NULL, bio.as_ref(), sel.want_bio())?;
    to.field::<ValueOf<Option<u32>>, _>(&PLAIN, plain.as_ref(), sel.want_plain())?;
    to.presence_field::<ValueOf<Price>, _>(&PRICE, &PRICE_NULL, price.as_ref(), sel.want_price())?;
    to.presence_list::<SingleOf<Option<u32>>, _, _>(
      &MARKS,
      &MARKS_NULL,
      marks.as_ref(),
      sel.want_marks(),
    )?;
    Ok(())
  }
}

impl<A: Allocator> Whole for PatchRef<'_, A> {
  type Selector = PatchSelector;
}

impl<A: Allocator> WriteFields<PatchSelector> for PatchRef<'_, A> {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &PatchSelector, to: &mut P) -> Result<(), P::Stop> {
    let Self {
      count,
      bio,
      plain,
      price,
      marks,
      __meta: _,
    } = self;
    to.presence_field::<SingleOf<u32>, _>(&COUNT, &COUNT_NULL, count.as_ref(), sel.want_count())?;
    to.presence_field::<SingleOf<Utf8Bytes<A>>, _>(&BIO, &BIO_NULL, bio.as_ref(), sel.want_bio())?;
    to.field::<SingleOf<Option<u32>>, _>(&PLAIN, Some(plain), sel.want_plain())?;
    to.presence_field::<SingleOf<Price>, _>(&PRICE, &PRICE_NULL, price.as_ref(), sel.want_price())?;
    to.presence_list::<SingleOf<Option<u32>>, _, _>(
      &MARKS,
      &MARKS_NULL,
      marks.as_ref(),
      sel.want_marks(),
    )?;
    Ok(())
  }
}

impl<A: Allocator> Whole for PartialPatchRef<'_, A> {
  type Selector = PatchSelector;
}

impl<A: Allocator> WriteFields<PatchSelector> for PartialPatchRef<'_, A> {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &PatchSelector, to: &mut P) -> Result<(), P::Stop> {
    let Self {
      count,
      bio,
      plain,
      price,
      marks,
      __meta: _,
    } = self;
    to.presence_field::<ValueOf<u32>, _>(&COUNT, &COUNT_NULL, count.as_ref(), sel.want_count())?;
    to.presence_field::<ValueOf<Utf8Bytes<A>>, _>(&BIO, &BIO_NULL, bio.as_ref(), sel.want_bio())?;
    to.field::<ValueOf<Option<u32>>, _>(&PLAIN, plain.as_ref(), sel.want_plain())?;
    to.presence_field::<ValueOf<Price>, _>(&PRICE, &PRICE_NULL, price.as_ref(), sel.want_price())?;
    to.presence_list::<SingleOf<Option<u32>>, _, _>(
      &MARKS,
      &MARKS_NULL,
      marks.as_ref(),
      sel.want_marks(),
    )?;
    Ok(())
  }
}

impl<A: Allocator + Clone> Patch<A> {
  /// Decodes a [`Patch`] under `alloc`.
  ///
  /// # Errors
  ///
  /// As for [`grost_proto::groto::decode_in`].
  #[inline]
  pub fn decode_in(input: &[u8], context: &Context, alloc: A) -> Result<Self, DecodeError> {
    grost_proto::groto::decode_in(input, context, alloc)
  }

  /// `old` is what an earlier body of the message gave.
  #[deny(unused_variables)]
  fn __read(
    old: Option<Self>,
    r: &mut Reader<'_>,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<Self, DecodeError> {
    let at = r.offset();
    let mut count = Presence::Absent;
    let mut bio = Presence::Absent;
    let mut plain = None;
    let mut price = Presence::Absent;
    let mut marks = Presence::Absent;
    if let Some(Self {
      count: old_count,
      bio: old_bio,
      plain: old_plain,
      price: old_price,
      marks: old_marks,
    }) = old
    {
      count = old_count;
      bio = old_bio;
      plain = Some(old_plain);
      price = old_price;
      marks = old_marks;
    }
    read_fields::<1, _, _>(r, cx, field_of, |field, record| match field {
      PatchIndex::Count => record.presence_value::<SingleOf<u32>, _>(&mut count),
      PatchIndex::Bio => record.presence_value::<SingleOf<Utf8Bytes<A>>, _>(&mut bio),
      PatchIndex::Plain => record.value::<SingleOf<Option<u32>>, _>(&mut plain),
      PatchIndex::Price => record.presence_value::<SingleOf<Price>, _>(&mut price),
      PatchIndex::Marks => record
        .presence_list::<SingleOf<Vec<Option<u32>, A>>, SingleOf<Option<u32>>, _, _>(
          &MARKS, &mut marks,
        ),
    })?;
    Ok(Self {
      count,
      bio,
      plain: finish_field::<SingleOf<Option<u32>>, _, _>(plain, "Patch.plain", at, cx)?,
      price,
      marks,
    })
  }
}

impl Patch<Global>
where
  for<'x> Global: DefaultIn<'x>,
{
  /// Decodes a [`Patch`] under [`Global`].
  ///
  /// # Errors
  ///
  /// As for [`grost_proto::groto::decode`].
  #[inline]
  pub fn decode(input: &[u8], context: &Context) -> Result<Self, DecodeError> {
    Self::decode_in(input, context, Global)
  }
}

impl<'de, A: Allocator + Clone> DecodeBody<'de, A> for Patch<A> {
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

impl<'de, A: Allocator + Clone> PartialDecodeBody<'de, PatchSelector, A> for PartialPatch<A> {
  fn partial_decode_body(
    r: &mut Reader<'de>,
    sel: &PatchSelector,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<Self, DecodeError> {
    Self {
      count: Presence::Absent,
      bio: Presence::Absent,
      plain: None,
      price: Presence::Absent,
      marks: Presence::Absent,
    }
    .partial_merge_body(r, sel, cx)
  }

  fn partial_merge_body(
    mut self,
    r: &mut Reader<'de>,
    sel: &PatchSelector,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<Self, DecodeError> {
    let wanted = |key| field_of(key).filter(|(field, _)| sel.contains(*field));
    read_fields::<1, _, _>(r, cx, wanted, |field, record| match field {
      PatchIndex::Count => {
        record.presence_value_through::<ValueOf<u32>, _>(&mut self.count, sel.want_count())
      }
      PatchIndex::Bio => {
        record.presence_value_through::<ValueOf<Utf8Bytes<A>>, _>(&mut self.bio, sel.want_bio())
      }
      PatchIndex::Plain => {
        record.value_through::<ValueOf<Option<u32>>, _>(&mut self.plain, sel.want_plain())
      }
      PatchIndex::Price => {
        record.presence_value_through::<ValueOf<Price>, _>(&mut self.price, sel.want_price())
      }
      PatchIndex::Marks => record
        .presence_list_through::<ValueOf<Vec<Option<u32>, A>>, SingleOf<Option<u32>>, _, _>(
          &MARKS,
          &mut self.marks,
          sel.want_marks(),
        ),
    })?;
    Ok(self)
  }
}

impl<'a, A: Allocator + Clone + 'a> DecodeBody<'a, A> for PatchRef<'a, A> {
  fn decode_body(r: &mut Reader<'a>, cx: &mut DecodeCx<'_, Groto, A>) -> Result<Self, DecodeError> {
    let at = r.offset();
    let mut count = Presence::Absent;
    let mut bio = Presence::Absent;
    let mut plain = None;
    let mut price = Presence::Absent;
    let mut marks = Presence::Absent;
    read_fields::<1, _, _>(r, cx, field_of, |field, record| match field {
      PatchIndex::Count => record.presence_value_ref::<u32>(&mut count),
      PatchIndex::Bio => record.presence_value_ref::<Utf8Bytes<A>>(&mut bio),
      PatchIndex::Plain => record.value_ref::<Option<u32>>(&mut plain),
      PatchIndex::Price => record.presence_value_ref::<Price>(&mut price),
      PatchIndex::Marks => {
        record.presence_list_ref::<Vec<Option<u32>, A>, Option<u32>>(&MARKS, &mut marks)
      }
    })?;
    Ok(Self {
      count,
      bio,
      plain: finish_field_ref::<Option<u32>, _>(plain, "Patch.plain", at, cx)?,
      price,
      marks,
      __meta: Meta::new(),
    })
  }
}

impl<'a, A: Allocator + Clone + 'a> PartialDecodeBody<'a, PatchSelector, A>
  for PartialPatchRef<'a, A>
{
  fn partial_decode_body(
    r: &mut Reader<'a>,
    sel: &PatchSelector,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<Self, DecodeError> {
    let mut part = Self {
      count: Presence::Absent,
      bio: Presence::Absent,
      plain: None,
      price: Presence::Absent,
      marks: Presence::Absent,
      __meta: Meta::new(),
    };
    let wanted = |key| field_of(key).filter(|(field, _)| sel.contains(*field));
    read_fields::<1, _, _>(r, cx, wanted, |field, record| match field {
      PatchIndex::Count => {
        record.presence_value_ref_through::<u32>(&mut part.count, sel.want_count())
      }
      PatchIndex::Bio => {
        record.presence_value_ref_through::<Utf8Bytes<A>>(&mut part.bio, sel.want_bio())
      }
      PatchIndex::Plain => {
        record.value_ref_through::<Option<u32>>(&mut part.plain, sel.want_plain())
      }
      PatchIndex::Price => {
        record.presence_value_ref_through::<Price>(&mut part.price, sel.want_price())
      }
      PatchIndex::Marks => record.presence_list_ref_through::<Vec<Option<u32>, A>, Option<u32>>(
        &MARKS,
        &mut part.marks,
        sel.want_marks(),
      ),
    })?;
    Ok(part)
  }
}

grost_proto::groto_codec! {
  message [A: Allocator + Clone] Patch<A>;
  shapes [A: Allocator + Clone] in A: 'a
    Patch<A> = PartialPatch<A>, PatchRef<'a, A>, PartialPatchRef<'a, A>;
}

impl<A: Allocator + Clone, B: Allocator + Clone> IntoOwnedShape<Groto, Patch<B>, B>
  for PatchRef<'_, A>
{
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto, B>) -> Result<Patch<B>, DecodeError> {
    Ok(Patch {
      count: self.count,
      bio: match self.bio {
        Presence::Absent => Presence::Absent,
        Presence::Null => Presence::Null,
        Presence::Value(text) => Presence::Value(IntoOwnedShape::to_owned_shape(&text, cx)?),
      },
      plain: IntoOwnedShape::to_owned_shape(&self.plain, cx)?,
      price: match &self.price {
        Presence::Absent => Presence::Absent,
        Presence::Null => Presence::Null,
        Presence::Value(price) => Presence::Value(IntoOwnedShape::to_owned_shape(price, cx)?),
      },
      marks: match &self.marks {
        Presence::Absent => Presence::Absent,
        Presence::Null => Presence::Null,
        Presence::Value(marks) => Presence::Value(IntoOwnedShape::to_owned_shape(marks, cx)?),
      },
    })
  }
}

impl<A: Allocator + Clone, B: Allocator + Clone> IntoOwnedShape<Groto, PartialPatch<B>, B>
  for PartialPatchRef<'_, A>
{
  fn to_owned_shape(
    &self,
    cx: &mut DecodeCx<'_, Groto, B>,
  ) -> Result<PartialPatch<B>, DecodeError> {
    Ok(PartialPatch {
      count: self.count,
      bio: match self.bio {
        Presence::Absent => Presence::Absent,
        Presence::Null => Presence::Null,
        Presence::Value(text) => Presence::Value(IntoOwnedShape::to_owned_shape(&text, cx)?),
      },
      plain: IntoOwnedShape::to_owned_shape(&self.plain, cx)?,
      price: match &self.price {
        Presence::Absent => Presence::Absent,
        Presence::Null => Presence::Null,
        Presence::Value(price) => Presence::Value(IntoOwnedShape::to_owned_shape(price, cx)?),
      },
      marks: match &self.marks {
        Presence::Absent => Presence::Absent,
        Presence::Null => Presence::Null,
        Presence::Value(marks) => Presence::Value(IntoOwnedShape::to_owned_shape(marks, cx)?),
      },
    })
  }
}
