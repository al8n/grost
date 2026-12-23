//! A message that contains itself, as a derive writes it. A derive sees the name `Comment` and
//! cannot know what it is. So the borrowed shapes write projections, a setter takes the new value
//! for one that left something out, and a selector nests, whatever the field's type turns out to
//! be.
use core::mem;
use traits::{body_codec, grost::*, groto::*, groto_lazy::*, numbers::Numbers, vec_lists};

#[derive(Clone, Debug, PartialEq)]
pub struct Comment {
  pub id: u32,
  pub text: String,
  pub marks: Vec<u32>,
  pub replies: Vec<Comment>,
  pub quoted: Option<Box<Comment>>,
}
type Marks = Vec<u32>;
type Replies = Vec<Comment>;
type Quoted = Option<Box<Comment>>;

#[derive(Clone, Debug, PartialEq)]
pub struct PartialComment {
  pub id: Option<u32>,
  pub text: Option<String>,
  pub marks: Option<<Marks as OwnedShape>::PartialValue>,
  pub replies: Option<<Replies as OwnedShape>::PartialValue>,
  pub quoted: Option<<Quoted as OwnedShape>::PartialValue>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(u32)]
pub enum CommentIndex {
  Id = 1,
  Text = 2,
  Marks = 3,
  Replies = 4,
  Quoted = 5,
}
impl From<CommentIndex> for u32 {
  fn from(i: CommentIndex) -> u32 {
    i as u32
  }
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CommentSelector {
  pub id: bool,
  pub text: bool,
  pub marks: <Marks as Selectable>::Selector,
  pub replies: Nested<<Replies as Selectable>::Selector>,
  pub quoted: Nested<<Quoted as Selectable>::Selector>,
}
impl Selector for CommentSelector {
  const ALL: Self = Self {
    id: true,
    text: true,
    marks: <<Marks as Selectable>::Selector as Selector>::ALL,
    replies: Nested::ALL,
    quoted: Nested::ALL,
  };
  const NONE: Self = Self {
    id: false,
    text: false,
    marks: <<Marks as Selectable>::Selector as Selector>::NONE,
    replies: Nested::NONE,
    quoted: Nested::NONE,
  };
  fn is_all(&self) -> bool {
    self.id && self.text && self.marks.is_all() && self.replies.is_all() && self.quoted.is_all()
  }
  fn is_none(&self) -> bool {
    !self.id
      && !self.text
      && self.marks.is_none()
      && self.replies.is_none()
      && self.quoted.is_none()
  }
  fn is_subset_of(&self, wider: &Self) -> bool {
    self.id.is_subset_of(&wider.id)
      && self.text.is_subset_of(&wider.text)
      && self.marks.is_subset_of(&wider.marks)
      && self.replies.is_subset_of(&wider.replies)
      && self.quoted.is_subset_of(&wider.quoted)
  }
}
impl CommentSelector {
  pub fn contains(&self, field: CommentIndex) -> bool {
    match field {
      CommentIndex::Id => self.id,
      CommentIndex::Text => self.text,
      CommentIndex::Marks => !self.marks.is_none(),
      CommentIndex::Replies => !self.replies.is_none(),
      CommentIndex::Quoted => !self.quoted.is_none(),
    }
  }
}

impl Selectable for Comment {
  type Selector = CommentSelector;
  type Null = Never;
}
impl OwnedShape for Comment {
  type Partial = PartialComment;
  type PartialValue = PartialComment;
  fn absent() -> Option<Self> {
    None
  }
  fn into_partial(self) -> PartialComment {
    PartialComment {
      id: self.id.into_partial_value(),
      text: self.text.into_partial_value(),
      marks: self.marks.into_partial_value(),
      replies: self.replies.into_partial_value(),
      quoted: self.quoted.into_partial_value(),
    }
  }
  fn into_partial_value(self) -> Option<PartialComment> {
    Some(self.into_partial())
  }
  fn complete(p: PartialComment) -> Result<Self, Incomplete> {
    Ok(Comment {
      id: p.id.ok_or("Comment.id")?,
      text: p.text.ok_or("Comment.text")?,
      marks: <Marks as OwnedShape>::complete_value(p.marks.ok_or("Comment.marks")?)?,
      replies: <Replies as OwnedShape>::complete_value(p.replies.ok_or("Comment.replies")?)?,
      quoted: match p.quoted {
        Some(v) => <Quoted as OwnedShape>::complete_value(v)?,
        None => <Quoted as OwnedShape>::absent().ok_or("Comment.quoted")?,
      },
    })
  }
  fn complete_value(p: PartialComment) -> Result<Self, Incomplete> {
    Self::complete(p)
  }
}
impl Message for Comment {
  type Index = CommentIndex;
  const NAME: &'static str = "Comment";
  fn selects(sel: &Self::Selector, field: CommentIndex) -> bool {
    sel.contains(field)
  }
}
impl Keep<CommentSelector> for PartialComment {
  fn keep(&mut self, sel: &CommentSelector) -> Result<(), Edited> {
    keep_field(&mut self.id, &sel.id)?;
    keep_field(&mut self.text, &sel.text)?;
    keep_field(&mut self.marks, &sel.marks)?;
    keep_field(&mut self.replies, &*sel.replies.get())?;
    keep_field(&mut self.quoted, &*sel.quoted.get())
  }
}

// --- the binary flavor
type Obj = ObjectMarker<Comment>;
type Val<T> = <T as Encodable<Groto>>::Value;
type Sing<T> = <T as Encodable<Groto>>::Single;
type Elem<T> = <T as Encodable<Groto>>::Element;

fn field_of(key: Key) -> Option<(CommentIndex, Form)> {
  match key.tag {
    1 => value_form::<u32>(key).map(|form| (CommentIndex::Id, form)),
    2 => value_form::<String>(key).map(|form| (CommentIndex::Text, form)),
    3 => list_form::<Sing<u32>>(key).map(|form| (CommentIndex::Marks, form)),
    4 => list_form::<Sing<Comment>>(key).map(|form| (CommentIndex::Replies, form)),
    5 => value_form::<Quoted>(key).map(|form| (CommentIndex::Quoted, form)),
    _ => None,
  }
}

/// What a shape holds, by reference: the text, the two lists, and what is quoted.
struct Parts<'f, X, L, R, Q> {
  id: Option<&'f u32>,
  text: Option<&'f X>,
  marks: Option<&'f L>,
  replies: Option<&'f R>,
  quoted: Option<&'f Q>,
}
/// The one encode. `quoted` is written under `QM`: `Single` in a full shape, where it can be a
/// null, and `Value` in a partial one.
fn encode_fields<QM, X, L, R, Q>(
  p: Parts<'_, X, L, R, Q>,
  sel: Option<&CommentSelector>,
  b: &mut Vec<u8>,
  cx: &mut WriteCx<'_, Groto>,
) -> Result<(), EncodeError>
where
  QM: Wire<Groto, Selector = CommentSelector>,
  X: PartialEncode<Groto, Sing<String>>,
  L: PartialEncode<Groto, Sing<Marks>>,
  R: PartialEncode<Groto, Sing<Replies>>,
  Q: PartialEncode<Groto, QM>,
{
  let replies = sel.map(|s| s.replies.get());
  let quoted = sel.map(|s| s.quoted.get());
  put_selected::<Sing<u32>, u32>(b, 1, p.id, sel.map(|s| &s.id), cx)?;
  put_selected::<Sing<String>, X>(b, 2, p.text, sel.map(|s| &s.text), cx)?;
  put_selected::<Sing<Marks>, L>(b, 3, p.marks, sel.map(|s| &s.marks), cx)?;
  put_selected::<Sing<Replies>, R>(b, 4, p.replies, replies.as_deref(), cx)?;
  put_selected::<QM, Q>(b, 5, p.quoted, quoted.as_deref(), cx)
}
fn forward_fields<QM, X, L, R, Q>(
  p: Parts<'_, X, L, R, Q>,
  b: &mut Vec<u8>,
  cx: &mut WriteCx<'_, Groto>,
) -> Result<(), EncodeError>
where
  QM: Wire<Groto>,
  X: Forward<Groto, Sing<String>>,
  L: Forward<Groto, Sing<Marks>>,
  R: Forward<Groto, Sing<Replies>>,
  Q: Forward<Groto, QM>,
{
  put_field::<Sing<u32>, u32>(b, 1, p.id, &Forwarded, cx)?;
  put_field::<Sing<String>, X>(b, 2, p.text, &Forwarded, cx)?;
  put_field::<Sing<Marks>, L>(b, 3, p.marks, &Forwarded, cx)?;
  put_field::<Sing<Replies>, R>(b, 4, p.replies, &Forwarded, cx)?;
  put_field::<QM, Q>(b, 5, p.quoted, &Forwarded, cx)
}
body_codec!([] Comment, Obj, |s, sel, b, cx| {
  let p = Parts {
    id: Some(&s.id), text: Some(&s.text), marks: Some(&s.marks), replies: Some(&s.replies), quoted: Some(&s.quoted),
  };
  encode_fields::<Sing<Quoted>, _, _, _, _>(p, sel, b, cx)
});
body_codec!([] PartialComment, Obj, |s, sel, b, cx| {
  let p = Parts {
    id: s.id.as_ref(), text: s.text.as_ref(), marks: s.marks.as_ref(), replies: s.replies.as_ref(), quoted: s.quoted.as_ref(),
  };
  encode_fields::<Val<Quoted>, _, _, _, _>(p, sel, b, cx)
});
body_codec!(['a] CommentRef<'a>, Obj, |s, sel, b, cx| encode_fields::<Sing<Quoted>, _, _, _, _>(s.parts(), sel, b, cx));
body_codec!(['a] PartialCommentRef<'a>, Obj, |s, sel, b, cx| encode_fields::<Val<Quoted>, _, _, _, _>(s.parts(), sel, b, cx));

// --- the owned decoders
impl<'de> Decode<'de, Groto, Obj> for Comment {
  fn decode(r: &mut Reader<'de>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    let mut b = r.sub()?;
    let (mut marks, mut replies) = (Fill::<Marks>::default(), Fill::<Replies>::default());
    let (mut id, mut text, mut quoted) = (None, None, None);
    loop {
      let start = b.pos();
      let Some(key) = b.key()? else { break };
      match field_of(key) {
        Some((CommentIndex::Id, form)) => {
          one_value(form)?;
          id = Some(<u32 as Decode<'de, Groto, Sing<u32>>>::decode(&mut b, cx)?)
        }
        Some((CommentIndex::Text, form)) => {
          one_value(form)?;
          text = Some(<String as Decode<'de, Groto, Sing<String>>>::decode(
            &mut b, cx,
          )?)
        }
        Some((CommentIndex::Marks, form)) => marks.record::<Elem<u32>, u32>(
          (form, start, key.tag),
          &mut b,
          cx,
          |r, cx| <Marks as Decode<'de, Groto, Sing<Marks>>>::decode(r, cx),
          |r, cx| <u32 as Decode<'de, Groto, Sing<u32>>>::decode(r, cx),
          || None,
        )?,
        Some((CommentIndex::Replies, form)) => replies.record::<Elem<Comment>, Comment>(
          (form, start, key.tag),
          &mut b,
          cx,
          |r, cx| <Replies as Decode<'de, Groto, Sing<Replies>>>::decode(r, cx),
          |r, cx| <Comment as Decode<'de, Groto, Sing<Comment>>>::decode(r, cx),
          || <Comment as OwnedShape>::absent(),
        )?,
        Some((CommentIndex::Quoted, form)) => {
          one_value(form)?;
          quoted = Some(<Quoted as Decode<'de, Groto, Sing<Quoted>>>::decode(
            &mut b, cx,
          )?)
        }
        None => b.skip(key)?,
      }
    }
    Ok(Comment {
      id: id.ok_or("Comment.id")?,
      text: text.ok_or("Comment.text")?,
      marks: marks.list.ok_or("Comment.marks")?,
      replies: replies.list.ok_or("Comment.replies")?,
      quoted: match quoted {
        Some(v) => v,
        None => <Quoted as OwnedShape>::absent().ok_or("Comment.quoted")?,
      },
    })
  }
}
impl<'de> PartialDecode<'de, Groto, Obj> for PartialComment {
  fn partial_decode(
    r: &mut Reader<'de>,
    sel: &CommentSelector,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    type Pv<T> = <T as OwnedShape>::PartialValue;
    type Part<T> = <T as OwnedShape>::Partial;
    let mut b = r.sub()?;
    let (in_replies, in_quoted) = (sel.replies.get(), sel.quoted.get());
    let (mut marks, mut replies) = (Fill::<Pv<Marks>>::default(), Fill::<Pv<Replies>>::default());
    let (mut id, mut text, mut quoted) = (None, None, None);
    loop {
      let start = b.pos();
      let Some(key) = b.key()? else { break };
      match field_of(key).filter(|(f, _)| sel.contains(*f)) {
        Some((CommentIndex::Id, form)) => {
          one_value(form)?;
          id = Some(<u32 as Decode<'de, Groto, Sing<u32>>>::decode(&mut b, cx)?)
        }
        Some((CommentIndex::Text, form)) => {
          one_value(form)?;
          text = Some(<String as Decode<'de, Groto, Sing<String>>>::decode(
            &mut b, cx,
          )?)
        }
        Some((CommentIndex::Marks, form)) => marks.record::<Elem<u32>, Part<u32>>(
          (form, start, key.tag),
          &mut b,
          cx,
          |r, cx| {
            <Pv<Marks> as PartialDecode<'de, Groto, Val<Marks>>>::partial_decode(r, &sel.marks, cx)
          },
          |r, cx| {
            <Part<u32> as PartialDecode<'de, Groto, Sing<u32>>>::partial_decode(r, &sel.marks, cx)
          },
          || None,
        )?,
        Some((CommentIndex::Replies, form)) => replies.record::<Elem<Comment>, Part<Comment>>(
          (form, start, key.tag),
          &mut b,
          cx,
          |r, cx| {
            <Pv<Replies> as PartialDecode<'de, Groto, Val<Replies>>>::partial_decode(
              r,
              &*in_replies,
              cx,
            )
          },
          |r, cx| {
            <Part<Comment> as PartialDecode<'de, Groto, Sing<Comment>>>::partial_decode(
              r,
              &*in_replies,
              cx,
            )
          },
          || <Part<Comment> as PartialDecode<'de, Groto, Sing<Comment>>>::null(),
        )?,
        Some((CommentIndex::Quoted, form)) => {
          one_value(form)?;
          quoted = Some(
            <Pv<Quoted> as PartialDecode<'de, Groto, Val<Quoted>>>::partial_decode(
              &mut b,
              &*in_quoted,
              cx,
            )?,
          )
        }
        None => b.skip(key)?,
      }
    }
    Ok(PartialComment {
      id,
      text,
      marks: marks.list,
      replies: replies.list,
      quoted,
    })
  }
}

