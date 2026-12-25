//! A message over an allocator, as a derive has to write one, and one that owns no memory. A macro
//! writes the four shapes of each from a line for every field.

use grost_proto::{
  alloc::{Allocator, Global},
  context::DecodeCx,
  error::{CompleteError, DecodeError, Edited},
  groto::{
    DecodeBody, Groto, Key, Meta, PartialDecodeBody, Pass, Reader, SingleOf, ValueOf, Whole,
    WriteFields,
    field::{
      Form, Head, finish_field, finish_field_ref, list_form, null_element, read_fields, value_form,
    },
    stream::StreamIds,
  },
  limits::Budget,
  narrow::{complete_field, keep_field},
  numbers::Numbers,
  shape::{Complete, IntoOwnedShape, Keep, Message, Never, OwnedShape, Selectable, ascending},
};
use packvec::{Bytes, Utf8Bytes};

/// What a field with one value is, a list that is written as one record for each element, and a
/// list that is written packed. Both lists are read in both forms. `value_as` and `list_as` use
/// the selector's marker so the selector may lie in another allocator than the value.
macro_rules! field {
  (form value, $key:expr, $ty:ty, $element:ty) => {
    value_form::<$ty>($key)
  };
  (form value_as, $key:expr, $ty:ty, $element:ty) => {
    value_form::<$ty>($key)
  };
  (form $list:ident, $key:expr, $ty:ty, $element:ty) => {
    list_form::<SingleOf<$element>>($key)
  };
  (write value, $to:expr, $marker:ident, $tag:literal, $value:expr, $want:expr, $ty:ty, $element:ty, $mty:ty, $mel:ty) => {
    $to.field::<$marker<$ty>, _>(&const { Head::field::<SingleOf<$ty>>($tag) }, $value, $want)
  };
  (write value_as, $to:expr, $marker:ident, $tag:literal, $value:expr, $want:expr, $ty:ty, $element:ty, $mty:ty, $mel:ty) => {
    $to.field::<$marker<$mty>, _>(&const { Head::field::<SingleOf<$mty>>($tag) }, $value, $want)
  };
  (write list, $to:expr, $marker:ident, $tag:literal, $value:expr, $want:expr, $ty:ty, $element:ty, $mty:ty, $mel:ty) => {
    $to.list::<SingleOf<$element>, _, _>(&field!(ids $tag, $element), $value, $want)
  };
  (write list_as, $to:expr, $marker:ident, $tag:literal, $value:expr, $want:expr, $ty:ty, $element:ty, $mty:ty, $mel:ty) => {
    $to.list::<SingleOf<$mel>, _, _>(&field!(ids $tag, $mel), $value, $want)
  };
  (write packed, $to:expr, $marker:ident, $tag:literal, $value:expr, $want:expr, $ty:ty, $element:ty, $mty:ty, $mel:ty) => {
    $to.field::<$marker<$ty>, _>(field!(ids $tag, $element).packed(), $value, $want)
  };
  (read value, $record:expr, $tag:literal, $slot:expr, $ty:ty, $element:ty) => {
    $record.value::<SingleOf<$ty>, _>($slot)
  };
  (read value_as, $record:expr, $tag:literal, $slot:expr, $ty:ty, $element:ty) => {
    $record.value::<SingleOf<$ty>, _>($slot)
  };
  (read $list:ident, $record:expr, $tag:literal, $slot:expr, $ty:ty, $element:ty) => {
    $record.list::<SingleOf<$ty>, SingleOf<$element>, _, _>(&field!(ids $tag, $element), $slot)
  };
  (part value, $record:expr, $tag:literal, $slot:expr, $want:expr, $ty:ty, $element:ty, $mty:ty, $mel:ty) => {
    $record.value_through::<ValueOf<$ty>, _>($slot, $want)
  };
  (part value_as, $record:expr, $tag:literal, $slot:expr, $want:expr, $ty:ty, $element:ty, $mty:ty, $mel:ty) => {
    $record.value_through::<ValueOf<$mty>, _>($slot, $want)
  };
  (part list_as, $record:expr, $tag:literal, $slot:expr, $want:expr, $ty:ty, $element:ty, $mty:ty, $mel:ty) => {
    $record.list_through::<ValueOf<$mty>, SingleOf<$mel>, _, _>(
      &field!(ids $tag, $mel),
      $slot,
      $want,
    )
  };
  (part $list:ident, $record:expr, $tag:literal, $slot:expr, $want:expr, $ty:ty, $element:ty, $mty:ty, $mel:ty) => {
    $record.list_through::<ValueOf<$ty>, SingleOf<$element>, _, _>(
      &field!(ids $tag, $element),
      $slot,
      $want,
    )
  };
  (lend value, $record:expr, $tag:literal, $slot:expr, $ty:ty, $element:ty) => {
    $record.value_ref::<$ty>($slot)
  };
  (lend value_as, $record:expr, $tag:literal, $slot:expr, $ty:ty, $element:ty) => {
    $record.value_ref::<$ty>($slot)
  };
  (lend $list:ident, $record:expr, $tag:literal, $slot:expr, $ty:ty, $element:ty) => {
    $record.list_ref::<$ty, $element>(&field!(ids $tag, $element), $slot)
  };
  (lend_part value, $record:expr, $tag:literal, $slot:expr, $want:expr, $ty:ty, $element:ty, $mty:ty, $mel:ty) => {
    $record.value_ref_through::<$ty>($slot, $want)
  };
  (lend_part value_as, $record:expr, $tag:literal, $slot:expr, $want:expr, $ty:ty, $element:ty, $mty:ty, $mel:ty) => {
    $record.value_ref_as::<ValueOf<$mty>, _>($slot, $want)
  };
  (lend_part list_as, $record:expr, $tag:literal, $slot:expr, $want:expr, $ty:ty, $element:ty, $mty:ty, $mel:ty) => {
    $record.list_through::<ValueOf<$mty>, SingleOf<$mel>, _, _>(
      &field!(ids $tag, $mel),
      $slot,
      $want,
    )
  };
  (lend_part $list:ident, $record:expr, $tag:literal, $slot:expr, $want:expr, $ty:ty, $element:ty, $mty:ty, $mel:ty) => {
    $record.list_ref_through::<$ty, $element>(&field!(ids $tag, $element), $slot, $want)
  };
  (ids $tag:literal, $element:ty) => {
    const { StreamIds::list::<SingleOf<$element>>($tag) }
  };
}

