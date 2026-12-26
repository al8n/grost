//! ```text
//! input OrdersArgs {
//!   first: i32! = 10   @grost(tag: 1)
//!   size: u32 = 20     @grost(tag: 2)
//! }
//!
//! input BorrowedOrdersArgs<'a> {
//!   first: i32! = 10           @grost(tag: 1)
//!   size: u32 = 20             @grost(tag: 2)
//!   after: &'a str = ""        @grost(tag: 3)
//!   cursor: Option<&'a str> = Some("start") @grost(tag: 4)
//! }
//! ```

use grost_proto::{
  alloc::Allocator,
  context::DecodeCx,
  error::{CompleteError, DecodeError, Edited},
  groto::{
    Context, DecodeBody, Groto, Key, Meta, NULL, PartialDecodeBody, Pass, Reader, SingleOf,
    ValueOf, Whole, WriteFields,
    field::{Form, Head, null_element, read_fields},
  },
  limits::Budget,
  narrow::{keep_field, keep_presence},
  shape::{Complete, IntoOwnedShape, Keep, Message, Never, OwnedShape, Selectable, ascending},
};
use vitrina::Presence;

/// Arguments with both kinds of defaults: a non-null field with a default (`first`), and a
/// nullable field with a default (`size`).
///
/// The type itself takes the defaults when decoded, completed, or converted from a borrowed shape,
/// and always writes `first` and an explicit `Null` record for `size: None`. Its partial and
/// borrowed shapes show only what came on the wire (`Option` for `first`, `Presence` for `size`).
#[derive(Debug, Clone, PartialEq)]
pub struct OrdersArgs {
  /// Non-null field with default `10`. Always written; a `Null` record is refused as
  /// `UnexpectedNull`.
  pub first: i32,
  /// Nullable field with default `Some(20)`. `None` is written as a `Null` record; an absent
  /// record reads as `Some(20)`.
  pub size: Option<u32>,
}

impl OrdersArgs {
  /// Default value for [`first`](Self::first) when no record is present.
  #[inline]
  pub const fn default_first() -> i32 {
    10
  }

  /// Default value for [`size`](Self::size) when no record is present.
  #[inline]
  pub const fn default_size() -> Option<u32> {
    Some(20)
  }
}

/// A part of [`OrdersArgs`]. Shows what was sent without applying defaults: `Option` where the
/// field may not be null, and [`Presence`] where it may.
#[derive(Debug, Clone, PartialEq)]
pub struct PartialOrdersArgs {
  /// `None` where absent or unselected.
  pub first: Option<i32>,
  /// `Absent` where absent or unselected; `Null` where explicitly cleared.
  pub size: Presence<u32>,
}

/// A borrowed [`OrdersArgs`]. Shows what was sent without applying defaults so a forwarder leaves
/// unsent fields out; [`IntoOwnedShape::to_owned_shape`] applies the defaults.
pub struct OrdersArgsRef<'a> {
  first: Option<i32>,
  size: Presence<u32>,
  __meta: Meta<'a>,
}

/// A borrowed partial [`OrdersArgs`]. Shows what was sent without applying defaults.
pub struct PartialOrdersArgsRef<'a> {
  first: Option<i32>,
  size: Presence<u32>,
  __meta: Meta<'a>,
}

