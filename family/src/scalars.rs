//! ```text
//! type Scalars {
//!   small: u8 = 1        signed: i32! = 2    long: i64 = 3      wide: u128 = 4      half: f32 = 5
//!   real: f64! = 6       letter: char = 7    color: Color! = 8  shade: Shade = 9    blob: bytes! = 10
//!   id: fixed128! = 11   digest: fixed256 = 12
//!   stamp: u64! = 16     # wire = fixed64
//!   steps: [i32!] = 17   # packed = varint
//!   reserved: 13
//! }
//! enum Color { 0  1  2  3  300 }    # closed, its numbers are `u32`
//! enum Shade { 0  1  … }            # open, its numbers are `i8`
//! ```

use grost_proto::{
  context::DecodeCx,
  enumeration::Enum,
  error::{CompleteError, DecodeError, Edited, Incomplete},
  groto::{
    DecodeBody, Groto, Key, Meta, PartialDecodeBody, Pass, Reader, SingleOf, ValueOf, Whole,
    WriteFields,
    encoding::{Fixed64, Fixed128, Fixed256, Varint},
    field::{Form, Head, finish_field, finish_field_ref, null_element, read_fields},
    stream::StreamIds,
  },
  limits::Budget,
  marker::{BytesMarker, ListMarker, Marker, NullMarker, ScalarMarker},
  narrow::{complete_field, keep_field, keep_leaf},
  numbers::Numbers,
  shape::{Complete, IntoOwnedShape, Keep, Message, Never, OwnedShape, Selectable, ascending},
};
use packvec::Bytes;

/// A colour. It is closed: a number that it does not list is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Color {
  /// The number 0.
  Red,
  /// The number 1.
  Green,
  /// The number 2.
  Blue,
  /// The number 3.
  Black,
  /// The number 300.
  Far,
}

impl Enum for Color {
  type Repr = u32;

  const NAME: &'static str = "Color";

  fn number(self) -> u32 {
    match self {
      Self::Red => 0,
      Self::Green => 1,
      Self::Blue => 2,
      Self::Black => 3,
      Self::Far => 300,
    }
  }

  fn from_number(number: u32) -> Option<Self> {
    match number {
      0 => Some(Self::Red),
      1 => Some(Self::Green),
      2 => Some(Self::Blue),
      3 => Some(Self::Black),
      300 => Some(Self::Far),
      _ => None,
    }
  }
}

grost_proto::enum_leaf!(Color: Groto);

/// A shade. It is open: it keeps every number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shade {
  /// The number 0.
  A,
  /// The number 1.
  B,
  /// A number that this version has no name for.
  Unknown(i8),
}

impl Enum for Shade {
  type Repr = i8;

  const NAME: &'static str = "Shade";

  fn number(self) -> i8 {
    match self {
      Self::A => 0,
      Self::B => 1,
      Self::Unknown(number) => number,
    }
  }

  fn from_number(number: i8) -> Option<Self> {
    Some(match number {
      0 => Self::A,
      1 => Self::B,
      other => Self::Unknown(other),
    })
  }
}

grost_proto::enum_leaf!(Shade: Groto);

/// One field for each kind of leaf.
#[derive(Debug, Clone, PartialEq)]
pub struct Scalars {
  /// A small number.
  pub small: Option<u8>,
  /// A number with a sign.
  pub signed: i32,
  /// A long one.
  pub long: Option<i64>,
  /// A wide one.
  pub wide: Option<u128>,
  /// A float of 32 bits.
  pub half: Option<f32>,
  /// A float of 64 bits.
  pub real: f64,
  /// A letter.
  pub letter: Option<char>,
  /// A colour of a closed enum.
  pub color: Color,
  /// A shade of an open one.
  pub shade: Option<Shade>,
  /// Bytes.
  pub blob: Bytes,
  /// An opaque value of 16 bytes.
  pub id: [u8; 16],
  /// One of 32 bytes.
  pub digest: Option<[u8; 32]>,
  /// A number in 8 bytes.
  pub stamp: u64,
  /// Numbers, each a varint.
  pub steps: Option<Vec<i32>>,
}

/// A part of a [`Scalars`]. A field is `None` where it was not wanted, and where it was not there.
#[derive(Debug, Clone, PartialEq)]
pub struct PartialScalars {
  /// A small number.
  pub small: Option<u8>,
  /// A number with a sign.
  pub signed: Option<i32>,
  /// A long one.
  pub long: Option<i64>,
  /// A wide one.
  pub wide: Option<u128>,
  /// A float of 32 bits.
  pub half: Option<f32>,
  /// A float of 64 bits.
  pub real: Option<f64>,
  /// A letter.
  pub letter: Option<char>,
  /// A colour of a closed enum.
  pub color: Option<Color>,
  /// A shade of an open one.
  pub shade: Option<Shade>,
  /// Bytes.
  pub blob: Option<Bytes>,
  /// An opaque value of 16 bytes.
  pub id: Option<[u8; 16]>,
  /// One of 32 bytes.
  pub digest: Option<[u8; 32]>,
  /// A number in 8 bytes.
  pub stamp: Option<u64>,
  /// Numbers, each a varint.
  pub steps: Option<Vec<i32>>,
}

/// A [`Scalars`] that borrows from its input.
pub struct ScalarsRef<'a> {
  small: Option<u8>,
  signed: i32,
  long: Option<i64>,
  wide: Option<u128>,
  half: Option<f32>,
  real: f64,
  letter: Option<char>,
  color: Color,
  shade: Option<Shade>,
  blob: &'a [u8],
  id: [u8; 16],
  digest: Option<[u8; 32]>,
  stamp: u64,
  steps: Option<Numbers<'a, i32>>,
  __meta: Meta<'a>,
}

