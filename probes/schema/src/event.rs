//! Types of a user's own that borrow, as a derive writes them: a struct with lifetime parameters.
//! Such a type has one form. It is written, whole or through a selector, and it is read by
//! borrowing from the input. No partial shape is derived from it, and no borrowed or lazy one.
use crate::{comment::Comment, page_json::member};
use text::Json;
use traits::{body_codec, grost::*, groto::*, labelled::BytesMarker};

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

/// What names no flavor: the index, the selector, and what they say of the type. A selector borrows
/// nothing, so where a derive asks a field's type for its part, each lifetime is `'static`.
macro_rules! flavor_free {
  ($ty:ty, $name:literal, $index:ident, $selector:ident {
    $($field:ident: $part:ty = $variant:ident $tag:literal),* $(,)?
  }) => {
    #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
    #[repr(u32)]
    pub enum $index {
      $($variant = $tag),*
    }
    impl From<$index> for u32 {
      fn from(i: $index) -> u32 {
        i as u32
      }
    }
    #[derive(Clone, PartialEq, Eq, Hash, Debug)]
    pub struct $selector {
      $(pub $field: $part),*
    }
    impl Selector for $selector {
      const ALL: Self = Self { $($field: <$part as Selector>::ALL),* };
      const NONE: Self = Self { $($field: <$part as Selector>::NONE),* };
      fn is_all(&self) -> bool {
        true $(&& self.$field.is_all())*
      }
      fn is_none(&self) -> bool {
        true $(&& self.$field.is_none())*
      }
      fn is_subset_of(&self, wider: &Self) -> bool {
        true $(&& self.$field.is_subset_of(&wider.$field))*
      }
    }
    impl Selectable for $ty {
      type Selector = $selector;
      type Null = Never;
    }
    impl Message for $ty {
      type Index = $index;
      const NAME: &'static str = $name;
      fn selects(sel: &$selector, field: $index) -> bool {
        match field {
          $($index::$variant => !sel.$field.is_none()),*
        }
      }
    }
  };
}
flavor_free!(Event<'_, '_>, "Event", EventIndex, EventSelector {
  id: bool = Id 1,
  topic: <&'static str as Selectable>::Selector = Topic 2,
  data: bool = Data 3,
  labels: <Vec<&'static str> as Selectable>::Selector = Labels 4,
  note: <Option<&'static str> as Selectable>::Selector = Note 5,
});
flavor_free!(Notice<'_>, "Notice", NoticeIndex, NoticeSelector {
  event: Nested<<Event<'static, 'static> as Selectable>::Selector> = Event 1,
  to: Nested<<&'static Comment as Selectable>::Selector> = To 2,
  copies: Nested<<Vec<&'static Comment> as Selectable>::Selector> = Copies 3,
});

// --- the binary flavor
type EventObj<'a, 'b> = ObjectMarker<Event<'a, 'b>>;
type NoticeObj<'a> = ObjectMarker<Notice<'a>>;
type Sing<T> = <T as Encodable<Groto>>::Single;
type Elem<T> = <T as Encodable<Groto>>::Element;

body_codec!(['a, 'b] Event<'a, 'b>, EventObj<'a, 'b>, |s, sel, b, cx| {
  put_selected::<Sing<u32>, u32>(b, 1, Some(&s.id), sel.map(|s| &s.id), cx)?;
  put_selected::<Sing<&'a str>, &'a str>(b, 2, Some(&s.topic), sel.map(|s| &s.topic), cx)?;
  put_selected::<BytesMarker, &'b [u8]>(b, 3, Some(&s.data), sel.map(|s| &s.data), cx)?;
  put_selected::<Sing<Vec<&'a str>>, Vec<&'a str>>(b, 4, Some(&s.labels), sel.map(|s| &s.labels), cx)?;
  put_selected::<Sing<Option<&'b str>>, Option<&'b str>>(b, 5, Some(&s.note), sel.map(|s| &s.note), cx)
});
impl<'a, 'b> Encodable<Groto> for Event<'a, 'b> {
  type Value = EventObj<'a, 'b>;
  type Single = EventObj<'a, 'b>;
  type Element = EventObj<'a, 'b>;
  const STREAM_ELEMENT: Option<WireType> = None;
}
body_codec!(['a] Notice<'a>, NoticeObj<'a>, |s, sel, b, cx| {
  let event = sel.map(|s| s.event.get());
  let to = sel.map(|s| s.to.get());
  let copies = sel.map(|s| s.copies.get());
  put_selected::<Sing<Event<'a, 'a>>, Event<'a, 'a>>(b, 1, Some(&s.event), event.as_deref(), cx)?;
  put_selected::<Sing<&'a Comment>, &'a Comment>(b, 2, Some(&s.to), to.as_deref(), cx)?;
  put_selected::<Sing<Vec<&'a Comment>>, Vec<&'a Comment>>(b, 3, Some(&s.copies), copies.as_deref(), cx)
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
  out.push('{');
  member::<One<u32>, u32>("id", Some(&e.id), sel.map(|s| &s.id), out, cx)?;
  member::<One<&str>, &str>("topic", Some(&e.topic), sel.map(|s| &s.topic), out, cx)?;
  member::<BytesMarker, &[u8]>("data", Some(&e.data), sel.map(|s| &s.data), out, cx)?;
  member::<One<Vec<&str>>, Vec<&str>>("labels", Some(&e.labels), sel.map(|s| &s.labels), out, cx)?;
  member::<One<Option<&str>>, Option<&str>>("note", Some(&e.note), sel.map(|s| &s.note), out, cx)?;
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
