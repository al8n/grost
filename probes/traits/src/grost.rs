//! The codec traits: what a flavor brings, and what a Rust type is under it. No flavor is named in
//! this file.
use core::{fmt::Debug, hash::Hash, marker::PhantomData};
use numbers::NumberItem;
use std::{borrow::Cow, collections::BTreeMap, rc::Rc, sync::Arc};
use vitrina::{Nullness, Sequence};

pub type DecodeError = &'static str;
pub type EncodeError = &'static str;
pub type Incomplete = &'static str;

// --- the flavor
/// What a flavor brings: its reader, its writer, and each container layout, once.
pub trait Flavor: 'static + Copy + Default + Debug {
  type WireType: Copy + Eq + Debug;
  type Context: Clone + Debug + Default;
  type Reader<'de>;
  type Writer<'b>;
  /// Where records stand in the body of their message. A flavor without streams never makes one
  /// (`Infallible`).
  type Record<'de>;
  /// How a list of numbers borrows: a view that keeps the input's bytes, or a `Vec` where the
  /// flavor has none.
  type NumberList<'a, E: NumberItem + 'a>;
  const NAME: &'static str;
  const LIST: Self::WireType;
  const MAP: Self::WireType;

  fn reader<'de>(input: &'de [u8]) -> Self::Reader<'de>;

  /// A null element's slot. It hangs on the marker, so no codec impl can change it.
  fn null_len<M: Wire<Self>>() -> usize;
  fn write_null<M: Wire<Self>>(out: &mut Self::Writer<'_>) -> Result<(), EncodeError>;

  fn list_len<'e, M, E, W, I>(items: I, how: &W, cx: &mut SizeCx<'_, Self>) -> usize
  where
    M: Wire<Self>,
    E: ?Sized + 'e,
    W: ItemWriter<Self, M, E>,
    I: Iterator<Item = &'e E> + Clone;
  fn write_list<'e, M, E, W, I>(
    items: I,
    how: &W,
    out: &mut Self::Writer<'_>,
    cx: &mut WriteCx<'_, Self>,
  ) -> Result<(), EncodeError>
  where
    M: Wire<Self>,
    E: ?Sized + 'e,
    W: ItemWriter<Self, M, E>,
    I: Iterator<Item = &'e E> + Clone;
  fn read_list<'de, M, S>(
    r: &mut Self::Reader<'de>,
    sink: &mut S,
    cx: &mut DecodeCx<'_, Self>,
  ) -> Result<(), DecodeError>
  where
    M: Wire<Self>,
    S: Elements<'de, Self>;

  fn map_len<'e, KM, VM, K, V, W, I>(entries: I, how: &W, cx: &mut SizeCx<'_, Self>) -> usize
  where
    KM: Wire<Self>,
    VM: Wire<Self>,
    K: Encode<Self, KM> + 'e,
    V: 'e,
    W: ItemWriter<Self, VM, V>,
    I: Iterator<Item = (&'e K, &'e V)> + Clone;
  fn write_map<'e, KM, VM, K, V, W, I>(
    entries: I,
    how: &W,
    out: &mut Self::Writer<'_>,
    cx: &mut WriteCx<'_, Self>,
  ) -> Result<(), EncodeError>
  where
    KM: Wire<Self>,
    VM: Wire<Self>,
    K: Encode<Self, KM> + 'e,
    V: 'e,
    W: ItemWriter<Self, VM, V>,
    I: Iterator<Item = (&'e K, &'e V)> + Clone;
  fn read_map<'de, KM, VM, S>(
    r: &mut Self::Reader<'de>,
    sink: &mut S,
    cx: &mut DecodeCx<'_, Self>,
  ) -> Result<(), DecodeError>
  where
    KM: Wire<Self>,
    VM: Wire<Self>,
    S: Entries<'de, Self>;
}

pub struct SizeCx<'c, F: Flavor> {
  pub ctx: &'c F::Context,
}
pub struct WriteCx<'c, F: Flavor> {
  pub ctx: &'c F::Context,
}
pub struct DecodeCx<'c, F: Flavor> {
  pub ctx: &'c F::Context,
  pub budget: usize,
  /// A field was not selected in what was just decoded, at its own level or below it. Each message
  /// leaves its answer here, so the one around it learns it, of a type parameter too.
  pub skipped: bool,
}
impl<'c, F: Flavor> DecodeCx<'c, F> {
  pub fn new(ctx: &'c F::Context, budget: usize) -> Self {
    Self {
      ctx,
      budget,
      skipped: false,
    }
  }
  pub fn charge(&mut self, count: usize, size: usize) -> Result<(), DecodeError> {
    let cost = count.checked_mul(size).ok_or("element memory")?;
    self.budget = self.budget.checked_sub(cost).ok_or("element memory")?;
    Ok(())
  }
}

// --- selectors and markers
pub trait Selector: Clone + Eq + Hash + Debug {
  const ALL: Self;
  const NONE: Self;
  fn is_all(&self) -> bool;
  fn is_none(&self) -> bool;
  fn is_subset_of(&self, wider: &Self) -> bool;
}
impl Selector for bool {
  const ALL: Self = true;
  const NONE: Self = false;
  fn is_all(&self) -> bool {
    *self
  }
  fn is_none(&self) -> bool {
    !*self
  }
  fn is_subset_of(&self, wider: &Self) -> bool {
    !*self || *wider
  }
}

