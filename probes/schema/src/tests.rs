//! What the tests of every message share.
use crate::*;
use core::{cell::Cell, fmt::Debug};
use page::*;
use text::{Json, JsonStr};
use traits::{
  grost::*,
  groto::{self, Groto},
};

mod bits;
mod borrowing;
mod labelled;
mod options;
mod pages;
mod recursive;
mod selecting;

thread_local! {
  static CHECKS: Cell<u32> = const { Cell::new(0) };
}
/// Each `check` of a borrowed partial message calls this once it knows that it has to look.
pub(crate) fn note_a_check() {
  CHECKS.set(CHECKS.get() + 1)
}
fn checks() -> u32 {
  CHECKS.get()
}
/// The body that goes out, without its length, or why nothing does. Every body here is shorter than
/// 128 bytes.
fn sent<M: Wire<Groto>>(shape: &impl Forward<Groto, M>) -> Result<Vec<u8>, EncodeError> {
  let out = groto::forward(shape, &groto::Context::default())?;
  Ok(out[1..].to_vec())
}

/// The six shapes of any message, in the binary flavor. Each reads `body`, and gives back what it
/// says.
fn six_shapes<M>(value: &M, body: &[u8], sel: &<M as Selectable>::Selector)
where
  M: Shape<Groto> + PartialEq + Debug,
  <M as OwnedShape>::Partial: PartialEq + Debug,
{
  type One<M> = <M as Encodable<Groto>>::Single;
  type Part<M> = <M as OwnedShape>::Partial;
  let ctx = groto::Context::default();
  let mut cx = DecodeCx::<Groto>::new(&ctx, 1 << 20);
  let bytes = [&[body.len() as u8][..], body].concat();
  let reader = || Groto::reader(&bytes);

  // Full: owned, borrowed, and read on demand.
  assert_eq!(written::<One<M>, _>(value), bytes);
  let owned = <M as Decode<'_, Groto, One<M>>>::decode(&mut reader(), &mut cx).unwrap();
  assert_eq!(owned, *value);
  let r = <M as Shape<Groto>>::decode_ref(&mut reader(), &mut cx).unwrap();
  assert_eq!(written::<One<M>, _>(&r), bytes);
  let back =
    <<M as Shape<Groto>>::Ref<'_> as IntoOwnedShape<Groto, M>>::to_owned_shape(&r, &mut cx);
  assert_eq!(back.unwrap(), *value);
  let mut lazy = <M as Shape<Groto>>::lazy(&bytes[..], Place::Single, &cx).unwrap();
  LazyShape::<Groto, M>::validate(&mut lazy, &mut cx).unwrap();
  let back = LazyShape::<Groto, M>::to_owned_shape(&lazy, &mut cx);
  assert_eq!(back.unwrap(), *value);

  // Partial: the same three, through a selector.
  let mut through = Vec::new();
  let mut wx = WriteCx::<Groto> { ctx: &ctx };
  let mut out = groto::Out { buf: &mut through };
  <M as PartialEncode<Groto, One<M>>>::partial_encode(value, sel, &mut out, &mut wx).unwrap();
  let owned =
    <Part<M> as PartialDecode<'_, Groto, One<M>>>::partial_decode(&mut reader(), sel, &mut cx)
      .unwrap();
  assert_eq!(written::<One<M>, _>(&owned), through);
  let r = <M as Shape<Groto>>::decode_partial_ref_single(&mut reader(), sel, &mut cx).unwrap();
  assert_eq!(written::<One<M>, _>(&r), through);
  let back =
    <<M as Shape<Groto>>::PartialRef<'_> as IntoOwnedShape<Groto, Part<M>>>::to_owned_shape(
      &r, &mut cx,
    );
  assert_eq!(back.unwrap(), owned);
  let mut lazy =
    <M as Shape<Groto>>::lazy_partial(&bytes[..], Place::Single, sel.clone(), &cx).unwrap();
  LazyPartialShape::<Groto, M>::validate(&mut lazy, &mut cx).unwrap();
  let back = LazyPartialShape::<Groto, M>::to_owned_shape(&lazy, &mut cx);
  assert_eq!(back.unwrap(), owned);

  // `keep` leaves what a selector reads, and a full selection completes.
  let all = <<M as Selectable>::Selector as Selector>::ALL;
  let whole = || {
    let mut cx = DecodeCx::<Groto>::new(&ctx, 1 << 20);
    let mut r = Groto::reader(&bytes);
    <Part<M> as PartialDecode<'_, Groto, One<M>>>::partial_decode(&mut r, &all, &mut cx).unwrap()
  };
  let mut narrowed = whole();
  Keep::keep(&mut narrowed, sel).unwrap();
  assert_eq!(narrowed, owned);
  assert_eq!(<M as OwnedShape>::complete(whole()).unwrap(), *value);
}
/// What a shape writes, as one value under the marker `M`.
fn written<M: Wire<Groto>, T: Encode<Groto, M>>(value: &T) -> Vec<u8> {
  let ctx = groto::Context::default();
  let mut bytes = Vec::new();
  let mut out = groto::Out { buf: &mut bytes };
  value
    .encode(&mut out, &mut WriteCx::<Groto> { ctx: &ctx })
    .unwrap();
  bytes
}

