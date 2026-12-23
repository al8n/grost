//! What the generator writes for a field with an option. It asks the marker of the field's own type
//! for the other encoding, so an alias, a newtype, a proxy and an `Option` all reach it.
use clock::Timestamp;
use ids::UserId;
use traits::{foreign::*, grost::*, groto::*, numbers::Numbers};

pub type Id = u64;
pub type Ids = Vec<u64>;

/// `as = UnixMillis`: the type of this crate that speaks for `Timestamp`, whose own crate has never
/// heard of these traits.
pub struct UnixMillis;
impl Proxy for UnixMillis {
  type For = Timestamp;
  type Repr = i64;
  fn to_repr(value: &Timestamp) -> i64 {
    value.as_millis()
  }
  fn from_repr(repr: i64) -> Result<Timestamp, Rejected> {
    Ok(Timestamp::from_millis(repr))
  }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Options {
  /// `tag = 1, wire = fixed64`
  pub a: Id,
  /// `tag = 2, wire = fixed64`
  pub b: UserId,
  /// `tag = 3, list(packed = varint)`
  pub c: Vec<Id>,
  /// `tag = 4, packed = varint`
  pub d: Ids,
  /// `tag = 5, wire = fixed64`
  pub e: Option<u64>,
  /// `tag = 6, as = UnixMillis, wire = fixed64`
  pub f: Timestamp,
  /// `tag = 7, list(list(as = UnixMillis))`
  pub g: Vec<Vec<Timestamp>>,
  /// `tag = 8, list(packed = varint)`
  pub h: Vec<UserId>,
}
/// An option changes the marker and no Rust type: each field borrows as it does without one. Behind
/// `as` a field borrows as the proxy's `Repr` does.
#[derive(Clone, Debug)]
pub struct OptionsRef<'a> {
  pub a: <Id as Shape<Groto>>::Ref<'a>,
  pub b: UserId,
  pub c: <Vec<Id> as Shape<Groto>>::Ref<'a>,
  pub d: <Ids as Shape<Groto>>::Ref<'a>,
  pub e: <Option<u64> as Shape<Groto>>::Ref<'a>,
  pub f: i64,
  pub g: Vec<Numbers<'a, i64>>,
  pub h: Numbers<'a, UserId>,
}

// One private alias for each projection, so that a wrong option is reported once.
type AMarker = <<Id as Encodable<Groto>>::Single as WithWire<Fixed64>>::Out;
type BMarker = <<UserId as Encodable<Groto>>::Single as WithWire<Fixed64>>::Out;
type CMarker = ListMarker<<<Id as Encodable<Groto>>::Element as WithPacked<Varint>>::Out>;
type DMarker = <<Ids as Encodable<Groto>>::Single as Repacked<Varint>>::Out;
type EMarker = <<Option<u64> as Encodable<Groto>>::Single as WithWire<Fixed64>>::Out;
type FMarker =
  <<<UnixMillis as Proxy>::Repr as Encodable<Groto>>::Single as WithWire<Fixed64>>::Out;
type GItem = <<UnixMillis as Proxy>::Repr as Encodable<Groto>>::Element;
type GMarker = ListMarker<ListMarker<GItem>>;
type HMarker = ListMarker<<<UserId as Encodable<Groto>>::Element as WithPacked<Varint>>::Out>;

// A concrete message knows each identifier whole. An encoding that no field can have fails here,
// when the message is compiled.
const A: WireType = <AMarker as Wire<Groto>>::WIRE_TYPE.unwrap();
const B: WireType = <BMarker as Wire<Groto>>::WIRE_TYPE.unwrap();
const C: WireType = <CMarker as Wire<Groto>>::WIRE_TYPE.unwrap();
const D: WireType = <DMarker as Wire<Groto>>::WIRE_TYPE.unwrap();
const E: WireType = <EMarker as Wire<Groto>>::WIRE_TYPE.unwrap();
const F: WireType = <FMarker as Wire<Groto>>::WIRE_TYPE.unwrap();
const G: WireType = <GMarker as Wire<Groto>>::WIRE_TYPE.unwrap();
const H: WireType = <HMarker as Wire<Groto>>::WIRE_TYPE.unwrap();