/// A part of a [`Scalars`] that borrows from its input.
pub struct PartialScalarsRef<'a> {
  small: Option<u8>,
  signed: Option<i32>,
  long: Option<i64>,
  wide: Option<u128>,
  half: Option<f32>,
  real: Option<f64>,
  letter: Option<char>,
  color: Option<Color>,
  shade: Option<Shade>,
  blob: Option<&'a [u8]>,
  id: Option<[u8; 16]>,
  digest: Option<[u8; 32]>,
  stamp: Option<u64>,
  steps: Option<Numbers<'a, i32>>,
  __meta: Meta<'a>,
}

grost_proto::borrowed_shape! {
  ['a] ScalarsRef<'a> as "ScalarsRef" {
    /// A small number.
    small -> Option<u8> = copy,
    /// A number with a sign.
    signed -> i32 = copy,
    /// A long one.
    long -> Option<i64> = copy,
    /// A wide one.
    wide -> Option<u128> = copy,
    /// A float of 32 bits.
    half -> Option<f32> = copy,
    /// A float of 64 bits.
    real -> f64 = copy,
    /// A letter.
    letter -> Option<char> = copy,
    /// A colour of a closed enum.
    color -> Color = copy,
    /// A shade of an open one.
    shade -> Option<Shade> = copy,
    /// Bytes.
    blob -> &'a [u8] = copy,
    /// An opaque value of 16 bytes.
    id -> [u8; 16] = copy,
    /// One of 32 bytes.
    digest -> Option<[u8; 32]> = copy,
    /// A number in 8 bytes.
    stamp -> u64 = copy,
    /// Numbers, each a varint.
    steps -> Option<&Numbers<'a, i32>> = as_ref,
  }
}

grost_proto::borrowed_shape! {
  ['a] PartialScalarsRef<'a> as "PartialScalarsRef" {
    /// A small number. `None` where it was not wanted, and where it was not there.
    small -> Option<u8> = copy,
    /// A number with a sign. `None` where it was not wanted, and where it was not there.
    signed -> Option<i32> = copy,
    /// A long one. `None` where it was not wanted, and where it was not there.
    long -> Option<i64> = copy,
    /// A wide one. `None` where it was not wanted, and where it was not there.
    wide -> Option<u128> = copy,
    /// A float of 32 bits. `None` where it was not wanted, and where it was not there.
    half -> Option<f32> = copy,
    /// A float of 64 bits. `None` where it was not wanted, and where it was not there.
    real -> Option<f64> = copy,
    /// A letter. `None` where it was not wanted, and where it was not there.
    letter -> Option<char> = copy,
    /// A colour of a closed enum. `None` where it was not wanted, and where it was not there.
    color -> Option<Color> = copy,
    /// A shade of an open one. `None` where it was not wanted, and where it was not there.
    shade -> Option<Shade> = copy,
    /// Bytes. `None` where it was not wanted, and where it was not there.
    blob -> Option<&'a [u8]> = copy,
    /// An opaque value of 16 bytes. `None` where it was not wanted, and where it was not there.
    id -> Option<[u8; 16]> = copy,
    /// One of 32 bytes. `None` where it was not wanted, and where it was not there.
    digest -> Option<[u8; 32]> = copy,
    /// A number in 8 bytes. `None` where it was not wanted, and where it was not there.
    stamp -> Option<u64> = copy,
    /// Numbers, each a varint. `None` where it was not wanted, and where it was not there.
    steps -> Option<&Numbers<'a, i32>> = as_ref,
  }
}

grost_proto::message_selector! {
  /// What is wanted of a [`Scalars`].
  tagged pub ScalarsSelector [] ScalarsIndex 2 {
    small want_small set_small: <Option<u8> as Selectable>::Selector = Small 0,
    signed want_signed set_signed: <i32 as Selectable>::Selector = Signed 1,
    long want_long set_long: <Option<i64> as Selectable>::Selector = Long 2,
    wide want_wide set_wide: <Option<u128> as Selectable>::Selector = Wide 3,
    half want_half set_half: <Option<f32> as Selectable>::Selector = Half 4,
    real want_real set_real: <f64 as Selectable>::Selector = Real 5,
    letter want_letter set_letter: <Option<char> as Selectable>::Selector = Letter 6,
    color want_color set_color: <Color as Selectable>::Selector = Color 7,
    shade want_shade set_shade: <Option<Shade> as Selectable>::Selector = Shade 8,
    blob want_blob set_blob: <BytesMarker as Marker>::Selector = Blob 9,
    id want_id set_id: <ScalarMarker<[u8; 16], Fixed128> as Marker>::Selector = Id 10,
    digest want_digest set_digest: <ScalarMarker<[u8; 32], Fixed256> as Marker>::Selector = Digest 11,
    stamp want_stamp set_stamp: <ScalarMarker<u64, Fixed64> as Marker>::Selector = Stamp 13,
    steps want_steps set_steps: <ListMarker<ScalarMarker<i32, Varint>> as Marker>::Selector = Steps 14,
  }
}

impl Selectable for Scalars {
  type Selector = ScalarsSelector;
  type Null = Never;
}

impl Message for Scalars {
  type Index = ScalarsIndex;
  const NAME: &'static str = "Scalars";
  const TAGS: &'static [u32] = ascending(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 16, 17]);

  fn selects(sel: &Self::Selector, field: ScalarsIndex) -> bool {
    sel.contains(field)
  }
}

impl OwnedShape for Scalars {
  type Partial = PartialScalars;
  type PartialValue = PartialScalars;
}

impl Complete for Scalars {
  fn into_partial(self, budget: &mut Budget) -> Result<Self::Partial, CompleteError> {
    Ok(PartialScalars {
      small: Complete::into_partial_value(self.small, budget)?,
      signed: Complete::into_partial_value(self.signed, budget)?,
      long: Complete::into_partial_value(self.long, budget)?,
      wide: Complete::into_partial_value(self.wide, budget)?,
      half: Complete::into_partial_value(self.half, budget)?,
      real: Complete::into_partial_value(self.real, budget)?,
      letter: Complete::into_partial_value(self.letter, budget)?,
      color: Complete::into_partial_value(self.color, budget)?,
      shade: Complete::into_partial_value(self.shade, budget)?,
      blob: Some(self.blob),
      id: Some(self.id),
      digest: self.digest,
      stamp: Some(self.stamp),
      steps: self.steps,
    })
  }

  fn into_partial_value(
    self,
    budget: &mut Budget,
  ) -> Result<Option<Self::PartialValue>, CompleteError> {
    Complete::into_partial(self, budget).map(Some)
  }

  fn complete(partial: Self::Partial, budget: &mut Budget) -> Result<Self, CompleteError> {
    Ok(Self {
      small: complete_field::<Option<u8>, _>(partial.small, "Scalars.small", budget)?,
      signed: complete_field::<i32, _>(partial.signed, "Scalars.signed", budget)?,
      long: complete_field::<Option<i64>, _>(partial.long, "Scalars.long", budget)?,
      wide: complete_field::<Option<u128>, _>(partial.wide, "Scalars.wide", budget)?,
      half: complete_field::<Option<f32>, _>(partial.half, "Scalars.half", budget)?,
      real: complete_field::<f64, _>(partial.real, "Scalars.real", budget)?,
      letter: complete_field::<Option<char>, _>(partial.letter, "Scalars.letter", budget)?,
      color: complete_field::<Color, _>(partial.color, "Scalars.color", budget)?,
      shade: complete_field::<Option<Shade>, _>(partial.shade, "Scalars.shade", budget)?,
      blob: partial.blob.ok_or(Incomplete::new("Scalars.blob"))?,
      id: partial.id.ok_or(Incomplete::new("Scalars.id"))?,
      digest: partial.digest,
      stamp: partial.stamp.ok_or(Incomplete::new("Scalars.stamp"))?,
      steps: partial.steps,
    })
  }

  fn complete_value(
    partial: Self::PartialValue,
    budget: &mut Budget,
  ) -> Result<Self, CompleteError> {
    Self::complete(partial, budget)
  }
}

grost_proto::message_parts! {
  [] Scalars, PartialScalars {
    small, signed, long, wide, half, real, letter, color, shade, blob, id, digest, stamp,
    steps,
  }
}

impl Keep<ScalarsSelector> for PartialScalars {
  #[deny(unused_variables)]
  fn keep(&mut self, sel: &ScalarsSelector) -> Result<(), Edited> {
    let Self {
      small,
      signed,
      long,
      wide,
      half,
      real,
      letter,
      color,
      shade,
      blob,
      id,
      digest,
      stamp,
      steps,
    } = self;
    keep_field(small, sel.want_small())?;
    keep_field(signed, sel.want_signed())?;
    keep_field(long, sel.want_long())?;
    keep_field(wide, sel.want_wide())?;
    keep_field(half, sel.want_half())?;
    keep_field(real, sel.want_real())?;
    keep_field(letter, sel.want_letter())?;
    keep_field(color, sel.want_color())?;
    keep_field(shade, sel.want_shade())?;
    keep_leaf(blob, sel.want_blob());
    keep_leaf(id, sel.want_id());
    keep_leaf(digest, sel.want_digest());
    keep_leaf(stamp, sel.want_stamp());
    keep_leaf(steps, sel.want_steps());
    Ok(())
  }
}

impl Keep<ScalarsSelector> for PartialScalarsRef<'_> {
  #[deny(unused_variables)]
  fn keep(&mut self, sel: &ScalarsSelector) -> Result<(), Edited> {
    let Self {
      small,
      signed,
      long,
      wide,
      half,
      real,
      letter,
      color,
      shade,
      blob,
      id,
      digest,
      stamp,
      steps,
      __meta: _,
    } = self;
    keep_field(small, sel.want_small())?;
    keep_field(signed, sel.want_signed())?;
    keep_field(long, sel.want_long())?;
    keep_field(wide, sel.want_wide())?;
    keep_field(half, sel.want_half())?;
    keep_field(real, sel.want_real())?;
    keep_field(letter, sel.want_letter())?;
    keep_field(color, sel.want_color())?;
    keep_field(shade, sel.want_shade())?;
    keep_leaf(blob, sel.want_blob());
    keep_leaf(id, sel.want_id());
    keep_leaf(digest, sel.want_digest());
    keep_leaf(stamp, sel.want_stamp());
    keep_leaf(steps, sel.want_steps());
    Ok(())
  }
}

const SMALL: Head = Head::field::<SingleOf<Option<u8>>>(1);
const SIGNED: Head = Head::field::<SingleOf<i32>>(2);
const LONG: Head = Head::field::<SingleOf<Option<i64>>>(3);
const WIDE: Head = Head::field::<SingleOf<Option<u128>>>(4);
const HALF: Head = Head::field::<SingleOf<Option<f32>>>(5);
const REAL: Head = Head::field::<SingleOf<f64>>(6);
const LETTER: Head = Head::field::<SingleOf<Option<char>>>(7);
const COLOR: Head = Head::field::<SingleOf<Color>>(8);
const SHADE: Head = Head::field::<SingleOf<Option<Shade>>>(9);
const BLOB: Head = Head::field::<BytesMarker>(10);
const ID: Head = Head::field::<ScalarMarker<[u8; 16], Fixed128>>(11);
const DIGEST: Head = Head::field::<NullMarker<ScalarMarker<[u8; 32], Fixed256>>>(12);
const STAMP: Head = Head::field::<ScalarMarker<u64, Fixed64>>(16);
const STEPS: StreamIds = StreamIds::list::<ScalarMarker<i32, Varint>>(17);

/// Which field a record belongs to, and in which form. `None`: an unknown field.
#[inline(always)]
fn field_of(key: Key) -> Option<(ScalarsIndex, Form)> {
  const SMALL_VALUE: u32 = SMALL.identifier();
  const SIGNED_VALUE: u32 = SIGNED.identifier();
  const LONG_VALUE: u32 = LONG.identifier();
  const WIDE_VALUE: u32 = WIDE.identifier();
  const HALF_VALUE: u32 = HALF.identifier();
  const REAL_VALUE: u32 = REAL.identifier();
  const LETTER_VALUE: u32 = LETTER.identifier();
  const COLOR_VALUE: u32 = COLOR.identifier();
  const SHADE_VALUE: u32 = SHADE.identifier();
  const BLOB_VALUE: u32 = BLOB.identifier();
  const ID_VALUE: u32 = ID.identifier();
  const DIGEST_VALUE: u32 = DIGEST.identifier();
  const STAMP_VALUE: u32 = STAMP.identifier();
  const STEPS_PACKED: u32 = STEPS.packed().identifier();
  const STEPS_ELEMENT: u32 = STEPS.element().identifier();
  match key.identifier() {
    SMALL_VALUE => Some((ScalarsIndex::Small, Form::Value)),
    SIGNED_VALUE => Some((ScalarsIndex::Signed, Form::Value)),
    LONG_VALUE => Some((ScalarsIndex::Long, Form::Value)),
    WIDE_VALUE => Some((ScalarsIndex::Wide, Form::Value)),
    HALF_VALUE => Some((ScalarsIndex::Half, Form::Value)),
    REAL_VALUE => Some((ScalarsIndex::Real, Form::Value)),
    LETTER_VALUE => Some((ScalarsIndex::Letter, Form::Value)),
    COLOR_VALUE => Some((ScalarsIndex::Color, Form::Value)),
    SHADE_VALUE => Some((ScalarsIndex::Shade, Form::Value)),
    BLOB_VALUE => Some((ScalarsIndex::Blob, Form::Value)),
    ID_VALUE => Some((ScalarsIndex::Id, Form::Value)),
    DIGEST_VALUE => Some((ScalarsIndex::Digest, Form::Value)),
    STAMP_VALUE => Some((ScalarsIndex::Stamp, Form::Value)),
    STEPS_PACKED => Some((ScalarsIndex::Steps, Form::Packed)),
    STEPS_ELEMENT => Some((ScalarsIndex::Steps, Form::Element)),
    _ => null_element(key, Scalars::TAGS, ScalarsIndex::at),
  }
}

impl Whole for Scalars {
  type Selector = ScalarsSelector;
}

impl WriteFields<ScalarsSelector> for Scalars {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &ScalarsSelector, to: &mut P) -> Result<(), P::Stop> {
    let Self {
      small,
      signed,
      long,
      wide,
      half,
      real,
      letter,
      color,
      shade,
      blob,
      id,
      digest,
      stamp,
      steps,
    } = self;
    to.field::<SingleOf<Option<u8>>, _>(&SMALL, Some(small), sel.want_small())?;
    to.field::<SingleOf<i32>, _>(&SIGNED, Some(signed), sel.want_signed())?;
    to.field::<SingleOf<Option<i64>>, _>(&LONG, Some(long), sel.want_long())?;
    to.field::<SingleOf<Option<u128>>, _>(&WIDE, Some(wide), sel.want_wide())?;
    to.field::<SingleOf<Option<f32>>, _>(&HALF, Some(half), sel.want_half())?;
    to.field::<SingleOf<f64>, _>(&REAL, Some(real), sel.want_real())?;
    to.field::<SingleOf<Option<char>>, _>(&LETTER, Some(letter), sel.want_letter())?;
    to.field::<SingleOf<Color>, _>(&COLOR, Some(color), sel.want_color())?;
    to.field::<SingleOf<Option<Shade>>, _>(&SHADE, Some(shade), sel.want_shade())?;
    to.field::<BytesMarker, _>(&BLOB, Some(blob), sel.want_blob())?;
    to.field::<ScalarMarker<[u8; 16], Fixed128>, _>(&ID, Some(id), sel.want_id())?;
    to.field::<NullMarker<ScalarMarker<[u8; 32], Fixed256>>, _>(
      &DIGEST,
      Some(digest),
      sel.want_digest(),
    )?;
    to.field::<ScalarMarker<u64, Fixed64>, _>(&STAMP, Some(stamp), sel.want_stamp())?;
    to.field::<NullMarker<ListMarker<ScalarMarker<i32, Varint>>>, _>(
      STEPS.packed(),
      Some(steps),
      sel.want_steps(),
    )?;
    Ok(())
  }
}

