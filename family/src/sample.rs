//! ```text
//! type Sample {
//!   id: u32! = 1                      name: string = 2
//!   sizes: [u32!]! = 3                notes: [string] = 4             # a stream
//!   counts: HashMap<string, u32>! = 5 # a stream
//!   marks: Set<u32!>! = 6             rows: [[u32!]!]! = 7            # a stream
//!   on: bool! = 8
//! }
//! ```

use std::collections::{BTreeMap, BTreeSet};

use grost_proto::{
  context::DecodeCx,
  error::{CompleteError, DecodeError, Edited},
  groto::{
    DecodeBody, Groto, Key, Meta, PartialDecodeBody, Pass, Reader, SingleOf, ValueOf, WriteFields,
    field::{Form, Head, finish_field, finish_field_ref, null_element, read_fields},
    stream::StreamIds,
  },
  limits::Budget,
  narrow::{complete_field, keep_field},
  numbers::Numbers,
  shape::{IntoOwnedShape, Keep, Message, Never, OwnedShape, Selectable, ascending},
};

/// Each container of leaves, in both deliveries.
#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
  /// The number of the sample.
  pub id: u32,
  /// Its name.
  pub name: Option<String>,
  /// Its sizes.
  pub sizes: Vec<u32>,
  /// Its notes.
  pub notes: Option<Vec<Option<String>>>,
  /// What was counted.
  pub counts: BTreeMap<String, Option<u32>>,
  /// Its marks, each once.
  pub marks: BTreeSet<u32>,
  /// Its rows.
  pub rows: Vec<Vec<u32>>,
  /// Whether it is on.
  pub on: bool,
}

/// A part of a [`Sample`]. A field is `None` where it was not wanted, and where it was not there.
#[derive(Debug, Clone, PartialEq)]
pub struct PartialSample {
  /// The number of the sample.
  pub id: Option<u32>,
  /// Its name.
  pub name: Option<String>,
  /// Its sizes.
  pub sizes: Option<Vec<u32>>,
  /// Its notes.
  pub notes: Option<Vec<Option<String>>>,
  /// What was counted.
  pub counts: Option<BTreeMap<String, Option<u32>>>,
  /// Its marks, each once.
  pub marks: Option<BTreeSet<u32>>,
  /// Its rows.
  pub rows: Option<Vec<Vec<u32>>>,
  /// Whether it is on.
  pub on: Option<bool>,
}

/// A [`Sample`] that borrows from its input.
pub struct SampleRef<'a> {
  id: u32,
  name: Option<&'a str>,
  sizes: Numbers<'a, u32>,
  notes: Option<Vec<Option<&'a str>>>,
  counts: Vec<(&'a str, Option<u32>)>,
  marks: Numbers<'a, u32>,
  rows: Vec<Numbers<'a, u32>>,
  on: bool,
  __meta: Meta<'a>,
}

/// A part of a [`Sample`] that borrows from its input.
pub struct PartialSampleRef<'a> {
  id: Option<u32>,
  name: Option<&'a str>,
  sizes: Option<Numbers<'a, u32>>,
  notes: Option<Vec<Option<&'a str>>>,
  counts: Option<Vec<(&'a str, Option<u32>)>>,
  marks: Option<Numbers<'a, u32>>,
  rows: Option<Vec<Numbers<'a, u32>>>,
  on: Option<bool>,
  __meta: Meta<'a>,
}

