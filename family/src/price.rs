//! ```text
//! type Price @allocator { mantissa: i64! = 1   exponent: u32 = 2 }
//! ```

use grost_proto::{
  alloc::Allocator,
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

/// A price. It owns no memory, so it has no allocator parameter and is read under every allocator.
#[derive(Debug, Clone, PartialEq)]
pub struct Price {
  /// The scaled integer amount.
  pub mantissa: i64,
  /// The decimal exponent.
  pub exponent: Option<u32>,
}

/// A part of a [`Price`]. A field is `None` where it was not wanted, and where it was not there.
#[derive(Debug, Clone, PartialEq)]
pub struct PartialPrice {
  /// The scaled integer amount.
  pub mantissa: Option<i64>,
  /// The decimal exponent.
  pub exponent: Option<u32>,
}

/// A [`Price`] that borrows from its input.
pub struct PriceRef<'a> {
  mantissa: i64,
  exponent: Option<u32>,
  __meta: Meta<'a>,
}

/// A part of a [`Price`] that borrows from its input.
pub struct PartialPriceRef<'a> {
  mantissa: Option<i64>,
  exponent: Option<u32>,
  __meta: Meta<'a>,
}

grost_proto::borrowed_shape! {
  ['a] PriceRef<'a> as "PriceRef" {
    /// The scaled integer amount.
    mantissa -> i64 = copy,
    /// The decimal exponent.
    exponent -> Option<u32> = copy,
  }
}

grost_proto::borrowed_shape! {
  ['a] PartialPriceRef<'a> as "PartialPriceRef" {
    /// The scaled integer amount. `None` where it was not wanted, and where it was not there.
    mantissa -> Option<i64> = copy,
    /// The decimal exponent. `None` where it was not wanted, and where it was not there.
    exponent -> Option<u32> = copy,
  }
}

grost_proto::message_selector! {
  /// What is wanted of a [`Price`]. Held in place, because `Price` owns no memory.
  tagged inside pub PriceSelector [] PriceIndex 1 {
    mantissa want_mantissa set_mantissa: <i64 as Selectable>::Selector = Mantissa 0,
    exponent want_exponent set_exponent: <Option<u32> as Selectable>::Selector = Exponent 1,
  }
}

impl Selectable for Price {
  type Selector = PriceSelector;
  type Null = Never;
}

impl Message for Price {
  type Index = PriceIndex;
  const NAME: &'static str = "Price";
  const TAGS: &'static [u32] = ascending(&[1, 2]);

  fn selects(sel: &Self::Selector, field: PriceIndex) -> bool {
    sel.contains(field)
  }
}

impl OwnedShape for Price {
  type Partial = PartialPrice;
  type PartialValue = PartialPrice;
}

impl<A: Allocator + Clone> Complete<A> for Price {
  fn into_partial(self, budget: &mut Budget<A>) -> Result<Self::Partial, CompleteError> {
    Ok(PartialPrice {
      mantissa: Complete::into_partial_value(self.mantissa, budget)?,
      exponent: Complete::into_partial_value(self.exponent, budget)?,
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
      mantissa: complete_field::<i64, _>(partial.mantissa, "Price.mantissa", budget)?,
      exponent: complete_field::<Option<u32>, _>(partial.exponent, "Price.exponent", budget)?,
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
  [] Price, PartialPrice;
  for [A: Allocator + Clone] in A {
    mantissa, exponent,
  }
}

impl Keep<PriceSelector> for PartialPrice {
  #[deny(unused_variables)]
  fn keep(&mut self, sel: &PriceSelector) -> Result<(), Edited> {
    let Self { mantissa, exponent } = self;
    keep_field(mantissa, sel.want_mantissa())?;
    keep_field(exponent, sel.want_exponent())?;
    Ok(())
  }
}

impl Keep<PriceSelector> for PartialPriceRef<'_> {
  #[deny(unused_variables)]
  fn keep(&mut self, sel: &PriceSelector) -> Result<(), Edited> {
    let Self {
      mantissa,
      exponent,
      __meta: _,
    } = self;
    keep_field(mantissa, sel.want_mantissa())?;
    keep_field(exponent, sel.want_exponent())?;
    Ok(())
  }
}

const MANTISSA: Head = Head::field::<SingleOf<i64>>(1);
const EXPONENT: Head = Head::field::<SingleOf<Option<u32>>>(2);

/// Which field a record belongs to, and in which form. `None`: an unknown field.
#[inline(always)]
fn field_of(key: Key) -> Option<(PriceIndex, Form)> {
  const MANTISSA_VALUE: u32 = MANTISSA.identifier();
  const EXPONENT_VALUE: u32 = EXPONENT.identifier();
  match key.identifier() {
    MANTISSA_VALUE => Some((PriceIndex::Mantissa, Form::Value)),
    EXPONENT_VALUE => Some((PriceIndex::Exponent, Form::Value)),
    _ => null_element(key, Price::TAGS, PriceIndex::at),
  }
}

impl Whole for Price {
  type Selector = PriceSelector;
}

impl WriteFields<PriceSelector> for Price {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &PriceSelector, to: &mut P) -> Result<(), P::Stop> {
    let Self { mantissa, exponent } = self;
    to.field::<SingleOf<i64>, _>(&MANTISSA, Some(mantissa), sel.want_mantissa())?;
    to.field::<SingleOf<Option<u32>>, _>(&EXPONENT, Some(exponent), sel.want_exponent())?;
    Ok(())
  }
}

impl Whole for PartialPrice {
  type Selector = PriceSelector;
}

impl WriteFields<PriceSelector> for PartialPrice {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &PriceSelector, to: &mut P) -> Result<(), P::Stop> {
    let Self { mantissa, exponent } = self;
    to.field::<ValueOf<i64>, _>(&MANTISSA, mantissa.as_ref(), sel.want_mantissa())?;
    to.field::<ValueOf<Option<u32>>, _>(&EXPONENT, exponent.as_ref(), sel.want_exponent())?;
    Ok(())
  }
}

impl Whole for PriceRef<'_> {
  type Selector = PriceSelector;
}

impl WriteFields<PriceSelector> for PriceRef<'_> {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &PriceSelector, to: &mut P) -> Result<(), P::Stop> {
    let Self {
      mantissa,
      exponent,
      __meta: _,
    } = self;
    to.field::<SingleOf<i64>, _>(&MANTISSA, Some(mantissa), sel.want_mantissa())?;
    to.field::<SingleOf<Option<u32>>, _>(&EXPONENT, Some(exponent), sel.want_exponent())?;
    Ok(())
  }
}