impl Whole for PartialScalars {
  type Selector = ScalarsSelector;
}

impl WriteFields<ScalarsSelector> for PartialScalars {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &ScalarsSelector, to: &mut P) -> Result<(), P::Stop> {
    let Self {
      small,
      signed,
      long,
      wide,
      half,
      real,
      letter,
      color,
      shade,
      blob,
      id,
      digest,
      stamp,
      steps,
    } = self;
    to.field::<ValueOf<Option<u8>>, _>(&SMALL, small.as_ref(), sel.want_small())?;
    to.field::<ValueOf<i32>, _>(&SIGNED, signed.as_ref(), sel.want_signed())?;
    to.field::<ValueOf<Option<i64>>, _>(&LONG, long.as_ref(), sel.want_long())?;
    to.field::<ValueOf<Option<u128>>, _>(&WIDE, wide.as_ref(), sel.want_wide())?;
    to.field::<ValueOf<Option<f32>>, _>(&HALF, half.as_ref(), sel.want_half())?;
    to.field::<ValueOf<f64>, _>(&REAL, real.as_ref(), sel.want_real())?;
    to.field::<ValueOf<Option<char>>, _>(&LETTER, letter.as_ref(), sel.want_letter())?;
    to.field::<ValueOf<Color>, _>(&COLOR, color.as_ref(), sel.want_color())?;
    to.field::<ValueOf<Option<Shade>>, _>(&SHADE, shade.as_ref(), sel.want_shade())?;
    to.field::<BytesMarker, _>(&BLOB, blob.as_ref(), sel.want_blob())?;
    to.field::<ScalarMarker<[u8; 16], Fixed128>, _>(&ID, id.as_ref(), sel.want_id())?;
    to.field::<ScalarMarker<[u8; 32], Fixed256>, _>(&DIGEST, digest.as_ref(), sel.want_digest())?;
    to.field::<ScalarMarker<u64, Fixed64>, _>(&STAMP, stamp.as_ref(), sel.want_stamp())?;
    to.field::<ListMarker<ScalarMarker<i32, Varint>>, _>(
      STEPS.packed(),
      steps.as_ref(),
      sel.want_steps(),
    )?;
    Ok(())
  }
}

