//! ```text
//! type Comment {
//!   id: u32! = 1               text: string! = 2     marks: [u32!]! = 3
//!   replies: [Comment!]! = 4   quoted: Comment = 5
//! }
//! ```

use grost_proto::{
  context::DecodeCx,
  error::{CompleteError, DecodeError, Edited},
  groto::{
    DecodeBody, Groto, Key, Meta, PartialDecodeBody, Pass, Reader, SingleOf, ValueOf, Whole,
    WriteFields,
    field::{Form, Head, finish_field, finish_field_ref, null_element, read_fields},
    stream::StreamIds,
  },
  limits::Budget,
  narrow::{complete_field, keep_field},
  numbers::Numbers,
  shape::{Complete, IntoOwnedShape, Keep, Message, Never, OwnedShape, Selectable, ascending},
};
use packvec::Utf8Bytes;

/// A comment, which can quote another one.
#[derive(Debug, Clone, PartialEq)]
pub struct Comment {
  /// The number of the comment.
  pub id: u32,
  /// What it says.
  pub text: Utf8Bytes,
  /// Its marks.
  pub marks: Vec<u32>,
  /// The answers to it.
  pub replies: Vec<Comment>,
  /// The comment that it quotes.
  pub quoted: Option<Box<Comment>>,
}

/// A part of a [`Comment`]. A field is `None` where it was not wanted, and where it was not there.
#[derive(Debug, Clone, PartialEq)]
pub struct PartialComment {
  /// The number of the comment.
  pub id: Option<u32>,
  /// What it says.
  pub text: Option<Utf8Bytes>,
  /// Its marks.
  pub marks: Option<Vec<u32>>,
  /// The answers to it.
  pub replies: Option<Vec<PartialComment>>,
  /// The comment that it quotes.
  pub quoted: Option<Box<PartialComment>>,
}

/// A [`Comment`] that borrows from its input.
pub struct CommentRef<'a> {
  id: u32,
  text: &'a str,
  marks: Numbers<'a, u32>,
  replies: Vec<CommentRef<'a>>,
  quoted: Option<Box<CommentRef<'a>>>,
  __meta: Meta<'a>,
}

/// A part of a [`Comment`] that borrows from its input.
pub struct PartialCommentRef<'a> {
  id: Option<u32>,
  text: Option<&'a str>,
  marks: Option<Numbers<'a, u32>>,
  replies: Option<Vec<PartialCommentRef<'a>>>,
  quoted: Option<Box<PartialCommentRef<'a>>>,
  __meta: Meta<'a>,
}