grost_proto::borrowed_shape! {
  ['a] OrdersArgsRef<'a> as "OrdersArgsRef" {
    /// What came for `first`, or `None` when absent.
    first -> Option<i32> = copy,
    /// What came for `size`: `Absent`, `Null`, or `Value`.
    size -> Presence<u32> = copy,
  }
}

grost_proto::borrowed_shape! {
  ['a] PartialOrdersArgsRef<'a> as "PartialOrdersArgsRef" {
    /// What came for `first`, or `None` when absent or unselected.
    first -> Option<i32> = copy,
    /// What came for `size`, or `Absent` when absent or unselected.
    size -> Presence<u32> = copy,
  }
}

grost_proto::message_selector! {
  /// What is wanted of [`OrdersArgs`]. Held in place, because it owns no memory.
  tagged inside pub OrdersArgsSelector [] OrdersArgsIndex 1 {
    first want_first set_first: <i32 as Selectable>::Selector = First 0,
    size want_size set_size: <Option<u32> as Selectable>::Selector = Size 1,
  }
}

impl Selectable for OrdersArgs {
  type Selector = OrdersArgsSelector;
  type Null = Never;
}

impl Message for OrdersArgs {
  type Index = OrdersArgsIndex;
  const NAME: &'static str = "OrdersArgs";
  const TAGS: &'static [u32] = ascending(&[1, 2]);

  fn selects(sel: &Self::Selector, field: OrdersArgsIndex) -> bool {
    sel.contains(field)
  }
}

impl OwnedShape for OrdersArgs {
  type Partial = PartialOrdersArgs;
  type PartialValue = PartialOrdersArgs;
}

impl<A: Allocator + Clone> Complete<A> for OrdersArgs {
  fn into_partial(self, budget: &mut Budget<A>) -> Result<Self::Partial, CompleteError> {
    let first = Complete::into_partial_value(self.first, budget)?;
    let size = match self.size {
      Some(value) => match Complete::into_partial_value(value, budget)? {
        Some(partial) => Presence::Value(partial),
        None => Presence::Absent,
      },
      None => Presence::Null,
    };
    Ok(PartialOrdersArgs { first, size })
  }

  fn into_partial_value(
    self,
    budget: &mut Budget<A>,
  ) -> Result<Option<Self::PartialValue>, CompleteError> {
    Complete::into_partial(self, budget).map(Some)
  }

  fn complete(partial: Self::Partial, budget: &mut Budget<A>) -> Result<Self, CompleteError> {
    let first = match partial.first {
      Some(value) => Complete::complete_value(value, budget)?,
      None => Self::default_first(),
    };
    let size = match partial.size {
      Presence::Absent => Self::default_size(),
      Presence::Null => None,
      Presence::Value(value) => Some(Complete::complete_value(value, budget)?),
    };
    Ok(Self { first, size })
  }

  fn complete_value(
    partial: Self::PartialValue,
    budget: &mut Budget<A>,
  ) -> Result<Self, CompleteError> {
    Self::complete(partial, budget)
  }
}

grost_proto::message_parts! {
  [] OrdersArgs, PartialOrdersArgs;
  for [A: Allocator + Clone] in A {
    first, size,
  }
}

impl Keep<OrdersArgsSelector> for PartialOrdersArgs {
  #[deny(unused_variables)]
  fn keep(&mut self, sel: &OrdersArgsSelector) -> Result<(), Edited> {
    let Self { first, size } = self;
    keep_field(first, sel.want_first())?;
    keep_presence(size, sel.want_size())?;
    Ok(())
  }
}

impl Keep<OrdersArgsSelector> for PartialOrdersArgsRef<'_> {
  #[deny(unused_variables)]
  fn keep(&mut self, sel: &OrdersArgsSelector) -> Result<(), Edited> {
    let Self {
      first,
      size,
      __meta: _,
    } = self;
    keep_field(first, sel.want_first())?;
    keep_presence(size, sel.want_size())?;
    Ok(())
  }
}

const FIRST: Head = Head::field::<SingleOf<i32>>(1);
const FIRST_NULL: Head = Head::null(1);
const SIZE: Head = Head::field::<ValueOf<Option<u32>>>(2);
const SIZE_NULL: Head = Head::null(2);

/// Which field a record belongs to, and in which form. `None`: an unknown field.
#[inline(always)]
fn field_of(key: Key) -> Option<(OrdersArgsIndex, Form)> {
  const FIRST_VALUE: u32 = FIRST.identifier();
  const FIRST_CLEAR: u32 = FIRST_NULL.identifier();
  const SIZE_VALUE: u32 = SIZE.identifier();
  const SIZE_CLEAR: u32 = SIZE_NULL.identifier();
  match key.identifier() {
    FIRST_VALUE => Some((OrdersArgsIndex::First, Form::Value)),
    FIRST_CLEAR if key.code() == NULL => Some((OrdersArgsIndex::First, Form::Null)),
    SIZE_VALUE => Some((OrdersArgsIndex::Size, Form::Value)),
    SIZE_CLEAR if key.code() == NULL => Some((OrdersArgsIndex::Size, Form::Null)),
    _ => null_element(key, OrdersArgs::TAGS, OrdersArgsIndex::at),
  }
}

impl Whole for OrdersArgs {
  type Selector = OrdersArgsSelector;
}

impl WriteFields<OrdersArgsSelector> for OrdersArgs {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &OrdersArgsSelector, to: &mut P) -> Result<(), P::Stop> {
    let Self { first, size } = self;
    to.field::<SingleOf<i32>, _>(&FIRST, Some(first), sel.want_first())?;
    let size = match size {
      Some(value) => Presence::Value(value),
      None => Presence::Null,
    };
    to.presence_field::<ValueOf<Option<u32>>, _>(&SIZE, &SIZE_NULL, size, sel.want_size())?;
    Ok(())
  }
}