// --- the eager borrowed shapes
pub struct CommentRef<'a> {
  id: u32,
  text: &'a str,
  marks: Numbers<'a, u32>,
  replies: <Replies as Shape<Groto>>::Ref<'a>,
  quoted: <Quoted as Shape<Groto>>::Ref<'a>,
  meta: Meta<'a>,
}
pub struct PartialCommentRef<'a> {
  id: Option<u32>,
  text: Option<&'a str>,
  marks: Option<Numbers<'a, u32>>,
  replies: Option<<Replies as Shape<Groto>>::PartialRefValue<'a>>,
  quoted: Option<<Quoted as Shape<Groto>>::PartialRefValue<'a>>,
  /// The fields this shape holds, one bit each: a record of any other field is copied on forward.
  held: u8,
  meta: Meta<'a>,
}
const fn bit(f: CommentIndex) -> u8 {
  1 << (f as u8)
}
const FIELDS: [CommentIndex; 5] = [
  CommentIndex::Id,
  CommentIndex::Text,
  CommentIndex::Marks,
  CommentIndex::Replies,
  CommentIndex::Quoted,
];

impl<'a> CommentRef<'a> {
  pub fn set_text(&mut self, v: &'a str) {
    self.meta.dirty = true;
    self.text = v
  }
  fn parts(
    &self,
  ) -> Parts<
    '_,
    &'a str,
    Numbers<'a, u32>,
    <Replies as Shape<Groto>>::Ref<'a>,
    <Quoted as Shape<Groto>>::Ref<'a>,
  > {
    Parts {
      id: Some(&self.id),
      text: Some(&self.text),
      marks: Some(&self.marks),
      replies: Some(&self.replies),
      quoted: Some(&self.quoted),
    }
  }
}
impl<'a> PartialCommentRef<'a> {
  /// The name of a leaf says that nothing can come in with it, so what was checked stays checked.
  pub fn set_text(&mut self, v: &'a str) {
    self.meta.set_leaf();
    self.held |= bit(CommentIndex::Text);
    self.text = Some(v)
  }
  /// The name `Comment` says nothing, so what comes in may have left something out.
  pub fn set_replies(&mut self, v: Option<<Replies as Shape<Groto>>::PartialRefValue<'a>>) {
    self.meta.set_message(true);
    self.held |= bit(CommentIndex::Replies);
    self.replies = v
  }
  pub fn set_quoted(&mut self, v: Option<<Quoted as Shape<Groto>>::PartialRefValue<'a>>) {
    *self.quoted_mut() = v
  }
  pub fn quoted_mut(&mut self) -> &mut Option<<Quoted as Shape<Groto>>::PartialRefValue<'a>> {
    self.meta.set_message(true);
    self.held |= bit(CommentIndex::Quoted);
    &mut self.quoted
  }
  /// Checks what decoding skipped, here and below, and remembers that it passed.
  pub fn validate(&mut self, ctx: &Context) -> Result<(), EncodeError> {
    <Self as Forward<Groto, Obj>>::check(self, ctx)?;
    self.meta.checked = true;
    Ok(())
  }
  fn parts(
    &self,
  ) -> Parts<
    '_,
    &'a str,
    Numbers<'a, u32>,
    <Replies as Shape<Groto>>::PartialRefValue<'a>,
    <Quoted as Shape<Groto>>::PartialRefValue<'a>,
  > {
    Parts {
      id: self.id.as_ref(),
      text: self.text.as_ref(),
      marks: self.marks.as_ref(),
      replies: self.replies.as_ref(),
      quoted: self.quoted.as_ref(),
    }
  }
}
/// Reads each record whose field is not in `held`, by the field's own type, and keeps nothing. It
/// asks for the form of each value, at every depth. A field that is missing or that comes twice is
/// no matter here.
fn check_fields(
  mut b: Reader<'_>,
  held: u8,
  cx: &mut DecodeCx<'_, Groto>,
) -> Result<(), DecodeError> {
  while let Some(key) = b.key()? {
    match field_of(key).filter(|(f, _)| held & bit(*f) == 0) {
      None => b.skip(key)?,
      Some((CommentIndex::Id, form)) => check_value::<u32>(form, &mut b, cx)?,
      Some((CommentIndex::Text, form)) => check_value::<String>(form, &mut b, cx)?,
      Some((CommentIndex::Marks, form)) => check_list::<u32>(form, &mut b, cx)?,
      Some((CommentIndex::Replies, form)) => check_list::<Comment>(form, &mut b, cx)?,
      Some((CommentIndex::Quoted, form)) => check_value::<Quoted>(form, &mut b, cx)?,
    }
  }
  Ok(())
}
impl Forward<Groto, Obj> for CommentRef<'_> {
  fn forward_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize {
    let mut b = Vec::new();
    let _ = <Self as Forward<Groto, Obj>>::forward(
      self,
      &mut Out { buf: &mut b },
      &mut WriteCx { ctx: cx.ctx },
    );
    b.len()
  }
  fn forward(&self, out: &mut Out<'_>, cx: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
    if !self.meta.dirty {
      put_body(out, self.meta.source);
      return Ok(());
    }
    let mut b = Vec::new();
    forward_fields::<Sing<Quoted>, _, _, _, _>(self.parts(), &mut b, cx)?;
    if self.meta.unknown > 0 {
      for raw in undecoded(self.meta.source, |key| field_of(key).is_none()) {
        b.extend_from_slice(raw)
      }
    }
    put_body(out, &b);
    Ok(())
  }
}
impl Forward<Groto, Obj> for PartialCommentRef<'_> {
  fn check(&self, ctx: &Context) -> Result<(), EncodeError> {
    if !self.meta.unchecked() {
      return Ok(());
    }
    #[cfg(test)]
    crate::tests::note_a_check();
    if self.meta.unselected {
      let mut cx = DecodeCx::<Groto>::new(ctx, usize::MAX);
      check_fields(Reader::new(self.meta.source), self.held, &mut cx)?
    }
    if self.meta.below {
      if let Some(v) = &self.replies {
        Forward::<Groto, Val<Replies>>::check(v, ctx)?
      }
      if let Some(v) = &self.quoted {
        Forward::<Groto, Val<Quoted>>::check(v, ctx)?
      }
    }
    Ok(())
  }
  fn forward_len(&self, cx: &mut SizeCx<'_, Groto>) -> usize {
    let mut b = Vec::new();
    let _ = <Self as Forward<Groto, Obj>>::forward(
      self,
      &mut Out { buf: &mut b },
      &mut WriteCx { ctx: cx.ctx },
    );
    b.len()
  }
  fn forward(&self, out: &mut Out<'_>, cx: &mut WriteCx<'_, Groto>) -> Result<(), EncodeError> {
    if !self.meta.dirty {
      put_body(out, self.meta.source);
      return Ok(());
    }
    let mut b = Vec::new();
    forward_fields::<Val<Quoted>, _, _, _, _>(self.parts(), &mut b, cx)?;
    if self.meta.unselected || self.meta.unknown > 0 {
      let mine = |key| field_of(key).is_some_and(|(f, _)| self.held & bit(f) != 0);
      for raw in undecoded(self.meta.source, |key| !mine(key)) {
        b.extend_from_slice(raw)
      }
    }
    put_body(out, &b);
    Ok(())
  }
}
impl<'a> IntoOwnedShape<Groto, Comment> for CommentRef<'a> {
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto>) -> Result<Comment, DecodeError> {
    Ok(Comment {
      id: self.id,
      text: String::from(self.text),
      marks: <Numbers<'a, u32> as IntoOwnedShape<Groto, Marks>>::to_owned_shape(&self.marks, cx)?,
      replies:
        <<Replies as Shape<Groto>>::Ref<'a> as IntoOwnedShape<Groto, Replies>>::to_owned_shape(
          &self.replies,
          cx,
        )?,
      quoted: <<Quoted as Shape<Groto>>::Ref<'a> as IntoOwnedShape<Groto, Quoted>>::to_owned_shape(
        &self.quoted,
        cx,
      )?,
    })
  }
}
impl<'a> IntoOwnedShape<Groto, PartialComment> for PartialCommentRef<'a> {
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto>) -> Result<PartialComment, DecodeError> {
    type Pv<T> = <T as OwnedShape>::PartialValue;
    let marks = match &self.marks {
      Some(v) => {
        Some(<Numbers<'a, u32> as IntoOwnedShape<Groto, Pv<Marks>>>::to_owned_shape(v, cx)?)
      }
      None => None,
    };
    let replies =
      match &self.replies {
        Some(v) => {
          Some(
            <<Replies as Shape<Groto>>::PartialRefValue<'a> as IntoOwnedShape<
              Groto,
              Pv<Replies>,
            >>::to_owned_shape(v, cx)?,
          )
        }
        None => None,
      };
    let quoted = match &self.quoted {
      Some(v) => Some(<<Quoted as Shape<Groto>>::PartialRefValue<'a> as IntoOwnedShape<Groto, Pv<Quoted>>>::to_owned_shape(v, cx)?),
      None => None,
    };
    Ok(PartialComment {
      id: self.id,
      text: self.text.map(String::from),
      marks,
      replies,
      quoted,
    })
  }
}
impl Keep<CommentSelector> for PartialCommentRef<'_> {
  fn keep(&mut self, sel: &CommentSelector) -> Result<(), Edited> {
    if self.meta.dirty {
      return Err(Edited);
    }
    keep_field(&mut self.id, &sel.id)?;
    keep_field(&mut self.text, &sel.text)?;
    keep_field(&mut self.marks, &sel.marks)?;
    keep_field(&mut self.replies, &*sel.replies.get())?;
    keep_field(&mut self.quoted, &*sel.quoted.get())?;
    let kept = FIELDS
      .into_iter()
      .filter(|f| sel.contains(*f))
      .fold(0, |b, f| b | bit(f));
    self.meta.unselected |= self.held & !kept != 0;
    self.held &= kept;
    // A leaf that is kept is kept whole.
    let narrowed = |f: CommentIndex, whole: bool| self.held & bit(f) != 0 && !whole;
    self.meta.below |= narrowed(CommentIndex::Replies, sel.replies.is_all())
      || narrowed(CommentIndex::Quoted, sel.quoted.is_all());
    Ok(())
  }
}

