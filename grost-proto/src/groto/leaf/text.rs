//! Texts.

use crate::{
  codec::{Decode, Encode},
  context::{DecodeCx, SizeCx, WriteCx},
  error::{DecodeError, DecodeErrorKind, EncodeError},
  groto::{Groto, Out, Reader, WireType, flavor::delimited_len},
  marker::{Leaf, StringMarker, Wire},
  shape::{Encodable, leaf::leaf_partial_encode},
};

impl Wire<Groto> for StringMarker {
  const WIRE_TYPE: Option<WireType> = Some(WireType::LengthDelimited);
}

impl Leaf<Groto> for StringMarker {
  type Ref<'a>
    = &'a str
  where
    Self: 'a;

  #[inline]
  fn decode_ref<'a, A>(
    r: &mut Reader<'a>,
    cx: &mut DecodeCx<'_, Groto, A>,
  ) -> Result<&'a str, DecodeError>
  where
    Self: 'a,
  {
    <&'a str as Decode<'a, Groto, Self, A>>::decode(r, cx)
  }
}

impl Encode<Groto, StringMarker> for str {
  #[inline]
  fn encoded_len(&self, _: &mut SizeCx<'_, Groto>) -> usize {
    delimited_len(self.len())
  }

  #[inline]
  fn encode(&self, out: &mut Out<'_>, _: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
    out.varint32(u32::try_from(self.len()).map_err(|_| EncodeError::TooLong)?)?;
    out.put(self.as_bytes())
  }
}

leaf_partial_encode!(Groto, StringMarker, str);

impl Encodable<Groto> for str {
  type Value = StringMarker;
  type Single = StringMarker;
  type Element = StringMarker;
  const STREAM_ELEMENT: Option<WireType> = None;
}

impl<'de: 'a, 'a, A> Decode<'de, Groto, StringMarker, A> for &'a str {
  #[inline]
  fn decode(r: &mut Reader<'de>, _: &mut DecodeCx<'_, Groto, A>) -> Result<Self, DecodeError> {
    let text = r.delimited()?;
    core::str::from_utf8(text.rest())
      .map_err(|_| DecodeError::new(DecodeErrorKind::InvalidUtf8, text.offset()))
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
mod owned {
  #[cfg(target_has_atomic = "ptr")]
  use std::sync::Arc;
  use std::{borrow::Cow, boxed::Box, collections::TryReserveError, rc::Rc, string::String};

  use super::*;
  use crate::alloc::Global;
  use crate::limits::header_and_items;
  use crate::shape::{
    IntoOwnedShape, Shape,
    leaf::leaf_partial_decode,
    list::{one_form, vec_lists},
    pointer::Counted,
  };

  /// How a type that holds a `str` is written.
  macro_rules! written_text {
    ($($ty:ty),*) => {$(
      impl Encode<Groto, StringMarker> for $ty {
        #[inline]
        fn encoded_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize {
          <str as Encode<Groto, StringMarker>>::encoded_len(self, cx)
        }

        #[inline]
        fn encode(
          &self,
          out: &mut Out<'_>,
          cx: &mut WriteCx<'_, Groto>,
        ) -> Result<(), EncodeError> {
          <str as Encode<Groto, StringMarker>>::encode(self, out, cx)
        }
      }

      leaf_partial_encode!(Groto, StringMarker, $ty);

      impl Encodable<Groto> for $ty {
        type Value = StringMarker;
        type Single = StringMarker;
        type Element = StringMarker;
        const STREAM_ELEMENT: Option<WireType> = None;
      }
    )*};
  }
  written_text!(String, Cow<'_, str>);

  /// A copy of the text, in memory for exactly as many bytes.
  fn copied(text: &str) -> Result<String, TryReserveError> {
    let mut copy = String::new();
    copy.try_reserve_exact(text.len())?;
    copy.push_str(text);
    Ok(copy)
  }

  /// How a text that owns its bytes is read: from any input, and as a copy. It borrows as a `&str`.
  /// `$beside` is what the type allocates beside the bytes. Each of these types takes its memory
  /// from the default allocator, whatever a caller says, so each is read under that one alone.
  ///
  /// The type is written twice. The return type of a function cannot say `'_` for a lifetime of its
  /// impl, so the second time a lifetime has a name.
  macro_rules! owned_text {
    ($($ty:ty, [$($lifetime:lifetime)?] $named:ty, $beside:ty: |$text:ident| $from:expr;)*) => {$(
      impl<'de> Decode<'de, Groto, StringMarker> for $ty {
        fn decode(r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
          let at = r.offset();
          let $text = <&'de str as Decode<'de, Groto, StringMarker>>::decode(r, cx)?;
          let bytes = header_and_items::<$beside, u8>($text.len(), at)?;
          cx.budget().charge_elements(bytes, 1, at)?;
          let copy: Result<Self, TryReserveError> = $from;
          copy.map_err(|_| DecodeError::new(DecodeErrorKind::OutOfMemory, at))
        }
      }

      leaf_partial_decode!([] Groto, StringMarker, $ty, Global);

      impl<$($lifetime)?> IntoOwnedShape<Groto, $named> for &str {
        fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto>) -> Result<$named, DecodeError> {
          let $text: &str = self;
          let bytes = header_and_items::<$beside, u8>($text.len(), 0)?;
          cx.charge_copy(bytes, 1)?;
          let copy: Result<$named, TryReserveError> = $from;
          copy.map_err(|_| DecodeError::new(DecodeErrorKind::OutOfMemory, 0))
        }
      }

      impl Shape<Groto> for $ty {
        type Ref<'a>
          = &'a str
        where
          Self: 'a;
        type PartialRef<'a>
          = &'a str
        where
          Self: 'a;
        type PartialRefValue<'a>
          = &'a str
        where
          Self: 'a;
        vec_lists!(Global);
        one_form!(Groto, Global);

        #[inline]
        fn decode_ref<'a>(
          r: &mut Reader<'a>,
          cx: &mut DecodeCx<'_, Groto>,
        ) -> Result<&'a str, DecodeError>
        where
          Self: 'a,
        {
          <&'a str as Decode<'a, Groto, StringMarker>>::decode(r, cx)
        }

        #[inline]
        fn decode_partial_ref<'a>(
          r: &mut Reader<'a>,
          _: &(),
          cx: &mut DecodeCx<'_, Groto>,
        ) -> Result<&'a str, DecodeError>
        where
          Self: 'a,
        {
          <&'a str as Decode<'a, Groto, StringMarker>>::decode(r, cx)
        }
      }
    )*};
  }
  owned_text! {
    String, [] String, (): |text| copied(text);
    Cow<'_, str>, ['t] Cow<'t, str>, (): |text| copied(text).map(Cow::Owned);
    // It has no more room than it needs, so nothing is given back.
    Box<str>, [] Box<str>, (): |text| copied(text).map(String::into_boxed_str);
    // std has no function for these two that could say that there is no memory.
    Rc<str>, [] Rc<str>, Counted<()>: |text| Ok(Rc::from(text));
  }
  // What points to a `str` is written by the impls of the pointers, as `Selectable` is.
  #[cfg(target_has_atomic = "ptr")]
  owned_text! {
    Arc<str>, [] Arc<str>, Counted<()>: |text| Ok(Arc::from(text));
  }
}