impl Whole for ScalarsRef<'_> {
  type Selector = ScalarsSelector;
}

impl WriteFields<ScalarsSelector> for ScalarsRef<'_> {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &ScalarsSelector, to: &mut P) -> Result<(), P::Stop> {
    let Self {
      small,
      signed,
      long,
      wide,
      half,
      real,
      letter,
      color,
      shade,
      blob,
      id,
      digest,
      stamp,
      steps,
      __meta: _,
    } = self;
    to.field::<SingleOf<Option<u8>>, _>(&SMALL, Some(small), sel.want_small())?;
    to.field::<SingleOf<i32>, _>(&SIGNED, Some(signed), sel.want_signed())?;
    to.field::<SingleOf<Option<i64>>, _>(&LONG, Some(long), sel.want_long())?;
    to.field::<SingleOf<Option<u128>>, _>(&WIDE, Some(wide), sel.want_wide())?;
    to.field::<SingleOf<Option<f32>>, _>(&HALF, Some(half), sel.want_half())?;
    to.field::<SingleOf<f64>, _>(&REAL, Some(real), sel.want_real())?;
    to.field::<SingleOf<Option<char>>, _>(&LETTER, Some(letter), sel.want_letter())?;
    to.field::<SingleOf<Color>, _>(&COLOR, Some(color), sel.want_color())?;
    to.field::<SingleOf<Option<Shade>>, _>(&SHADE, Some(shade), sel.want_shade())?;
    to.field::<BytesMarker, _>(&BLOB, Some(blob), sel.want_blob())?;
    to.field::<ScalarMarker<[u8; 16], Fixed128>, _>(&ID, Some(id), sel.want_id())?;
    to.field::<NullMarker<ScalarMarker<[u8; 32], Fixed256>>, _>(
      &DIGEST,
      Some(digest),
      sel.want_digest(),
    )?;
    to.field::<ScalarMarker<u64, Fixed64>, _>(&STAMP, Some(stamp), sel.want_stamp())?;
    to.field::<NullMarker<ListMarker<ScalarMarker<i32, Varint>>>, _>(
      STEPS.packed(),
      Some(steps),
      sel.want_steps(),
    )?;
    Ok(())
  }
}

