//! Types of a user's own that borrow, as a derive writes them: a struct with lifetime parameters.
//! Such a type has one form. It is written, whole or through a selector, and it is read by
//! borrowing from the input. No partial shape is derived from it, and no borrowed or lazy one.
use crate::{comment::Comment, page_json::member};
use text::Json;
use traits::{body_codec, grost::*, groto::*, labelled::BytesMarker, message_selector};

#[derive(Clone, Debug, PartialEq)]
pub struct Event<'a, 'b> {
  /// `tag = 1`
  pub id: u32,
  /// `tag = 2`
  pub topic: &'a str,
  /// `tag = 3, bytes`
  pub data: &'b [u8],
  /// `tag = 4`
  pub labels: Vec<&'a str>,
  /// `tag = 5`
  pub note: Option<&'b str>,
}
/// Two of its fields point to messages. An input holds bytes and no `Comment`, so nothing can be
/// read into them. The derive sees the references, and writes no `Decode`.
#[derive(Clone, Debug, PartialEq)]
pub struct Notice<'a> {
  /// `tag = 1`: a message that borrows is a field like any other.
  pub event: Event<'a, 'a>,
  /// `tag = 2`
  pub to: &'a Comment,
  /// `tag = 3`
  pub copies: Vec<&'a Comment>,
}

// What names no flavor. A selector borrows nothing, so where a derive asks a field's type for its
// part, each lifetime is `'static`.
message_selector!(EventSelector [] EventIndex 1 {
  id set_id: <u32 as Selectable>::Selector = Id 0,
  topic set_topic: <&'static str as Selectable>::Selector = Topic 1,
  data set_data: <BytesMarker as Marker>::Selector = Data 2,
  labels set_labels: <Vec<&'static str> as Selectable>::Selector = Labels 3,
  note set_note: <Option<&'static str> as Selectable>::Selector = Note 4,
});
message_selector!(NoticeSelector [] NoticeIndex 1 {
  event set_event: <Event<'static, 'static> as Selectable>::Selector = Event 0,
  to set_to: <&'static Comment as Selectable>::Selector = To 1,
  copies set_copies: <Vec<&'static Comment> as Selectable>::Selector = Copies 2,
});
impl Selectable for Event<'_, '_> {
  type Selector = EventSelector;
  type Null = Never;
}
impl Message for Event<'_, '_> {
  type Index = EventIndex;
  const NAME: &'static str = "Event";
  fn selects(sel: &EventSelector, field: EventIndex) -> bool {
    sel.contains(field)
  }
}
impl Selectable for Notice<'_> {
  type Selector = NoticeSelector;
  type Null = Never;
}
impl Message for Notice<'_> {
  type Index = NoticeIndex;
  const NAME: &'static str = "Notice";
  fn selects(sel: &NoticeSelector, field: NoticeIndex) -> bool {
    sel.contains(field)
  }
}

// --- the binary flavor
type EventObj<'a, 'b> = ObjectMarker<Event<'a, 'b>>;
type NoticeObj<'a> = ObjectMarker<Notice<'a>>;
type Sing<T> = <T as Encodable<Groto>>::Single;
type Elem<T> = <T as Encodable<Groto>>::Element;

body_codec!(['a, 'b] Event<'a, 'b>, EventObj<'a, 'b>, |s, sel, b, cx| {
  let all = EventSelector::ALL;
  let sel = sel.unwrap_or(&all);
  put_selected::<Sing<u32>, u32>(b, 1, Some(&s.id), sel.id(), cx)?;
  put_selected::<Sing<&'a str>, &'a str>(b, 2, Some(&s.topic), sel.topic(), cx)?;
  put_selected::<BytesMarker, &'b [u8]>(b, 3, Some(&s.data), sel.data(), cx)?;
  put_selected::<Sing<Vec<&'a str>>, Vec<&'a str>>(b, 4, Some(&s.labels), sel.labels(), cx)?;
  put_selected::<Sing<Option<&'b str>>, Option<&'b str>>(b, 5, Some(&s.note), sel.note(), cx)
});
impl<'a, 'b> Encodable<Groto> for Event<'a, 'b> {
  type Value = EventObj<'a, 'b>;
  type Single = EventObj<'a, 'b>;
  type Element = EventObj<'a, 'b>;
  const STREAM_ELEMENT: Option<WireType> = None;
}
body_codec!(['a] Notice<'a>, NoticeObj<'a>, |s, sel, b, cx| {
  let all = NoticeSelector::ALL;
  let sel = sel.unwrap_or(&all);
  put_selected::<Sing<Event<'a, 'a>>, Event<'a, 'a>>(b, 1, Some(&s.event), sel.event(), cx)?;
  put_selected::<Sing<&'a Comment>, &'a Comment>(b, 2, Some(&s.to), sel.to(), cx)?;
  put_selected::<Sing<Vec<&'a Comment>>, Vec<&'a Comment>>(b, 3, Some(&s.copies), sel.copies(), cx)
});
impl<'a> Encodable<Groto> for Notice<'a> {
  type Value = NoticeObj<'a>;
  type Single = NoticeObj<'a>;
  type Element = NoticeObj<'a>;
  const STREAM_ELEMENT: Option<WireType> = None;
}