impl Whole for PartialOrdersArgs {
  type Selector = OrdersArgsSelector;
}

impl WriteFields<OrdersArgsSelector> for PartialOrdersArgs {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &OrdersArgsSelector, to: &mut P) -> Result<(), P::Stop> {
    let Self { first, size } = self;
    to.field::<ValueOf<i32>, _>(&FIRST, first.as_ref(), sel.want_first())?;
    to.presence_field::<ValueOf<Option<u32>>, _>(
      &SIZE,
      &SIZE_NULL,
      size.as_ref(),
      sel.want_size(),
    )?;
    Ok(())
  }
}

impl Whole for OrdersArgsRef<'_> {
  type Selector = OrdersArgsSelector;
}

impl WriteFields<OrdersArgsSelector> for OrdersArgsRef<'_> {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &OrdersArgsSelector, to: &mut P) -> Result<(), P::Stop> {
    let Self {
      first,
      size,
      __meta: _,
    } = self;
    to.field::<ValueOf<i32>, _>(&FIRST, first.as_ref(), sel.want_first())?;
    to.presence_field::<ValueOf<Option<u32>>, _>(
      &SIZE,
      &SIZE_NULL,
      size.as_ref(),
      sel.want_size(),
    )?;
    Ok(())
  }
}

impl Whole for PartialOrdersArgsRef<'_> {
  type Selector = OrdersArgsSelector;
}

impl WriteFields<OrdersArgsSelector> for PartialOrdersArgsRef<'_> {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &OrdersArgsSelector, to: &mut P) -> Result<(), P::Stop> {
    let Self {
      first,
      size,
      __meta: _,
    } = self;
    to.field::<ValueOf<i32>, _>(&FIRST, first.as_ref(), sel.want_first())?;
    to.presence_field::<ValueOf<Option<u32>>, _>(
      &SIZE,
      &SIZE_NULL,
      size.as_ref(),
      sel.want_size(),
    )?;
    Ok(())
  }
}

impl OrdersArgs {
  /// Decodes [`OrdersArgs`] under the default allocator.
  ///
  /// # Errors
  ///
  /// As for [`grost_proto::groto::decode`].
  #[inline]
  pub fn decode(input: &[u8], context: &Context) -> Result<Self, DecodeError> {
    grost_proto::groto::decode(input, context)
  }

  /// Decodes [`OrdersArgs`] under `alloc`.
  ///
  /// # Errors
  ///
  /// As for [`grost_proto::groto::decode_in`].
  #[inline]
  pub fn decode_in<A: Allocator + Clone>(
    input: &[u8],
    context: &Context,
    alloc: A,
  ) -> Result<Self, DecodeError> {
    grost_proto::groto::decode_in(input, context, alloc)
  }

  /// `old` is what an earlier body of the message gave.
  #[deny(unused_variables)]
  fn __read<A: Allocator + Clone>(
    old: Option<Self>,
    r: &mut Reader<'_>,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<Self, DecodeError> {
    let mut first = None;
    let mut size = Presence::Absent;
    if let Some(Self {
      first: old_first,
      size: old_size,
    }) = old
    {
      first = Some(old_first);
      size = match old_size {
        Some(value) => Presence::Value(value),
        None => Presence::Null,
      };
    }
    read_fields::<1, _, _>(r, cx, field_of, |field, record| match field {
      OrdersArgsIndex::First => record.value::<SingleOf<i32>, _>(&mut first),
      OrdersArgsIndex::Size => record.presence_value::<ValueOf<Option<u32>>, _>(&mut size),
    })?;
    Ok(Self {
      first: first.unwrap_or_else(Self::default_first),
      size: match size {
        Presence::Absent => Self::default_size(),
        Presence::Null => None,
        Presence::Value(value) => Some(value),
      },
    })
  }
}