/// Writes one message, with its parameters in brackets: as its structs declare them, as its shapes
/// are called with them, as the impls for the whole message have them that write it, as all others
/// do, and as those that lend do when they read. Behind `for` stands the parameter for the
/// allocator of the reader, where that is none of the message's own.
macro_rules! message {
  (
    $(#[$doc:meta])*
    $name:literal $message:ident $part:ident $lent:ident $lent_part:ident $index:ident,
    selector [$($sel_params:tt)*] $sel_ty:ty, own $own_sel:ty, whole $whole_sel:ty,
    struct [$($owns:tt)*] [$($lends:tt)*], args [$($args:tt)*] [$($lent_args:tt)*] [$($other:tt)*],
    impls [$($writes:tt)*] [$($reads:tt)*] [$($reads_lent:tt)*] for [$($reader:tt)*] in $alloc:ty, $a:lifetime $de:lifetime;
    $(
      $field:ident $variant:ident $want:ident, $tag:literal
        $kind:ident $element:ty | $mel:ty: $ty:ty | $mty:ty, $part_ty:ty, $lent_ty:ty, $lent_part_ty:ty;
    )*
  ) => {
    $(#[$doc])*
    #[derive(Clone)]
    pub struct $message $($owns)* {
      $(pub $field: $ty,)*
    }

    /// A part of it.
    #[derive(Clone)]
    pub struct $part $($owns)* {
      $(pub $field: Option<$part_ty>,)*
    }

    /// It, borrowed.
    pub struct $lent $($lends)* {
      $($field: $lent_ty,)*
      __meta: Meta<$a>,
    }

    /// A part of it, borrowed.
    pub struct $lent_part $($lends)* {
      $($field: Option<$lent_part_ty>,)*
      __meta: Meta<$a>,
    }

    grost_proto::borrowed_shape! {
      [$a, $($reads)*] $lent $($lent_args)* as $name { $($field -> &$lent_ty = lend,)* }
    }
    grost_proto::borrowed_shape! {
      [$a, $($reads)*] $lent_part $($lent_args)* as $name {
        $($field -> &Option<$lent_part_ty> = lend,)*
      }
    }

    impl<$($writes)*> core::fmt::Debug for $message $($args)* {
      fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct($name)$(.field(stringify!($field), &self.$field))*.finish()
      }
    }

    impl<$($writes)*> core::fmt::Debug for $part $($args)* {
      fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct($name)$(.field(stringify!($field), &self.$field))*.finish()
      }
    }

    impl<$($reads)*> Selectable for $message $($args)* {
      type Selector = $own_sel;
      type Null = Never;
    }

    impl<$($reads)*> Message for $message $($args)* {
      type Index = $index;
      const NAME: &'static str = $name;
      const TAGS: &'static [u32] = ascending(&[$($tag),*]);

      fn selects(sel: &$own_sel, field: $index) -> bool {
        sel.contains(field)
      }
    }

    impl<$($reads)*> OwnedShape for $message $($args)* {
      type Partial = $part $($args)*;
      type PartialValue = $part $($args)*;
    }

    impl<$($reads)* $($reader)*> Complete<$alloc> for $message $($args)* {
      fn into_partial(self, budget: &mut Budget<$alloc>) -> Result<Self::Partial, CompleteError> {
        Ok($part {
          $($field: Complete::into_partial_value(self.$field, budget)?,)*
        })
      }

      fn into_partial_value(
        self,
        budget: &mut Budget<$alloc>,
      ) -> Result<Option<Self::PartialValue>, CompleteError> {
        Complete::into_partial(self, budget).map(Some)
      }

      fn complete(
        partial: Self::Partial,
        budget: &mut Budget<$alloc>,
      ) -> Result<Self, CompleteError> {
        Ok(Self {
          $($field: complete_field::<$ty, _>(
            partial.$field,
            concat!($name, ".", stringify!($field)),
            budget,
          )?,)*
        })
      }

      fn complete_value(
        partial: Self::PartialValue,
        budget: &mut Budget<$alloc>,
      ) -> Result<Self, CompleteError> {
        Self::complete(partial, budget)
      }
    }

    impl<$($writes)* $($sel_params)*> Keep<$sel_ty> for $part $($args)* {
      fn keep(&mut self, sel: &$sel_ty) -> Result<(), Edited> {
        $(keep_field(&mut self.$field, sel.$want())?;)*
        Ok(())
      }
    }

    impl<$a, $($writes)* $($sel_params)*> Keep<$sel_ty> for $lent_part $($lent_args)* {
      fn keep(&mut self, sel: &$sel_ty) -> Result<(), Edited> {
        $(keep_field(&mut self.$field, sel.$want())?;)*
        Ok(())
      }
    }

    impl<$($reads)*> Whole for $message $($args)* {
      type Selector = $whole_sel;
    }

    impl<$($reads)* $($sel_params)*> WriteFields<$sel_ty> for $message $($args)* {
      fn write_fields<P: Pass>(&self, sel: &$sel_ty, to: &mut P) -> Result<(), P::Stop> {
        $(field!(write $kind, to, SingleOf, $tag, Some(&self.$field), sel.$want(), $ty, $element, $mty, $mel)?;)*
        Ok(())
      }
    }

    impl<$($reads)*> Whole for $part $($args)* {
      type Selector = $whole_sel;
    }

    impl<$($reads)* $($sel_params)*> WriteFields<$sel_ty> for $part $($args)* {
      fn write_fields<P: Pass>(&self, sel: &$sel_ty, to: &mut P) -> Result<(), P::Stop> {
        $(field!(write $kind, to, ValueOf, $tag, self.$field.as_ref(), sel.$want(), $ty, $element, $mty, $mel)?;)*
        Ok(())
      }
    }

    impl<$a, $($reads)*> Whole for $lent $($lent_args)* {
      type Selector = $whole_sel;
    }

    impl<$a, $($reads)* $($sel_params)*> WriteFields<$sel_ty> for $lent $($lent_args)* {
      fn write_fields<P: Pass>(&self, sel: &$sel_ty, to: &mut P) -> Result<(), P::Stop> {
        $(field!(write $kind, to, SingleOf, $tag, Some(&self.$field), sel.$want(), $ty, $element, $mty, $mel)?;)*
        Ok(())
      }
    }

    impl<$a, $($reads)*> Whole for $lent_part $($lent_args)* {
      type Selector = $whole_sel;
    }

    impl<$a, $($reads)* $($sel_params)*> WriteFields<$sel_ty> for $lent_part $($lent_args)* {
      fn write_fields<P: Pass>(&self, sel: &$sel_ty, to: &mut P) -> Result<(), P::Stop> {
        $(field!(write $kind, to, ValueOf, $tag, self.$field.as_ref(), sel.$want(), $ty, $element, $mty, $mel)?;)*
        Ok(())
      }
    }

    impl<$($reads)*> $message $($args)* {
      fn __field_of(key: Key) -> Option<($index, Form)> {
        let field = match key.tag() {
          $($tag => field!(form $kind, key, $ty, $element).map(|form| ($index::$variant, form)),)*
          _ => None,
        };
        field.or_else(|| null_element(key, Self::TAGS, $index::at))
      }
    }

    impl<$de, $($reads)* $($reader)*> DecodeBody<$de, $alloc> for $message $($args)* {
      fn decode_body(
        r: &mut Reader<$de>,
        cx: &mut DecodeCx<'_, Groto, $alloc>,
      ) -> Result<Self, DecodeError> {
        let at = r.offset();
        $(let mut $field = None;)*
        read_fields::<1, _, _>(r, cx, Self::__field_of, |field, record| match field {
          $($index::$variant => field!(read $kind, record, $tag, &mut $field, $ty, $element),)*
        })?;
        Ok(Self {
          $($field: finish_field::<SingleOf<$ty>, _, _>(
            $field,
            concat!($name, ".", stringify!($field)),
            at,
            cx,
          )?,)*
        })
      }

      fn merge_body(
        self,
        r: &mut Reader<$de>,
        cx: &mut DecodeCx<'_, Groto, $alloc>,
      ) -> Result<Self, DecodeError> {
        let at = r.offset();
        $(let mut $field = Some(self.$field);)*
        read_fields::<1, _, _>(r, cx, Self::__field_of, |field, record| match field {
          $($index::$variant => field!(read $kind, record, $tag, &mut $field, $ty, $element),)*
        })?;
        Ok(Self {
          $($field: finish_field::<SingleOf<$ty>, _, _>(
            $field,
            concat!($name, ".", stringify!($field)),
            at,
            cx,
          )?,)*
        })
      }
    }

    impl<$de, $($reads)* $($reader)* $($sel_params)*> PartialDecodeBody<$de, $sel_ty, $alloc>
      for $part $($args)*
    {
      fn partial_decode_body(
        r: &mut Reader<$de>,
        sel: &$sel_ty,
        cx: &mut DecodeCx<'_, Groto, $alloc>,
      ) -> Result<Self, DecodeError> {
        Self { $($field: None,)* }.partial_merge_body(r, sel, cx)
      }

      fn partial_merge_body(
        mut self,
        r: &mut Reader<$de>,
        sel: &$sel_ty,
        cx: &mut DecodeCx<'_, Groto, $alloc>,
      ) -> Result<Self, DecodeError> {
        let wanted =
          |key| <$message $($args)*>::__field_of(key).filter(|(field, _)| sel.contains(*field));
        read_fields::<1, _, _>(r, cx, wanted, |field, record| match field {
          $($index::$variant => {
            field!(part $kind, record, $tag, &mut self.$field, sel.$want(), $ty, $element, $mty, $mel)
          })*
        })?;
        Ok(self)
      }
    }

    impl<$a, $($reads_lent)* $($reader)*> DecodeBody<$a, $alloc> for $lent $($lent_args)* {
      fn decode_body(
        r: &mut Reader<$a>,
        cx: &mut DecodeCx<'_, Groto, $alloc>,
      ) -> Result<Self, DecodeError> {
        let at = r.offset();
        $(let mut $field = None;)*
        let field_of = <$message $($args)*>::__field_of;
        read_fields::<1, _, _>(r, cx, field_of, |field, record| match field {
          $($index::$variant => field!(lend $kind, record, $tag, &mut $field, $ty, $element),)*
        })?;
        Ok(Self {
          $($field: finish_field_ref::<$ty, _>(
            $field,
            concat!($name, ".", stringify!($field)),
            at,
            cx,
          )?,)*
          __meta: Meta::new(),
        })
      }
    }

    impl<$a, $($reads_lent)* $($reader)* $($sel_params)*> PartialDecodeBody<$a, $sel_ty, $alloc>
      for $lent_part $($lent_args)*
    {
      fn partial_decode_body(
        r: &mut Reader<$a>,
        sel: &$sel_ty,
        cx: &mut DecodeCx<'_, Groto, $alloc>,
      ) -> Result<Self, DecodeError> {
        let mut part = Self { $($field: None,)* __meta: Meta::new() };
        let wanted =
          |key| <$message $($args)*>::__field_of(key).filter(|(field, _)| sel.contains(*field));
        read_fields::<1, _, _>(r, cx, wanted, |field, record| match field {
          $($index::$variant => {
            field!(lend_part $kind, record, $tag, &mut part.$field, sel.$want(), $ty, $element, $mty, $mel)
          })*
        })?;
        Ok(part)
      }
    }

    // The copy lies in an allocator of its own.
    impl<$a, $($writes)* __B: Allocator + Clone>
      IntoOwnedShape<Groto, $message $($other)*, __B> for $lent $($lent_args)*
    {
      fn to_owned_shape(
        &self,
        cx: &mut DecodeCx<'_, Groto, __B>,
      ) -> Result<$message $($other)*, DecodeError> {
        Ok($message {
          $($field: IntoOwnedShape::to_owned_shape(&self.$field, cx)?,)*
        })
      }
    }

    impl<$a, $($writes)* __B: Allocator + Clone>
      IntoOwnedShape<Groto, $part $($other)*, __B> for $lent_part $($lent_args)*
    {
      fn to_owned_shape(
        &self,
        cx: &mut DecodeCx<'_, Groto, __B>,
      ) -> Result<$part $($other)*, DecodeError> {
        Ok($part {
          $($field: IntoOwnedShape::to_owned_shape(&self.$field, cx)?,)*
        })
      }
    }
  };
}