impl Whole for PartialPriceRef<'_> {
  type Selector = PriceSelector;
}

impl WriteFields<PriceSelector> for PartialPriceRef<'_> {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &PriceSelector, to: &mut P) -> Result<(), P::Stop> {
    let Self {
      mantissa,
      exponent,
      __meta: _,
    } = self;
    to.field::<ValueOf<i64>, _>(&MANTISSA, mantissa.as_ref(), sel.want_mantissa())?;
    to.field::<ValueOf<Option<u32>>, _>(&EXPONENT, exponent.as_ref(), sel.want_exponent())?;
    Ok(())
  }
}

impl Price {
  /// `old` is what an earlier body of the message gave.
  #[deny(unused_variables)]
  fn __read<A: Allocator + Clone>(
    old: Option<Self>,
    r: &mut Reader<'_>,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<Self, DecodeError> {
    let at = r.offset();
    let mut mantissa = None;
    let mut exponent = None;
    if let Some(Self {
      mantissa: old_mantissa,
      exponent: old_exponent,
    }) = old
    {
      mantissa = Some(old_mantissa);
      exponent = Some(old_exponent);
    }
    read_fields::<1, _, _>(r, cx, field_of, |field, record| match field {
      PriceIndex::Mantissa => record.value::<SingleOf<i64>, _>(&mut mantissa),
      PriceIndex::Exponent => record.value::<SingleOf<Option<u32>>, _>(&mut exponent),
    })?;
    Ok(Self {
      mantissa: finish_field::<SingleOf<i64>, _, _>(mantissa, "Price.mantissa", at, cx)?,
      exponent: finish_field::<SingleOf<Option<u32>>, _, _>(exponent, "Price.exponent", at, cx)?,
    })
  }
}