type Millis = Via<UnixMillis, Timestamp>;
/// The writers of `g`, nested as its label is.
const ROWS: ListOf<ListOf<ViaItem<UnixMillis>>> = ListOf(ListOf(ViaItem::new()));
/// The reader of `g`: two calls of one function, nested in the same way.
fn read_rows(
  r: &mut Reader<'_>,
  cx: &mut DecodeCx<'_, Groto>,
) -> Result<Vec<Vec<Timestamp>>, DecodeError> {
  let mut rows = Vec::new();
  let mut sink = Each {
    size: size_of::<Vec<Timestamp>>(),
    null: || None,
    one: read_row,
    put: Push(&mut rows),
  };
  Groto::read_list::<ListMarker<GItem>, _>(r, &mut sink, cx)?;
  Ok(rows)
}
fn read_row(
  r: &mut Reader<'_>,
  cx: &mut DecodeCx<'_, Groto>,
) -> Result<Vec<Timestamp>, DecodeError> {
  let mut row = Vec::new();
  let mut sink = Each {
    size: size_of::<Timestamp>(),
    null: || None,
    one: read_millis,
    put: Push(&mut row),
  };
  Groto::read_list::<GItem, _>(r, &mut sink, cx)?;
  Ok(row)
}
fn read_millis(r: &mut Reader<'_>, cx: &mut DecodeCx<'_, Groto>) -> Result<Timestamp, DecodeError> {
  <Millis as Decode<'_, Groto, GItem>>::decode(r, cx).map(Via::into_inner)
}