grost_proto::borrowed_shape! {
  ['a] CommentRef<'a> as "CommentRef" {
    /// The number of the comment.
    id -> u32 = copy,
    /// What it says.
    text -> &'a str = copy,
    /// Its marks.
    marks -> &Numbers<'a, u32> = lend,
    /// The answers to it.
    replies -> &[CommentRef<'a>] = lend,
    /// The comment that it quotes.
    quoted -> Option<&CommentRef<'a>> = as_deref,
  }
}

grost_proto::borrowed_shape! {
  ['a] PartialCommentRef<'a> as "PartialCommentRef" {
    /// The number of the comment. `None` where it was not wanted, and where it was not there.
    id -> Option<u32> = copy,
    /// What it says. `None` where it was not wanted, and where it was not there.
    text -> Option<&'a str> = copy,
    /// Its marks. `None` where it was not wanted, and where it was not there.
    marks -> Option<&Numbers<'a, u32>> = as_ref,
    /// The answers to it. `None` where it was not wanted, and where it was not there.
    replies -> Option<&[PartialCommentRef<'a>]> = as_deref,
    /// The comment that it quotes. `None` where it was not wanted, and where it was not there.
    quoted -> Option<&PartialCommentRef<'a>> = as_deref,
  }
}

grost_proto::message_selector! {
  /// What is wanted of a [`Comment`].
  tagged pub CommentSelector [; A] CommentIndex 1 {
    id want_id set_id set_id_in: <u32 as Selectable>::Selector = Id 0,
    text want_text set_text set_text_in: <Utf8Bytes as Selectable>::Selector = Text 1,
    marks want_marks set_marks set_marks_in: <Vec<u32> as Selectable>::Selector = Marks 2,
    replies want_replies set_replies set_replies_in: CommentSelector<A> = Replies 3,
    quoted want_quoted set_quoted set_quoted_in: CommentSelector<A> = Quoted 4,
  }
}

impl Selectable for Comment {
  type Selector = CommentSelector;
  type Null = Never;
}

impl Message for Comment {
  type Index = CommentIndex;
  const NAME: &'static str = "Comment";
  const TAGS: &'static [u32] = ascending(&[1, 2, 3, 4, 5]);

  fn selects(sel: &Self::Selector, field: CommentIndex) -> bool {
    sel.contains(field)
  }
}

impl OwnedShape for Comment {
  type Partial = PartialComment;
  type PartialValue = PartialComment;
}

impl Complete for Comment {
  fn into_partial(self, budget: &mut Budget) -> Result<Self::Partial, CompleteError> {
    Ok(PartialComment {
      id: Complete::into_partial_value(self.id, budget)?,
      text: Complete::into_partial_value(self.text, budget)?,
      marks: Complete::into_partial_value(self.marks, budget)?,
      replies: Complete::into_partial_value(self.replies, budget)?,
      quoted: Complete::into_partial_value(self.quoted, budget)?,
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
      id: complete_field::<u32, _>(partial.id, "Comment.id", budget)?,
      text: complete_field::<Utf8Bytes, _>(partial.text, "Comment.text", budget)?,
      marks: complete_field::<Vec<u32>, _>(partial.marks, "Comment.marks", budget)?,
      replies: complete_field::<Vec<Comment>, _>(partial.replies, "Comment.replies", budget)?,
      quoted: complete_field::<Option<Box<Comment>>, _>(partial.quoted, "Comment.quoted", budget)?,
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
  [] Comment, PartialComment {
    id, text, marks, replies, quoted,
  }
}

impl Keep<CommentSelector> for PartialComment {
  #[deny(unused_variables)]
  fn keep(&mut self, sel: &CommentSelector) -> Result<(), Edited> {
    let Self {
      id,
      text,
      marks,
      replies,
      quoted,
    } = self;
    keep_field(id, sel.want_id())?;
    keep_field(text, sel.want_text())?;
    keep_field(marks, sel.want_marks())?;
    keep_field(replies, sel.want_replies())?;
    keep_field(quoted, sel.want_quoted())?;
    Ok(())
  }
}

impl Keep<CommentSelector> for PartialCommentRef<'_> {
  #[deny(unused_variables)]
  fn keep(&mut self, sel: &CommentSelector) -> Result<(), Edited> {
    let Self {
      id,
      text,
      marks,
      replies,
      quoted,
      __meta: _,
    } = self;
    keep_field(id, sel.want_id())?;
    keep_field(text, sel.want_text())?;
    keep_field(marks, sel.want_marks())?;
    keep_field(replies, sel.want_replies())?;
    keep_field(quoted, sel.want_quoted())?;
    Ok(())
  }
}

const ID: Head = Head::field::<SingleOf<u32>>(1);
const TEXT: Head = Head::field::<SingleOf<Utf8Bytes>>(2);
const MARKS: StreamIds = StreamIds::list::<SingleOf<u32>>(3);
const REPLIES: StreamIds = StreamIds::list::<SingleOf<Comment>>(4);
const QUOTED: Head = Head::field::<SingleOf<Option<Box<Comment>>>>(5);

/// Which field a record belongs to, and in which form. `None`: an unknown field.
#[inline(always)]
fn field_of(key: Key) -> Option<(CommentIndex, Form)> {
  const ID_VALUE: u32 = ID.identifier();
  const TEXT_VALUE: u32 = TEXT.identifier();
  const MARKS_PACKED: u32 = MARKS.packed().identifier();
  const MARKS_ELEMENT: u32 = MARKS.element().identifier();
  const REPLIES_PACKED: u32 = REPLIES.packed().identifier();
  const REPLIES_ELEMENT: u32 = REPLIES.element().identifier();
  const QUOTED_VALUE: u32 = QUOTED.identifier();
  match key.identifier() {
    ID_VALUE => Some((CommentIndex::Id, Form::Value)),
    TEXT_VALUE => Some((CommentIndex::Text, Form::Value)),
    MARKS_PACKED => Some((CommentIndex::Marks, Form::Packed)),
    MARKS_ELEMENT => Some((CommentIndex::Marks, Form::Element)),
    REPLIES_PACKED => Some((CommentIndex::Replies, Form::Packed)),
    REPLIES_ELEMENT => Some((CommentIndex::Replies, Form::Element)),
    QUOTED_VALUE => Some((CommentIndex::Quoted, Form::Value)),
    _ => null_element(key, Comment::TAGS, CommentIndex::at),
  }
}

impl Whole for Comment {
  type Selector = CommentSelector;
}

impl WriteFields<CommentSelector> for Comment {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &CommentSelector, to: &mut P) -> Result<(), P::Stop> {
    let Self {
      id,
      text,
      marks,
      replies,
      quoted,
    } = self;
    to.field::<SingleOf<u32>, _>(&ID, Some(id), sel.want_id())?;
    to.field::<SingleOf<Utf8Bytes>, _>(&TEXT, Some(text), sel.want_text())?;
    to.field::<SingleOf<Vec<u32>>, _>(MARKS.packed(), Some(marks), sel.want_marks())?;
    to.field::<SingleOf<Vec<Comment>>, _>(REPLIES.packed(), Some(replies), sel.want_replies())?;
    to.field::<SingleOf<Option<Box<Comment>>>, _>(&QUOTED, Some(quoted), sel.want_quoted())?;
    Ok(())
  }
}

impl Whole for PartialComment {
  type Selector = CommentSelector;
}

impl WriteFields<CommentSelector> for PartialComment {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &CommentSelector, to: &mut P) -> Result<(), P::Stop> {
    let Self {
      id,
      text,
      marks,
      replies,
      quoted,
    } = self;
    to.field::<ValueOf<u32>, _>(&ID, id.as_ref(), sel.want_id())?;
    to.field::<ValueOf<Utf8Bytes>, _>(&TEXT, text.as_ref(), sel.want_text())?;
    to.field::<ValueOf<Vec<u32>>, _>(MARKS.packed(), marks.as_ref(), sel.want_marks())?;
    to.field::<ValueOf<Vec<Comment>>, _>(REPLIES.packed(), replies.as_ref(), sel.want_replies())?;
    to.field::<ValueOf<Option<Box<Comment>>>, _>(&QUOTED, quoted.as_ref(), sel.want_quoted())?;
    Ok(())
  }
}

impl Whole for CommentRef<'_> {
  type Selector = CommentSelector;
}

impl WriteFields<CommentSelector> for CommentRef<'_> {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &CommentSelector, to: &mut P) -> Result<(), P::Stop> {
    let Self {
      id,
      text,
      marks,
      replies,
      quoted,
      __meta: _,
    } = self;
    to.field::<SingleOf<u32>, _>(&ID, Some(id), sel.want_id())?;
    to.field::<SingleOf<Utf8Bytes>, _>(&TEXT, Some(text), sel.want_text())?;
    to.field::<SingleOf<Vec<u32>>, _>(MARKS.packed(), Some(marks), sel.want_marks())?;
    to.field::<SingleOf<Vec<Comment>>, _>(REPLIES.packed(), Some(replies), sel.want_replies())?;
    to.field::<SingleOf<Option<Box<Comment>>>, _>(&QUOTED, Some(quoted), sel.want_quoted())?;
    Ok(())
  }
}

impl Whole for PartialCommentRef<'_> {
  type Selector = CommentSelector;
}