impl Whole for PartialScalarsRef<'_> {
  type Selector = ScalarsSelector;
}

impl WriteFields<ScalarsSelector> for PartialScalarsRef<'_> {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &ScalarsSelector, to: &mut P) -> Result<(), P::Stop> {
    let Self {
      small,
      signed,
      long,
      wide,
      half,
      real,
      letter,
      color,
      shade,
      blob,
      id,
      digest,
      stamp,
      steps,
      __meta: _,
    } = self;
    to.field::<ValueOf<Option<u8>>, _>(&SMALL, small.as_ref(), sel.want_small())?;
    to.field::<ValueOf<i32>, _>(&SIGNED, signed.as_ref(), sel.want_signed())?;
    to.field::<ValueOf<Option<i64>>, _>(&LONG, long.as_ref(), sel.want_long())?;
    to.field::<ValueOf<Option<u128>>, _>(&WIDE, wide.as_ref(), sel.want_wide())?;
    to.field::<ValueOf<Option<f32>>, _>(&HALF, half.as_ref(), sel.want_half())?;
    to.field::<ValueOf<f64>, _>(&REAL, real.as_ref(), sel.want_real())?;
    to.field::<ValueOf<Option<char>>, _>(&LETTER, letter.as_ref(), sel.want_letter())?;
    to.field::<ValueOf<Color>, _>(&COLOR, color.as_ref(), sel.want_color())?;
    to.field::<ValueOf<Option<Shade>>, _>(&SHADE, shade.as_ref(), sel.want_shade())?;
    to.field::<BytesMarker, _>(&BLOB, blob.as_ref(), sel.want_blob())?;
    to.field::<ScalarMarker<[u8; 16], Fixed128>, _>(&ID, id.as_ref(), sel.want_id())?;
    to.field::<ScalarMarker<[u8; 32], Fixed256>, _>(&DIGEST, digest.as_ref(), sel.want_digest())?;
    to.field::<ScalarMarker<u64, Fixed64>, _>(&STAMP, stamp.as_ref(), sel.want_stamp())?;
    to.field::<ListMarker<ScalarMarker<i32, Varint>>, _>(
      STEPS.packed(),
      steps.as_ref(),
      sel.want_steps(),
    )?;
    Ok(())
  }
}

