//! `cower::Cow<'_, str, P>` and `cower::Cow<'_, [u8], P>`, behind feature `cower_0_1`.
//!
//! Each is read under whichever allocator its policy's owned type reads under, by delegating to
//! that owned type. `cower::Cow<'_, [u8], P>` has no default marker: a field that holds one names
//! `bytes`.

use cower_0_1::{Cow, ToOwned};

use crate::{
  codec::{Decode, Encode, PartialDecode, PartialEncode},
  context::{DecodeCx, SizeCx, WriteCx},
  error::{CompleteError, DecodeError, Edited, EncodeError},
  groto::{Groto, Out, Reader, WireType},
  limits::Budget,
  marker::{BytesMarker, StringMarker},
  shape::{Complete, DecodeOwned, Encodable, IntoOwnedShape, Keep, Never, OwnedShape, Selectable},
};

/// What a `cower::Cow` of `$lent` is under groto: written as `$lent`, and read by delegating to
/// the policy's owned type under that type's allocator.
macro_rules! cower_leaf {
  ($($lent:ty, $marker:ty;)*) => {$(
    impl<P: ?Sized> Selectable for Cow<'_, $lent, P>
    where
      $lent: ToOwned<P>,
    {
      type Selector = ();
      type Null = Never;
    }

    impl<P: ?Sized> OwnedShape for Cow<'_, $lent, P>
    where
      $lent: ToOwned<P>,
    {
      type Partial = Self;
      type PartialValue = Self;
    }

    impl<P: ?Sized, A> Complete<A> for Cow<'_, $lent, P>
    where
      $lent: ToOwned<P>,
    {
      #[inline]
      fn into_partial(self, _: &mut Budget<A>) -> Result<Self, CompleteError> {
        Ok(self)
      }

      #[inline]
      fn into_partial_value(self, _: &mut Budget<A>) -> Result<Option<Self>, CompleteError> {
        Ok(Some(self))
      }

      #[inline]
      fn complete(partial: Self, _: &mut Budget<A>) -> Result<Self, CompleteError> {
        Ok(partial)
      }

      #[inline]
      fn complete_value(partial: Self, _: &mut Budget<A>) -> Result<Self, CompleteError> {
        Ok(partial)
      }

      crate::__leaf_lists!(A);
    }

    impl<P: ?Sized> Keep<()> for Cow<'_, $lent, P>
    where
      $lent: ToOwned<P>,
    {
      #[inline]
      fn keep(&mut self, _: &()) -> Result<(), Edited> {
        Ok(())
      }
    }

    impl<P: ?Sized> Encode<Groto, $marker> for Cow<'_, $lent, P>
    where
      $lent: ToOwned<P>,
    {
      #[inline]
      fn encoded_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize {
        <$lent as Encode<Groto, $marker>>::encoded_len(<Self as AsRef<$lent>>::as_ref(self), cx)
      }

      #[inline]
      fn encode(&self, out: &mut Out<'_>, cx: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
        <$lent as Encode<Groto, $marker>>::encode(<Self as AsRef<$lent>>::as_ref(self), out, cx)
      }
    }

    impl<P: ?Sized> PartialEncode<Groto, $marker> for Cow<'_, $lent, P>
    where
      $lent: ToOwned<P>,
    {
      #[inline]
      fn partial_encoded_len(&self, _: &(), cx: &mut SizeCx<'_, Groto>) -> usize {
        <$lent as Encode<Groto, $marker>>::encoded_len(<Self as AsRef<$lent>>::as_ref(self), cx)
      }

      #[inline]
      fn partial_encode(
        &self,
        _: &(),
        out: &mut Out<'_>,
        cx: &mut WriteCx<'_, Groto>,
      ) -> Result<(), EncodeError> {
        <$lent as Encode<Groto, $marker>>::encode(<Self as AsRef<$lent>>::as_ref(self), out, cx)
      }
    }

    impl<'de, P: ?Sized, A> Decode<'de, Groto, $marker, A> for Cow<'_, $lent, P>
    where
      $lent: ToOwned<P>,
      <$lent as ToOwned<P>>::Owned: DecodeOwned<Groto, $marker, A>,
    {
      #[inline]
      fn decode(r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto, A>) -> Result<Self, DecodeError> {
        <<$lent as ToOwned<P>>::Owned as Decode<'de, Groto, $marker, A>>::decode(r, cx)
          .map(Cow::owned)
      }
    }

    impl<'de, P: ?Sized, A> PartialDecode<'de, Groto, $marker, A> for Cow<'_, $lent, P>
    where
      $lent: ToOwned<P>,
      <$lent as ToOwned<P>>::Owned: DecodeOwned<Groto, $marker, A>,
    {
      #[inline]
      fn partial_decode(
        r: &mut Reader<'de>,
        _: &(),
        cx: &mut DecodeCx<'_, Groto, A>,
      ) -> Result<Self, DecodeError> {
        <Self as Decode<'de, Groto, $marker, A>>::decode(r, cx)
      }
    }

    impl<'t, P: ?Sized, A> IntoOwnedShape<Groto, Cow<'t, $lent, P>, A> for &$lent
    where
      $lent: ToOwned<P>,
      Self: IntoOwnedShape<Groto, <$lent as ToOwned<P>>::Owned, A>,
    {
      #[inline]
      fn to_owned_shape(
        &self,
        cx: &mut DecodeCx<'_, Groto, A>,
      ) -> Result<Cow<'t, $lent, P>, DecodeError> {
        <Self as IntoOwnedShape<Groto, <$lent as ToOwned<P>>::Owned, A>>::to_owned_shape(self, cx)
          .map(Cow::owned)
      }
    }
  )*};
}
cower_leaf! {
  str, StringMarker;
  [u8], BytesMarker;
}

impl<P: ?Sized> Encodable<Groto> for Cow<'_, str, P>
where
  str: ToOwned<P>,
{
  type Value = StringMarker;
  type Single = StringMarker;
  type Element = StringMarker;
  const STREAM_ELEMENT: Option<WireType> = None;
}

#[cfg(any(feature = "std", feature = "alloc"))]
mod owned {
  use super::*;
  use crate::{
    alloc::Allocator,
    shape::{
      Shape,
      list::{one_form, vec_lists},
    },
  };

  impl<P: ?Sized, A> Shape<Groto, A> for Cow<'_, str, P>
  where
    str: ToOwned<P>,
    <str as ToOwned<P>>::Owned: DecodeOwned<Groto, StringMarker, A>,
    for<'a> &'a str: IntoOwnedShape<Groto, <str as ToOwned<P>>::Owned, A>,
    A: Allocator + Clone,
  {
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
    vec_lists!(A);
    one_form!(Groto, A);

    #[inline]
    fn decode_ref<'a>(
      r: &mut Reader<'a>,
      cx: &mut DecodeCx<'_, Groto, A>,
    ) -> Result<&'a str, DecodeError>
    where
      Self: 'a,
    {
      <&'a str as Decode<'a, Groto, StringMarker, A>>::decode(r, cx)
    }

    #[inline]
    fn decode_partial_ref<'a>(
      r: &mut Reader<'a>,
      _: &(),
      cx: &mut DecodeCx<'_, Groto, A>,
    ) -> Result<&'a str, DecodeError>
    where
      Self: 'a,
    {
      <&'a str as Decode<'a, Groto, StringMarker, A>>::decode(r, cx)
    }
  }
}