/// No constant and no classifier depends on what is borrowed, so the lifetimes are left out here.
fn field_of(key: Key) -> Option<(EventIndex, Form)> {
  match key.tag {
    1 => value_form::<u32>(key).map(|form| (EventIndex::Id, form)),
    2 => value_form::<&str>(key).map(|form| (EventIndex::Topic, form)),
    3 => leaf_form::<BytesMarker>(key).map(|form| (EventIndex::Data, form)),
    4 => list_form::<Sing<&str>>(key).map(|form| (EventIndex::Labels, form)),
    5 => value_form::<Option<&str>>(key).map(|form| (EventIndex::Note, form)),
    _ => None,
  }
}
/// The input lives at least as long as everything that is borrowed from it. A missing field is what
/// the decoder of its type makes of a null, because there is no `absent` to ask.
fn read<'de, 'a, 'b>(
  mut r: Reader<'de>,
  cx: &mut DecodeCx<'_, Groto>,
) -> Result<Event<'a, 'b>, DecodeError>
where
  'de: 'a + 'b,
{
  let mut labels = Fill::<Vec<&'a str>>::default();
  let (mut id, mut topic, mut data, mut note) = (None, None, None, None);
  loop {
    let start = r.pos();
    let Some(key) = r.key()? else { break };
    match field_of(key) {
      Some((EventIndex::Id, form)) => {
        one_value(form)?;
        id = Some(<u32 as Decode<'de, Groto, Sing<u32>>>::decode(&mut r, cx)?)
      }
      Some((EventIndex::Topic, form)) => {
        one_value(form)?;
        topic = Some(<&'a str as Decode<'de, Groto, Sing<&'a str>>>::decode(
          &mut r, cx,
        )?)
      }
      Some((EventIndex::Data, form)) => {
        one_value(form)?;
        data = Some(<&'b [u8] as Decode<'de, Groto, BytesMarker>>::decode(
          &mut r, cx,
        )?)
      }
      Some((EventIndex::Labels, form)) => labels.record::<Elem<&'a str>, &'a str>(
        (form, start, key.tag),
        &mut r,
        cx,
        |r, cx| <Vec<&'a str> as Decode<'de, Groto, Sing<Vec<&'a str>>>>::decode(r, cx),
        |r, cx| <&'a str as Decode<'de, Groto, Sing<&'a str>>>::decode(r, cx),
        || <&'a str as Decode<'de, Groto, Sing<&'a str>>>::null(),
      )?,
      Some((EventIndex::Note, form)) => {
        one_value(form)?;
        note = Some(<Option<&'b str> as Decode<
          'de,
          Groto,
          Sing<Option<&'b str>>,
        >>::decode(&mut r, cx)?)
      }
      None => r.skip(key)?,
    }
  }
  Ok(Event {
    id: id.ok_or("Event.id")?,
    topic: topic.ok_or("Event.topic")?,
    data: data.ok_or("Event.data")?,
    labels: labels.list.ok_or("Event.labels")?,
    note: match note {
      Some(v) => v,
      None => <Option<&'b str> as Decode<'de, Groto, Sing<Option<&'b str>>>>::null()
        .ok_or("Event.note")?,
    },
  })
}
impl<'de, 'a, 'b> Decode<'de, Groto, EventObj<'a, 'b>> for Event<'a, 'b>
where
  'de: 'a + 'b,
{
  fn decode(r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    read(r.sub()?, cx)
  }
}
pub fn decode<'de, 'a, 'b>(body: &'de [u8], ctx: &Context) -> Result<Event<'a, 'b>, DecodeError>
where
  'de: 'a + 'b,
{
  read(Reader::new(body), &mut DecodeCx::new(ctx, 1 << 20))
}

// --- the text flavor: it writes an event, and has no bytes to lend
fn write_text(
  e: &Event<'_, '_>,
  sel: Option<&EventSelector>,
  out: &mut String,
  cx: &mut WriteCx<'_, Json>,
) -> Result<(), EncodeError> {
  type One<T> = <T as Encodable<Json>>::Single;
  let all = EventSelector::ALL;
  let sel = sel.unwrap_or(&all);
  out.push('{');
  member::<One<u32>, u32>("id", Some(&e.id), sel.id(), out, cx)?;
  member::<One<&str>, &str>("topic", Some(&e.topic), sel.topic(), out, cx)?;
  member::<BytesMarker, &[u8]>("data", Some(&e.data), sel.data(), out, cx)?;
  member::<One<Vec<&str>>, Vec<&str>>("labels", Some(&e.labels), sel.labels(), out, cx)?;
  member::<One<Option<&str>>, Option<&str>>("note", Some(&e.note), sel.note(), out, cx)?;
  out.push('}');
  Ok(())
}
impl<'a, 'b> Encode<Json, EventObj<'a, 'b>> for Event<'a, 'b> {
  fn encoded_len(&self, cx: &mut SizeCx<'_, Json>) -> usize {
    let mut text = String::new();
    let _ = write_text(self, None, &mut text, &mut WriteCx { ctx: cx.ctx });
    text.len()
  }
  fn encode(&self, out: &mut String, cx: &mut WriteCx<'_, Json>) -> Result<(), EncodeError> {
    write_text(self, None, out, cx)
  }
}
impl<'a, 'b> PartialEncode<Json, EventObj<'a, 'b>> for Event<'a, 'b> {
  fn partial_encoded_len(&self, sel: &EventSelector, cx: &mut SizeCx<'_, Json>) -> usize {
    let mut text = String::new();
    let _ = write_text(self, Some(sel), &mut text, &mut WriteCx { ctx: cx.ctx });
    text.len()
  }
  fn partial_encode(
    &self,
    sel: &EventSelector,
    out: &mut String,
    cx: &mut WriteCx<'_, Json>,
  ) -> Result<(), EncodeError> {
    write_text(self, Some(sel), out, cx)
  }
}
impl<'a, 'b> Encodable<Json> for Event<'a, 'b> {
  type Value = EventObj<'a, 'b>;
  type Single = EventObj<'a, 'b>;
  type Element = EventObj<'a, 'b>;
  const STREAM_ELEMENT: Option<()> = None;
}