grost_proto::message_selector! {
  /// What is wanted of a [`Trade`].
  tagged pub TradeSelector [; A] TradeIndex 2 {
    id want_id set_id set_id_in: () = Id 0,
    note want_note set_note set_note_in: () = Note 1,
    legs want_legs set_legs set_legs_in: TradeSelector<A> = Legs 2,
    sizes want_sizes set_sizes set_sizes_in: () = Sizes 3,
    names want_names set_names set_names_in: () = Names 4,
    raw want_raw set_raw set_raw_in: () = Raw 5,
    parent want_parent set_parent set_parent_in: TradeSelector<A> = Parent 6,
    rows want_rows set_rows set_rows_in: () = Rows 7,
    price want_price set_price set_price_in: PriceSelector = Price 8,
  }
}

message! {
  /// A trade. Everything in it lies in one allocator.
  "Trade" Trade PartialTrade TradeRef PartialTradeRef TradeIndex,
  selector [__S: Allocator + Clone,] TradeSelector<__S>, own TradeSelector<A>, whole TradeSelector,
  struct [<A: Allocator = Global>] [<'a, A: Allocator = Global>], args [<A>] [<'a, A>] [<__B>],
  impls [A: Allocator,] [A: Allocator + Clone,] [A: Allocator + Clone + 'a,] for [] in A, 'a 'de;
  id Id want_id, 1 value u32 | u32: u32 | u32, u32, u32, u32;
  note Note want_note, 2 value Utf8Bytes<A> | Utf8Bytes<A>:
    Option<Utf8Bytes<A>> | Option<Utf8Bytes<A>>, Utf8Bytes<A>, Option<&'a str>, &'a str;
  legs Legs want_legs, 3 list_as Trade<A> | Trade<__S>:
    Vec<Trade<A>, A> | Vec<Trade<__S>, __S>, Vec<PartialTrade<A>, A>, Vec<TradeRef<'a, A>, A>, Vec<PartialTradeRef<'a, A>, A>;
  sizes Sizes want_sizes, 4 packed u32 | u32:
    Vec<u32, A> | Vec<u32, A>, Vec<u32, A>, Numbers<'a, u32, A>, Numbers<'a, u32, A>;
  names Names want_names, 5 list Option<Utf8Bytes<A>> | Option<Utf8Bytes<A>>:
    Vec<Option<Utf8Bytes<A>>, A> | Vec<Option<Utf8Bytes<A>>, A>, Vec<Option<Utf8Bytes<A>>, A>, Vec<Option<&'a str>, A>, Vec<Option<&'a str>, A>;
  raw Raw want_raw, 6 value Bytes<A> | Bytes<A>: Bytes<A> | Bytes<A>, Bytes<A>, &'a [u8], &'a [u8];
  parent Parent want_parent, 7 value_as Trade<A> | Trade<__S>:
    Option<Box<Trade<A>, A>> | Option<Box<Trade<__S>, __S>>, Box<PartialTrade<A>, A>, Option<Box<TradeRef<'a, A>, A>>, Box<PartialTradeRef<'a, A>, A>;
  rows Rows want_rows, 8 list Vec<u32, A> | Vec<u32, A>:
    Vec<Vec<u32, A>, A> | Vec<Vec<u32, A>, A>, Vec<Vec<u32, A>, A>, Vec<Numbers<'a, u32, A>, A>, Vec<Numbers<'a, u32, A>, A>;
  price Price want_price, 9 value Price | Price:
    Price | Price, PartialPrice, PriceRef<'a>, PartialPriceRef<'a>;
}

grost_proto::groto_codec! {
  message [A: Allocator + Clone,] Trade<A> as [__S: Allocator + Clone] Trade<__S>;
  shapes [A: Allocator + Clone,] in A: 'a
    Trade<A> = PartialTrade<A>, TradeRef<'a, A>, PartialTradeRef<'a, A>
    as [__S: Allocator + Clone] Trade<__S>;
  read_part ['a, A: Allocator + Clone + 'a, __S: Allocator + Clone] in A: 'a
    PartialTradeRef<'a, A> as Trade<__S>;
}

grost_proto::message_selector! {
  /// What is wanted of a [`Price`]. Held in place, because `Price` owns no memory.
  tagged inside pub PriceSelector [] PriceIndex 1 {
    amount want_amount set_amount: () = Amount 0,
    scale want_scale set_scale: () = Scale 1,
  }
}

message! {
  /// It owns no memory, so it has no parameter, and is read under every allocator.
  "Price" Price PartialPrice PriceRef PartialPriceRef PriceIndex,
  selector [] PriceSelector, own PriceSelector, whole PriceSelector,
  struct [] [<'a>], args [] [<'a>] [],
  impls [] [] [] for [A: Allocator + Clone] in A, 'a 'de;
  amount Amount want_amount, 1 value i64 | i64: i64 | i64, i64, i64, i64;
  scale Scale want_scale, 2 value u32 | u32: Option<u32> | Option<u32>, u32, Option<u32>, u32;
}

grost_proto::groto_codec! {
  message [] Price;
  shapes [] for [A: Allocator + Clone] in A: 'a Price = PartialPrice, PriceRef<'a>, PartialPriceRef<'a>;
}

grost_proto::message_parts! {
  [] Trade, PartialTrade { id, note, legs, sizes, names, raw, parent, rows, price }
}
