//! What the generator writes for `Page<T>` under the text flavor. Its borrowed shapes are other
//! types than the binary flavor's; the owned ones, the selector and the index are the same.
use crate::{NonNull, Scope, page::*};
use text::*;
use traits::{grost::*, lazy_values, vec_lists};

type Val<T> = <T as Encodable<Json>>::Value;
type Sing<T> = <T as Encodable<Json>>::Single;
type Items<T> = ListMarker<<T as Encodable<Json>>::Element>;
type Obj<T> = ObjectMarker<Page<T>>;
type Sel<T> = PageSelector<<T as Selectable>::Selector>;

/// One member. A null field is left out, so `present` is asked first.
pub(crate) fn member<M: Wire<Json>, V: PartialEncode<Json, M>>(
  name: &str,
  v: Option<&V>,
  want: Want<'_, M::Selector>,
  out: &mut String,
  cx: &mut WriteCx<'_, Json>,
) -> Result<(), EncodeError> {
  let Some(v) = v.filter(|v| <V as Encode<Json, M>>::present(v) && !want.is_nothing()) else {
    return Ok(());
  };
  out.push_str(if out.ends_with('{') { "\"" } else { ",\"" });
  out.push_str(name);
  out.push_str("\":");
  match want {
    Want::Nothing | Want::Everything => v.encode(out, cx),
    Want::Part(part) => v.partial_encode(part, out, cx),
  }
}
/// A stream is an array like any other list, so `feed` is written as `items` is.
struct Parts<'f, I, V, N> {
  items: Option<&'f I>,
  maybe: Option<&'f V>,
  first: Option<&'f N>,
  feed: Option<&'f I>,
}
fn write<T, VM, I, V, N>(
  p: Parts<'_, I, V, N>,
  sel: Option<&Sel<T>>,
  out: &mut String,
  cx: &mut WriteCx<'_, Json>,
) -> Result<(), EncodeError>
where
  T: Encodable<Json>,
  VM: Wire<Json, Selector = <T as Selectable>::Selector>,
  I: PartialEncode<Json, Items<T>>,
  V: PartialEncode<Json, VM>,
  N: PartialEncode<Json, Val<T>>,
{
  let all = Sel::<T>::ALL;
  let sel = sel.unwrap_or(&all);
  out.push('{');
  member::<Items<T>, I>("items", p.items, sel.items(), out, cx)?;
  member::<VM, V>("maybe", p.maybe, sel.maybe(), out, cx)?;
  member::<Val<T>, N>("first", p.first, sel.first(), out, cx)?;
  member::<Items<T>, I>("feed", p.feed, sel.feed(), out, cx)?;
  out.push('}');
  Ok(())
}
macro_rules! shape_encode { ([$($g:tt)*] $ty:ty, $vm:ty, |$s:ident| $parts:expr) => {
  impl<$($g)*> Encode<Json, Obj<T>> for $ty {
    fn encoded_len(&self, cx: &mut SizeCx<'_, Json>) -> usize { let mut s = String::new(); let _ = <Self as Encode<Json, Obj<T>>>::encode(self, &mut s, &mut WriteCx { ctx: cx.ctx }); s.len() }
    fn encode(&self, out: &mut String, cx: &mut WriteCx<'_, Json>) -> Result<(), EncodeError> { let $s = self; write::<T, $vm, _, _, _>($parts, None, out, cx) }
  }
  impl<$($g)*> PartialEncode<Json, Obj<T>> for $ty {
    fn partial_encoded_len(&self, sel: &Sel<T>, cx: &mut SizeCx<'_, Json>) -> usize {
      let mut s = String::new();
      let _ = <Self as PartialEncode<Json, Obj<T>>>::partial_encode(self, sel, &mut s, &mut WriteCx { ctx: cx.ctx });
      s.len()
    }
    fn partial_encode(&self, sel: &Sel<T>, out: &mut String, cx: &mut WriteCx<'_, Json>) -> Result<(), EncodeError> { let $s = self; write::<T, $vm, _, _, _>($parts, Some(sel), out, cx) }
  }
} }
shape_encode!([T: EncodeParam<Scope, Json>] Page<T>, Sing<T>,
  |s| Parts { items: Some(&s.items), maybe: Some(&s.maybe), first: Some(&s.first), feed: Some(&s.feed) });
shape_encode!([T: Param<Scope, Json>] PartialPage<T>, Val<T>,
  |s| Parts { items: s.items.as_ref(), maybe: s.maybe.as_ref(), first: s.first.as_ref(), feed: s.feed.as_ref() });
shape_encode!(['a, T: Param<Scope, Json> + 'a] PageJsonRef<'a, T>, Sing<T>,
  |s| Parts { items: Some(&s.items), maybe: Some(&s.maybe), first: Some(&s.first), feed: Some(&s.feed) });
shape_encode!(['a, T: Param<Scope, Json> + 'a] PartialPageJsonRef<'a, T>, Val<T>,
  |s| Parts { items: s.items.as_ref(), maybe: s.maybe.as_ref(), first: s.first.as_ref(), feed: s.feed.as_ref() });

pub struct PageJsonRef<'a, T: Param<Scope, Json> + 'a> {
  pub items: <T as Shape<Json>>::ListRef<'a>,
  pub maybe: <T as Shape<Json>>::Ref<'a>,
  pub first: <NonNull<T> as Shape<Json>>::Ref<'a>,
  pub feed: <T as Shape<Json>>::ListRef<'a>,
}
pub struct PartialPageJsonRef<'a, T: Param<Scope, Json> + 'a> {
  pub items: Option<<T as Shape<Json>>::PartialListRef<'a>>,
  pub maybe: Option<<T as Shape<Json>>::PartialRefValue<'a>>,
  pub first: Option<<T as Shape<Json>>::PartialRefValue<'a>>,
  pub feed: Option<<T as Shape<Json>>::PartialListRef<'a>>,
}

/// The member loop. `null` is an absent member; `f` reads one value.
fn members<'de>(
  r: &mut Reader<'de>,
  mut f: impl FnMut(&str, &mut Reader<'de>) -> Result<(), DecodeError>,
) -> Result<(), DecodeError> {
  r.want(b'{')?;
  if r.eat(b'}') {
    return Ok(());
  }
  loop {
    let name = r.raw_str()?;
    r.want(b':')?;
    if !r.null() {
      f(name, r)?
    }
    if r.eat(b'}') {
      return Ok(());
    }
    r.want(b',')?;
  }
}
impl<'de, T: Param<Scope, Json>> Decode<'de, Json, Obj<T>> for Page<T> {
  fn decode(r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Json>) -> Result<Self, DecodeError> {
    let (mut items, mut maybe, mut first, mut feed) = (None, None, None, None);
    members(r, |name, r| {
      match name {
        "items" => items = Some(<Vec<T> as Decode<'de, Json, Items<T>>>::decode(r, cx)?),
        "maybe" => maybe = Some(<T as Decode<'de, Json, Sing<T>>>::decode(r, cx)?),
        "first" => first = Some(<NonNull<T> as Decode<'de, Json, Val<T>>>::decode(r, cx)?),
        "feed" => feed = Some(<Vec<T> as Decode<'de, Json, Items<T>>>::decode(r, cx)?),
        _ => return Err("unknown member"),
      }
      Ok(())
    })?;
    Ok(Page {
      items: items.ok_or("items")?,
      maybe: match maybe {
        Some(v) => v,
        None => <T as OwnedShape>::absent().ok_or("maybe")?,
      },
      first: first.ok_or("first")?,
      feed: feed.ok_or("feed")?,
    })
  }
}
impl<'de, T: Param<Scope, Json>> PartialDecode<'de, Json, Obj<T>> for PartialPage<T> {
  fn partial_decode(
    r: &mut Reader<'de>,
    sel: &Sel<T>,
    cx: &mut DecodeCx<'_, Json>,
  ) -> Result<Self, DecodeError> {
    let mut p = PartialPage {
      items: None,
      maybe: None,
      first: None,
      feed: None,
    };
    members(r, |name, r| {
      match name {
        "items" => {
          p.items = Some(<Vec<<T as OwnedShape>::Partial> as PartialDecode<
            'de,
            Json,
            Items<T>,
          >>::partial_decode(r, &*sel.items().through(), cx)?)
        }
        "maybe" => {
          p.maybe = Some(<<T as OwnedShape>::PartialValue as PartialDecode<
            'de,
            Json,
            Val<T>,
          >>::partial_decode(r, &*sel.maybe().through(), cx)?)
        }
        "first" => {
          p.first = Some(<<T as OwnedShape>::PartialValue as PartialDecode<
            'de,
            Json,
            Val<T>,
          >>::partial_decode(r, &*sel.first().through(), cx)?)
        }
        "feed" => {
          p.feed = Some(<Vec<<T as OwnedShape>::Partial> as PartialDecode<
            'de,
            Json,
            Items<T>,
          >>::partial_decode(r, &*sel.feed().through(), cx)?)
        }
        _ => return Err("unknown member"),
      }
      Ok(())
    })?;
    // There is no `skip_value` here, so it reads all and then lets go.
    <Self as Keep<Sel<T>>>::keep(&mut p, sel).map_err(|Edited| "edited")?;
    Ok(p)
  }
}
fn read_ref<'a, T: Param<Scope, Json> + 'a>(
  r: &mut Reader<'a>,
  cx: &mut DecodeCx<'_, Json>,
) -> Result<PageJsonRef<'a, T>, DecodeError> {
  let (mut items, mut maybe, mut first, mut feed) = (None, None, None, None);
  members(r, |name, r| {
    match name {
      "items" => items = Some(<Vec<T> as Shape<Json>>::decode_ref(r, cx)?),
      "maybe" => maybe = Some(<T as Shape<Json>>::decode_ref(r, cx)?),
      "first" => first = Some(<NonNull<T> as Shape<Json>>::decode_ref(r, cx)?),
      "feed" => feed = Some(<Vec<T> as Shape<Json>>::decode_ref(r, cx)?),
      _ => return Err("unknown member"),
    }
    Ok(())
  })?;
  Ok(PageJsonRef {
    items: items.ok_or("items")?,
    maybe: match maybe {
      Some(v) => v,
      None => <T as Shape<Json>>::absent_ref().ok_or("maybe")?,
    },
    first: first.ok_or("first")?,
    feed: feed.ok_or("feed")?,
  })
}
fn read_partial_ref<'a, T: Param<Scope, Json> + 'a>(
  r: &mut Reader<'a>,
  sel: &Sel<T>,
  cx: &mut DecodeCx<'_, Json>,
) -> Result<PartialPageJsonRef<'a, T>, DecodeError> {
  let mut p: PartialPageJsonRef<'a, T> = PartialPageJsonRef {
    items: None,
    maybe: None,
    first: None,
    feed: None,
  };
  members(r, |name, r| {
    match name {
      "items" => {
        p.items = Some(<Vec<T> as Shape<Json>>::decode_partial_ref(
          r,
          &*sel.items().through(),
          cx,
        )?)
      }
      "maybe" => {
        p.maybe = Some(<T as Shape<Json>>::decode_partial_ref(
          r,
          &*sel.maybe().through(),
          cx,
        )?)
      }
      "first" => {
        p.first = Some(<T as Shape<Json>>::decode_partial_ref(
          r,
          &*sel.first().through(),
          cx,
        )?)
      }
      "feed" => {
        p.feed = Some(<Vec<T> as Shape<Json>>::decode_partial_ref(
          r,
          &*sel.feed().through(),
          cx,
        )?)
      }
      _ => return Err("unknown member"),
    }
    Ok(())
  })?;
  <PartialPageJsonRef<'a, T> as Keep<Sel<T>>>::keep(&mut p, sel).map_err(|Edited| "edited")?;
  Ok(p)
}
impl<'a, T: Param<Scope, Json> + 'a> Forward<Json, Obj<T>> for PageJsonRef<'a, T> {}
impl<'a, T: Param<Scope, Json> + 'a> Forward<Json, Obj<T>> for PartialPageJsonRef<'a, T> {}
impl<'a, T: Param<Scope, Json> + 'a> IntoOwnedShape<Json, Page<T>> for PageJsonRef<'a, T> {
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Json>) -> Result<Page<T>, DecodeError> {
    Ok(Page {
      items: <<T as Shape<Json>>::ListRef<'a> as IntoOwnedShape<Json, Vec<T>>>::to_owned_shape(
        &self.items,
        cx,
      )?,
      maybe: <<T as Shape<Json>>::Ref<'a> as IntoOwnedShape<Json, T>>::to_owned_shape(
        &self.maybe,
        cx,
      )?,
      first:
        <<NonNull<T> as Shape<Json>>::Ref<'a> as IntoOwnedShape<Json, NonNull<T>>>::to_owned_shape(
          &self.first,
          cx,
        )?,
      feed: <<T as Shape<Json>>::ListRef<'a> as IntoOwnedShape<Json, Vec<T>>>::to_owned_shape(
        &self.feed, cx,
      )?,
    })
  }
}
impl<'a, T: Param<Scope, Json> + 'a> IntoOwnedShape<Json, PartialPage<T>>
  for PartialPageJsonRef<'a, T>
{
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Json>) -> Result<PartialPage<T>, DecodeError> {
    type Pv<T> = <T as OwnedShape>::PartialValue;
    type Pl<T> = Vec<<T as OwnedShape>::Partial>;
    let list = |v: &Option<<T as Shape<Json>>::PartialListRef<'a>>, cx: &mut DecodeCx<'_, Json>| {
      v.as_ref()
        .map(|v| {
          <<T as Shape<Json>>::PartialListRef<'a> as IntoOwnedShape<Json, Pl<T>>>::to_owned_shape(
            v, cx,
          )
        })
        .transpose()
    };
    let value = |v: &Option<<T as Shape<Json>>::PartialRefValue<'a>>,
                 cx: &mut DecodeCx<'_, Json>| {
      v.as_ref()
        .map(|v| {
          <<T as Shape<Json>>::PartialRefValue<'a> as IntoOwnedShape<Json, Pv<T>>>::to_owned_shape(
            v, cx,
          )
        })
        .transpose()
    };
    Ok(PartialPage {
      items: list(&self.items, cx)?,
      maybe: value(&self.maybe, cx)?,
      first: value(&self.first, cx)?,
      feed: list(&self.feed, cx)?,
    })
  }
}
impl<'a, T: Param<Scope, Json> + 'a> Keep<Sel<T>> for PartialPageJsonRef<'a, T> {
  fn keep(&mut self, sel: &Sel<T>) -> Result<(), Edited> {
    keep_field(&mut self.items, sel.items())?;
    keep_field(&mut self.maybe, sel.maybe())?;
    keep_field(&mut self.first, sel.first())?;
    keep_field(&mut self.feed, sel.feed())
  }
}
impl<T: EncodeParam<Scope, Json>> Encodable<Json> for Page<T> {
  type Value = Obj<T>;
  type Single = Obj<T>;
  type Element = Obj<T>;
  const STREAM_ELEMENT: Option<()> = None;
}
impl<T: Param<Scope, Json>> Shape<Json> for Page<T> {
  fn check_form(
    r: &mut Reader<'_>,
    _: Place,
    cx: &mut DecodeCx<'_, Json>,
  ) -> Result<(), DecodeError> {
    members(r, |name, r| match name {
      "items" | "feed" => <Vec<T> as Shape<Json>>::check_form(r, Place::Single, cx),
      "maybe" | "first" => <T as Shape<Json>>::check_form(r, Place::Single, cx),
      _ => Err("unknown member"),
    })
  }
  type Ref<'a>
    = PageJsonRef<'a, T>
  where
    Self: 'a;
  type PartialRef<'a>
    = PartialPageJsonRef<'a, T>
  where
    Self: 'a;
  type PartialRefValue<'a>
    = PartialPageJsonRef<'a, T>
  where
    Self: 'a;
  vec_lists!();
  lazy_values!(Json); // a text flavor cannot find a member without reading what stands before it
  fn absent_ref<'a>() -> Option<PageJsonRef<'a, T>>
  where
    Self: 'a,
  {
    None
  }
  fn absent_partial_ref<'a>() -> Option<PartialPageJsonRef<'a, T>>
  where
    Self: 'a,
  {
    None
  }
  fn decode_ref<'a>(
    r: &mut Reader<'a>,
    cx: &mut DecodeCx<'_, Json>,
  ) -> Result<PageJsonRef<'a, T>, DecodeError>
  where
    Self: 'a,
  {
    read_ref::<T>(r, cx)
  }
  fn decode_ref_element<'a>(
    r: &mut Reader<'a>,
    cx: &mut DecodeCx<'_, Json>,
  ) -> Result<PageJsonRef<'a, T>, DecodeError>
  where
    Self: 'a,
  {
    read_ref::<T>(r, cx)
  }
  fn decode_partial_ref<'a>(
    r: &mut Reader<'a>,
    sel: &Sel<T>,
    cx: &mut DecodeCx<'_, Json>,
  ) -> Result<PartialPageJsonRef<'a, T>, DecodeError>
  where
    Self: 'a,
  {
    read_partial_ref::<T>(r, sel, cx)
  }
  fn decode_partial_ref_single<'a>(
    r: &mut Reader<'a>,
    sel: &Sel<T>,
    cx: &mut DecodeCx<'_, Json>,
  ) -> Result<PartialPageJsonRef<'a, T>, DecodeError>
  where
    Self: 'a,
  {
    read_partial_ref::<T>(r, sel, cx)
  }
  fn decode_partial_ref_element<'a>(
    r: &mut Reader<'a>,
    sel: &Sel<T>,
    cx: &mut DecodeCx<'_, Json>,
  ) -> Result<PartialPageJsonRef<'a, T>, DecodeError>
  where
    Self: 'a,
  {
    read_partial_ref::<T>(r, sel, cx)
  }
}