impl<'de, A: Allocator + Clone> DecodeBody<'de, A> for OrdersArgs {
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

impl<'de, A: Allocator + Clone> PartialDecodeBody<'de, OrdersArgsSelector, A>
  for PartialOrdersArgs
{
  fn partial_decode_body(
    r: &mut Reader<'de>,
    sel: &OrdersArgsSelector,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<Self, DecodeError> {
    Self::default().partial_merge_body(r, sel, cx)
  }

  fn partial_merge_body(
    mut self,
    r: &mut Reader<'de>,
    sel: &OrdersArgsSelector,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<Self, DecodeError> {
    let wanted = |key| field_of(key).filter(|(field, _)| sel.contains(*field));
    read_fields::<1, _, _>(r, cx, wanted, |field, record| match field {
      OrdersArgsIndex::First => {
        record.value_through::<ValueOf<i32>, _>(&mut self.first, sel.want_first())
      }
      OrdersArgsIndex::Size => {
        record.presence_value_through::<ValueOf<Option<u32>>, _>(&mut self.size, sel.want_size())
      }
    })?;
    Ok(self)
  }
}

impl<'a, A: Allocator + Clone> DecodeBody<'a, A> for OrdersArgsRef<'a> {
  fn decode_body(r: &mut Reader<'a>, cx: &mut DecodeCx<'_, Groto, A>) -> Result<Self, DecodeError> {
    let mut first = None;
    let mut size = Presence::Absent;
    read_fields::<1, _, _>(r, cx, field_of, |field, record| match field {
      OrdersArgsIndex::First => record.value_ref::<i32>(&mut first),
      OrdersArgsIndex::Size => record.presence_value_ref::<u32>(&mut size),
    })?;
    Ok(Self {
      first,
      size,
      __meta: Meta::new(),
    })
  }
}

impl<'a, A: Allocator + Clone> PartialDecodeBody<'a, OrdersArgsSelector, A>
  for PartialOrdersArgsRef<'a>
{
  fn partial_decode_body(
    r: &mut Reader<'a>,
    sel: &OrdersArgsSelector,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<Self, DecodeError> {
    let mut part = Self {
      first: None,
      size: Presence::Absent,
      __meta: Meta::new(),
    };
    let wanted = |key| field_of(key).filter(|(field, _)| sel.contains(*field));
    read_fields::<1, _, _>(r, cx, wanted, |field, record| match field {
      OrdersArgsIndex::First => record.value_ref_through::<i32>(&mut part.first, sel.want_first()),
      OrdersArgsIndex::Size => {
        record.presence_value_ref_through::<u32>(&mut part.size, sel.want_size())
      }
    })?;
    Ok(part)
  }
}

grost_proto::groto_codec! {
  message [] OrdersArgs;
  shapes [] for [A: Allocator + Clone] in A: 'a
    OrdersArgs = PartialOrdersArgs, OrdersArgsRef<'a>, PartialOrdersArgsRef<'a>;
}

impl<A: Allocator + Clone> IntoOwnedShape<Groto, OrdersArgs, A> for OrdersArgsRef<'_> {
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto, A>) -> Result<OrdersArgs, DecodeError> {
    Ok(OrdersArgs {
      first: match self.first {
        Some(value) => IntoOwnedShape::to_owned_shape(&value, cx)?,
        None => OrdersArgs::default_first(),
      },
      size: match self.size {
        Presence::Absent => OrdersArgs::default_size(),
        Presence::Null => None,
        Presence::Value(value) => Some(IntoOwnedShape::to_owned_shape(&value, cx)?),
      },
    })
  }
}

impl<A: Allocator + Clone> IntoOwnedShape<Groto, PartialOrdersArgs, A>
  for PartialOrdersArgsRef<'_>
{
  fn to_owned_shape(
    &self,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<PartialOrdersArgs, DecodeError> {
    Ok(PartialOrdersArgs {
      first: IntoOwnedShape::to_owned_shape(&self.first, cx)?,
      size: match self.size {
        Presence::Absent => Presence::Absent,
        Presence::Null => Presence::Null,
        Presence::Value(value) => Presence::Value(IntoOwnedShape::to_owned_shape(&value, cx)?),
      },
    })
  }
}

/// A borrowed input message with both kinds of defaults, including borrowed text defaults.
///
/// As a single-shape borrowed type, the type itself takes its defaults directly when decoded.
#[derive(Debug, Clone, PartialEq)]
pub struct BorrowedOrdersArgs<'a> {
  /// Non-null integer with default `10`.
  pub first: i32,
  /// Nullable integer with default `Some(20)`.
  pub size: Option<u32>,
  /// Non-null borrowed text with default `""`.
  pub after: &'a str,
  /// Nullable borrowed text with default `Some("start")`.
  pub cursor: Option<&'a str>,
}

impl BorrowedOrdersArgs<'_> {
  /// Default value for [`first`](Self::first).
  #[inline]
  pub const fn default_first() -> i32 {
    10
  }