// --- the lazy shapes
pub struct LazyCommentRef<RB> {
  at: Handle<RB, 5>,
}
pub struct LazyPartialCommentRef<RB> {
  at: Handle<RB, 5>,
  sel: CommentSelector,
}
impl<RB: Chunk> LazyCommentRef<RB> {
  fn new(body: RB, cx: &DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    let at = Handle::new(body, cx, |key| field_of(key).map(|(_, form)| form))?;
    Ok(Self { at })
  }
  pub fn text(&self) -> Result<Option<<String as Shape<Groto>>::Lazy<RB>>, DecodeError> {
    self.at.value::<String>(2)
  }
  pub fn replies(&self) -> Result<LazyList<RB, Comment>, DecodeError> {
    self.at.list::<Comment>(4)
  }
  pub fn quoted(&self) -> Result<Option<<Quoted as Shape<Groto>>::Lazy<RB>>, DecodeError> {
    self.at.value::<Quoted>(5)
  }
}
impl<RB: Chunk> LazyPartialCommentRef<RB> {
  fn new(body: RB, sel: CommentSelector, cx: &DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    let at = Handle::new(body, cx, |key| field_of(key).map(|(_, form)| form))?;
    Ok(Self { at, sel })
  }
  pub fn replies(&self) -> Result<Option<LazyPartialList<RB, Comment>>, DecodeError> {
    self.at.partial_list::<Comment>(4, &*self.sel.replies.get())
  }
  pub fn quoted(&self) -> Result<Option<<Quoted as Shape<Groto>>::LazyPartial<RB>>, DecodeError> {
    self.at.partial_value::<Quoted>(5, &*self.sel.quoted.get())
  }
}
impl<RB: Chunk> LazyShape<Groto, Comment> for LazyCommentRef<RB> {
  fn validate(&mut self, cx: &mut DecodeCx<'_, Groto>) -> Result<(), DecodeError> {
    check_fields(self.at.reader(), 0, cx)
  }
  fn to_eager<'a>(&'a self, cx: &mut DecodeCx<'_, Groto>) -> Result<CommentRef<'a>, DecodeError>
  where
    Comment: 'a,
  {
    read_ref(self.at.reader(), cx)
  }
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto>) -> Result<Comment, DecodeError> {
    let r = read_ref(self.at.reader(), cx)?;
    <CommentRef<'_> as IntoOwnedShape<Groto, Comment>>::to_owned_shape(&r, cx)
  }
}
impl<RB: Chunk> LazyPartialShape<Groto, Comment> for LazyPartialCommentRef<RB> {
  fn validate(&mut self, cx: &mut DecodeCx<'_, Groto>) -> Result<(), DecodeError> {
    check_fields(self.at.reader(), 0, cx)
  }
  fn to_eager<'a>(
    &'a self,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<PartialCommentRef<'a>, DecodeError>
  where
    Comment: 'a,
  {
    read_partial_ref(self.at.reader(), &self.sel, cx)
  }
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto>) -> Result<PartialComment, DecodeError> {
    let r = read_partial_ref(self.at.reader(), &self.sel, cx)?;
    <PartialCommentRef<'_> as IntoOwnedShape<Groto, PartialComment>>::to_owned_shape(&r, cx)
  }
}