impl WriteFields<CommentSelector> for PartialCommentRef<'_> {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &CommentSelector, to: &mut P) -> Result<(), P::Stop> {
    let Self {
      id,
      text,
      marks,
      replies,
      quoted,
      __meta: _,
    } = self;
    to.field::<ValueOf<u32>, _>(&ID, id.as_ref(), sel.want_id())?;
    to.field::<ValueOf<Utf8Bytes>, _>(&TEXT, text.as_ref(), sel.want_text())?;
    to.field::<ValueOf<Vec<u32>>, _>(MARKS.packed(), marks.as_ref(), sel.want_marks())?;
    to.field::<ValueOf<Vec<Comment>>, _>(REPLIES.packed(), replies.as_ref(), sel.want_replies())?;
    to.field::<ValueOf<Option<Box<Comment>>>, _>(&QUOTED, quoted.as_ref(), sel.want_quoted())?;
    Ok(())
  }
}

impl Comment {
  /// `old` is what an earlier body of the message gave.
  #[deny(unused_variables)]
  fn __read(
    old: Option<Self>,
    r: &mut Reader<'_>,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    let at = r.offset();
    let mut id = None;
    let mut text = None;
    let mut marks = None;
    let mut replies = None;
    let mut quoted = None;
    if let Some(Self {
      id: old_id,
      text: old_text,
      marks: old_marks,
      replies: old_replies,
      quoted: old_quoted,
    }) = old
    {
      id = Some(old_id);
      text = Some(old_text);
      marks = Some(old_marks);
      replies = Some(old_replies);
      quoted = Some(old_quoted);
    }
    read_fields::<1, _, _>(r, cx, field_of, |field, record| match field {
      CommentIndex::Id => record.value::<SingleOf<u32>, _>(&mut id),
      CommentIndex::Text => record.value::<SingleOf<Utf8Bytes>, _>(&mut text),
      CommentIndex::Marks => {
        record.list::<SingleOf<Vec<u32>>, SingleOf<u32>, _, _>(&MARKS, &mut marks)
      }
      CommentIndex::Replies => {
        record.list::<SingleOf<Vec<Comment>>, SingleOf<Comment>, _, _>(&REPLIES, &mut replies)
      }
      CommentIndex::Quoted => record.value::<SingleOf<Option<Box<Comment>>>, _>(&mut quoted),
    })?;
    Ok(Self {
      id: finish_field::<SingleOf<u32>, _, _>(id, "Comment.id", at, cx)?,
      text: finish_field::<SingleOf<Utf8Bytes>, _, _>(text, "Comment.text", at, cx)?,
      marks: finish_field::<SingleOf<Vec<u32>>, _, _>(marks, "Comment.marks", at, cx)?,
      replies: finish_field::<SingleOf<Vec<Comment>>, _, _>(replies, "Comment.replies", at, cx)?,
      quoted: finish_field::<SingleOf<Option<Box<Comment>>>, _, _>(
        quoted,
        "Comment.quoted",
        at,
        cx,
      )?,
    })
  }
}