  /// Default value for [`size`](Self::size).
  #[inline]
  pub const fn default_size() -> Option<u32> {
    Some(20)
  }

  /// Default value for [`after`](Self::after).
  #[inline]
  pub const fn default_after() -> &'static str {
    ""
  }

  /// Default value for [`cursor`](Self::cursor).
  #[inline]
  pub const fn default_cursor() -> Option<&'static str> {
    Some("start")
  }
}

grost_proto::message_selector! {
  /// What is wanted of [`BorrowedOrdersArgs`].
  tagged pub BorrowedOrdersArgsSelector [] BorrowedOrdersArgsIndex 1 {
    first want_first set_first: <i32 as Selectable>::Selector = First 0,
    size want_size set_size: <Option<u32> as Selectable>::Selector = Size 1,
    after want_after set_after: <&'static str as Selectable>::Selector = After 2,
    cursor want_cursor set_cursor: <Option<&'static str> as Selectable>::Selector = Cursor 3,
  }
}

impl Selectable for BorrowedOrdersArgs<'_> {
  type Selector = BorrowedOrdersArgsSelector;
  type Null = Never;
}

impl Message for BorrowedOrdersArgs<'_> {
  type Index = BorrowedOrdersArgsIndex;
  const NAME: &'static str = "BorrowedOrdersArgs";
  const TAGS: &'static [u32] = ascending(&[1, 2, 3, 4]);

  fn selects(sel: &Self::Selector, field: BorrowedOrdersArgsIndex) -> bool {
    sel.contains(field)
  }
}

const AFTER: Head = Head::field::<SingleOf<&'static str>>(3);
const AFTER_NULL: Head = Head::null(3);
const CURSOR: Head = Head::field::<ValueOf<Option<&'static str>>>(4);
const CURSOR_NULL: Head = Head::null(4);

#[inline(always)]
fn borrowed_field_of(key: Key) -> Option<(BorrowedOrdersArgsIndex, Form)> {
  const FIRST_VALUE: u32 = FIRST.identifier();
  const FIRST_CLEAR: u32 = FIRST_NULL.identifier();
  const SIZE_VALUE: u32 = SIZE.identifier();
  const SIZE_CLEAR: u32 = SIZE_NULL.identifier();
  const AFTER_VALUE: u32 = AFTER.identifier();
  const AFTER_CLEAR: u32 = AFTER_NULL.identifier();
  const CURSOR_VALUE: u32 = CURSOR.identifier();
  const CURSOR_CLEAR: u32 = CURSOR_NULL.identifier();
  match key.identifier() {
    FIRST_VALUE => Some((BorrowedOrdersArgsIndex::First, Form::Value)),
    FIRST_CLEAR if key.code() == NULL => Some((BorrowedOrdersArgsIndex::First, Form::Null)),
    SIZE_VALUE => Some((BorrowedOrdersArgsIndex::Size, Form::Value)),
    SIZE_CLEAR if key.code() == NULL => Some((BorrowedOrdersArgsIndex::Size, Form::Null)),
    AFTER_VALUE => Some((BorrowedOrdersArgsIndex::After, Form::Value)),
    AFTER_CLEAR if key.code() == NULL => Some((BorrowedOrdersArgsIndex::After, Form::Null)),
    CURSOR_VALUE => Some((BorrowedOrdersArgsIndex::Cursor, Form::Value)),
    CURSOR_CLEAR if key.code() == NULL => Some((BorrowedOrdersArgsIndex::Cursor, Form::Null)),
    _ => null_element(key, BorrowedOrdersArgs::TAGS, BorrowedOrdersArgsIndex::at),
  }
}