/// Everything generic code may do with a page, for ONE argument type that has BOTH flavors.
fn every_shape<T>(p: Page<T>, sel: PageSelector<<T as Selectable>::Selector>) -> Vec<u8>
where
  T: Param<Scope, Groto> + Param<Scope, Json> + PartialEq + Debug + Clone,
  NonNull<T>: PartialEq + Debug + Clone,
  <T as OwnedShape>::Partial: PartialEq + Debug + Clone,
  <T as OwnedShape>::PartialValue: PartialEq + Debug + Clone,
{
  let ctx = groto::Context::default();
  type G<T> = ObjectMarker<Page<T>>;

  // Binary: every shape writes the owned shape's bytes.
  let wire = p.body(None, &ctx).unwrap();
  let r = page_groto::decode::<T>(&wire, &ctx).unwrap();
  assert_eq!(r.body(None, &ctx).unwrap(), wire);
  let mut cx = DecodeCx::<Groto>::new(&ctx, 1 << 20);
  assert_eq!(
    <page_groto::PageRef<'_, T> as IntoOwnedShape<Groto, Page<T>>>::to_owned_shape(&r, &mut cx)
      .unwrap(),
    p
  );

  // The selector: owned, borrowed, and owned from borrowed agree; `complete` undoes a full
  // selection.
  let part = p.body(Some(&sel), &ctx).unwrap();
  let pr = page_groto::partial_decode::<T>(&wire, &sel, &ctx).unwrap();
  assert_eq!(pr.body(None, &ctx).unwrap(), part);
  let po =
    <page_groto::PartialPageRef<'_, T> as IntoOwnedShape<Groto, PartialPage<T>>>::to_owned_shape(
      &pr, &mut cx,
    )
    .unwrap();
  assert_eq!(po.body(None, &ctx).unwrap(), part);
  let all = page_groto::partial_decode::<T>(&wire, &PageSelector::ALL, &ctx).unwrap();
  let all =
    <page_groto::PartialPageRef<'_, T> as IntoOwnedShape<Groto, PartialPage<T>>>::to_owned_shape(
      &all, &mut cx,
    )
    .unwrap();
  let mut narrowed = all.clone();
  Keep::keep(&mut narrowed, &sel).unwrap();
  assert_eq!(narrowed, po);
  assert_eq!(PartialPage::from(p.clone()), all);
  assert_eq!(Page::try_from(all).unwrap(), p);

  // The owned decoders, over the value codec.
  let mut value = Vec::new();
  <Page<T> as Encode<Groto, G<T>>>::encode(
    &p,
    &mut groto::Out { buf: &mut value },
    &mut WriteCx { ctx: &ctx },
  )
  .unwrap();
  assert_eq!(
    <Page<T> as Decode<'_, Groto, G<T>>>::decode(&mut Groto::reader(&value), &mut cx).unwrap(),
    p
  );
  assert_eq!(
    <PartialPage<T> as PartialDecode<'_, Groto, G<T>>>::partial_decode(
      &mut Groto::reader(&value),
      &sel,
      &mut cx
    )
    .unwrap(),
    po
  );

  // Lazy: a handle on the value, and the same results. A list gives each element as it stands: a
  // number is four bytes in `items` and a varint in `feed`.
  let mut lazy = <Page<T> as Shape<Groto>>::lazy(&value[..], Place::Single, &cx).unwrap();
  assert_eq!(
    lazy.maybe().unwrap().is_some(),
    <T as Encode<Groto, <T as Encodable<Groto>>::Single>>::present(&p.maybe)
  );
  LazyShape::<Groto, Page<T>>::validate(&mut lazy, &mut cx).unwrap();
  assert_eq!(
    LazyShape::<Groto, Page<T>>::to_owned_shape(&lazy, &mut cx).unwrap(),
    p
  );
  for (list, owned) in [
    (lazy.items().unwrap(), &p.items),
    (lazy.feed().unwrap(), &p.feed),
  ] {
    let mut got: Vec<T> = Vec::new();
    list
      .each(|e| {
        let mut cx = DecodeCx::<Groto>::new(&ctx, 1 << 20);
        got.push(match e {
          Some(v) => LazyShape::<Groto, T>::to_owned_shape(&v, &mut cx)?,
          None => <T as OwnedShape>::absent().ok_or("null")?,
        });
        Ok(())
      })
      .unwrap();
    assert_eq!(&got, owned);
  }
  let lp =
    <Page<T> as Shape<Groto>>::lazy_partial(&value[..], Place::Single, sel.clone(), &cx).unwrap();
  assert_eq!(lp.maybe().unwrap().is_some(), po.maybe.is_some());
  assert_eq!(
    LazyPartialShape::<Groto, Page<T>>::to_owned_shape(&lp, &mut cx).unwrap(),
    po
  );
  for (list, owned) in [
    (lp.items().unwrap(), &po.items),
    (lp.feed().unwrap(), &po.feed),
  ] {
    assert_eq!(list.is_some(), owned.is_some());
    let (Some(list), Some(owned)) = (list, owned) else {
      continue;
    };
    let mut got: Vec<<T as OwnedShape>::Partial> = Vec::new();
    list
      .each(|e| {
        let mut cx = DecodeCx::<Groto>::new(&ctx, 1 << 20);
        got.push(match e {
          Some(v) => LazyPartialShape::<Groto, T>::to_owned_shape(&v, &mut cx)?,
          None => <T as OwnedShape>::into_partial(<T as OwnedShape>::absent().ok_or("null")?),
        });
        Ok(())
      })
      .unwrap();
    assert_eq!(&got, owned);
  }

  // Text: the same owned types, the same selector, another flavor.
  let mut text = String::new();
  <Page<T> as Encode<Json, G<T>>>::encode(&p, &mut text, &mut WriteCx { ctx: &() }).unwrap();
  let mut jx = DecodeCx::<Json>::new(&(), 1 << 20);
  let j =
    <Page<T> as Shape<Json>>::decode_ref(&mut Json::reader(text.as_bytes()), &mut jx).unwrap();
  assert_eq!(
    <page_json::PageJsonRef<'_, T> as IntoOwnedShape<Json, Page<T>>>::to_owned_shape(&j, &mut jx)
      .unwrap(),
    p
  );
  let jp =
    <Page<T> as Shape<Json>>::decode_partial_ref(&mut Json::reader(text.as_bytes()), &sel, &mut jx)
      .unwrap();
  assert_eq!(
    <page_json::PartialPageJsonRef<'_, T> as IntoOwnedShape<Json, PartialPage<T>>>::to_owned_shape(
      &jp, &mut jx
    )
    .unwrap(),
    po
  );
  wire.clone()
}
/// What is wanted of each field of a page whose argument has parts.
fn sel<S: Selector>(items: S, maybe: S, first: S, feed: S) -> PageSelector<S> {
  let mut page = PageSelector::NONE;
  page.set_items(items);
  page.set_maybe(maybe);
  page.set_first(first);
  page.set_feed(feed);
  page
}
/// The same, where each field is wanted whole or not at all. An argument without parts knows
/// nothing else.
fn which<S: Selector>(items: bool, maybe: bool, first: bool, feed: bool) -> PageSelector<S> {
  let mut page = PageSelector::NONE;
  let fields = [
    (items, PageIndex::Items),
    (maybe, PageIndex::Maybe),
    (first, PageIndex::First),
    (feed, PageIndex::Feed),
  ];
  for (_, field) in fields.into_iter().filter(|(wanted, _)| *wanted) {
    page.insert(field)
  }
  page
}
fn owned(r: &page_groto::PageRef<'_, Option<u32>>, ctx: &groto::Context) -> Page<Option<u32>> {
  <page_groto::PageRef<'_, Option<u32>> as IntoOwnedShape<Groto, Page<Option<u32>>>>::to_owned_shape(r, &mut DecodeCx::new(ctx, 1 << 20)).unwrap()
}