impl<'de> DecodeBody<'de> for Comment {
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

impl<'de> PartialDecodeBody<'de, CommentSelector> for PartialComment {
  fn partial_decode_body(
    r: &mut Reader<'de>,
    sel: &CommentSelector,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    Self::default().partial_merge_body(r, sel, cx)
  }

  fn partial_merge_body(
    mut self,
    r: &mut Reader<'de>,
    sel: &CommentSelector,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    let wanted = |key| field_of(key).filter(|(field, _)| sel.contains(*field));
    read_fields::<1, _, _>(r, cx, wanted, |field, record| match field {
      CommentIndex::Id => record.value_through::<ValueOf<u32>, _>(&mut self.id, sel.want_id()),
      CommentIndex::Text => {
        record.value_through::<ValueOf<Utf8Bytes>, _>(&mut self.text, sel.want_text())
      }
      CommentIndex::Marks => record.list_through::<ValueOf<Vec<u32>>, SingleOf<u32>, _, _>(
        &MARKS,
        &mut self.marks,
        sel.want_marks(),
      ),
      CommentIndex::Replies => record
        .list_through::<ValueOf<Vec<Comment>>, SingleOf<Comment>, _, _>(
          &REPLIES,
          &mut self.replies,
          sel.want_replies(),
        ),
      CommentIndex::Quoted => record
        .value_through::<ValueOf<Option<Box<Comment>>>, _>(&mut self.quoted, sel.want_quoted()),
    })?;
    Ok(self)
  }
}

impl<'a> DecodeBody<'a> for CommentRef<'a> {
  fn decode_body(r: &mut Reader<'a>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    let at = r.offset();
    let mut id = None;
    let mut text = None;
    let mut marks = None;
    let mut replies = None;
    let mut quoted = None;
    read_fields::<1, _, _>(r, cx, field_of, |field, record| match field {
      CommentIndex::Id => record.value_ref::<u32>(&mut id),
      CommentIndex::Text => record.value_ref::<Utf8Bytes>(&mut text),
      CommentIndex::Marks => record.list_ref::<Vec<u32>, u32>(&MARKS, &mut marks),
      CommentIndex::Replies => record.list_ref::<Vec<Comment>, Comment>(&REPLIES, &mut replies),
      CommentIndex::Quoted => record.value_ref::<Option<Box<Comment>>>(&mut quoted),
    })?;
    Ok(Self {
      id: finish_field_ref::<u32, _>(id, "Comment.id", at, cx)?,
      text: finish_field_ref::<Utf8Bytes, _>(text, "Comment.text", at, cx)?,
      marks: finish_field_ref::<Vec<u32>, _>(marks, "Comment.marks", at, cx)?,
      replies: finish_field_ref::<Vec<Comment>, _>(replies, "Comment.replies", at, cx)?,
      quoted: finish_field_ref::<Option<Box<Comment>>, _>(quoted, "Comment.quoted", at, cx)?,
      __meta: Meta::new(),
    })
  }
}