impl Scalars {
  /// `old` is what an earlier body of the message gave.
  #[deny(unused_variables)]
  fn __read(
    old: Option<Self>,
    r: &mut Reader<'_>,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    let at = r.offset();
    let mut small = None;
    let mut signed = None;
    let mut long = None;
    let mut wide = None;
    let mut half = None;
    let mut real = None;
    let mut letter = None;
    let mut color = None;
    let mut shade = None;
    let mut blob = None;
    let mut id = None;
    let mut digest = None;
    let mut stamp = None;
    let mut steps = None;
    if let Some(Self {
      small: old_small,
      signed: old_signed,
      long: old_long,
      wide: old_wide,
      half: old_half,
      real: old_real,
      letter: old_letter,
      color: old_color,
      shade: old_shade,
      blob: old_blob,
      id: old_id,
      digest: old_digest,
      stamp: old_stamp,
      steps: old_steps,
    }) = old
    {
      small = Some(old_small);
      signed = Some(old_signed);
      long = Some(old_long);
      wide = Some(old_wide);
      half = Some(old_half);
      real = Some(old_real);
      letter = Some(old_letter);
      color = Some(old_color);
      shade = Some(old_shade);
      blob = Some(old_blob);
      id = Some(old_id);
      digest = Some(old_digest);
      stamp = Some(old_stamp);
      steps = old_steps;
    }
    read_fields::<1, _, _>(r, cx, field_of, |field, record| match field {
      ScalarsIndex::Small => record.value::<SingleOf<Option<u8>>, _>(&mut small),
      ScalarsIndex::Signed => record.value::<SingleOf<i32>, _>(&mut signed),
      ScalarsIndex::Long => record.value::<SingleOf<Option<i64>>, _>(&mut long),
      ScalarsIndex::Wide => record.value::<SingleOf<Option<u128>>, _>(&mut wide),
      ScalarsIndex::Half => record.value::<SingleOf<Option<f32>>, _>(&mut half),
      ScalarsIndex::Real => record.value::<SingleOf<f64>, _>(&mut real),
      ScalarsIndex::Letter => record.value::<SingleOf<Option<char>>, _>(&mut letter),
      ScalarsIndex::Color => record.value::<SingleOf<Color>, _>(&mut color),
      ScalarsIndex::Shade => record.value::<SingleOf<Option<Shade>>, _>(&mut shade),
      ScalarsIndex::Blob => record.value::<BytesMarker, _>(&mut blob),
      ScalarsIndex::Id => record.value::<ScalarMarker<[u8; 16], Fixed128>, _>(&mut id),
      ScalarsIndex::Digest => {
        record.value::<NullMarker<ScalarMarker<[u8; 32], Fixed256>>, _>(&mut digest)
      }
      ScalarsIndex::Stamp => record.value::<ScalarMarker<u64, Fixed64>, _>(&mut stamp),
      ScalarsIndex::Steps => record
        .list::<ListMarker<ScalarMarker<i32, Varint>>, ScalarMarker<i32, Varint>, _, _>(
          &STEPS, &mut steps,
        ),
    })?;
    Ok(Self {
      small: finish_field::<SingleOf<Option<u8>>, _, _>(small, "Scalars.small", at, cx)?,
      signed: finish_field::<SingleOf<i32>, _, _>(signed, "Scalars.signed", at, cx)?,
      long: finish_field::<SingleOf<Option<i64>>, _, _>(long, "Scalars.long", at, cx)?,
      wide: finish_field::<SingleOf<Option<u128>>, _, _>(wide, "Scalars.wide", at, cx)?,
      half: finish_field::<SingleOf<Option<f32>>, _, _>(half, "Scalars.half", at, cx)?,
      real: finish_field::<SingleOf<f64>, _, _>(real, "Scalars.real", at, cx)?,
      letter: finish_field::<SingleOf<Option<char>>, _, _>(letter, "Scalars.letter", at, cx)?,
      color: finish_field::<SingleOf<Color>, _, _>(color, "Scalars.color", at, cx)?,
      shade: finish_field::<SingleOf<Option<Shade>>, _, _>(shade, "Scalars.shade", at, cx)?,
      blob: finish_field::<BytesMarker, _, _>(blob, "Scalars.blob", at, cx)?,
      id: finish_field::<ScalarMarker<[u8; 16], Fixed128>, _, _>(id, "Scalars.id", at, cx)?,
      digest: finish_field::<NullMarker<ScalarMarker<[u8; 32], Fixed256>>, _, _>(
        digest,
        "Scalars.digest",
        at,
        cx,
      )?,
      stamp: finish_field::<ScalarMarker<u64, Fixed64>, _, _>(stamp, "Scalars.stamp", at, cx)?,
      steps,
    })
  }
}

impl<'de> DecodeBody<'de> for Scalars {
  fn decode_body(r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    Self::__read(None, r, cx)
  }

  fn merge_body(
    self,
    r: &mut Reader<'de>,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    Self::__read(Some(self), r, cx)
  }
}