pub(crate) mod sealed {
  pub trait Sealed {}
}
/// What is selected of a field that holds a message: nothing, everything, or a part. With it `ALL`
/// is a constant even where a message contains itself.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Nested<S>(Extent<S>);
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
enum Extent<S> {
  Nothing,
  Everything,
  Part(Box<S>),
}
impl<S: Selector> Nested<S> {
  /// One selection is one value: a part that selects everything is the same as *everything*.
  pub fn new(part: S) -> Self {
    Self(if part.is_none() {
      Extent::Nothing
    } else if part.is_all() {
      Extent::Everything
    } else {
      Extent::Part(Box::new(part))
    })
  }
  /// The selector that the message inside is read through.
  pub fn get(&self) -> Cow<'_, S> {
    match &self.0 {
      Extent::Nothing => Cow::Owned(S::NONE),
      Extent::Everything => Cow::Owned(S::ALL),
      Extent::Part(part) => Cow::Borrowed(&**part),
    }
  }
}
impl<S: Selector> Selector for Nested<S> {
  const ALL: Self = Self(Extent::Everything);
  const NONE: Self = Self(Extent::Nothing);
  fn is_all(&self) -> bool {
    matches!(self.0, Extent::Everything)
  }
  fn is_none(&self) -> bool {
    matches!(self.0, Extent::Nothing)
  }
  fn is_subset_of(&self, wider: &Self) -> bool {
    match (&self.0, &wider.0) {
      (Extent::Nothing, _) | (_, Extent::Everything) => true,
      (Extent::Part(part), Extent::Part(wider)) => part.is_subset_of(wider),
      _ => false,
    }
  }
}

/// A schema type. It is sealed: a user names markers and never writes one.
pub trait Marker: sealed::Sealed {
  type Selector: Selector;
  const NULLABLE: bool = false;
}
/// What a map's key and a set's element may be: every leaf but a float.
pub trait KeyMarker: Marker {}
pub trait Wire<F: Flavor>: Marker {
  /// `None` for an encoding that lives only inside a packed container.
  const WIRE_TYPE: Option<F::WireType>;
  const FIXED: Option<usize> = None;
  const MIN_LEN: usize = 1;
  /// A varint of a signed number is zigzag-coded, and a view that keeps the bytes has to know.
  const ZIGZAG: bool = false;
}

pub struct ScalarMarker<S, W>(PhantomData<(S, W)>);
pub struct StringMarker;
pub struct ObjectMarker<T>(PhantomData<T>);
pub struct NullMarker<M>(PhantomData<M>);
/// How a field is delivered, packed or as a stream, is the field's business and not the marker's.
pub struct ListMarker<M>(PhantomData<M>);
pub struct SetMarker<M>(PhantomData<M>);
pub struct MapMarker<K, V>(PhantomData<(K, V)>);

impl<S, W> sealed::Sealed for ScalarMarker<S, W> {}
impl sealed::Sealed for StringMarker {}
impl<T> sealed::Sealed for ObjectMarker<T> {}
impl<M> sealed::Sealed for NullMarker<M> {}
impl<M> sealed::Sealed for ListMarker<M> {}
impl<M> sealed::Sealed for SetMarker<M> {}
impl<K, V> sealed::Sealed for MapMarker<K, V> {}

impl<S, W> Marker for ScalarMarker<S, W> {
  type Selector = bool;
}
impl Marker for StringMarker {
  type Selector = bool;
}
impl<T: Message> Marker for ObjectMarker<T> {
  type Selector = <T as Selectable>::Selector;
}
impl<M: Marker> Marker for NullMarker<M> {
  type Selector = M::Selector;
  const NULLABLE: bool = true;
}
impl<M: Marker> Marker for ListMarker<M> {
  type Selector = M::Selector;
}
impl<M: Marker> Marker for SetMarker<M> {
  type Selector = bool;
} // all or nothing
impl<K: Marker, V: Marker> Marker for MapMarker<K, V> {
  type Selector = V::Selector;
}

impl<F: Flavor, M: Wire<F>> Wire<F> for NullMarker<M> {
  const WIRE_TYPE: Option<F::WireType> = M::WIRE_TYPE;
  const FIXED: Option<usize> = M::FIXED;
  const MIN_LEN: usize = M::MIN_LEN;
  const ZIGZAG: bool = M::ZIGZAG;
}
impl<F: Flavor, M: Wire<F>> Wire<F> for ListMarker<M> {
  const WIRE_TYPE: Option<F::WireType> = Some(F::LIST);
}
impl<F: Flavor, M: Wire<F>> Wire<F> for SetMarker<M> {
  const WIRE_TYPE: Option<F::WireType> = Some(F::LIST);
}
impl<F: Flavor, K: Wire<F>, V: Wire<F>> Wire<F> for MapMarker<K, V> {
  const WIRE_TYPE: Option<F::WireType> = Some(F::MAP);
}