// --- the borrowed decoders, and the family
fn read_ref<'a>(
  mut b: Reader<'a>,
  cx: &mut DecodeCx<'_, Groto>,
) -> Result<CommentRef<'a>, DecodeError> {
  let mut marks = Fill::<Numbers<'a, u32>>::default();
  let mut replies = Fill::<<Replies as Shape<Groto>>::Ref<'a>>::default();
  let (mut id, mut text, mut quoted, mut unknown) = (None, None, None, 0);
  loop {
    let start = b.pos();
    let Some(key) = b.key()? else { break };
    match field_of(key) {
      Some((CommentIndex::Id, form)) => {
        one_value(form)?;
        id = Some(<u32 as Shape<Groto>>::decode_ref(&mut b, cx)?)
      }
      Some((CommentIndex::Text, form)) => {
        one_value(form)?;
        text = Some(<String as Shape<Groto>>::decode_ref(&mut b, cx)?)
      }
      Some((CommentIndex::Marks, form)) => marks.record::<Elem<u32>, u32>(
        (form, start, key.tag),
        &mut b,
        cx,
        |r, cx| <Marks as Shape<Groto>>::decode_ref(r, cx),
        |r, cx| <u32 as Shape<Groto>>::decode_ref(r, cx),
        || None,
      )?,
      Some((CommentIndex::Replies, form)) => replies
        .record::<Elem<Comment>, <Comment as Shape<Groto>>::Ref<'a>>(
          (form, start, key.tag),
          &mut b,
          cx,
          |r, cx| <Replies as Shape<Groto>>::decode_ref(r, cx),
          |r, cx| <Comment as Shape<Groto>>::decode_ref(r, cx),
          || <Comment as Shape<Groto>>::absent_ref(),
        )?,
      Some((CommentIndex::Quoted, form)) => {
        one_value(form)?;
        quoted = Some(<Quoted as Shape<Groto>>::decode_ref(&mut b, cx)?)
      }
      None => {
        b.skip(key)?;
        unknown += 1
      }
    }
  }
  Ok(CommentRef {
    id: id.ok_or("Comment.id")?,
    text: text.ok_or("Comment.text")?,
    marks: marks.list.ok_or("Comment.marks")?,
    replies: replies.list.ok_or("Comment.replies")?,
    quoted: match quoted {
      Some(v) => v,
      None => <Quoted as Shape<Groto>>::absent_ref().ok_or("Comment.quoted")?,
    },
    meta: Meta::new(b.since(0), unknown, false, false),
  })
}
fn read_partial_ref<'a>(
  mut b: Reader<'a>,
  sel: &CommentSelector,
  cx: &mut DecodeCx<'_, Groto>,
) -> Result<PartialCommentRef<'a>, DecodeError> {
  let (in_replies, in_quoted) = (sel.replies.get(), sel.quoted.get());
  let mut marks = Fill::<Numbers<'a, u32>>::default();
  let mut replies = Fill::<<Replies as Shape<Groto>>::PartialRefValue<'a>>::default();
  let (mut id, mut text, mut quoted) = (None, None, None);
  let (mut unknown, mut unselected) = (0, false);
  let before = mem::take(&mut cx.skipped);
  loop {
    let start = b.pos();
    let Some(key) = b.key()? else { break };
    let field = field_of(key);
    match field.filter(|(f, _)| sel.contains(*f)) {
      Some((CommentIndex::Id, form)) => {
        one_value(form)?;
        id = Some(<u32 as Shape<Groto>>::decode_ref(&mut b, cx)?)
      }
      Some((CommentIndex::Text, form)) => {
        one_value(form)?;
        text = Some(<String as Shape<Groto>>::decode_ref(&mut b, cx)?)
      }
      Some((CommentIndex::Marks, form)) => marks.record::<Elem<u32>, u32>(
        (form, start, key.tag),
        &mut b,
        cx,
        |r, cx| <Marks as Shape<Groto>>::decode_partial_ref(r, &sel.marks, cx),
        |r, cx| <u32 as Shape<Groto>>::decode_partial_ref_single(r, &sel.marks, cx),
        || None,
      )?,
      Some((CommentIndex::Replies, form)) => replies
        .record::<Elem<Comment>, <Comment as Shape<Groto>>::PartialRef<'a>>(
          (form, start, key.tag),
          &mut b,
          cx,
          |r, cx| <Replies as Shape<Groto>>::decode_partial_ref(r, &*in_replies, cx),
          |r, cx| <Comment as Shape<Groto>>::decode_partial_ref_single(r, &*in_replies, cx),
          || <Comment as Shape<Groto>>::absent_partial_ref(),
        )?,
      Some((CommentIndex::Quoted, form)) => {
        one_value(form)?;
        quoted = Some(<Quoted as Shape<Groto>>::decode_partial_ref(
          &mut b,
          &*in_quoted,
          cx,
        )?)
      }
      None => {
        b.skip(key)?;
        if field.is_some() {
          unselected = true
        } else {
          unknown += 1
        }
      }
    }
  }
  let below = cx.skipped;
  cx.skipped = before | unselected | below;
  let held = FIELDS
    .into_iter()
    .filter(|f| sel.contains(*f))
    .fold(0, |b, f| b | bit(f));
  Ok(PartialCommentRef {
    id,
    text,
    marks: marks.list,
    replies: replies.list,
    quoted,
    held,
    meta: Meta::new(b.since(0), unknown, unselected, below),
  })
}
impl Encodable<Groto> for Comment {
  type Value = Obj;
  type Single = Obj;
  type Element = Obj;
  const STREAM_ELEMENT: Option<WireType> = None;
}
impl Shape<Groto> for Comment {
  fn check_form(
    r: &mut Reader<'_>,
    _: Place,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<(), DecodeError> {
    check_fields(r.sub()?, 0, cx)
  }
  type Ref<'a> = CommentRef<'a>;
  type PartialRef<'a> = PartialCommentRef<'a>;
  type PartialRefValue<'a> = PartialCommentRef<'a>;
  vec_lists!();
  type Lazy<RB: Chunk> = LazyCommentRef<RB>;
  type LazyPartial<RB: Chunk> = LazyPartialCommentRef<RB>;
  fn absent_ref<'a>() -> Option<CommentRef<'a>>
  where
    Self: 'a,
  {
    None
  }
  fn absent_partial_ref<'a>() -> Option<PartialCommentRef<'a>>
  where
    Self: 'a,
  {
    None
  }
  fn decode_ref<'a>(
    r: &mut Reader<'a>,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<CommentRef<'a>, DecodeError>
  where
    Self: 'a,
  {
    read_ref(r.sub()?, cx)
  }
  fn decode_ref_element<'a>(
    r: &mut Reader<'a>,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<CommentRef<'a>, DecodeError>
  where
    Self: 'a,
  {
    read_ref(r.sub()?, cx)
  }
  fn decode_partial_ref<'a>(
    r: &mut Reader<'a>,
    sel: &CommentSelector,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<PartialCommentRef<'a>, DecodeError>
  where
    Self: 'a,
  {
    read_partial_ref(r.sub()?, sel, cx)
  }
  fn decode_partial_ref_single<'a>(
    r: &mut Reader<'a>,
    sel: &CommentSelector,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<PartialCommentRef<'a>, DecodeError>
  where
    Self: 'a,
  {
    read_partial_ref(r.sub()?, sel, cx)
  }
  fn decode_partial_ref_element<'a>(
    r: &mut Reader<'a>,
    sel: &CommentSelector,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<PartialCommentRef<'a>, DecodeError>
  where
    Self: 'a,
  {
    read_partial_ref(r.sub()?, sel, cx)
  }
  fn lazy<RB: Chunk>(
    bytes: RB,
    _: Place,
    cx: &DecodeCx<'_, Groto>,
  ) -> Result<LazyCommentRef<RB>, DecodeError> {
    LazyCommentRef::new(body_of(bytes), cx)
  }
  fn lazy_partial<RB: Chunk>(
    bytes: RB,
    _: Place,
    sel: CommentSelector,
    cx: &DecodeCx<'_, Groto>,
  ) -> Result<LazyPartialCommentRef<RB>, DecodeError> {
    LazyPartialCommentRef::new(body_of(bytes), sel, cx)
  }
}
pub fn decode<'a>(body: &'a [u8], ctx: &Context) -> Result<CommentRef<'a>, DecodeError> {
  read_ref(Reader::new(body), &mut DecodeCx::new(ctx, 1 << 20))
}
pub fn partial_decode<'a>(
  body: &'a [u8],
  sel: &CommentSelector,
  ctx: &Context,
) -> Result<PartialCommentRef<'a>, DecodeError> {
  read_partial_ref(Reader::new(body), sel, &mut DecodeCx::new(ctx, 1 << 20))
}