impl<'de> PartialDecodeBody<'de, ScalarsSelector> for PartialScalars {
  fn partial_decode_body(
    r: &mut Reader<'de>,
    sel: &ScalarsSelector,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    Self::default().partial_merge_body(r, sel, cx)
  }

  fn partial_merge_body(
    mut self,
    r: &mut Reader<'de>,
    sel: &ScalarsSelector,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    let wanted = |key| field_of(key).filter(|(field, _)| sel.contains(*field));
    read_fields::<1, _, _>(r, cx, wanted, |field, record| match field {
      ScalarsIndex::Small => {
        record.value_through::<ValueOf<Option<u8>>, _>(&mut self.small, sel.want_small())
      }
      ScalarsIndex::Signed => {
        record.value_through::<ValueOf<i32>, _>(&mut self.signed, sel.want_signed())
      }
      ScalarsIndex::Long => {
        record.value_through::<ValueOf<Option<i64>>, _>(&mut self.long, sel.want_long())
      }
      ScalarsIndex::Wide => {
        record.value_through::<ValueOf<Option<u128>>, _>(&mut self.wide, sel.want_wide())
      }
      ScalarsIndex::Half => {
        record.value_through::<ValueOf<Option<f32>>, _>(&mut self.half, sel.want_half())
      }
      ScalarsIndex::Real => {
        record.value_through::<ValueOf<f64>, _>(&mut self.real, sel.want_real())
      }
      ScalarsIndex::Letter => {
        record.value_through::<ValueOf<Option<char>>, _>(&mut self.letter, sel.want_letter())
      }
      ScalarsIndex::Color => {
        record.value_through::<ValueOf<Color>, _>(&mut self.color, sel.want_color())
      }
      ScalarsIndex::Shade => {
        record.value_through::<ValueOf<Option<Shade>>, _>(&mut self.shade, sel.want_shade())
      }
      ScalarsIndex::Blob => record.value::<BytesMarker, _>(&mut self.blob),
      ScalarsIndex::Id => record.value::<ScalarMarker<[u8; 16], Fixed128>, _>(&mut self.id),
      ScalarsIndex::Digest => record.value::<ScalarMarker<[u8; 32], Fixed256>, _>(&mut self.digest),
      ScalarsIndex::Stamp => record.value::<ScalarMarker<u64, Fixed64>, _>(&mut self.stamp),
      ScalarsIndex::Steps => record
        .list::<ListMarker<ScalarMarker<i32, Varint>>, ScalarMarker<i32, Varint>, _, _>(
          &STEPS,
          &mut self.steps,
        ),
    })?;
    Ok(self)
  }
}

impl<'a> DecodeBody<'a> for ScalarsRef<'a> {
  fn decode_body(r: &mut Reader<'a>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    let at = r.offset();
    let mut small = None;
    let mut signed = None;
    let mut long = None;
    let mut wide = None;
    let mut half = None;
    let mut real = None;
    let mut letter = None;
    let mut color = None;
    let mut shade = None;
    let mut blob = None;
    let mut id = None;
    let mut digest = None;
    let mut stamp = None;
    let mut steps = None;
    read_fields::<1, _, _>(r, cx, field_of, |field, record| match field {
      ScalarsIndex::Small => record.value_ref::<Option<u8>>(&mut small),
      ScalarsIndex::Signed => record.value_ref::<i32>(&mut signed),
      ScalarsIndex::Long => record.value_ref::<Option<i64>>(&mut long),
      ScalarsIndex::Wide => record.value_ref::<Option<u128>>(&mut wide),
      ScalarsIndex::Half => record.value_ref::<Option<f32>>(&mut half),
      ScalarsIndex::Real => record.value_ref::<f64>(&mut real),
      ScalarsIndex::Letter => record.value_ref::<Option<char>>(&mut letter),
      ScalarsIndex::Color => record.value_ref::<Color>(&mut color),
      ScalarsIndex::Shade => record.value_ref::<Option<Shade>>(&mut shade),
      ScalarsIndex::Blob => record.value::<BytesMarker, _>(&mut blob),
      ScalarsIndex::Id => record.value::<ScalarMarker<[u8; 16], Fixed128>, _>(&mut id),
      ScalarsIndex::Digest => {
        record.value::<NullMarker<ScalarMarker<[u8; 32], Fixed256>>, _>(&mut digest)
      }
      ScalarsIndex::Stamp => record.value::<ScalarMarker<u64, Fixed64>, _>(&mut stamp),
      ScalarsIndex::Steps => record
        .list::<ListMarker<ScalarMarker<i32, Varint>>, ScalarMarker<i32, Varint>, _, _>(
          &STEPS, &mut steps,
        ),
    })?;
    Ok(Self {
      small: finish_field_ref::<Option<u8>, _>(small, "Scalars.small", at, cx)?,
      signed: finish_field_ref::<i32, _>(signed, "Scalars.signed", at, cx)?,
      long: finish_field_ref::<Option<i64>, _>(long, "Scalars.long", at, cx)?,
      wide: finish_field_ref::<Option<u128>, _>(wide, "Scalars.wide", at, cx)?,
      half: finish_field_ref::<Option<f32>, _>(half, "Scalars.half", at, cx)?,
      real: finish_field_ref::<f64, _>(real, "Scalars.real", at, cx)?,
      letter: finish_field_ref::<Option<char>, _>(letter, "Scalars.letter", at, cx)?,
      color: finish_field_ref::<Color, _>(color, "Scalars.color", at, cx)?,
      shade: finish_field_ref::<Option<Shade>, _>(shade, "Scalars.shade", at, cx)?,
      blob: finish_field::<BytesMarker, _, _>(blob, "Scalars.blob", at, cx)?,
      id: finish_field::<ScalarMarker<[u8; 16], Fixed128>, _, _>(id, "Scalars.id", at, cx)?,
      digest: finish_field::<NullMarker<ScalarMarker<[u8; 32], Fixed256>>, _, _>(
        digest,
        "Scalars.digest",
        at,
        cx,
      )?,
      stamp: finish_field::<ScalarMarker<u64, Fixed64>, _, _>(stamp, "Scalars.stamp", at, cx)?,
      steps,
      __meta: Meta::new(),
    })
  }
}