grost_proto::borrowed_shape! {
  ['a] SampleRef<'a> as "SampleRef" {
    /// The number of the sample.
    id -> u32 = copy,
    /// Its name.
    name -> Option<&'a str> = copy,
    /// Its sizes.
    sizes -> &Numbers<'a, u32> = lend,
    /// Its notes.
    notes -> Option<&[Option<&'a str>]> = as_deref,
    /// What was counted.
    counts -> &[(&'a str, Option<u32>)] = lend,
    /// Its marks, each once.
    marks -> &Numbers<'a, u32> = lend,
    /// Its rows.
    rows -> &[Numbers<'a, u32>] = lend,
    /// Whether it is on.
    on -> bool = copy,
  }
}

grost_proto::borrowed_shape! {
  ['a] PartialSampleRef<'a> as "PartialSampleRef" {
    /// The number of the sample. `None` where it was not wanted, and where it was not there.
    id -> Option<u32> = copy,
    /// Its name. `None` where it was not wanted, and where it was not there.
    name -> Option<&'a str> = copy,
    /// Its sizes. `None` where it was not wanted, and where it was not there.
    sizes -> Option<&Numbers<'a, u32>> = as_ref,
    /// Its notes. `None` where it was not wanted, and where it was not there.
    notes -> Option<&[Option<&'a str>]> = as_deref,
    /// What was counted. `None` where it was not wanted, and where it was not there.
    counts -> Option<&[(&'a str, Option<u32>)]> = as_deref,
    /// Its marks, each once. `None` where it was not wanted, and where it was not there.
    marks -> Option<&Numbers<'a, u32>> = as_ref,
    /// Its rows. `None` where it was not wanted, and where it was not there.
    rows -> Option<&[Numbers<'a, u32>]> = as_deref,
    /// Whether it is on. `None` where it was not wanted, and where it was not there.
    on -> Option<bool> = copy,
  }
}

grost_proto::message_selector! {
  /// What is wanted of a [`Sample`].
  tagged pub SampleSelector [] SampleIndex 2 {
    id want_id set_id: <u32 as Selectable>::Selector = Id 0,
    name want_name set_name: <Option<String> as Selectable>::Selector = Name 1,
    sizes want_sizes set_sizes: <Vec<u32> as Selectable>::Selector = Sizes 2,
    notes want_notes set_notes: <Option<Vec<Option<String>>> as Selectable>::Selector = Notes 3,
    counts want_counts set_counts: <BTreeMap<String, Option<u32>> as Selectable>::Selector = Counts 4,
    marks want_marks set_marks: <BTreeSet<u32> as Selectable>::Selector = Marks 5,
    rows want_rows set_rows: <Vec<Vec<u32>> as Selectable>::Selector = Rows 6,
    on want_on set_on: <bool as Selectable>::Selector = On 7,
  }
}

impl Selectable for Sample {
  type Selector = SampleSelector;
  type Null = Never;
}

impl Message for Sample {
  type Index = SampleIndex;
  const NAME: &'static str = "Sample";
  const TAGS: &'static [u32] = ascending(&[1, 2, 3, 4, 5, 6, 7, 8]);

  fn selects(sel: &Self::Selector, field: SampleIndex) -> bool {
    sel.contains(field)
  }
}

impl OwnedShape for Sample {
  type Partial = PartialSample;
  type PartialValue = PartialSample;

  fn into_partial(self) -> Self::Partial {
    PartialSample {
      id: OwnedShape::into_partial_value(self.id),
      name: OwnedShape::into_partial_value(self.name),
      sizes: OwnedShape::into_partial_value(self.sizes),
      notes: OwnedShape::into_partial_value(self.notes),
      counts: OwnedShape::into_partial_value(self.counts),
      marks: OwnedShape::into_partial_value(self.marks),
      rows: OwnedShape::into_partial_value(self.rows),
      on: OwnedShape::into_partial_value(self.on),
    }
  }

  fn into_partial_value(self) -> Option<Self::PartialValue> {
    Some(self.into_partial())
  }

  fn complete(partial: Self::Partial, budget: &mut Budget) -> Result<Self, CompleteError> {
    Ok(Self {
      id: complete_field::<u32>(partial.id, "Sample.id", budget)?,
      name: complete_field::<Option<String>>(partial.name, "Sample.name", budget)?,
      sizes: complete_field::<Vec<u32>>(partial.sizes, "Sample.sizes", budget)?,
      notes: complete_field::<Option<Vec<Option<String>>>>(partial.notes, "Sample.notes", budget)?,
      counts: complete_field::<BTreeMap<String, Option<u32>>>(
        partial.counts,
        "Sample.counts",
        budget,
      )?,
      marks: complete_field::<BTreeSet<u32>>(partial.marks, "Sample.marks", budget)?,
      rows: complete_field::<Vec<Vec<u32>>>(partial.rows, "Sample.rows", budget)?,
      on: complete_field::<bool>(partial.on, "Sample.on", budget)?,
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
  [] Sample, PartialSample {
    id, name, sizes, notes, counts, marks, rows, on,
  }
}

impl Keep<SampleSelector> for PartialSample {
  fn keep(&mut self, sel: &SampleSelector) -> Result<(), Edited> {
    keep_field(&mut self.id, sel.want_id())?;
    keep_field(&mut self.name, sel.want_name())?;
    keep_field(&mut self.sizes, sel.want_sizes())?;
    keep_field(&mut self.notes, sel.want_notes())?;
    keep_field(&mut self.counts, sel.want_counts())?;
    keep_field(&mut self.marks, sel.want_marks())?;
    keep_field(&mut self.rows, sel.want_rows())?;
    keep_field(&mut self.on, sel.want_on())?;
    Ok(())
  }
}

impl Keep<SampleSelector> for PartialSampleRef<'_> {
  fn keep(&mut self, sel: &SampleSelector) -> Result<(), Edited> {
    keep_field(&mut self.id, sel.want_id())?;
    keep_field(&mut self.name, sel.want_name())?;
    keep_field(&mut self.sizes, sel.want_sizes())?;
    keep_field(&mut self.notes, sel.want_notes())?;
    keep_field(&mut self.counts, sel.want_counts())?;
    keep_field(&mut self.marks, sel.want_marks())?;
    keep_field(&mut self.rows, sel.want_rows())?;
    keep_field(&mut self.on, sel.want_on())?;
    Ok(())
  }
}

const ID: Head = Head::field::<SingleOf<u32>>(1);
const NAME: Head = Head::field::<SingleOf<Option<String>>>(2);
const SIZES: StreamIds = StreamIds::list::<SingleOf<u32>>(3);
const NOTES: StreamIds = StreamIds::list::<SingleOf<Option<String>>>(4);
const COUNTS: StreamIds = StreamIds::map(5);
const MARKS: StreamIds = StreamIds::list::<SingleOf<u32>>(6);
const ROWS: StreamIds = StreamIds::list::<SingleOf<Vec<u32>>>(7);
const ON: Head = Head::field::<SingleOf<bool>>(8);

/// Which field a record belongs to, and in which form. `None`: an unknown field.
#[inline(always)]
fn field_of(key: Key) -> Option<(SampleIndex, Form)> {
  const ID_VALUE: u32 = ID.identifier();
  const NAME_VALUE: u32 = NAME.identifier();
  const SIZES_PACKED: u32 = SIZES.packed().identifier();
  const SIZES_ELEMENT: u32 = SIZES.element().identifier();
  const NOTES_PACKED: u32 = NOTES.packed().identifier();
  const NOTES_ELEMENT: u32 = NOTES.element().identifier();
  const COUNTS_PACKED: u32 = COUNTS.packed().identifier();
  const COUNTS_ELEMENT: u32 = COUNTS.element().identifier();
  const MARKS_PACKED: u32 = MARKS.packed().identifier();
  const MARKS_ELEMENT: u32 = MARKS.element().identifier();
  const ROWS_PACKED: u32 = ROWS.packed().identifier();
  const ROWS_ELEMENT: u32 = ROWS.element().identifier();
  const ON_VALUE: u32 = ON.identifier();
  match key.identifier() {
    ID_VALUE => Some((SampleIndex::Id, Form::Value)),
    NAME_VALUE => Some((SampleIndex::Name, Form::Value)),
    SIZES_PACKED => Some((SampleIndex::Sizes, Form::Packed)),
    SIZES_ELEMENT => Some((SampleIndex::Sizes, Form::Element)),
    NOTES_PACKED => Some((SampleIndex::Notes, Form::Packed)),
    NOTES_ELEMENT => Some((SampleIndex::Notes, Form::Element)),
    COUNTS_PACKED => Some((SampleIndex::Counts, Form::Packed)),
    COUNTS_ELEMENT => Some((SampleIndex::Counts, Form::Element)),
    MARKS_PACKED => Some((SampleIndex::Marks, Form::Packed)),
    MARKS_ELEMENT => Some((SampleIndex::Marks, Form::Element)),
    ROWS_PACKED => Some((SampleIndex::Rows, Form::Packed)),
    ROWS_ELEMENT => Some((SampleIndex::Rows, Form::Element)),
    ON_VALUE => Some((SampleIndex::On, Form::Value)),
    _ => null_element(key, Sample::TAGS, SampleIndex::at),
  }
}

impl WriteFields for Sample {
  type Selector = SampleSelector;

  fn write_fields<P: Pass>(&self, sel: &SampleSelector, to: &mut P) -> Result<(), P::Stop> {
    to.field::<SingleOf<u32>, _>(&ID, Some(&self.id), sel.want_id())?;
    to.field::<SingleOf<Option<String>>, _>(&NAME, Some(&self.name), sel.want_name())?;
    to.field::<SingleOf<Vec<u32>>, _>(SIZES.packed(), Some(&self.sizes), sel.want_sizes())?;
    to.list::<SingleOf<Option<String>>, _, _>(&NOTES, self.notes.as_ref(), sel.want_notes())?;
    to.map::<SingleOf<String>, SingleOf<Option<u32>>, _, _, _>(
      &COUNTS,
      Some(&self.counts),
      sel.want_counts(),
    )?;
    to.field::<SingleOf<BTreeSet<u32>>, _>(MARKS.packed(), Some(&self.marks), sel.want_marks())?;
    to.list::<SingleOf<Vec<u32>>, _, _>(&ROWS, Some(&self.rows), sel.want_rows())?;
    to.field::<SingleOf<bool>, _>(&ON, Some(&self.on), sel.want_on())?;
    Ok(())
  }
}

impl WriteFields for PartialSample {
  type Selector = SampleSelector;

  fn write_fields<P: Pass>(&self, sel: &SampleSelector, to: &mut P) -> Result<(), P::Stop> {
    to.field::<ValueOf<u32>, _>(&ID, self.id.as_ref(), sel.want_id())?;
    to.field::<ValueOf<Option<String>>, _>(&NAME, self.name.as_ref(), sel.want_name())?;
    to.field::<ValueOf<Vec<u32>>, _>(SIZES.packed(), self.sizes.as_ref(), sel.want_sizes())?;
    to.list::<SingleOf<Option<String>>, _, _>(&NOTES, self.notes.as_ref(), sel.want_notes())?;
    to.map::<SingleOf<String>, SingleOf<Option<u32>>, _, _, _>(
      &COUNTS,
      self.counts.as_ref(),
      sel.want_counts(),
    )?;
    to.field::<ValueOf<BTreeSet<u32>>, _>(MARKS.packed(), self.marks.as_ref(), sel.want_marks())?;
    to.list::<SingleOf<Vec<u32>>, _, _>(&ROWS, self.rows.as_ref(), sel.want_rows())?;
    to.field::<ValueOf<bool>, _>(&ON, self.on.as_ref(), sel.want_on())?;
    Ok(())
  }
}

impl WriteFields for SampleRef<'_> {
  type Selector = SampleSelector;

  fn write_fields<P: Pass>(&self, sel: &SampleSelector, to: &mut P) -> Result<(), P::Stop> {
    to.field::<SingleOf<u32>, _>(&ID, Some(&self.id), sel.want_id())?;
    to.field::<SingleOf<Option<String>>, _>(&NAME, Some(&self.name), sel.want_name())?;
    to.field::<SingleOf<Vec<u32>>, _>(SIZES.packed(), Some(&self.sizes), sel.want_sizes())?;
    to.list::<SingleOf<Option<String>>, _, _>(&NOTES, self.notes.as_ref(), sel.want_notes())?;
    to.map::<SingleOf<String>, SingleOf<Option<u32>>, _, _, _>(
      &COUNTS,
      Some(&self.counts),
      sel.want_counts(),
    )?;
    to.field::<SingleOf<BTreeSet<u32>>, _>(MARKS.packed(), Some(&self.marks), sel.want_marks())?;
    to.list::<SingleOf<Vec<u32>>, _, _>(&ROWS, Some(&self.rows), sel.want_rows())?;
    to.field::<SingleOf<bool>, _>(&ON, Some(&self.on), sel.want_on())?;
    Ok(())
  }
}

impl WriteFields for PartialSampleRef<'_> {
  type Selector = SampleSelector;

  fn write_fields<P: Pass>(&self, sel: &SampleSelector, to: &mut P) -> Result<(), P::Stop> {
    to.field::<ValueOf<u32>, _>(&ID, self.id.as_ref(), sel.want_id())?;
    to.field::<ValueOf<Option<String>>, _>(&NAME, self.name.as_ref(), sel.want_name())?;
    to.field::<ValueOf<Vec<u32>>, _>(SIZES.packed(), self.sizes.as_ref(), sel.want_sizes())?;
    to.list::<SingleOf<Option<String>>, _, _>(&NOTES, self.notes.as_ref(), sel.want_notes())?;
    to.map::<SingleOf<String>, SingleOf<Option<u32>>, _, _, _>(
      &COUNTS,
      self.counts.as_ref(),
      sel.want_counts(),
    )?;
    to.field::<ValueOf<BTreeSet<u32>>, _>(MARKS.packed(), self.marks.as_ref(), sel.want_marks())?;
    to.list::<SingleOf<Vec<u32>>, _, _>(&ROWS, self.rows.as_ref(), sel.want_rows())?;
    to.field::<ValueOf<bool>, _>(&ON, self.on.as_ref(), sel.want_on())?;
    Ok(())
  }
}

impl Sample {
  /// `old` is what an earlier body of the message gave.
  fn __read(
    old: Option<Self>,
    r: &mut Reader<'_>,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    let at = r.offset();
    let mut id = None;
    let mut name = None;
    let mut sizes = None;
    let mut notes = None;
    let mut counts = None;
    let mut marks = None;
    let mut rows = None;
    let mut on = None;
    if let Some(old) = old {
      id = Some(old.id);
      name = Some(old.name);
      sizes = Some(old.sizes);
      notes = old.notes;
      counts = Some(old.counts);
      marks = Some(old.marks);
      rows = Some(old.rows);
      on = Some(old.on);
    }
    read_fields::<1, _>(r, cx, field_of, |field, record| {
      match field {
      SampleIndex::Id => record.value::<SingleOf<u32>, _>(&mut id),
      SampleIndex::Name => record.value::<SingleOf<Option<String>>, _>(&mut name),
      SampleIndex::Sizes => record.list::<SingleOf<Vec<u32>>, SingleOf<u32>, _, _>(&SIZES, &mut sizes),
      SampleIndex::Notes => record.list::<SingleOf<Vec<Option<String>>>, SingleOf<Option<String>>, _, _>(&NOTES, &mut notes),
      SampleIndex::Counts => record.map::<SingleOf<BTreeMap<String, Option<u32>>>, SingleOf<String>, SingleOf<Option<u32>>, _, _, _>(&COUNTS, &mut counts),
      SampleIndex::Marks => record.list::<SingleOf<BTreeSet<u32>>, SingleOf<u32>, _, _>(&MARKS, &mut marks),
      SampleIndex::Rows => record.list::<SingleOf<Vec<Vec<u32>>>, SingleOf<Vec<u32>>, _, _>(&ROWS, &mut rows),
      SampleIndex::On => record.value::<SingleOf<bool>, _>(&mut on),
    }
    })?;
    Ok(Self {
      id: finish_field::<SingleOf<u32>, _>(id, "Sample.id", at, cx)?,
      name: finish_field::<SingleOf<Option<String>>, _>(name, "Sample.name", at, cx)?,
      sizes: finish_field::<SingleOf<Vec<u32>>, _>(sizes, "Sample.sizes", at, cx)?,
      notes,
      counts: finish_field::<SingleOf<BTreeMap<String, Option<u32>>>, _>(
        counts,
        "Sample.counts",
        at,
        cx,
      )?,
      marks: finish_field::<SingleOf<BTreeSet<u32>>, _>(marks, "Sample.marks", at, cx)?,
      rows: finish_field::<SingleOf<Vec<Vec<u32>>>, _>(rows, "Sample.rows", at, cx)?,
      on: finish_field::<SingleOf<bool>, _>(on, "Sample.on", at, cx)?,
    })
  }
}

impl<'de> DecodeBody<'de> for Sample {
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

impl<'de> PartialDecodeBody<'de, SampleSelector> for PartialSample {
  fn partial_decode_body(
    r: &mut Reader<'de>,
    sel: &SampleSelector,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    Self::default().partial_merge_body(r, sel, cx)
  }

  fn partial_merge_body(
    mut self,
    r: &mut Reader<'de>,
    sel: &SampleSelector,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    let wanted = |key| field_of(key).filter(|(field, _)| sel.contains(*field));
    read_fields::<1, _>(r, cx, wanted, |field, record| {
      match field {
      SampleIndex::Id => record.value_through::<ValueOf<u32>, _>(&mut self.id, sel.want_id()),
      SampleIndex::Name => record.value_through::<ValueOf<Option<String>>, _>(&mut self.name, sel.want_name()),
      SampleIndex::Sizes => record.list_through::<ValueOf<Vec<u32>>, SingleOf<u32>, _, _>(&SIZES, &mut self.sizes, sel.want_sizes()),
      SampleIndex::Notes => record.list_through::<ValueOf<Vec<Option<String>>>, SingleOf<Option<String>>, _, _>(&NOTES, &mut self.notes, sel.want_notes()),
      SampleIndex::Counts => record.map_through::<ValueOf<BTreeMap<String, Option<u32>>>, SingleOf<String>, SingleOf<Option<u32>>, _, _, _>(&COUNTS, &mut self.counts, sel.want_counts()),
      SampleIndex::Marks => record.list_through::<ValueOf<BTreeSet<u32>>, SingleOf<u32>, _, _>(&MARKS, &mut self.marks, sel.want_marks()),
      SampleIndex::Rows => record.list_through::<ValueOf<Vec<Vec<u32>>>, SingleOf<Vec<u32>>, _, _>(&ROWS, &mut self.rows, sel.want_rows()),
      SampleIndex::On => record.value_through::<ValueOf<bool>, _>(&mut self.on, sel.want_on()),
    }
    })?;
    Ok(self)
  }
}

impl<'a> DecodeBody<'a> for SampleRef<'a> {
  fn decode_body(r: &mut Reader<'a>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    let at = r.offset();
    let mut id = None;
    let mut name = None;
    let mut sizes = None;
    let mut notes = None;
    let mut counts = None;
    let mut marks = None;
    let mut rows = None;
    let mut on = None;
    read_fields::<1, _>(r, cx, field_of, |field, record| match field {
      SampleIndex::Id => record.value_ref::<u32>(&mut id),
      SampleIndex::Name => record.value_ref::<Option<String>>(&mut name),
      SampleIndex::Sizes => record.list_ref::<Vec<u32>, u32>(&SIZES, &mut sizes),
      SampleIndex::Notes => {
        record.list_ref::<Vec<Option<String>>, Option<String>>(&NOTES, &mut notes)
      }
      SampleIndex::Counts => {
        record.map_ref::<BTreeMap<String, Option<u32>>, String, Option<u32>>(&COUNTS, &mut counts)
      }
      SampleIndex::Marks => record.list_ref::<BTreeSet<u32>, u32>(&MARKS, &mut marks),
      SampleIndex::Rows => record.list_ref::<Vec<Vec<u32>>, Vec<u32>>(&ROWS, &mut rows),
      SampleIndex::On => record.value_ref::<bool>(&mut on),
    })?;
    Ok(Self {
      id: finish_field_ref::<u32>(id, "Sample.id", at, cx)?,
      name: finish_field_ref::<Option<String>>(name, "Sample.name", at, cx)?,
      sizes: finish_field_ref::<Vec<u32>>(sizes, "Sample.sizes", at, cx)?,
      notes,
      counts: finish_field_ref::<BTreeMap<String, Option<u32>>>(counts, "Sample.counts", at, cx)?,
      marks: finish_field_ref::<BTreeSet<u32>>(marks, "Sample.marks", at, cx)?,
      rows: finish_field_ref::<Vec<Vec<u32>>>(rows, "Sample.rows", at, cx)?,
      on: finish_field_ref::<bool>(on, "Sample.on", at, cx)?,
      __meta: Meta::new(),
    })
  }
}

impl<'a> PartialDecodeBody<'a, SampleSelector> for PartialSampleRef<'a> {
  fn partial_decode_body(
    r: &mut Reader<'a>,
    sel: &SampleSelector,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    let mut part = Self {
      id: None,
      name: None,
      sizes: None,
      notes: None,
      counts: None,
      marks: None,
      rows: None,
      on: None,
      __meta: Meta::new(),
    };
    let wanted = |key| field_of(key).filter(|(field, _)| sel.contains(*field));
    read_fields::<1, _>(r, cx, wanted, |field, record| match field {
      SampleIndex::Id => record.value_ref_through::<u32>(&mut part.id, sel.want_id()),
      SampleIndex::Name => {
        record.value_ref_through::<Option<String>>(&mut part.name, sel.want_name())
      }
      SampleIndex::Sizes => {
        record.list_ref_through::<Vec<u32>, u32>(&SIZES, &mut part.sizes, sel.want_sizes())
      }
      SampleIndex::Notes => record.list_ref_through::<Vec<Option<String>>, Option<String>>(
        &NOTES,
        &mut part.notes,
        sel.want_notes(),
      ),
      SampleIndex::Counts => record
        .map_ref_through::<BTreeMap<String, Option<u32>>, String, Option<u32>>(
          &COUNTS,
          &mut part.counts,
          sel.want_counts(),
        ),
      SampleIndex::Marks => {
        record.list_ref_through::<BTreeSet<u32>, u32>(&MARKS, &mut part.marks, sel.want_marks())
      }
      SampleIndex::Rows => {
        record.list_ref_through::<Vec<Vec<u32>>, Vec<u32>>(&ROWS, &mut part.rows, sel.want_rows())
      }
      SampleIndex::On => record.value_ref_through::<bool>(&mut part.on, sel.want_on()),
    })?;
    Ok(part)
  }
}

grost_proto::groto_codec! {
  message [] Sample;
  shapes [] 'a Sample = PartialSample, SampleRef<'a>, PartialSampleRef<'a>;
}

impl IntoOwnedShape<Groto, Sample> for SampleRef<'_> {
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto>) -> Result<Sample, DecodeError> {
    Ok(Sample {
      id: IntoOwnedShape::to_owned_shape(&self.id, cx)?,
      name: IntoOwnedShape::to_owned_shape(&self.name, cx)?,
      sizes: IntoOwnedShape::to_owned_shape(&self.sizes, cx)?,
      notes: IntoOwnedShape::to_owned_shape(&self.notes, cx)?,
      counts: IntoOwnedShape::to_owned_shape(&self.counts, cx)?,
      marks: IntoOwnedShape::to_owned_shape(&self.marks, cx)?,
      rows: IntoOwnedShape::to_owned_shape(&self.rows, cx)?,
      on: IntoOwnedShape::to_owned_shape(&self.on, cx)?,
    })
  }
}

impl IntoOwnedShape<Groto, PartialSample> for PartialSampleRef<'_> {
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto>) -> Result<PartialSample, DecodeError> {
    Ok(PartialSample {
      id: IntoOwnedShape::to_owned_shape(&self.id, cx)?,
      name: IntoOwnedShape::to_owned_shape(&self.name, cx)?,
      sizes: IntoOwnedShape::to_owned_shape(&self.sizes, cx)?,
      notes: IntoOwnedShape::to_owned_shape(&self.notes, cx)?,
      counts: IntoOwnedShape::to_owned_shape(&self.counts, cx)?,
      marks: IntoOwnedShape::to_owned_shape(&self.marks, cx)?,
      rows: IntoOwnedShape::to_owned_shape(&self.rows, cx)?,
      on: IntoOwnedShape::to_owned_shape(&self.on, cx)?,
    })
  }
}