impl Whole for BorrowedOrdersArgs<'_> {
  type Selector = BorrowedOrdersArgsSelector;
}

impl WriteFields<BorrowedOrdersArgsSelector> for BorrowedOrdersArgs<'_> {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(
    &self,
    sel: &BorrowedOrdersArgsSelector,
    to: &mut P,
  ) -> Result<(), P::Stop> {
    let Self {
      first,
      size,
      after,
      cursor,
    } = self;
    to.field::<SingleOf<i32>, _>(&FIRST, Some(first), sel.want_first())?;
    let size = match size {
      Some(value) => Presence::Value(value),
      None => Presence::Null,
    };
    to.presence_field::<ValueOf<Option<u32>>, _>(&SIZE, &SIZE_NULL, size, sel.want_size())?;
    to.field::<SingleOf<&str>, _>(&AFTER, Some(after), sel.want_after())?;
    let cursor = match cursor {
      Some(value) => Presence::Value(value),
      None => Presence::Null,
    };
    to.presence_field::<ValueOf<Option<&str>>, _>(
      &CURSOR,
      &CURSOR_NULL,
      cursor,
      sel.want_cursor(),
    )?;
    Ok(())
  }
}

impl<'a> BorrowedOrdersArgs<'a> {
  #[deny(unused_variables)]
  fn __read<'de: 'a, A: Allocator + Clone>(
    old: Option<Self>,
    r: &mut Reader<'de>,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<Self, DecodeError> {
    let mut first = None;
    let mut size = Presence::Absent;
    let mut after = None;
    let mut cursor = Presence::Absent;
    if let Some(Self {
      first: old_first,
      size: old_size,
      after: old_after,
      cursor: old_cursor,
    }) = old
    {
      first = Some(old_first);
      size = match old_size {
        Some(value) => Presence::Value(value),
        None => Presence::Null,
      };
      after = Some(old_after);
      cursor = match old_cursor {
        Some(value) => Presence::Value(value),
        None => Presence::Null,
      };
    }
    read_fields::<1, _, _>(r, cx, borrowed_field_of, |field, record| match field {
      BorrowedOrdersArgsIndex::First => record.value::<SingleOf<i32>, _>(&mut first),
      BorrowedOrdersArgsIndex::Size => record.presence_value::<ValueOf<Option<u32>>, _>(&mut size),
      BorrowedOrdersArgsIndex::After => record.value::<SingleOf<&'a str>, _>(&mut after),
      BorrowedOrdersArgsIndex::Cursor => {
        record.presence_value::<ValueOf<Option<&'a str>>, _>(&mut cursor)
      }
    })?;
    Ok(Self {
      first: first.unwrap_or_else(Self::default_first),
      size: match size {
        Presence::Absent => Self::default_size(),
        Presence::Null => None,
        Presence::Value(value) => Some(value),
      },
      after: match after {
        Some(value) => value,
        None => Self::default_after(),
      },
      cursor: match cursor {
        Presence::Absent => Self::default_cursor(),
        Presence::Null => None,
        Presence::Value(value) => Some(value),
      },
    })
  }
}

impl<'de: 'a, 'a, A: Allocator + Clone> DecodeBody<'de, A> for BorrowedOrdersArgs<'a> {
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

grost_proto::groto_codec! {
  message ['a] BorrowedOrdersArgs<'a>;
  read ['de: 'a, 'a,] for [A: Allocator + Clone] in A: 'de
    BorrowedOrdersArgs<'a> as BorrowedOrdersArgs<'a>;
}
