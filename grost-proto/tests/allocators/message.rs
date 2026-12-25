//! A message over an allocator, as a derive has to write one, and one that owns no memory. A macro
//! writes the four shapes of each from a line for every field.

use grost_proto::{
  alloc::{Allocator, Global},
  context::DecodeCx,
  error::{CompleteError, DecodeError, Edited},
  groto::{
    DecodeBody, Groto, Key, Meta, PartialDecodeBody, Pass, Reader, SingleOf, ValueOf, WriteFields,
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
/// list that is written packed. Both lists are read in both forms.
macro_rules! field {
  (form value, $key:expr, $ty:ty, $element:ty) => {
    value_form::<$ty>($key)
  };
  (form $list:ident, $key:expr, $ty:ty, $element:ty) => {
    list_form::<SingleOf<$element>>($key)
  };
  (write value, $to:expr, $marker:ident, $tag:literal, $value:expr, $want:expr, $ty:ty, $element:ty) => {
    $to.field::<$marker<$ty>, _>(&const { Head::field::<SingleOf<$ty>>($tag) }, $value, $want)
  };
  (write list, $to:expr, $marker:ident, $tag:literal, $value:expr, $want:expr, $ty:ty, $element:ty) => {
    $to.list::<SingleOf<$element>, _, _>(&field!(ids $tag, $element), $value, $want)
  };
  (write packed, $to:expr, $marker:ident, $tag:literal, $value:expr, $want:expr, $ty:ty, $element:ty) => {
    $to.field::<$marker<$ty>, _>(field!(ids $tag, $element).packed(), $value, $want)
  };
  (read value, $record:expr, $tag:literal, $slot:expr, $ty:ty, $element:ty) => {
    $record.value::<SingleOf<$ty>, _>($slot)
  };
  (read $list:ident, $record:expr, $tag:literal, $slot:expr, $ty:ty, $element:ty) => {
    $record.list::<SingleOf<$ty>, SingleOf<$element>, _, _>(&field!(ids $tag, $element), $slot)
  };
  (part value, $record:expr, $tag:literal, $slot:expr, $want:expr, $ty:ty, $element:ty) => {
    $record.value_through::<ValueOf<$ty>, _>($slot, $want)
  };
  (part $list:ident, $record:expr, $tag:literal, $slot:expr, $want:expr, $ty:ty, $element:ty) => {
    $record.list_through::<ValueOf<$ty>, SingleOf<$element>, _, _>(
      &field!(ids $tag, $element),
      $slot,
      $want,
    )
  };
  (lend value, $record:expr, $tag:literal, $slot:expr, $ty:ty, $element:ty) => {
    $record.value_ref::<$ty>($slot)
  };
  (lend $list:ident, $record:expr, $tag:literal, $slot:expr, $ty:ty, $element:ty) => {
    $record.list_ref::<$ty, $element>(&field!(ids $tag, $element), $slot)
  };
  (lend_part value, $record:expr, $tag:literal, $slot:expr, $want:expr, $ty:ty, $element:ty) => {
    $record.value_ref_through::<$ty>($slot, $want)
  };
  (lend_part $list:ident, $record:expr, $tag:literal, $slot:expr, $want:expr, $ty:ty, $element:ty) => {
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
    $name:literal $message:ident $part:ident $lent:ident $lent_part:ident $selector:ident $index:ident,
    struct [$($owns:tt)*] [$($lends:tt)*], args [$($args:tt)*] [$($lent_args:tt)*] [$($other:tt)*],
    impls [$($writes:tt)*] [$($reads:tt)*] [$($reads_lent:tt)*] for [$($reader:tt)*] in $alloc:ty, $a:lifetime $de:lifetime;
    $(
      $field:ident $variant:ident $want:ident $set:ident $wanted:ty, $tag:literal $place:literal
        $kind:ident $element:ty: $ty:ty, $part_ty:ty, $lent_ty:ty, $lent_part_ty:ty;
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

    grost_proto::message_selector! {
      /// What is wanted of it.
      tagged pub $selector [] $index 2 {
        $($field $want $set: $wanted = $variant $place,)*
      }
    }

    impl<$($writes)*> Selectable for $message $($args)* {
      type Selector = $selector;
      type Null = Never;
    }

    impl<$($writes)*> Message for $message $($args)* {
      type Index = $index;
      const NAME: &'static str = $name;
      const TAGS: &'static [u32] = ascending(&[$($tag),*]);

      fn selects(sel: &$selector, field: $index) -> bool {
        sel.contains(field)
      }
    }

    impl<$($writes)*> OwnedShape for $message $($args)* {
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

    impl<$($writes)*> Keep<$selector> for $part $($args)* {
      fn keep(&mut self, sel: &$selector) -> Result<(), Edited> {
        $(keep_field(&mut self.$field, sel.$want())?;)*
        Ok(())
      }
    }

    impl<$a, $($writes)*> Keep<$selector> for $lent_part $($lent_args)* {
      fn keep(&mut self, sel: &$selector) -> Result<(), Edited> {
        $(keep_field(&mut self.$field, sel.$want())?;)*
        Ok(())
      }
    }

    impl<$($writes)*> WriteFields for $message $($args)* {
      type Selector = $selector;

      fn write_fields<P: Pass>(&self, sel: &$selector, to: &mut P) -> Result<(), P::Stop> {
        $(field!(write $kind, to, SingleOf, $tag, Some(&self.$field), sel.$want(), $ty, $element)?;)*
        Ok(())
      }
    }

    impl<$($reads)*> WriteFields for $part $($args)* {
      type Selector = $selector;

      fn write_fields<P: Pass>(&self, sel: &$selector, to: &mut P) -> Result<(), P::Stop> {
        $(field!(write $kind, to, ValueOf, $tag, self.$field.as_ref(), sel.$want(), $ty, $element)?;)*
        Ok(())
      }
    }

    impl<$a, $($reads)*> WriteFields for $lent $($lent_args)* {
      type Selector = $selector;

      fn write_fields<P: Pass>(&self, sel: &$selector, to: &mut P) -> Result<(), P::Stop> {
        $(field!(write $kind, to, SingleOf, $tag, Some(&self.$field), sel.$want(), $ty, $element)?;)*
        Ok(())
      }
    }

    impl<$a, $($reads)*> WriteFields for $lent_part $($lent_args)* {
      type Selector = $selector;

      fn write_fields<P: Pass>(&self, sel: &$selector, to: &mut P) -> Result<(), P::Stop> {
        $(field!(write $kind, to, ValueOf, $tag, self.$field.as_ref(), sel.$want(), $ty, $element)?;)*
        Ok(())
      }
    }

    impl<$($writes)*> $message $($args)* {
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

    impl<$de, $($reads)* $($reader)*> PartialDecodeBody<$de, $selector, $alloc>
      for $part $($args)*
    {
      fn partial_decode_body(
        r: &mut Reader<$de>,
        sel: &$selector,
        cx: &mut DecodeCx<'_, Groto, $alloc>,
      ) -> Result<Self, DecodeError> {
        Self { $($field: None,)* }.partial_merge_body(r, sel, cx)
      }

      fn partial_merge_body(
        mut self,
        r: &mut Reader<$de>,
        sel: &$selector,
        cx: &mut DecodeCx<'_, Groto, $alloc>,
      ) -> Result<Self, DecodeError> {
        let wanted =
          |key| <$message $($args)*>::__field_of(key).filter(|(field, _)| sel.contains(*field));
        read_fields::<1, _, _>(r, cx, wanted, |field, record| match field {
          $($index::$variant => {
            field!(part $kind, record, $tag, &mut self.$field, sel.$want(), $ty, $element)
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

    impl<$a, $($reads_lent)* $($reader)*> PartialDecodeBody<$a, $selector, $alloc>
      for $lent_part $($lent_args)*
    {
      fn partial_decode_body(
        r: &mut Reader<$a>,
        sel: &$selector,
        cx: &mut DecodeCx<'_, Groto, $alloc>,
      ) -> Result<Self, DecodeError> {
        let mut part = Self { $($field: None,)* __meta: Meta::new() };
        let wanted =
          |key| <$message $($args)*>::__field_of(key).filter(|(field, _)| sel.contains(*field));
        read_fields::<1, _, _>(r, cx, wanted, |field, record| match field {
          $($index::$variant => {
            field!(lend_part $kind, record, $tag, &mut part.$field, sel.$want(), $ty, $element)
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

message! {
  /// A trade. Everything in it lies in one allocator.
  "Trade" Trade PartialTrade TradeRef PartialTradeRef TradeSelector TradeIndex,
  struct [<A: Allocator = Global>] [<'a, A: Allocator = Global>], args [<A>] [<'a, A>] [<__B>],
  impls [A: Allocator,] [A: Allocator + Clone,] [A: Allocator + Clone + 'a,] for [] in A, 'a 'de;
  id Id want_id set_id (), 1 0 value u32: u32, u32, u32, u32;
  note Note want_note set_note (), 2 1 value Utf8Bytes<A>:
    Option<Utf8Bytes<A>>, Utf8Bytes<A>, Option<&'a str>, &'a str;
  legs Legs want_legs set_legs TradeSelector, 3 2 list Trade<A>:
    Vec<Trade<A>, A>, Vec<PartialTrade<A>, A>, Vec<TradeRef<'a, A>, A>, Vec<PartialTradeRef<'a, A>, A>;
  sizes Sizes want_sizes set_sizes (), 4 3 packed u32:
    Vec<u32, A>, Vec<u32, A>, Numbers<'a, u32, A>, Numbers<'a, u32, A>;
  names Names want_names set_names (), 5 4 list Option<Utf8Bytes<A>>:
    Vec<Option<Utf8Bytes<A>>, A>, Vec<Option<Utf8Bytes<A>>, A>, Vec<Option<&'a str>, A>, Vec<Option<&'a str>, A>;
  raw Raw want_raw set_raw (), 6 5 value Bytes<A>: Bytes<A>, Bytes<A>, &'a [u8], &'a [u8];
  parent Parent want_parent set_parent TradeSelector, 7 6 value Trade<A>:
    Option<Box<Trade<A>, A>>, Box<PartialTrade<A>, A>, Option<Box<TradeRef<'a, A>, A>>, Box<PartialTradeRef<'a, A>, A>;
  rows Rows want_rows set_rows (), 8 7 list Vec<u32, A>:
    Vec<Vec<u32, A>, A>, Vec<Vec<u32, A>, A>, Vec<Numbers<'a, u32, A>, A>, Vec<Numbers<'a, u32, A>, A>;
  price Price want_price set_price PriceSelector, 9 8 value Price:
    Price, PartialPrice, PriceRef<'a>, PartialPriceRef<'a>;
}

grost_proto::groto_codec! {
  message [A: Allocator] Trade<A>;
  shapes [A: Allocator + Clone] in A: 'a Trade<A> = PartialTrade<A>, TradeRef<'a, A>, PartialTradeRef<'a, A>;
}

message! {
  /// It owns no memory, so it has no parameter, and is read under every allocator.
  "Price" Price PartialPrice PriceRef PartialPriceRef PriceSelector PriceIndex,
  struct [] [<'a>], args [] [<'a>] [],
  impls [] [] [] for [A: Allocator + Clone] in A, 'a 'de;
  amount Amount want_amount set_amount (), 1 0 value i64: i64, i64, i64, i64;
  scale Scale want_scale set_scale (), 2 1 value u32: Option<u32>, u32, Option<u32>, u32;
}

grost_proto::groto_codec! {
  message [] Price;
  shapes [] for [A: Allocator + Clone] in A: 'a Price = PartialPrice, PriceRef<'a>, PartialPriceRef<'a>;
}

grost_proto::message_parts! {
  [] Trade, PartialTrade { id, note, legs, sizes, names, raw, parent, rows, price }
}
