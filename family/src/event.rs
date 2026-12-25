//! ```text
//! struct Event<'a, 'b> {
//!   id: u32 = 1              topic: &'a str = 2     data: &'b [u8] = 3     # `bytes`
//!   labels: Vec<&'a str> = 4   note: Option<&'b str> = 5
//! }
//! ```

use grost_proto::{
  context::DecodeCx,
  error::DecodeError,
  groto::{
    DecodeBody, Groto, Key, Pass, Reader, SingleOf, Whole, WriteFields,
    field::{Form, Head, finish_field, null_element, read_fields},
    stream::StreamIds,
  },
  marker::{BytesMarker, Marker},
  shape::{Message, Never, Selectable, ascending},
};

/// Something that happened, as it borrows from whoever tells of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Event<'a, 'b> {
  /// The number of the event.
  pub id: u32,
  /// What it is about.
  pub topic: &'a str,
  /// What it carries.
  pub data: &'b [u8],
  /// Its labels.
  pub labels: Vec<&'a str>,
  /// A note on it.
  pub note: Option<&'b str>,
}

grost_proto::message_selector! {
  /// What is wanted of an [`Event`].
  tagged pub EventSelector [] EventIndex 1 {
    id want_id set_id: <u32 as Selectable>::Selector = Id 0,
    topic want_topic set_topic: <&'static str as Selectable>::Selector = Topic 1,
    data want_data set_data: <BytesMarker as Marker>::Selector = Data 2,
    labels want_labels set_labels: <Vec<&'static str> as Selectable>::Selector = Labels 3,
    note want_note set_note: <Option<&'static str> as Selectable>::Selector = Note 4,
  }
}

impl Selectable for Event<'_, '_> {
  type Selector = EventSelector;
  type Null = Never;
}

impl Message for Event<'_, '_> {
  type Index = EventIndex;
  const NAME: &'static str = "Event";
  const TAGS: &'static [u32] = ascending(&[1, 2, 3, 4, 5]);

  fn selects(sel: &Self::Selector, field: EventIndex) -> bool {
    sel.contains(field)
  }
}

const ID: Head = Head::field::<SingleOf<u32>>(1);
const TOPIC: Head = Head::field::<SingleOf<&'static str>>(2);
const DATA: Head = Head::field::<BytesMarker>(3);
const LABELS: StreamIds = StreamIds::list::<SingleOf<&'static str>>(4);
const NOTE: Head = Head::field::<SingleOf<Option<&'static str>>>(5);

/// Which field a record belongs to, and in which form. `None`: an unknown field.
#[inline(always)]
fn field_of(key: Key) -> Option<(EventIndex, Form)> {
  const ID_VALUE: u32 = ID.identifier();
  const TOPIC_VALUE: u32 = TOPIC.identifier();
  const DATA_VALUE: u32 = DATA.identifier();
  const LABELS_PACKED: u32 = LABELS.packed().identifier();
  const LABELS_ELEMENT: u32 = LABELS.element().identifier();
  const NOTE_VALUE: u32 = NOTE.identifier();
  match key.identifier() {
    ID_VALUE => Some((EventIndex::Id, Form::Value)),
    TOPIC_VALUE => Some((EventIndex::Topic, Form::Value)),
    DATA_VALUE => Some((EventIndex::Data, Form::Value)),
    LABELS_PACKED => Some((EventIndex::Labels, Form::Packed)),
    LABELS_ELEMENT => Some((EventIndex::Labels, Form::Element)),
    NOTE_VALUE => Some((EventIndex::Note, Form::Value)),
    _ => null_element(key, Event::TAGS, EventIndex::at),
  }
}

impl Whole for Event<'_, '_> {
  type Selector = EventSelector;
}

impl WriteFields<EventSelector> for Event<'_, '_> {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &EventSelector, to: &mut P) -> Result<(), P::Stop> {
    let Self {
      id,
      topic,
      data,
      labels,
      note,
    } = self;
    to.field::<SingleOf<u32>, _>(&ID, Some(id), sel.want_id())?;
    to.field::<SingleOf<&str>, _>(&TOPIC, Some(topic), sel.want_topic())?;
    to.field::<BytesMarker, _>(&DATA, Some(data), sel.want_data())?;
    to.field::<SingleOf<Vec<&str>>, _>(LABELS.packed(), Some(labels), sel.want_labels())?;
    to.field::<SingleOf<Option<&str>>, _>(&NOTE, Some(note), sel.want_note())?;
    Ok(())
  }
}

impl<'a, 'b> Event<'a, 'b> {
  /// `old` is what an earlier body of the message gave.
  #[deny(unused_variables)]
  fn __read<'de: 'a + 'b>(
    old: Option<Self>,
    r: &mut Reader<'de>,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    let at = r.offset();
    let mut id = None;
    let mut topic = None;
    let mut data = None;
    let mut labels = None;
    let mut note = None;
    if let Some(Self {
      id: old_id,
      topic: old_topic,
      data: old_data,
      labels: old_labels,
      note: old_note,
    }) = old
    {
      id = Some(old_id);
      topic = Some(old_topic);
      data = Some(old_data);
      labels = Some(old_labels);
      note = Some(old_note);
    }
    read_fields::<1, _, _>(r, cx, field_of, |field, record| match field {
      EventIndex::Id => record.value::<SingleOf<u32>, _>(&mut id),
      EventIndex::Topic => record.value::<SingleOf<&'a str>, _>(&mut topic),
      EventIndex::Data => record.value::<BytesMarker, _>(&mut data),
      EventIndex::Labels => {
        record.list::<SingleOf<Vec<&'a str>>, SingleOf<&'a str>, _, _>(&LABELS, &mut labels)
      }
      EventIndex::Note => record.value::<SingleOf<Option<&'b str>>, _>(&mut note),
    })?;
    Ok(Self {
      id: finish_field::<SingleOf<u32>, _, _>(id, "Event.id", at, cx)?,
      topic: finish_field::<SingleOf<&'a str>, _, _>(topic, "Event.topic", at, cx)?,
      data: finish_field::<BytesMarker, _, _>(data, "Event.data", at, cx)?,
      labels: finish_field::<SingleOf<Vec<&'a str>>, _, _>(labels, "Event.labels", at, cx)?,
      note: finish_field::<SingleOf<Option<&'b str>>, _, _>(note, "Event.note", at, cx)?,
    })
  }
}

impl<'de: 'a + 'b, 'a, 'b> DecodeBody<'de> for Event<'a, 'b> {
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

grost_proto::groto_codec! {
  message ['a, 'b] Event<'a, 'b>;
  read ['de: 'a + 'b, 'a, 'b] 'de Event<'a, 'b> as Event<'a, 'b>;
}
