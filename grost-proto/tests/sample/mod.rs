//! A message, written by hand in the two shapes that a generator would write for it, owned and
//! borrowed. The tests and a fuzz target share it.
//!
//! ```text
//! type Sample {
//!   id: u32! = 1                      name: string = 2
//!   sizes: [u32!]! = 3                notes: [string] = 4             # a stream
//!   counts: HashMap<string, u32>! = 5 # a stream
//!   marks: Set<u32!>! = 6             rows: [[u32!]!]! = 7            # a stream
//!   on: bool! = 8
//! }
//! ```

use std::{
  collections::{BTreeMap, BTreeSet},
  string::String,
  vec::Vec,
};

use grost_proto::{
  codec::Whole,
  context::{DecodeCx, SizeCx, WriteCx},
  error::{DecodeError, EncodeError},
  groto::{
    Body, DecodeBody, Groto, Key, Out, Reader,
    encoding::{Fixed32, Varint},
    field::{self, Form, Head, finish_field, leaf_form, list_form, map_form, read_fields},
    stream::{self, StreamIds},
  },
  marker::{ListMarker, MapMarker, NullMarker, ScalarMarker, SetMarker, StringMarker},
  numbers::Numbers,
};

/// A `u32` in a record of its own.
type Single = ScalarMarker<u32, Varint>;
/// A `u32` inside a packed container.
type Element = ScalarMarker<u32, Fixed32>;
type Flag = ScalarMarker<bool, Varint>;
/// One of `notes`.
type Note = NullMarker<StringMarker>;
/// A value of `counts` inside a packed map, and in an entry.
type Count = NullMarker<Element>;
type CountAlone = NullMarker<Single>;
/// One of `rows`.
type Row = ListMarker<Element>;
type Counts = MapMarker<StringMarker, Count>;

const ID: Head = Head::field::<Single>(1);
const NAME: Head = Head::field::<StringMarker>(2);
const SIZES: StreamIds = StreamIds::list::<Single>(3);
const NOTES: StreamIds = StreamIds::list::<Note>(4);
const COUNTS: StreamIds = StreamIds::map(5);
const MARKS: StreamIds = StreamIds::list::<Single>(6);
const ROWS: StreamIds = StreamIds::list::<Row>(7);
const ON: Head = Head::field::<Flag>(8);

/// The message with all that it holds.
#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
  id: u32,
  name: Option<String>,
  sizes: Vec<u32>,
  notes: Option<Vec<Option<String>>>,
  counts: BTreeMap<String, Option<u32>>,
  marks: BTreeSet<u32>,
  rows: Vec<Vec<u32>>,
  on: bool,
}

/// The message as it borrows from its input. Its map and its set are lists, and keep what comes
/// twice.
#[derive(Debug, Clone)]
pub struct SampleRef<'a> {
  id: u32,
  name: Option<&'a str>,
  sizes: Numbers<'a, u32>,
  notes: Option<Vec<Option<&'a str>>>,
  counts: Vec<(&'a str, Option<u32>)>,
  marks: Numbers<'a, u32>,
  rows: Vec<Numbers<'a, u32>>,
  on: bool,
}

/// What a record is to the field of its tag. `None`: unknown.
fn form(key: Key) -> Option<Form> {
  match key.tag() {
    1 => leaf_form::<Single>(key),
    2 => leaf_form::<StringMarker>(key),
    3 | 6 => list_form::<Single>(key),
    4 => list_form::<Note>(key),
    5 => map_form(key),
    7 => list_form::<Row>(key),
    8 => leaf_form::<Flag>(key),
    _ => None,
  }
}