impl<'de, A: Allocator + Clone> DecodeBody<'de, A> for Price {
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

impl<'de, A: Allocator + Clone> PartialDecodeBody<'de, PriceSelector, A> for PartialPrice {
  fn partial_decode_body(
    r: &mut Reader<'de>,
    sel: &PriceSelector,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<Self, DecodeError> {
    Self::default().partial_merge_body(r, sel, cx)
  }

  fn partial_merge_body(
    mut self,
    r: &mut Reader<'de>,
    sel: &PriceSelector,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<Self, DecodeError> {
    let wanted = |key| field_of(key).filter(|(field, _)| sel.contains(*field));
    read_fields::<1, _, _>(r, cx, wanted, |field, record| match field {
      PriceIndex::Mantissa => {
        record.value_through::<ValueOf<i64>, _>(&mut self.mantissa, sel.want_mantissa())
      }
      PriceIndex::Exponent => {
        record.value_through::<ValueOf<Option<u32>>, _>(&mut self.exponent, sel.want_exponent())
      }
    })?;
    Ok(self)
  }
}

impl<'a, A: Allocator + Clone> DecodeBody<'a, A> for PriceRef<'a> {
  fn decode_body(r: &mut Reader<'a>, cx: &mut DecodeCx<'_, Groto, A>) -> Result<Self, DecodeError> {
    let at = r.offset();
    let mut mantissa = None;
    let mut exponent = None;
    read_fields::<1, _, _>(r, cx, field_of, |field, record| match field {
      PriceIndex::Mantissa => record.value_ref::<i64>(&mut mantissa),
      PriceIndex::Exponent => record.value_ref::<Option<u32>>(&mut exponent),
    })?;
    Ok(Self {
      mantissa: finish_field_ref::<i64, _>(mantissa, "Price.mantissa", at, cx)?,
      exponent: finish_field_ref::<Option<u32>, _>(exponent, "Price.exponent", at, cx)?,
      __meta: Meta::new(),
    })
  }
}

impl<'a, A: Allocator + Clone> PartialDecodeBody<'a, PriceSelector, A> for PartialPriceRef<'a> {
  fn partial_decode_body(
    r: &mut Reader<'a>,
    sel: &PriceSelector,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<Self, DecodeError> {
    let mut part = Self {
      mantissa: None,
      exponent: None,
      __meta: Meta::new(),
    };
    let wanted = |key| field_of(key).filter(|(field, _)| sel.contains(*field));
    read_fields::<1, _, _>(r, cx, wanted, |field, record| match field {
      PriceIndex::Mantissa => {
        record.value_ref_through::<i64>(&mut part.mantissa, sel.want_mantissa())
      }
      PriceIndex::Exponent => {
        record.value_ref_through::<Option<u32>>(&mut part.exponent, sel.want_exponent())
      }
    })?;
    Ok(part)
  }
}

grost_proto::groto_codec! {
  message [] Price;
  shapes [] for [A: Allocator + Clone] in A: 'a
    Price = PartialPrice, PriceRef<'a>, PartialPriceRef<'a>;
}

impl Price {
  /// Reads a [`Price`] from `input`, over the default allocator.
  ///
  /// # Errors
  ///
  /// Those of [`grost_proto::groto::decode`].
  pub fn decode(input: &[u8], context: &Context) -> Result<Self, DecodeError> {
    grost_proto::groto::decode(input, context)
  }

  /// Reads a [`Price`] from `input`, under `alloc`.
  ///
  /// # Errors
  ///
  /// Those of [`grost_proto::groto::decode_in`].
  pub fn decode_in<A: Allocator + Clone>(
    input: &[u8],
    context: &Context,
    alloc: A,
  ) -> Result<Self, DecodeError> {
    grost_proto::groto::decode_in(input, context, alloc)
  }
}

impl<B> IntoOwnedShape<Groto, Price, B> for PriceRef<'_> {
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto, B>) -> Result<Price, DecodeError> {
    Ok(Price {
      mantissa: IntoOwnedShape::to_owned_shape(&self.mantissa, cx)?,
      exponent: IntoOwnedShape::to_owned_shape(&self.exponent, cx)?,
    })
  }
}

impl<B> IntoOwnedShape<Groto, PartialPrice, B> for PartialPriceRef<'_> {
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto, B>) -> Result<PartialPrice, DecodeError> {
    Ok(PartialPrice {
      mantissa: IntoOwnedShape::to_owned_shape(&self.mantissa, cx)?,
      exponent: IntoOwnedShape::to_owned_shape(&self.exponent, cx)?,
    })
  }
}