impl<'a> PartialDecodeBody<'a, ScalarsSelector> for PartialScalarsRef<'a> {
  fn partial_decode_body(
    r: &mut Reader<'a>,
    sel: &ScalarsSelector,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    let mut part = Self {
      small: None,
      signed: None,
      long: None,
      wide: None,
      half: None,
      real: None,
      letter: None,
      color: None,
      shade: None,
      blob: None,
      id: None,
      digest: None,
      stamp: None,
      steps: None,
      __meta: Meta::new(),
    };
    let wanted = |key| field_of(key).filter(|(field, _)| sel.contains(*field));
    read_fields::<1, _, _>(r, cx, wanted, |field, record| match field {
      ScalarsIndex::Small => {
        record.value_ref_through::<Option<u8>>(&mut part.small, sel.want_small())
      }
      ScalarsIndex::Signed => record.value_ref_through::<i32>(&mut part.signed, sel.want_signed()),
      ScalarsIndex::Long => {
        record.value_ref_through::<Option<i64>>(&mut part.long, sel.want_long())
      }
      ScalarsIndex::Wide => {
        record.value_ref_through::<Option<u128>>(&mut part.wide, sel.want_wide())
      }
      ScalarsIndex::Half => {
        record.value_ref_through::<Option<f32>>(&mut part.half, sel.want_half())
      }
      ScalarsIndex::Real => record.value_ref_through::<f64>(&mut part.real, sel.want_real()),
      ScalarsIndex::Letter => {
        record.value_ref_through::<Option<char>>(&mut part.letter, sel.want_letter())
      }
      ScalarsIndex::Color => record.value_ref_through::<Color>(&mut part.color, sel.want_color()),
      ScalarsIndex::Shade => {
        record.value_ref_through::<Option<Shade>>(&mut part.shade, sel.want_shade())
      }
      ScalarsIndex::Blob => record.value::<BytesMarker, _>(&mut part.blob),
      ScalarsIndex::Id => record.value::<ScalarMarker<[u8; 16], Fixed128>, _>(&mut part.id),
      ScalarsIndex::Digest => record.value::<ScalarMarker<[u8; 32], Fixed256>, _>(&mut part.digest),
      ScalarsIndex::Stamp => record.value::<ScalarMarker<u64, Fixed64>, _>(&mut part.stamp),
      ScalarsIndex::Steps => record
        .list::<ListMarker<ScalarMarker<i32, Varint>>, ScalarMarker<i32, Varint>, _, _>(
          &STEPS,
          &mut part.steps,
        ),
    })?;
    Ok(part)
  }
}

grost_proto::groto_codec! {
  message [] Scalars;
  shapes [] 'a Scalars = PartialScalars, ScalarsRef<'a>, PartialScalarsRef<'a>;
}

impl IntoOwnedShape<Groto, Scalars> for ScalarsRef<'_> {
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto>) -> Result<Scalars, DecodeError> {
    Ok(Scalars {
      small: IntoOwnedShape::to_owned_shape(&self.small, cx)?,
      signed: IntoOwnedShape::to_owned_shape(&self.signed, cx)?,
      long: IntoOwnedShape::to_owned_shape(&self.long, cx)?,
      wide: IntoOwnedShape::to_owned_shape(&self.wide, cx)?,
      half: IntoOwnedShape::to_owned_shape(&self.half, cx)?,
      real: IntoOwnedShape::to_owned_shape(&self.real, cx)?,
      letter: IntoOwnedShape::to_owned_shape(&self.letter, cx)?,
      color: IntoOwnedShape::to_owned_shape(&self.color, cx)?,
      shade: IntoOwnedShape::to_owned_shape(&self.shade, cx)?,
      blob: IntoOwnedShape::to_owned_shape(&self.blob, cx)?,
      id: self.id,
      digest: self.digest,
      stamp: self.stamp,
      steps: IntoOwnedShape::to_owned_shape(&self.steps, cx)?,
    })
  }
}

impl IntoOwnedShape<Groto, PartialScalars> for PartialScalarsRef<'_> {
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto>) -> Result<PartialScalars, DecodeError> {
    Ok(PartialScalars {
      small: IntoOwnedShape::to_owned_shape(&self.small, cx)?,
      signed: IntoOwnedShape::to_owned_shape(&self.signed, cx)?,
      long: IntoOwnedShape::to_owned_shape(&self.long, cx)?,
      wide: IntoOwnedShape::to_owned_shape(&self.wide, cx)?,
      half: IntoOwnedShape::to_owned_shape(&self.half, cx)?,
      real: IntoOwnedShape::to_owned_shape(&self.real, cx)?,
      letter: IntoOwnedShape::to_owned_shape(&self.letter, cx)?,
      color: IntoOwnedShape::to_owned_shape(&self.color, cx)?,
      shade: IntoOwnedShape::to_owned_shape(&self.shade, cx)?,
      blob: IntoOwnedShape::to_owned_shape(&self.blob, cx)?,
      id: self.id,
      digest: self.digest,
      stamp: self.stamp,
      steps: IntoOwnedShape::to_owned_shape(&self.steps, cx)?,
    })
  }
}