impl Body for Sample {
  fn body_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize {
    let mut len = field::len::<Single, _, _>(&ID, Some(&self.id), &Whole, cx);
    len += field::len::<StringMarker, _, _>(&NAME, self.name.as_ref(), &Whole, cx);
    len += field::len::<ListMarker<Element>, _, _>(SIZES.packed(), Some(&self.sizes), &Whole, cx);
    if let Some(notes) = &self.notes {
      len += stream::list_len::<Note, Option<String>, _, _>(&NOTES, notes, &Whole, cx);
    }
    len += stream::map_len::<StringMarker, CountAlone, String, Option<u32>, _, _>(
      &COUNTS,
      self.counts.iter(),
      &Whole,
      cx,
    );
    len += field::len::<SetMarker<Element>, _, _>(MARKS.packed(), Some(&self.marks), &Whole, cx);
    len += stream::list_len::<Row, Vec<u32>, _, _>(&ROWS, &self.rows, &Whole, cx);
    len + field::len::<Flag, _, _>(&ON, Some(&self.on), &Whole, cx)
  }

  fn encode_body(&self, out: &mut Out<'_>, cx: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
    field::put::<Single, _, _>(&ID, Some(&self.id), &Whole, out, cx)?;
    field::put::<StringMarker, _, _>(&NAME, self.name.as_ref(), &Whole, out, cx)?;
    field::put::<ListMarker<Element>, _, _>(SIZES.packed(), Some(&self.sizes), &Whole, out, cx)?;
    if let Some(notes) = &self.notes {
      stream::write_list::<Note, Option<String>, _, _>(&NOTES, notes, &Whole, out, cx)?;
    }
    stream::write_map::<StringMarker, CountAlone, String, Option<u32>, _, _>(
      &COUNTS,
      self.counts.iter(),
      &Whole,
      out,
      cx,
    )?;
    field::put::<SetMarker<Element>, _, _>(MARKS.packed(), Some(&self.marks), &Whole, out, cx)?;
    stream::write_list::<Row, Vec<u32>, _, _>(&ROWS, &self.rows, &Whole, out, cx)?;
    field::put::<Flag, _, _>(&ON, Some(&self.on), &Whole, out, cx)
  }
}

impl Body for SampleRef<'_> {
  fn body_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize {
    let mut len = field::len::<Single, _, _>(&ID, Some(&self.id), &Whole, cx);
    len += field::len::<StringMarker, str, _>(&NAME, self.name, &Whole, cx);
    len += field::len::<ListMarker<Element>, _, _>(SIZES.packed(), Some(&self.sizes), &Whole, cx);
    if let Some(notes) = &self.notes {
      len += stream::list_len::<Note, Option<&str>, _, _>(&NOTES, notes, &Whole, cx);
    }
    len += stream::map_len::<StringMarker, CountAlone, &str, Option<u32>, _, _>(
      &COUNTS,
      self.counts.iter().map(|entry| (&entry.0, &entry.1)),
      &Whole,
      cx,
    );
    len += field::len::<SetMarker<Element>, _, _>(MARKS.packed(), Some(&self.marks), &Whole, cx);
    len += stream::list_len::<Row, Numbers<'_, u32>, _, _>(&ROWS, &self.rows, &Whole, cx);
    len + field::len::<Flag, _, _>(&ON, Some(&self.on), &Whole, cx)
  }

  fn encode_body(&self, out: &mut Out<'_>, cx: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
    field::put::<Single, _, _>(&ID, Some(&self.id), &Whole, out, cx)?;
    field::put::<StringMarker, str, _>(&NAME, self.name, &Whole, out, cx)?;
    field::put::<ListMarker<Element>, _, _>(SIZES.packed(), Some(&self.sizes), &Whole, out, cx)?;
    if let Some(notes) = &self.notes {
      stream::write_list::<Note, Option<&str>, _, _>(&NOTES, notes, &Whole, out, cx)?;
    }
    stream::write_map::<StringMarker, CountAlone, &str, Option<u32>, _, _>(
      &COUNTS,
      self.counts.iter().map(|entry| (&entry.0, &entry.1)),
      &Whole,
      out,
      cx,
    )?;
    field::put::<SetMarker<Element>, _, _>(MARKS.packed(), Some(&self.marks), &Whole, out, cx)?;
    stream::write_list::<Row, Numbers<'_, u32>, _, _>(&ROWS, &self.rows, &Whole, out, cx)?;
    field::put::<Flag, _, _>(&ON, Some(&self.on), &Whole, out, cx)
  }
}