// --- the other encodings of a schema type
/// The same schema type in another singular encoding. An option asks the marker that a field's type
/// has by itself, so an alias, a newtype and an `Option` all reach it.
#[diagnostic::on_unimplemented(
  message = "`{Self}` has no encoding `{W}` behind an identifier of its own"
)]
pub trait WithWire<W>: Marker {
  type Out: Marker<Selector = Self::Selector>;
}
/// The same inside a packed container.
#[diagnostic::on_unimplemented(
  message = "`{Self}` has no element that `{W}` can encode in a packed container"
)]
pub trait WithPacked<W>: Marker {
  type Out: Marker<Selector = Self::Selector>;
}
/// The short form, for a whole field whose container has one packed integer element.
#[diagnostic::on_unimplemented(
  message = "`{Self}` has no single packed integer element",
  note = "for a map, write `key(..)` or `value(..)`"
)]
pub trait Repacked<W>: Marker {
  type Out: Marker<Selector = Self::Selector>;
}
// A null has one thing inside, and hands each of the three inward. A list and a set hand in what
// stands in a packed container, and nothing else.
impl<W, M: WithWire<W>> WithWire<W> for NullMarker<M> {
  type Out = NullMarker<M::Out>;
}
impl<W, M: WithPacked<W>> WithPacked<W> for NullMarker<M> {
  type Out = NullMarker<M::Out>;
}
impl<W, M: WithPacked<W>> WithPacked<W> for ListMarker<M> {
  type Out = ListMarker<M::Out>;
}
impl<W, M: WithPacked<W>> WithPacked<W> for SetMarker<M> {
  type Out = SetMarker<M::Out>;
}
impl<W, M: WithPacked<W>> Repacked<W> for ListMarker<M> {
  type Out = ListMarker<M::Out>;
}
impl<W, M: WithPacked<W>> Repacked<W> for SetMarker<M> {
  type Out = SetMarker<M::Out>;
}
impl<W, M: Repacked<W>> Repacked<W> for NullMarker<M> {
  type Out = NullMarker<M::Out>;
}

// --- codecs
pub trait Encode<F: Flavor, M: Wire<F>> {
  /// `false` only for `None` under `NullMarker`.
  fn present(&self) -> bool {
    true
  }
  fn encoded_len(&self, cx: &mut SizeCx<'_, F>) -> usize;
  fn encode(&self, out: &mut F::Writer<'_>, cx: &mut WriteCx<'_, F>) -> Result<(), EncodeError>;
}
pub trait PartialEncode<F: Flavor, M: Wire<F>>: Encode<F, M> {
  /// `sel` is never empty: the caller skips an unselected field, identifier included.
  fn partial_encoded_len(&self, sel: &M::Selector, cx: &mut SizeCx<'_, F>) -> usize;
  fn partial_encode(
    &self,
    sel: &M::Selector,
    out: &mut F::Writer<'_>,
    cx: &mut WriteCx<'_, F>,
  ) -> Result<(), EncodeError>;
}
/// Writes a borrowed value back without losing what its shape does not hold. A leaf keeps the
/// defaults.
pub trait Forward<F: Flavor, M: Wire<F>>: Encode<F, M> {
  /// Before anything is sent on: checks what decoding skipped, here and below. A leaf has nothing
  /// to check.
  fn check(&self, _: &F::Context) -> Result<(), EncodeError> {
    Ok(())
  }
  fn forward_len(&self, cx: &mut SizeCx<'_, F>) -> usize {
    self.encoded_len(cx)
  }
  fn forward(&self, out: &mut F::Writer<'_>, cx: &mut WriteCx<'_, F>) -> Result<(), EncodeError> {
    self.encode(out, cx)
  }
}
/// Reads a value. One that borrows keeps what the input lends: then `'de` outlives what is
/// borrowed.
#[diagnostic::on_unimplemented(
  message = "`{Self}` cannot be read as `{M}` under `{F}`",
  note = "a reference is read where the input can lend what it points to: `&str`, and `&[u8]` under the label `bytes`",
  note = "every other reference points to a value that no input holds, so a type with such a field is written and not read"
)]
pub trait Decode<'de, F: Flavor, M: Wire<F>>: Sized {
  /// What a null element becomes. `None` for every type that has no null.
  fn null() -> Option<Self> {
    None
  }
  fn decode(r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<Self, DecodeError>;
}
pub trait PartialDecode<'de, F: Flavor, M: Wire<F>>: Sized {
  fn null() -> Option<Self> {
    None
  }
  fn partial_decode(
    r: &mut F::Reader<'de>,
    sel: &M::Selector,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self, DecodeError>;
}

/// How one element is written: whole, through a selector, or forwarded.
pub trait ItemWriter<F: Flavor, M: Wire<F>, E: ?Sized> {
  fn present(&self, item: &E) -> bool;
  fn len(&self, item: &E, cx: &mut SizeCx<'_, F>) -> usize;
  fn write(
    &self,
    item: &E,
    out: &mut F::Writer<'_>,
    cx: &mut WriteCx<'_, F>,
  ) -> Result<(), EncodeError>;
}
pub struct Whole;
pub struct Select<'s, S>(pub &'s S);
pub struct Forwarded;
impl<F: Flavor, M: Wire<F>, E: Encode<F, M> + ?Sized> ItemWriter<F, M, E> for Whole {
  fn present(&self, item: &E) -> bool {
    item.present()
  }
  fn len(&self, item: &E, cx: &mut SizeCx<'_, F>) -> usize {
    item.encoded_len(cx)
  }
  fn write(
    &self,
    item: &E,
    out: &mut F::Writer<'_>,
    cx: &mut WriteCx<'_, F>,
  ) -> Result<(), EncodeError> {
    item.encode(out, cx)
  }
}
impl<F: Flavor, M: Wire<F>, E: PartialEncode<F, M> + ?Sized> ItemWriter<F, M, E>
  for Select<'_, M::Selector>
{
  fn present(&self, item: &E) -> bool {
    item.present()
  }
  fn len(&self, item: &E, cx: &mut SizeCx<'_, F>) -> usize {
    item.partial_encoded_len(self.0, cx)
  }
  fn write(
    &self,
    item: &E,
    out: &mut F::Writer<'_>,
    cx: &mut WriteCx<'_, F>,
  ) -> Result<(), EncodeError> {
    item.partial_encode(self.0, out, cx)
  }
}
impl<F: Flavor, M: Wire<F>, E: Forward<F, M> + ?Sized> ItemWriter<F, M, E> for Forwarded {
  fn present(&self, item: &E) -> bool {
    item.present()
  }
  fn len(&self, item: &E, cx: &mut SizeCx<'_, F>) -> usize {
    item.forward_len(cx)
  }
  fn write(
    &self,
    item: &E,
    out: &mut F::Writer<'_>,
    cx: &mut WriteCx<'_, F>,
  ) -> Result<(), EncodeError> {
    item.forward(out, cx)
  }
}