impl<'a> PartialDecodeBody<'a, CommentSelector> for PartialCommentRef<'a> {
  fn partial_decode_body(
    r: &mut Reader<'a>,
    sel: &CommentSelector,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    let mut part = Self {
      id: None,
      text: None,
      marks: None,
      replies: None,
      quoted: None,
      __meta: Meta::new(),
    };
    let wanted = |key| field_of(key).filter(|(field, _)| sel.contains(*field));
    read_fields::<1, _, _>(r, cx, wanted, |field, record| match field {
      CommentIndex::Id => record.value_ref_through::<u32>(&mut part.id, sel.want_id()),
      CommentIndex::Text => record.value_ref_through::<Utf8Bytes>(&mut part.text, sel.want_text()),
      CommentIndex::Marks => {
        record.list_ref_through::<Vec<u32>, u32>(&MARKS, &mut part.marks, sel.want_marks())
      }
      CommentIndex::Replies => record.list_ref_through::<Vec<Comment>, Comment>(
        &REPLIES,
        &mut part.replies,
        sel.want_replies(),
      ),
      CommentIndex::Quoted => {
        record.value_ref_through::<Option<Box<Comment>>>(&mut part.quoted, sel.want_quoted())
      }
    })?;
    Ok(part)
  }
}

grost_proto::groto_codec! {
  message [] Comment;
  shapes [] 'a Comment = PartialComment, CommentRef<'a>, PartialCommentRef<'a>;
}

impl IntoOwnedShape<Groto, Comment> for CommentRef<'_> {
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto>) -> Result<Comment, DecodeError> {
    Ok(Comment {
      id: IntoOwnedShape::to_owned_shape(&self.id, cx)?,
      text: IntoOwnedShape::to_owned_shape(&self.text, cx)?,
      marks: IntoOwnedShape::to_owned_shape(&self.marks, cx)?,
      replies: IntoOwnedShape::to_owned_shape(&self.replies, cx)?,
      quoted: IntoOwnedShape::to_owned_shape(&self.quoted, cx)?,
    })
  }
}

impl IntoOwnedShape<Groto, PartialComment> for PartialCommentRef<'_> {
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto>) -> Result<PartialComment, DecodeError> {
    Ok(PartialComment {
      id: IntoOwnedShape::to_owned_shape(&self.id, cx)?,
      text: IntoOwnedShape::to_owned_shape(&self.text, cx)?,
      marks: IntoOwnedShape::to_owned_shape(&self.marks, cx)?,
      replies: IntoOwnedShape::to_owned_shape(&self.replies, cx)?,
      quoted: IntoOwnedShape::to_owned_shape(&self.quoted, cx)?,
    })
  }
}