impl<'de> DecodeBody<'de> for Sample {
  fn decode_body(r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    let at = r.offset();
    let (mut id, mut name, mut sizes, mut notes) = (None, None, None, None);
    let (mut counts, mut marks, mut rows, mut on) = (None, None, None, None);
    let field_of = |key: Key| form(key).map(|form| (key.tag(), form));
    read_fields::<1, _>(r, cx, field_of, |tag, record| match tag {
      1 => record.value::<Single, _>(&mut id),
      2 => record.value::<StringMarker, _>(&mut name),
      3 => record.list::<ListMarker<Element>, Single, _, _>(&SIZES, &mut sizes),
      4 => record.list::<ListMarker<Note>, Note, _, _>(&NOTES, &mut notes),
      5 => record.map::<Counts, StringMarker, CountAlone, _, _, _>(&COUNTS, &mut counts),
      6 => record.list::<SetMarker<Element>, Single, _, _>(&MARKS, &mut marks),
      7 => record.list::<ListMarker<Row>, Row, _, _>(&ROWS, &mut rows),
      _ => record.value::<Flag, _>(&mut on),
    })?;
    Ok(Self {
      id: finish_field::<Single, _>(id, "Sample.id", at, cx)?,
      name,
      sizes: finish_field::<ListMarker<Element>, _>(sizes, "Sample.sizes", at, cx)?,
      notes,
      counts: finish_field::<Counts, _>(counts, "Sample.counts", at, cx)?,
      marks: finish_field::<SetMarker<Element>, _>(marks, "Sample.marks", at, cx)?,
      rows: finish_field::<ListMarker<Row>, _>(rows, "Sample.rows", at, cx)?,
      on: finish_field::<Flag, _>(on, "Sample.on", at, cx)?,
    })
  }
}

impl<'de> DecodeBody<'de> for SampleRef<'de> {
  fn decode_body(r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    let at = r.offset();
    let (mut id, mut name, mut sizes, mut notes) = (None, None, None, None);
    let (mut counts, mut marks, mut rows, mut on) = (None, None, None, None);
    let field_of = |key: Key| form(key).map(|form| (key.tag(), form));
    read_fields::<1, _>(r, cx, field_of, |tag, record| match tag {
      1 => record.value::<Single, _>(&mut id),
      2 => record.value::<StringMarker, _>(&mut name),
      3 => record.list::<ListMarker<Element>, Single, _, _>(&SIZES, &mut sizes),
      4 => record.list::<ListMarker<Note>, Note, _, _>(&NOTES, &mut notes),
      5 => record.map::<Counts, StringMarker, CountAlone, _, _, _>(&COUNTS, &mut counts),
      6 => record.list::<SetMarker<Element>, Single, _, _>(&MARKS, &mut marks),
      7 => record.list::<ListMarker<Row>, Row, _, _>(&ROWS, &mut rows),
      _ => record.value::<Flag, _>(&mut on),
    })?;
    Ok(Self {
      id: finish_field::<Single, _>(id, "Sample.id", at, cx)?,
      name,
      sizes: finish_field::<ListMarker<Element>, _>(sizes, "Sample.sizes", at, cx)?,
      notes,
      counts: finish_field::<Counts, _>(counts, "Sample.counts", at, cx)?,
      marks: finish_field::<SetMarker<Element>, _>(marks, "Sample.marks", at, cx)?,
      rows: finish_field::<ListMarker<Row>, _>(rows, "Sample.rows", at, cx)?,
      on: finish_field::<Flag, _>(on, "Sample.on", at, cx)?,
    })
  }
}