// --- who receives decoded elements
pub trait Elements<'de, F: Flavor> {
  /// Called once, before element 0. A text flavor does not know the count.
  fn begin(&mut self, count: Option<usize>, cx: &mut DecodeCx<'_, F>) -> Result<(), DecodeError>;
  fn value(&mut self, r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<(), DecodeError>;
  fn null(&mut self) -> Result<(), DecodeError>;
}
/// A map's keys and values can sit in two columns, so an entry arrives as two calls.
pub trait Entries<'de, F: Flavor> {
  fn begin(&mut self, count: Option<usize>, cx: &mut DecodeCx<'_, F>) -> Result<(), DecodeError>;
  fn key(&mut self, r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<(), DecodeError>;
  fn value(&mut self, r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<(), DecodeError>;
  fn null(&mut self) -> Result<(), DecodeError>;
}

/// The one sink here: `null` and `one` say how an element is made, and `put` where it goes.
pub struct Each<N, D, P> {
  pub size: usize,
  pub null: N,
  pub one: D,
  pub put: P,
}
impl<'de, F, R, N, D, P> Elements<'de, F> for Each<N, D, P>
where
  F: Flavor,
  N: Fn() -> Option<R>,
  D: FnMut(&mut F::Reader<'de>, &mut DecodeCx<'_, F>) -> Result<R, DecodeError>,
  P: Put<R>,
{
  fn begin(&mut self, count: Option<usize>, cx: &mut DecodeCx<'_, F>) -> Result<(), DecodeError> {
    let n = count.unwrap_or(0);
    cx.charge(n, self.size)?;
    self.put.reserve(n);
    Ok(())
  }
  fn value(&mut self, r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<(), DecodeError> {
    let v = (self.one)(r, cx)?;
    self.put.put(v)
  }
  fn null(&mut self) -> Result<(), DecodeError> {
    let v = (self.null)().ok_or("null in a list that has none")?;
    self.put.put(v)
  }
}
pub trait Put<R> {
  fn reserve(&mut self, n: usize);
  fn put(&mut self, item: R) -> Result<(), DecodeError>;
}
/// Into any growable container, through vitrina.
pub struct Push<'o, C>(pub &'o mut C);
impl<C: Sequence> Put<C::Item> for Push<'_, C> {
  fn reserve(&mut self, n: usize) {
    self.0.reserve_exact(n)
  }
  fn put(&mut self, item: C::Item) -> Result<(), DecodeError> {
    self.0.push(item);
    Ok(())
  }
}

pub struct Pairs<K, V, KD, VN, VD, P> {
  pub key: Option<K>,
  pub kd: KD,
  pub vn: VN,
  pub vd: VD,
  pub put: P,
  pub v: PhantomData<fn() -> V>,
}
impl<'de, F, K, V, KD, VN, VD, P> Entries<'de, F> for Pairs<K, V, KD, VN, VD, P>
where
  F: Flavor,
  KD: FnMut(&mut F::Reader<'de>, &mut DecodeCx<'_, F>) -> Result<K, DecodeError>,
  VN: Fn() -> Option<V>,
  VD: FnMut(&mut F::Reader<'de>, &mut DecodeCx<'_, F>) -> Result<V, DecodeError>,
  P: FnMut(K, V) -> Result<(), DecodeError>,
{
  fn begin(&mut self, count: Option<usize>, cx: &mut DecodeCx<'_, F>) -> Result<(), DecodeError> {
    cx.charge(count.unwrap_or(0), size_of::<K>() + size_of::<V>())
  }
  fn key(&mut self, r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<(), DecodeError> {
    self.key = Some((self.kd)(r, cx)?);
    Ok(())
  }
  fn value(&mut self, r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<(), DecodeError> {
    let v = (self.vd)(r, cx)?;
    let k = self.key.take().ok_or("value without a key")?;
    (self.put)(k, v)
  }
  fn null(&mut self) -> Result<(), DecodeError> {
    let v = (self.vn)().ok_or("null in a map that has none")?;
    let k = self.key.take().ok_or("value without a key")?;
    (self.put)(k, v)
  }
}

// --- conversions
pub trait IntoOwnedShape<F: Flavor, T> {
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, F>) -> Result<T, DecodeError>;
}
/// A borrowed list whose elements become `T`. Every owned list container builds itself from it.
pub trait IntoOwnedList<F: Flavor, T> {
  fn len(&self) -> usize;
  fn each_owned(
    &self,
    cx: &mut DecodeCx<'_, F>,
    push: impl FnMut(T) -> Result<(), DecodeError>,
  ) -> Result<(), DecodeError>;
}
impl<F: Flavor, T, R: IntoOwnedShape<F, T>> IntoOwnedList<F, T> for Vec<R> {
  fn len(&self) -> usize {
    Vec::len(self)
  }
  fn each_owned(
    &self,
    cx: &mut DecodeCx<'_, F>,
    mut push: impl FnMut(T) -> Result<(), DecodeError>,
  ) -> Result<(), DecodeError> {
    for r in self {
      push(r.to_owned_shape(cx)?)?
    }
    Ok(())
  }
}
/// How a borrowed list is read: `Vec<R>` collects, and a view of numbers keeps the bytes of a
/// packed list.
pub trait ReadList<'a, F: Flavor, M: Wire<F>, R>: Sized {
  /// The whole list, as one value.
  fn read<N, D>(
    r: &mut F::Reader<'a>,
    null: N,
    one: D,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self, DecodeError>
  where
    N: Fn() -> Option<R>,
    D: FnMut(&mut F::Reader<'a>, &mut DecodeCx<'_, F>) -> Result<R, DecodeError>;
  /// One element of a stream, already read and checked. `all` is the stretch from the field's first
  /// record to this one.
  fn push(
    list: &mut Option<Self>,
    all: F::Record<'a>,
    item: R,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<(), DecodeError>;
  /// One more packed record, where the policy adds it to what came before.
  fn merge(
    list: Self,
    more: Self,
    all: F::Record<'a>,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self, DecodeError>;
}
impl<'a, F: Flavor, M: Wire<F>, R> ReadList<'a, F, M, R> for Vec<R> {
  fn read<N, D>(
    r: &mut F::Reader<'a>,
    null: N,
    one: D,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self, DecodeError>
  where
    N: Fn() -> Option<R>,
    D: FnMut(&mut F::Reader<'a>, &mut DecodeCx<'_, F>) -> Result<R, DecodeError>,
  {
    let mut out = Vec::new();
    F::read_list::<M, _>(
      r,
      &mut Each {
        size: size_of::<R>(),
        null,
        one,
        put: Push(&mut out),
      },
      cx,
    )?;
    Ok(out)
  }
  fn push(
    list: &mut Option<Self>,
    _: F::Record<'a>,
    item: R,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<(), DecodeError> {
    cx.charge(1, size_of::<R>())?;
    list.get_or_insert_with(Vec::new).push(item);
    Ok(())
  }
  fn merge(
    mut list: Self,
    more: Self,
    _: F::Record<'a>,
    _: &mut DecodeCx<'_, F>,
  ) -> Result<Self, DecodeError> {
    list.extend(more);
    Ok(list)
  }
}
/// Shows each element by reference, as often as it is asked: the source of a stream. A view of
/// numbers makes each one on the way, so it has no iterator of references to give.
pub trait EachRef<R: ?Sized> {
  fn each<X>(&self, f: impl FnMut(&R) -> Result<(), X>) -> Result<(), X>;
}
impl<R> EachRef<R> for Vec<R> {
  fn each<X>(&self, f: impl FnMut(&R) -> Result<(), X>) -> Result<(), X> {
    self.iter().try_for_each(f)
  }
}

/// A borrowed message that was changed after it was decoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Edited;
/// Keeps only what `sel` selects. The caller has dropped a field whose sub-selection is empty.
pub trait Keep<S> {
  fn keep(&mut self, sel: &S) -> Result<(), Edited>;
}
/// One field of a partial shape: drops it if its sub-selection is empty, and narrows it otherwise.
pub fn keep_field<S: Selector, V: Keep<S>>(field: &mut Option<V>, sel: &S) -> Result<(), Edited> {
  if sel.is_none() {
    *field = None
  }
  Keep::keep(field, sel)
}
impl<S, R: Keep<S>> Keep<S> for Option<R> {
  fn keep(&mut self, sel: &S) -> Result<(), Edited> {
    match self {
      Some(r) => r.keep(sel),
      None => Ok(()),
    }
  }
}
impl<S, R: Keep<S>> Keep<S> for Box<R> {
  fn keep(&mut self, sel: &S) -> Result<(), Edited> {
    (**self).keep(sel)
  }
}
macro_rules! keep_shared { ($($ptr:ident),*) => {$(
  impl<S, R: Keep<S> + Clone> Keep<S> for $ptr<R> {
    fn keep(&mut self, sel: &S) -> Result<(), Edited> { $ptr::make_mut(self).keep(sel) }
  }
)*} }
keep_shared!(Rc, Arc);
impl<S, R: Keep<S>> Keep<S> for Vec<R> {
  fn keep(&mut self, sel: &S) -> Result<(), Edited> {
    self.iter_mut().try_for_each(|r| Keep::keep(r, sel))
  }
}
/// An entry keeps its key whole.
impl<S, K, V: Keep<S>> Keep<S> for (K, V) {
  fn keep(&mut self, sel: &S) -> Result<(), Edited> {
    self.1.keep(sel)
  }
}
impl<S, K, V: Keep<S>> Keep<S> for BTreeMap<K, V> {
  fn keep(&mut self, sel: &S) -> Result<(), Edited> {
    self.values_mut().try_for_each(|v| Keep::keep(v, sel))
  }
}

// --- the flavor-free facts of a Rust type
pub enum Never {}
pub enum Maybe {}
/// What every type says of itself, a borrow too: what is selected of it, and whether it has a null.
pub trait Selectable {
  type Selector: Selector;
  /// `Maybe` for `Option<T>` and for a pointer or a reference to one, `Never` for the rest.
  type Null;
}
/// The owned shapes of a type: the type itself, the same with some of its fields, and the way from
/// one to the other. They are the same under every flavor. A borrow has none of it, because nothing
/// can be turned back into a borrow.
#[diagnostic::on_unimplemented(
  message = "`{Self}` has no partial form",
  note = "a reference, or a type with a lifetime parameter, has one form, its own. It is written, whole or in part, and read where the input can lend what it holds",
  note = "derive the type with owned fields, and it has a partial form, a borrowed one that reads without a copy, and a lazy one"
)]
pub trait OwnedShape: Selectable + Sized {
  /// The partial shape as an element, its null kept.
  type Partial: Keep<Self::Selector>;
  /// The partial shape at a field, never an `Option`.
  type PartialValue: Keep<Self::Selector>;
  /// What a missing field becomes: `Some(None)` for `Option<T>`, `None` (it is required) for the
  /// rest.
  fn absent() -> Option<Self>;
  fn into_partial(self) -> Self::Partial;
  fn into_partial_value(self) -> Option<Self::PartialValue>;
  fn complete(partial: Self::Partial) -> Result<Self, Incomplete>;
  fn complete_value(partial: Self::PartialValue) -> Result<Self, Incomplete>;
}
pub trait Message: Selectable {
  type Index: Copy + Ord + Hash + Debug + Into<u32>;
  const NAME: &'static str;
  fn selects(sel: &Self::Selector, field: Self::Index) -> bool;
}

// --- sets of bounds, each with one blanket impl
/// Reads from an input of any lifetime, so it keeps nothing of it.
pub trait DecodeOwned<F: Flavor, M: Wire<F>>: for<'de> Decode<'de, F, M> {}
impl<F: Flavor, M: Wire<F>, T: for<'de> Decode<'de, F, M>> DecodeOwned<F, M> for T {}
pub trait PartialCodec<F: Flavor, M: Wire<F>>:
  PartialEncode<F, M> + for<'de> PartialDecode<'de, F, M>
{
}
impl<F: Flavor, M: Wire<F>, T: PartialEncode<F, M> + for<'de> PartialDecode<'de, F, M>>
  PartialCodec<F, M> for T
{
}
/// What a borrowed value can do.
pub trait Borrowed<F: Flavor, M: Wire<F>, T>:
  PartialEncode<F, M> + Forward<F, M> + IntoOwnedShape<F, T>
{
}
impl<F: Flavor, M: Wire<F>, T, R: PartialEncode<F, M> + Forward<F, M> + IntoOwnedShape<F, T>>
  Borrowed<F, M, T> for R
{
}
/// What a borrowed list can do. A list and a set of one element type have the same bytes, so one
/// type serves both.
pub trait BorrowedList<'a, F: Flavor, M: Wire<F>, T, R>:
  PartialEncode<F, ListMarker<M>>
  + Forward<F, ListMarker<M>>
  + PartialEncode<F, SetMarker<M>>
  + Forward<F, SetMarker<M>>
  + IntoOwnedList<F, T>
  + ReadList<'a, F, M, R>
  + EachRef<R>
{
}
impl<'a, F, M, T, R, L> BorrowedList<'a, F, M, T, R> for L
where
  F: Flavor,
  M: Wire<F>,
  L: PartialEncode<F, ListMarker<M>>
    + Forward<F, ListMarker<M>>
    + PartialEncode<F, SetMarker<M>>
    + Forward<F, SetMarker<M>>
    + IntoOwnedList<F, T>
    + ReadList<'a, F, M, R>
    + EachRef<R>,
{
}

/// A shared or borrowed input buffer.
pub trait Chunk: Clone {
  fn buffer(&self) -> &[u8];
  fn segment(&self, range: core::ops::Range<usize>) -> Self;
}
impl Chunk for &[u8] {
  fn buffer(&self) -> &[u8] {
    self
  }
  fn segment(&self, range: core::ops::Range<usize>) -> Self {
    &self[range]
  }
}
/// Where a deferred value stands: behind an identifier of its own, or inside a packed container. A
/// number is written differently in the two, so the handle remembers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
  Single,
  Element,
}
pub trait LazyShape<F: Flavor, T: Shape<F>> {
  /// Whether every field has the form of its type, at every depth. A valid message can still lack a
  /// field: `to_eager` and `to_owned_shape` ask for that.
  fn validate(&mut self, cx: &mut DecodeCx<'_, F>) -> Result<(), DecodeError>;
  fn to_eager<'a>(&'a self, cx: &mut DecodeCx<'_, F>) -> Result<T::Ref<'a>, DecodeError>
  where
    T: 'a;
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, F>) -> Result<T, DecodeError>;
}
/// The same through the selector the handle carries.
pub trait LazyPartialShape<F: Flavor, T: Shape<F>> {
  /// Every field, whether or not it is selected: this is what goes on when the handle is sent on.
  fn validate(&mut self, cx: &mut DecodeCx<'_, F>) -> Result<(), DecodeError>;
  fn to_eager<'a>(&'a self, cx: &mut DecodeCx<'_, F>) -> Result<T::PartialRef<'a>, DecodeError>
  where
    T: 'a;
  fn to_owned_shape(
    &self,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<<T as OwnedShape>::Partial, DecodeError>;
}

// --- a Rust type under one flavor
/// How a flavor writes a type that stands without a label: its schema type, in each of the places
/// where a value can stand. A borrow has it too, so a function that only writes asks for this.
#[diagnostic::on_unimplemented(
  message = "`{Self}` has no encoding of its own under `{F}`",
  note = "a type of another crate is written through a label at its field, such as `as = ..`, or through a newtype"
)]
pub trait Encodable<F: Flavor>:
  Selectable
  + PartialEncode<F, <Self as Encodable<F>>::Element>
  + PartialEncode<F, <Self as Encodable<F>>::Single>
{
  /// The schema type without its null.
  type Value: Wire<F, Selector = <Self as Selectable>::Selector>;
  /// Behind an identifier of its own: at a field, or as one element of a stream. `Value`, or
  /// `NullMarker<Value>` for `Option<T>`: its `present()` says whether there is a record at all.
  type Single: Wire<F, Selector = <Self as Selectable>::Selector>;
  /// Inside a packed container: the packed encoding, and `NullMarker<..>` for `Option<T>`.
  type Element: Wire<F, Selector = <Self as Selectable>::Selector>;
  /// `Some` for a container alone: the wire type of its elements behind an identifier of their own.
  /// Where `Self` fills a type parameter, a reader refuses a record of this type. There is no
  /// default, because a container that forgot this constant would lose such a list in silence.
  const STREAM_ELEMENT: Option<F::WireType>;
}
/// The shapes of a type that borrow from an input, eager and lazy. Every bound that generic code
/// needs for reading is written here, once.
#[diagnostic::on_unimplemented(
  message = "`{Self}` has no borrowed and no lazy form under `{F}`",
  note = "a reference, or a type with a lifetime parameter, has one form, its own. It is written, whole or in part, and read where the input can lend what it holds",
  note = "derive the type with owned fields, and it has a partial form, a borrowed one that reads without a copy, and a lazy one"
)]
pub trait Shape<F: Flavor>:
  OwnedShape<
    Partial: PartialCodec<F, <Self as Encodable<F>>::Element>
               + PartialCodec<F, <Self as Encodable<F>>::Single>,
    PartialValue: PartialCodec<F, <Self as Encodable<F>>::Value>,
  > + Encodable<F>
  + DecodeOwned<F, <Self as Encodable<F>>::Element>
  + DecodeOwned<F, <Self as Encodable<F>>::Single>
{
  type Ref<'a>: Borrowed<F, Self::Element, Self> + Borrowed<F, Self::Single, Self>
  where
    Self: 'a;
  type PartialRef<'a>: Borrowed<F, Self::Element, <Self as OwnedShape>::Partial>
    + Borrowed<F, Self::Single, <Self as OwnedShape>::Partial>
    + Keep<<Self as Selectable>::Selector>
  where
    Self: 'a;
  type PartialRefValue<'a>: Borrowed<F, Self::Value, <Self as OwnedShape>::PartialValue>
    + Keep<<Self as Selectable>::Selector>
  where
    Self: 'a;

  /// How a list of this type borrows: `Vec<Self::Ref<'a>>`, or a view that allocates nothing for a
  /// number.
  type ListRef<'a>: BorrowedList<'a, F, Self::Element, Self, Self::Ref<'a>>
  where
    Self: 'a;
  type NullListRef<'a>: BorrowedList<'a, F, NullMarker<Self::Element>, Option<Self>, Option<Self::Ref<'a>>>
  where
    Self: 'a;
  type PartialListRef<'a>: BorrowedList<'a, F, Self::Element, <Self as OwnedShape>::Partial, Self::PartialRef<'a>>
    + Keep<<Self as Selectable>::Selector>
  where
    Self: 'a;
  type NullPartialListRef<'a>: BorrowedList<
      'a,
      F,
      NullMarker<Self::Element>,
      Option<<Self as OwnedShape>::Partial>,
      Option<Self::PartialRef<'a>>,
    > + Keep<<Self as Selectable>::Selector>
  where
    Self: 'a;

  type Lazy<RB: Chunk>: LazyShape<F, Self>;
  type LazyPartial<RB: Chunk>: LazyPartialShape<F, Self>;

  /// For a missing field and for a null element. `None`: the type has no null.
  fn absent_ref<'a>() -> Option<Self::Ref<'a>>
  where
    Self: 'a;
  fn absent_partial_ref<'a>() -> Option<Self::PartialRef<'a>>
  where
    Self: 'a;
  /// One value of `Single`, of `Element`.
  fn decode_ref<'a>(
    r: &mut F::Reader<'a>,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self::Ref<'a>, DecodeError>
  where
    Self: 'a;
  fn decode_ref_element<'a>(
    r: &mut F::Reader<'a>,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self::Ref<'a>, DecodeError>
  where
    Self: 'a;
  /// One value of `Value`, for a field; of `Single`, for a stream; of `Element`.
  fn decode_partial_ref<'a>(
    r: &mut F::Reader<'a>,
    sel: &<Self as Selectable>::Selector,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self::PartialRefValue<'a>, DecodeError>
  where
    Self: 'a;
  fn decode_partial_ref_single<'a>(
    r: &mut F::Reader<'a>,
    sel: &<Self as Selectable>::Selector,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self::PartialRef<'a>, DecodeError>
  where
    Self: 'a;
  fn decode_partial_ref_element<'a>(
    r: &mut F::Reader<'a>,
    sel: &<Self as Selectable>::Selector,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<Self::PartialRef<'a>, DecodeError>
  where
    Self: 'a;
  /// Reads one value that is not null, as it is written at `place`, and keeps nothing. It asks
  /// whether the bytes have the form of this type, at every depth, and nothing else. Whether a
  /// message is complete is not its question, and neither is a field that comes twice.
  ///
  /// There is no default: a type that read itself with its own decoder here would ask for
  /// completeness.
  fn check_form(
    r: &mut F::Reader<'_>,
    place: Place,
    cx: &mut DecodeCx<'_, F>,
  ) -> Result<(), DecodeError>;
  /// `bytes` holds one value that is not null, as it is written at `place`. The walk of one level
  /// finds framing errors, and what is left of the budget goes with the handle.
  fn lazy<RB: Chunk>(
    bytes: RB,
    place: Place,
    cx: &DecodeCx<'_, F>,
  ) -> Result<Self::Lazy<RB>, DecodeError>;
  fn lazy_partial<RB: Chunk>(
    bytes: RB,
    place: Place,
    sel: <Self as Selectable>::Selector,
    cx: &DecodeCx<'_, F>,
  ) -> Result<Self::LazyPartial<RB>, DecodeError>;
}

/// The sink that keeps nothing: each element of a list of `T`, or each entry of a map of `(K, V)`,
/// is read by its own type and let go.
pub struct Discard<T>(PhantomData<fn() -> T>);
impl<T> Discard<T> {
  pub const fn new() -> Self {
    Self(PhantomData)
  }
}
impl<'de, F: Flavor, T: Shape<F>> Elements<'de, F> for Discard<T> {
  fn begin(&mut self, _: Option<usize>, _: &mut DecodeCx<'_, F>) -> Result<(), DecodeError> {
    Ok(())
  }
  fn value(&mut self, r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<(), DecodeError> {
    T::check_form(r, Place::Element, cx)
  }
  fn null(&mut self) -> Result<(), DecodeError> {
    nullable::<F, <T as Encodable<F>>::Element>()
  }
}
impl<'de, F: Flavor, K: Shape<F>, V: Shape<F>> Entries<'de, F> for Discard<(K, V)> {
  fn begin(&mut self, _: Option<usize>, _: &mut DecodeCx<'_, F>) -> Result<(), DecodeError> {
    Ok(())
  }
  fn key(&mut self, r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<(), DecodeError> {
    K::check_form(r, Place::Element, cx)
  }
  fn value(&mut self, r: &mut F::Reader<'de>, cx: &mut DecodeCx<'_, F>) -> Result<(), DecodeError> {
    V::check_form(r, Place::Element, cx)
  }
  fn null(&mut self) -> Result<(), DecodeError> {
    nullable::<F, <V as Encodable<F>>::Element>()
  }
}
/// A null where `M` stands.
pub fn nullable<F: Flavor, M: Wire<F>>() -> Result<(), DecodeError> {
  if M::NULLABLE {
    Ok(())
  } else {
    Err("null element")
  }
}

/// A type argument in a tree's scope `S`, a borrow too: `T!` differs from `T` in its null alone.
pub trait Arg<S>:
  Selectable
  + Nullness<S, NonNull: Selectable<Selector = <Self as Selectable>::Selector, Null = Never>>
{
}
impl<S, T> Arg<S> for T
where
  T: Selectable + Nullness<S>,
  <T as Nullness<S>>::NonNull: Selectable<Selector = <T as Selectable>::Selector, Null = Never>,
{
}
/// One that owns what it holds, so there is a partial shape. `T!` has the same partial value.
pub trait OwnedArg<S>:
  Arg<S>
  + OwnedShape
  + Nullness<S, NonNull: OwnedShape<PartialValue = <Self as OwnedShape>::PartialValue>>
{
}
impl<S, T> OwnedArg<S> for T
where
  T: Arg<S> + OwnedShape + Nullness<S>,
  <T as Nullness<S>>::NonNull: OwnedShape<PartialValue = <T as OwnedShape>::PartialValue>,
{
}
/// One that a flavor can write. `T!` has no null, so its `Single` is its `Value`.
pub trait EncodeParam<S, F: Flavor>:
  Arg<S>
  + Encodable<F>
  + Nullness<
    S,
    NonNull: Encodable<
      F,
      Value = <Self as Encodable<F>>::Value,
      Single = <Self as Encodable<F>>::Value,
    >,
  >
{
}
impl<S, F, T> EncodeParam<S, F> for T
where
  F: Flavor,
  T: Arg<S> + Encodable<F> + Nullness<S>,
  <T as Nullness<S>>::NonNull:
    Encodable<F, Value = <T as Encodable<F>>::Value, Single = <T as Encodable<F>>::Value>,
{
}
/// One that has every shape there.
pub trait Param<S, F: Flavor>:
  OwnedArg<S> + EncodeParam<S, F> + Shape<F> + Nullness<S, NonNull: Shape<F>>
{
}
impl<S, F, T> Param<S, F> for T
where
  F: Flavor,
  T: OwnedArg<S> + EncodeParam<S, F> + Shape<F> + Nullness<S>,
  <T as Nullness<S>>::NonNull: Shape<F>,
{
}
