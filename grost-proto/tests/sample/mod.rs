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
  codec::{Decode, Whole},
  context::{DecodeCx, SizeCx, WriteCx},
  error::{DecodeError, DecodeErrorKind, EncodeError},
  groto::{
    Body, DecodeBody, Groto, Key, Out, Reader,
    encoding::{Fixed32, Varint},
    field::{self, Fill, Form, Head, Seen, leaf_form, list_form, map_form, one_value},
    read_entry,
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

/// A field that may not be null did not come, to the message that begins at `at`.
fn missing(name: &'static str, at: usize) -> DecodeError {
  DecodeError::new(DecodeErrorKind::MissingField(name), at)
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
    let begins = r.offset();
    let (mut id, mut name, mut on) = (None, None, None);
    let mut seen = Seen::<1>::new();
    let (mut sizes, mut notes, mut counts) = (Fill::new(), Fill::new(), Fill::new());
    let (mut marks, mut rows) = (Fill::new(), Fill::new());
    loop {
      let before = r.clone();
      let Some(key) = r.key()? else {
        break;
      };
      let Some(form) = form(key) else {
        r.skip(key)?;
        continue;
      };
      let at = before.offset();
      match key.tag() {
        1 => {
          one_value(form, at)?;
          seen.once(0, at, cx)?;
          id = Some(<u32 as Decode<'de, Groto, Single>>::decode(r, cx)?);
        }
        2 => {
          one_value(form, at)?;
          seen.once(1, at, cx)?;
          name = Some(<String as Decode<'de, Groto, StringMarker>>::decode(r, cx)?);
        }
        3 => sizes.record(
          form,
          &SIZES,
          &before,
          r,
          cx,
          <Vec<u32> as Decode<'de, Groto, ListMarker<Element>>>::decode,
          <u32 as Decode<'de, Groto, Single>>::decode,
          <u32 as Decode<'de, Groto, Single>>::null,
        )?,
        4 => notes.record(
          form,
          &NOTES,
          &before,
          r,
          cx,
          <Vec<Option<String>> as Decode<'de, Groto, ListMarker<Note>>>::decode,
          <Option<String> as Decode<'de, Groto, Note>>::decode,
          <Option<String> as Decode<'de, Groto, Note>>::null,
        )?,
        5 => counts.record(
          form,
          &COUNTS,
          &before,
          r,
          cx,
          <BTreeMap<String, Option<u32>> as Decode<'de, Groto, Counts>>::decode,
          |r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>| {
            read_entry::<StringMarker, CountAlone, String, Option<u32>>(
              r,
              cx,
              <String as Decode<'de, Groto, StringMarker>>::decode,
              <Option<u32> as Decode<'de, Groto, CountAlone>>::decode,
              <Option<u32> as Decode<'de, Groto, CountAlone>>::null,
            )
          },
          |_, _| Ok(None),
        )?,
        6 => marks.record(
          form,
          &MARKS,
          &before,
          r,
          cx,
          <BTreeSet<u32> as Decode<'de, Groto, SetMarker<Element>>>::decode,
          <u32 as Decode<'de, Groto, Single>>::decode,
          <u32 as Decode<'de, Groto, Single>>::null,
        )?,
        7 => rows.record(
          form,
          &ROWS,
          &before,
          r,
          cx,
          <Vec<Vec<u32>> as Decode<'de, Groto, ListMarker<Row>>>::decode,
          <Vec<u32> as Decode<'de, Groto, Row>>::decode,
          <Vec<u32> as Decode<'de, Groto, Row>>::null,
        )?,
        _ => {
          one_value(form, at)?;
          seen.once(2, at, cx)?;
          on = Some(<bool as Decode<'de, Groto, Flag>>::decode(r, cx)?);
        }
      }
    }
    Ok(Self {
      id: id.ok_or(missing("Sample.id", begins))?,
      name,
      sizes: sizes.finish().ok_or(missing("Sample.sizes", begins))?,
      notes: notes.finish(),
      counts: counts.finish().ok_or(missing("Sample.counts", begins))?,
      marks: marks.finish().ok_or(missing("Sample.marks", begins))?,
      rows: rows.finish().ok_or(missing("Sample.rows", begins))?,
      on: on.ok_or(missing("Sample.on", begins))?,
    })
  }
}

impl<'de> DecodeBody<'de> for SampleRef<'de> {
  fn decode_body(r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    let begins = r.offset();
    let (mut id, mut name, mut on) = (None, None, None);
    let mut seen = Seen::<1>::new();
    let (mut sizes, mut notes, mut counts) = (Fill::new(), Fill::new(), Fill::new());
    let (mut marks, mut rows) = (Fill::new(), Fill::new());
    loop {
      let before = r.clone();
      let Some(key) = r.key()? else {
        break;
      };
      let Some(form) = form(key) else {
        r.skip(key)?;
        continue;
      };
      let at = before.offset();
      match key.tag() {
        1 => {
          one_value(form, at)?;
          seen.once(0, at, cx)?;
          id = Some(<u32 as Decode<'de, Groto, Single>>::decode(r, cx)?);
        }
        2 => {
          one_value(form, at)?;
          seen.once(1, at, cx)?;
          name = Some(<&'de str as Decode<'de, Groto, StringMarker>>::decode(
            r, cx,
          )?);
        }
        3 => sizes.record(
          form,
          &SIZES,
          &before,
          r,
          cx,
          <Numbers<'de, u32> as Decode<'de, Groto, ListMarker<Element>>>::decode,
          <u32 as Decode<'de, Groto, Single>>::decode,
          <u32 as Decode<'de, Groto, Single>>::null,
        )?,
        4 => notes.record(
          form,
          &NOTES,
          &before,
          r,
          cx,
          <Vec<Option<&'de str>> as Decode<'de, Groto, ListMarker<Note>>>::decode,
          <Option<&'de str> as Decode<'de, Groto, Note>>::decode,
          <Option<&'de str> as Decode<'de, Groto, Note>>::null,
        )?,
        5 => counts.record(
          form,
          &COUNTS,
          &before,
          r,
          cx,
          <Vec<(&'de str, Option<u32>)> as Decode<'de, Groto, Counts>>::decode,
          |r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>| {
            read_entry::<StringMarker, CountAlone, &'de str, Option<u32>>(
              r,
              cx,
              <&'de str as Decode<'de, Groto, StringMarker>>::decode,
              <Option<u32> as Decode<'de, Groto, CountAlone>>::decode,
              <Option<u32> as Decode<'de, Groto, CountAlone>>::null,
            )
          },
          |_, _| Ok(None),
        )?,
        6 => marks.record(
          form,
          &MARKS,
          &before,
          r,
          cx,
          <Numbers<'de, u32> as Decode<'de, Groto, SetMarker<Element>>>::decode,
          <u32 as Decode<'de, Groto, Single>>::decode,
          <u32 as Decode<'de, Groto, Single>>::null,
        )?,
        7 => rows.record(
          form,
          &ROWS,
          &before,
          r,
          cx,
          <Vec<Numbers<'de, u32>> as Decode<'de, Groto, ListMarker<Row>>>::decode,
          <Numbers<'de, u32> as Decode<'de, Groto, Row>>::decode,
          <Numbers<'de, u32> as Decode<'de, Groto, Row>>::null,
        )?,
        _ => {
          one_value(form, at)?;
          seen.once(2, at, cx)?;
          on = Some(<bool as Decode<'de, Groto, Flag>>::decode(r, cx)?);
        }
      }
    }
    Ok(Self {
      id: id.ok_or(missing("Sample.id", begins))?,
      name,
      sizes: sizes.finish().ok_or(missing("Sample.sizes", begins))?,
      notes: notes.finish(),
      counts: counts.finish().ok_or(missing("Sample.counts", begins))?,
      marks: marks.finish().ok_or(missing("Sample.marks", begins))?,
      rows: rows.finish().ok_or(missing("Sample.rows", begins))?,
      on: on.ok_or(missing("Sample.on", begins))?,
    })
  }
}