impl Options {
  pub fn body(&self, ctx: &Context) -> Result<Vec<u8>, EncodeError> {
    let mut out = Vec::new();
    let (b, cx) = (&mut out, &mut WriteCx::<Groto> { ctx });
    put_field::<AMarker, _>(b, 1, Some(&self.a), &Whole, cx)?;
    put_field::<BMarker, _>(b, 2, Some(&self.b), &Whole, cx)?;
    put_field::<CMarker, _>(b, 3, Some(&self.c), &Whole, cx)?;
    put_field::<DMarker, _>(b, 4, Some(&self.d), &Whole, cx)?;
    put_field::<EMarker, _>(b, 5, Some(&self.e), &Whole, cx)?;
    put_field::<FMarker, _>(b, 6, Some(Millis::new(&self.f)), &Whole, cx)?;
    put_field::<GMarker, _>(b, 7, Some(&self.g), &ROWS, cx)?;
    put_field::<HMarker, _>(b, 8, Some(&self.h), &Whole, cx)?;
    Ok(out)
  }
  /// The lists take their packed form alone here. `Page` has both.
  pub fn decode(body: &[u8], ctx: &Context) -> Result<Self, DecodeError> {
    let (r, cx) = (
      &mut Reader::new(body),
      &mut DecodeCx::<Groto>::new(ctx, 1 << 20),
    );
    let (mut a, mut b, mut c, mut d) = (None, None, None, None);
    let (mut e, mut f, mut g, mut h) = (None, None, None, None);
    while let Some(key) = r.key()? {
      match (key.tag, key.wire) {
        (1, A) => a = Some(<Id as Decode<'_, Groto, AMarker>>::decode(r, cx)?),
        (2, B) => b = Some(<UserId as Decode<'_, Groto, BMarker>>::decode(r, cx)?),
        (3, C) => c = Some(<Vec<Id> as Decode<'_, Groto, CMarker>>::decode(r, cx)?),
        (4, D) => d = Some(<Ids as Decode<'_, Groto, DMarker>>::decode(r, cx)?),
        (5, E) => e = <Option<u64> as Decode<'_, Groto, EMarker>>::decode(r, cx)?,
        (6, F) => f = Some(<Millis as Decode<'_, Groto, FMarker>>::decode(r, cx)?.into_inner()),
        (7, G) => g = Some(read_rows(r, cx)?),
        (8, H) => h = Some(<Vec<UserId> as Decode<'_, Groto, HMarker>>::decode(r, cx)?),
        _ => r.skip(key)?,
      }
    }
    Ok(Self {
      a: a.ok_or("Options.a")?,
      b: b.ok_or("Options.b")?,
      c: c.ok_or("Options.c")?,
      d: d.ok_or("Options.d")?,
      e,
      f: f.ok_or("Options.f")?,
      g: g.ok_or("Options.g")?,
      h: h.ok_or("Options.h")?,
    })
  }
}
impl<'a> OptionsRef<'a> {
  pub fn body(&self, ctx: &Context) -> Result<Vec<u8>, EncodeError> {
    let mut out = Vec::new();
    let (b, cx) = (&mut out, &mut WriteCx::<Groto> { ctx });
    put_field::<AMarker, _>(b, 1, Some(&self.a), &Whole, cx)?;
    put_field::<BMarker, _>(b, 2, Some(&self.b), &Whole, cx)?;
    put_field::<CMarker, _>(b, 3, Some(&self.c), &Whole, cx)?;
    put_field::<DMarker, _>(b, 4, Some(&self.d), &Whole, cx)?;
    put_field::<EMarker, _>(b, 5, Some(&self.e), &Whole, cx)?;
    put_field::<FMarker, _>(b, 6, Some(&self.f), &Whole, cx)?;
    put_field::<GMarker, _>(b, 7, Some(&self.g), &Whole, cx)?;
    put_field::<HMarker, _>(b, 8, Some(&self.h), &Whole, cx)?;
    Ok(out)
  }
  /// `Shape` reads a type under the type's own markers. So a field with an option asks the borrowed
  /// type for its codec under the other one.
  pub fn decode(body: &'a [u8], ctx: &Context) -> Result<Self, DecodeError> {
    let (r, cx) = (
      &mut Reader::new(body),
      &mut DecodeCx::<Groto>::new(ctx, 1 << 20),
    );
    let (mut a, mut b, mut c, mut d) = (None, None, None, None);
    let (mut e, mut f, mut g, mut h) = (None, None, None, None);
    while let Some(key) = r.key()? {
      match (key.tag, key.wire) {
        (1, A) => a = Some(<u64 as Decode<'a, Groto, AMarker>>::decode(r, cx)?),
        (2, B) => b = Some(<UserId as Decode<'a, Groto, BMarker>>::decode(r, cx)?),
        (3, C) => {
          c = Some(<Numbers<'a, u64> as Decode<'a, Groto, CMarker>>::decode(
            r, cx,
          )?)
        }
        (4, D) => {
          d = Some(<Numbers<'a, u64> as Decode<'a, Groto, DMarker>>::decode(
            r, cx,
          )?)
        }
        (5, E) => e = <Option<u64> as Decode<'a, Groto, EMarker>>::decode(r, cx)?,
        (6, F) => f = Some(<i64 as Decode<'a, Groto, FMarker>>::decode(r, cx)?),
        (7, G) => g = Some(<Vec<Vec<i64>> as Shape<Groto>>::decode_ref(r, cx)?),
        (8, H) => {
          h = Some(<Numbers<'a, UserId> as Decode<'a, Groto, HMarker>>::decode(
            r, cx,
          )?)
        }
        _ => r.skip(key)?,
      }
    }
    Ok(Self {
      a: a.ok_or("Options.a")?,
      b: b.ok_or("Options.b")?,
      c: c.ok_or("Options.c")?,
      d: d.ok_or("Options.d")?,
      e,
      f: f.ok_or("Options.f")?,
      g: g.ok_or("Options.g")?,
      h: h.ok_or("Options.h")?,
    })
  }
}
impl IntoOwnedShape<Groto, Options> for OptionsRef<'_> {
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto>) -> Result<Options, DecodeError> {
    let mut g = Vec::new();
    for row in &self.g {
      let row: Result<Vec<_>, _> = row.iter().map(UnixMillis::from_repr).collect();
      g.push(row?);
    }
    Ok(Options {
      a: self.a,
      b: self.b,
      c: <Numbers<'_, u64> as IntoOwnedShape<Groto, Vec<Id>>>::to_owned_shape(&self.c, cx)?,
      d: <Numbers<'_, u64> as IntoOwnedShape<Groto, Ids>>::to_owned_shape(&self.d, cx)?,
      e: self.e,
      f: UnixMillis::from_repr(self.f)?,
      g,
      h: <Numbers<'_, UserId> as IntoOwnedShape<Groto, Vec<UserId>>>::to_owned_shape(&self.h, cx)?,
    })
  }
}
