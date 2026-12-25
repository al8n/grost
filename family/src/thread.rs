//! ```text
//! type Thread {
//!   id: u32! = 1                              owner: User! = 2    users: [User!]! = 3
//!   comments: [Comment!]! = 4                                      # a stream
//!   by_name: HashMap<string, User!>! = 5
//!   maybe: [User] = 6                                              # a stream
//!   by_nick: HashMap<string, User!> = 7                            # a stream
//! }
//! ```

use std::collections::BTreeMap;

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
  shape::{Complete, IntoOwnedShape, Keep, Message, Never, OwnedShape, Selectable, ascending},
};
use packvec::Utf8Bytes;

use crate::{
  comment::{Comment, CommentRef, CommentSelector, PartialComment, PartialCommentRef},
  user::{PartialUser, PartialUserRef, User, UserRef},
};

/// What was said about one thing.
#[derive(Debug, Clone, PartialEq)]
pub struct Thread {
  /// The number of the thread.
  pub id: u32,
  /// Who began it.
  pub owner: User,
  /// Who takes part.
  pub users: Vec<User>,
  /// What was said.
  pub comments: Vec<Comment>,
  /// Who takes part, by the name.
  pub by_name: BTreeMap<Utf8Bytes, User>,
  /// Who may come.
  pub maybe: Option<Vec<Option<User>>>,
  /// Who takes part, by the nick.
  pub by_nick: Option<BTreeMap<Utf8Bytes, User>>,
}

/// A part of a [`Thread`]. A field is `None` where it was not wanted, and where it was not there.
#[derive(Debug, Clone, PartialEq)]
pub struct PartialThread {
  /// The number of the thread.
  pub id: Option<u32>,
  /// Who began it.
  pub owner: Option<PartialUser>,
  /// Who takes part.
  pub users: Option<Vec<PartialUser>>,
  /// What was said.
  pub comments: Option<Vec<PartialComment>>,
  /// Who takes part, by the name.
  pub by_name: Option<BTreeMap<Utf8Bytes, PartialUser>>,
  /// Who may come.
  pub maybe: Option<Vec<Option<PartialUser>>>,
  /// Who takes part, by the nick.
  pub by_nick: Option<BTreeMap<Utf8Bytes, PartialUser>>,
}

/// A [`Thread`] that borrows from its input.
pub struct ThreadRef<'a> {
  id: u32,
  owner: UserRef<'a>,
  users: Vec<UserRef<'a>>,
  comments: Vec<CommentRef<'a>>,
  by_name: Vec<(&'a str, UserRef<'a>)>,
  maybe: Option<Vec<Option<UserRef<'a>>>>,
  by_nick: Option<Vec<(&'a str, UserRef<'a>)>>,
  __meta: Meta<'a>,
}

/// A part of a [`Thread`] that borrows from its input.
pub struct PartialThreadRef<'a> {
  id: Option<u32>,
  owner: Option<PartialUserRef<'a>>,
  users: Option<Vec<PartialUserRef<'a>>>,
  comments: Option<Vec<PartialCommentRef<'a>>>,
  by_name: Option<Vec<(&'a str, PartialUserRef<'a>)>>,
  maybe: Option<Vec<Option<PartialUserRef<'a>>>>,
  by_nick: Option<Vec<(&'a str, PartialUserRef<'a>)>>,
  __meta: Meta<'a>,
}

grost_proto::borrowed_shape! {
  ['a] ThreadRef<'a> as "ThreadRef" {
    /// The number of the thread.
    id -> u32 = copy,
    /// Who began it.
    owner -> &UserRef<'a> = lend,
    /// Who takes part.
    users -> &[UserRef<'a>] = lend,
    /// What was said.
    comments -> &[CommentRef<'a>] = lend,
    /// Who takes part, by the name.
    by_name -> &[(&'a str, UserRef<'a>)] = lend,
    /// Who may come.
    maybe -> Option<&[Option<UserRef<'a>>]> = as_deref,
    /// Who takes part, by the nick.
    by_nick -> Option<&[(&'a str, UserRef<'a>)]> = as_deref,
  }
}

grost_proto::borrowed_shape! {
  ['a] PartialThreadRef<'a> as "PartialThreadRef" {
    /// The number of the thread. `None` where it was not wanted, and where it was not there.
    id -> Option<u32> = copy,
    /// Who began it. `None` where it was not wanted, and where it was not there.
    owner -> Option<&PartialUserRef<'a>> = as_ref,
    /// Who takes part. `None` where it was not wanted, and where it was not there.
    users -> Option<&[PartialUserRef<'a>]> = as_deref,
    /// What was said. `None` where it was not wanted, and where it was not there.
    comments -> Option<&[PartialCommentRef<'a>]> = as_deref,
    /// Who takes part, by the name. `None` where it was not wanted, and where it was not there.
    by_name -> Option<&[(&'a str, PartialUserRef<'a>)]> = as_deref,
    /// Who may come. `None` where it was not wanted, and where it was not there.
    maybe -> Option<&[Option<PartialUserRef<'a>>]> = as_deref,
    /// Who takes part, by the nick. `None` where it was not wanted, and where it was not there.
    by_nick -> Option<&[(&'a str, PartialUserRef<'a>)]> = as_deref,
  }
}

grost_proto::message_selector! {
  /// What is wanted of a [`Thread`].
  tagged pub ThreadSelector [; A] ThreadIndex 1 {
    id want_id set_id set_id_in: <u32 as Selectable>::Selector = Id 0,
    owner want_owner set_owner set_owner_in: <User as Selectable>::Selector = Owner 1,
    users want_users set_users set_users_in: <Vec<User> as Selectable>::Selector = Users 2,
    comments want_comments set_comments set_comments_in: CommentSelector<A> = Comments 3,
    by_name want_by_name set_by_name set_by_name_in: <BTreeMap<Utf8Bytes, User> as Selectable>::Selector = ByName 4,
    maybe want_maybe set_maybe set_maybe_in: <Option<Vec<Option<User>>> as Selectable>::Selector = Maybe 5,
    by_nick want_by_nick set_by_nick set_by_nick_in: <Option<BTreeMap<Utf8Bytes, User>> as Selectable>::Selector = ByNick 6,
  }
}

impl Selectable for Thread {
  type Selector = ThreadSelector;
  type Null = Never;
}

impl Message for Thread {
  type Index = ThreadIndex;
  const NAME: &'static str = "Thread";
  const TAGS: &'static [u32] = ascending(&[1, 2, 3, 4, 5, 6, 7]);

  fn selects(sel: &Self::Selector, field: ThreadIndex) -> bool {
    sel.contains(field)
  }
}

impl OwnedShape for Thread {
  type Partial = PartialThread;
  type PartialValue = PartialThread;
}

impl Complete for Thread {
  fn into_partial(self, budget: &mut Budget) -> Result<Self::Partial, CompleteError> {
    Ok(PartialThread {
      id: Complete::into_partial_value(self.id, budget)?,
      owner: Complete::into_partial_value(self.owner, budget)?,
      users: Complete::into_partial_value(self.users, budget)?,
      comments: Complete::into_partial_value(self.comments, budget)?,
      by_name: Complete::into_partial_value(self.by_name, budget)?,
      maybe: Complete::into_partial_value(self.maybe, budget)?,
      by_nick: Complete::into_partial_value(self.by_nick, budget)?,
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
      id: complete_field::<u32, _>(partial.id, "Thread.id", budget)?,
      owner: complete_field::<User, _>(partial.owner, "Thread.owner", budget)?,
      users: complete_field::<Vec<User>, _>(partial.users, "Thread.users", budget)?,
      comments: complete_field::<Vec<Comment>, _>(partial.comments, "Thread.comments", budget)?,
      by_name: complete_field::<BTreeMap<Utf8Bytes, User>, _>(
        partial.by_name,
        "Thread.by_name",
        budget,
      )?,
      maybe: complete_field::<Option<Vec<Option<User>>>, _>(partial.maybe, "Thread.maybe", budget)?,
      by_nick: complete_field::<Option<BTreeMap<Utf8Bytes, User>>, _>(
        partial.by_nick,
        "Thread.by_nick",
        budget,
      )?,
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
  [] Thread, PartialThread {
    id, owner, users, comments, by_name, maybe, by_nick,
  }
}

impl Keep<ThreadSelector> for PartialThread {
  #[deny(unused_variables)]
  fn keep(&mut self, sel: &ThreadSelector) -> Result<(), Edited> {
    let Self {
      id,
      owner,
      users,
      comments,
      by_name,
      maybe,
      by_nick,
    } = self;
    keep_field(id, sel.want_id())?;
    keep_field(owner, sel.want_owner())?;
    keep_field(users, sel.want_users())?;
    keep_field(comments, sel.want_comments())?;
    keep_field(by_name, sel.want_by_name())?;
    keep_field(maybe, sel.want_maybe())?;
    keep_field(by_nick, sel.want_by_nick())?;
    Ok(())
  }
}

impl Keep<ThreadSelector> for PartialThreadRef<'_> {
  #[deny(unused_variables)]
  fn keep(&mut self, sel: &ThreadSelector) -> Result<(), Edited> {
    let Self {
      id,
      owner,
      users,
      comments,
      by_name,
      maybe,
      by_nick,
      __meta: _,
    } = self;
    keep_field(id, sel.want_id())?;
    keep_field(owner, sel.want_owner())?;
    keep_field(users, sel.want_users())?;
    keep_field(comments, sel.want_comments())?;
    keep_field(by_name, sel.want_by_name())?;
    keep_field(maybe, sel.want_maybe())?;
    keep_field(by_nick, sel.want_by_nick())?;
    Ok(())
  }
}

const ID: Head = Head::field::<SingleOf<u32>>(1);
const OWNER: Head = Head::field::<SingleOf<User>>(2);
const USERS: StreamIds = StreamIds::list::<SingleOf<User>>(3);
const COMMENTS: StreamIds = StreamIds::list::<SingleOf<Comment>>(4);
const BY_NAME: StreamIds = StreamIds::map(5);
const MAYBE: StreamIds = StreamIds::list::<SingleOf<Option<User>>>(6);
const BY_NICK: StreamIds = StreamIds::map(7);

/// Which field a record belongs to, and in which form. `None`: an unknown field.
#[inline(always)]
fn field_of(key: Key) -> Option<(ThreadIndex, Form)> {
  const ID_VALUE: u32 = ID.identifier();
  const OWNER_VALUE: u32 = OWNER.identifier();
  const USERS_PACKED: u32 = USERS.packed().identifier();
  const USERS_ELEMENT: u32 = USERS.element().identifier();
  const COMMENTS_PACKED: u32 = COMMENTS.packed().identifier();
  const COMMENTS_ELEMENT: u32 = COMMENTS.element().identifier();
  const BY_NAME_PACKED: u32 = BY_NAME.packed().identifier();
  const BY_NAME_ELEMENT: u32 = BY_NAME.element().identifier();
  const MAYBE_PACKED: u32 = MAYBE.packed().identifier();
  const MAYBE_ELEMENT: u32 = MAYBE.element().identifier();
  const BY_NICK_PACKED: u32 = BY_NICK.packed().identifier();
  const BY_NICK_ELEMENT: u32 = BY_NICK.element().identifier();
  match key.identifier() {
    ID_VALUE => Some((ThreadIndex::Id, Form::Value)),
    OWNER_VALUE => Some((ThreadIndex::Owner, Form::Value)),
    USERS_PACKED => Some((ThreadIndex::Users, Form::Packed)),
    USERS_ELEMENT => Some((ThreadIndex::Users, Form::Element)),
    COMMENTS_PACKED => Some((ThreadIndex::Comments, Form::Packed)),
    COMMENTS_ELEMENT => Some((ThreadIndex::Comments, Form::Element)),
    BY_NAME_PACKED => Some((ThreadIndex::ByName, Form::Packed)),
    BY_NAME_ELEMENT => Some((ThreadIndex::ByName, Form::Element)),
    MAYBE_PACKED => Some((ThreadIndex::Maybe, Form::Packed)),
    MAYBE_ELEMENT => Some((ThreadIndex::Maybe, Form::Element)),
    BY_NICK_PACKED => Some((ThreadIndex::ByNick, Form::Packed)),
    BY_NICK_ELEMENT => Some((ThreadIndex::ByNick, Form::Element)),
    _ => null_element(key, Thread::TAGS, ThreadIndex::at),
  }
}

impl Whole for Thread {
  type Selector = ThreadSelector;
}

impl WriteFields<ThreadSelector> for Thread {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &ThreadSelector, to: &mut P) -> Result<(), P::Stop> {
    let Self {
      id,
      owner,
      users,
      comments,
      by_name,
      maybe,
      by_nick,
    } = self;
    to.field::<SingleOf<u32>, _>(&ID, Some(id), sel.want_id())?;
    to.field::<SingleOf<User>, _>(&OWNER, Some(owner), sel.want_owner())?;
    to.field::<SingleOf<Vec<User>>, _>(StreamIds::packed(&USERS), Some(users), sel.want_users())?;
    to.list::<SingleOf<Comment>, _, _>(&COMMENTS, Some(comments), sel.want_comments())?;
    to.field::<SingleOf<BTreeMap<Utf8Bytes, User>>, _>(
      BY_NAME.packed(),
      Some(by_name),
      sel.want_by_name(),
    )?;
    to.list::<SingleOf<Option<User>>, _, _>(&MAYBE, maybe.as_ref(), sel.want_maybe())?;
    to.map::<SingleOf<Utf8Bytes>, SingleOf<User>, _, _, _>(
      &BY_NICK,
      by_nick.as_ref(),
      sel.want_by_nick(),
    )?;
    Ok(())
  }
}

impl Whole for PartialThread {
  type Selector = ThreadSelector;
}

impl WriteFields<ThreadSelector> for PartialThread {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &ThreadSelector, to: &mut P) -> Result<(), P::Stop> {
    let Self {
      id,
      owner,
      users,
      comments,
      by_name,
      maybe,
      by_nick,
    } = self;
    to.field::<ValueOf<u32>, _>(&ID, id.as_ref(), sel.want_id())?;
    to.field::<ValueOf<User>, _>(&OWNER, owner.as_ref(), sel.want_owner())?;
    to.field::<ValueOf<Vec<User>>, _>(StreamIds::packed(&USERS), users.as_ref(), sel.want_users())?;
    to.list::<SingleOf<Comment>, _, _>(&COMMENTS, comments.as_ref(), sel.want_comments())?;
    to.field::<ValueOf<BTreeMap<Utf8Bytes, User>>, _>(
      BY_NAME.packed(),
      by_name.as_ref(),
      sel.want_by_name(),
    )?;
    to.list::<SingleOf<Option<User>>, _, _>(&MAYBE, maybe.as_ref(), sel.want_maybe())?;
    to.map::<SingleOf<Utf8Bytes>, SingleOf<User>, _, _, _>(
      &BY_NICK,
      by_nick.as_ref(),
      sel.want_by_nick(),
    )?;
    Ok(())
  }
}

impl Whole for ThreadRef<'_> {
  type Selector = ThreadSelector;
}

impl WriteFields<ThreadSelector> for ThreadRef<'_> {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &ThreadSelector, to: &mut P) -> Result<(), P::Stop> {
    let Self {
      id,
      owner,
      users,
      comments,
      by_name,
      maybe,
      by_nick,
      __meta: _,
    } = self;
    to.field::<SingleOf<u32>, _>(&ID, Some(id), sel.want_id())?;
    to.field::<SingleOf<User>, _>(&OWNER, Some(owner), sel.want_owner())?;
    to.field::<SingleOf<Vec<User>>, _>(StreamIds::packed(&USERS), Some(users), sel.want_users())?;
    to.list::<SingleOf<Comment>, _, _>(&COMMENTS, Some(comments), sel.want_comments())?;
    to.field::<SingleOf<BTreeMap<Utf8Bytes, User>>, _>(
      BY_NAME.packed(),
      Some(by_name),
      sel.want_by_name(),
    )?;
    to.list::<SingleOf<Option<User>>, _, _>(&MAYBE, maybe.as_ref(), sel.want_maybe())?;
    to.map::<SingleOf<Utf8Bytes>, SingleOf<User>, _, _, _>(
      &BY_NICK,
      by_nick.as_ref(),
      sel.want_by_nick(),
    )?;
    Ok(())
  }
}

impl Whole for PartialThreadRef<'_> {
  type Selector = ThreadSelector;
}

impl WriteFields<ThreadSelector> for PartialThreadRef<'_> {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &ThreadSelector, to: &mut P) -> Result<(), P::Stop> {
    let Self {
      id,
      owner,
      users,
      comments,
      by_name,
      maybe,
      by_nick,
      __meta: _,
    } = self;
    to.field::<ValueOf<u32>, _>(&ID, id.as_ref(), sel.want_id())?;
    to.field::<ValueOf<User>, _>(&OWNER, owner.as_ref(), sel.want_owner())?;
    to.field::<ValueOf<Vec<User>>, _>(StreamIds::packed(&USERS), users.as_ref(), sel.want_users())?;
    to.list::<SingleOf<Comment>, _, _>(&COMMENTS, comments.as_ref(), sel.want_comments())?;
    to.field::<ValueOf<BTreeMap<Utf8Bytes, User>>, _>(
      BY_NAME.packed(),
      by_name.as_ref(),
      sel.want_by_name(),
    )?;
    to.list::<SingleOf<Option<User>>, _, _>(&MAYBE, maybe.as_ref(), sel.want_maybe())?;
    to.map::<SingleOf<Utf8Bytes>, SingleOf<User>, _, _, _>(
      &BY_NICK,
      by_nick.as_ref(),
      sel.want_by_nick(),
    )?;
    Ok(())
  }
}

impl Thread {
  /// `old` is what an earlier body of the message gave.
  #[deny(unused_variables)]
  fn __read(
    old: Option<Self>,
    r: &mut Reader<'_>,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    let at = r.offset();
    let mut id = None;
    let mut owner = None;
    let mut users = None;
    let mut comments = None;
    let mut by_name = None;
    let mut maybe = None;
    let mut by_nick = None;
    if let Some(Self {
      id: old_id,
      owner: old_owner,
      users: old_users,
      comments: old_comments,
      by_name: old_by_name,
      maybe: old_maybe,
      by_nick: old_by_nick,
    }) = old
    {
      id = Some(old_id);
      owner = Some(old_owner);
      users = Some(old_users);
      comments = Some(old_comments);
      by_name = Some(old_by_name);
      maybe = old_maybe;
      by_nick = old_by_nick;
    }
    read_fields::<1, _, _>(r, cx, field_of, |field, record| match field {
      ThreadIndex::Id => record.value::<SingleOf<u32>, _>(&mut id),
      ThreadIndex::Owner => record.value::<SingleOf<User>, _>(&mut owner),
      ThreadIndex::Users => {
        record.list::<SingleOf<Vec<User>>, SingleOf<User>, _, _>(&USERS, &mut users)
      }
      ThreadIndex::Comments => {
        record.list::<SingleOf<Vec<Comment>>, SingleOf<Comment>, _, _>(&COMMENTS, &mut comments)
      }
      ThreadIndex::ByName => record
        .map::<SingleOf<BTreeMap<Utf8Bytes, User>>, SingleOf<Utf8Bytes>, SingleOf<User>, _, _, _>(
          &BY_NAME,
          &mut by_name,
        ),
      ThreadIndex::Maybe => {
        record.list::<SingleOf<Vec<Option<User>>>, SingleOf<Option<User>>, _, _>(&MAYBE, &mut maybe)
      }
      ThreadIndex::ByNick => record
        .map::<SingleOf<BTreeMap<Utf8Bytes, User>>, SingleOf<Utf8Bytes>, SingleOf<User>, _, _, _>(
          &BY_NICK,
          &mut by_nick,
        ),
    })?;
    Ok(Self {
      id: finish_field::<SingleOf<u32>, _, _>(id, "Thread.id", at, cx)?,
      owner: finish_field::<SingleOf<User>, _, _>(owner, "Thread.owner", at, cx)?,
      users: finish_field::<SingleOf<Vec<User>>, _, _>(users, "Thread.users", at, cx)?,
      comments: finish_field::<SingleOf<Vec<Comment>>, _, _>(comments, "Thread.comments", at, cx)?,
      by_name: finish_field::<SingleOf<BTreeMap<Utf8Bytes, User>>, _, _>(
        by_name,
        "Thread.by_name",
        at,
        cx,
      )?,
      maybe,
      by_nick,
    })
  }
}

impl<'de> DecodeBody<'de> for Thread {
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

impl<'de> PartialDecodeBody<'de, ThreadSelector> for PartialThread {
  fn partial_decode_body(
    r: &mut Reader<'de>,
    sel: &ThreadSelector,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    Self::default().partial_merge_body(r, sel, cx)
  }

  fn partial_merge_body(
    mut self,
    r: &mut Reader<'de>,
    sel: &ThreadSelector,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    let wanted = |key| field_of(key).filter(|(field, _)| sel.contains(*field));
    read_fields::<1, _, _>(r, cx, wanted, |field, record| {
      match field {
      ThreadIndex::Id => record.value_through::<ValueOf<u32>, _>(&mut self.id, sel.want_id()),
      ThreadIndex::Owner => {
        record.value_through::<ValueOf<User>, _>(&mut self.owner, sel.want_owner())
      }
      ThreadIndex::Users => record.list_through::<ValueOf<Vec<User>>, SingleOf<User>, _, _>(
        &USERS,
        &mut self.users,
        sel.want_users(),
      ),
      ThreadIndex::Comments => record
        .list_through::<ValueOf<Vec<Comment>>, SingleOf<Comment>, _, _>(
          &COMMENTS,
          &mut self.comments,
          sel.want_comments(),
        ),
      ThreadIndex::ByName => record
        .map_through::<ValueOf<BTreeMap<Utf8Bytes, User>>, SingleOf<Utf8Bytes>, SingleOf<User>, _, _, _>(
          &BY_NAME,
          &mut self.by_name,
          sel.want_by_name(),
        ),
      ThreadIndex::Maybe => record
        .list_through::<ValueOf<Vec<Option<User>>>, SingleOf<Option<User>>, _, _>(
          &MAYBE,
          &mut self.maybe,
          sel.want_maybe(),
        ),
      ThreadIndex::ByNick => record
        .map_through::<ValueOf<BTreeMap<Utf8Bytes, User>>, SingleOf<Utf8Bytes>, SingleOf<User>, _, _, _>(
          &BY_NICK,
          &mut self.by_nick,
          sel.want_by_nick(),
        ),
    }
    })?;
    Ok(self)
  }
}

impl<'a> DecodeBody<'a> for ThreadRef<'a> {
  fn decode_body(r: &mut Reader<'a>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    let at = r.offset();
    let mut id = None;
    let mut owner = None;
    let mut users = None;
    let mut comments = None;
    let mut by_name = None;
    let mut maybe = None;
    let mut by_nick = None;
    read_fields::<1, _, _>(r, cx, field_of, |field, record| match field {
      ThreadIndex::Id => record.value_ref::<u32>(&mut id),
      ThreadIndex::Owner => record.value_ref::<User>(&mut owner),
      ThreadIndex::Users => record.list_ref::<Vec<User>, User>(&USERS, &mut users),
      ThreadIndex::Comments => record.list_ref::<Vec<Comment>, Comment>(&COMMENTS, &mut comments),
      ThreadIndex::ByName => {
        record.map_ref::<BTreeMap<Utf8Bytes, User>, Utf8Bytes, User>(&BY_NAME, &mut by_name)
      }
      ThreadIndex::Maybe => record.list_ref::<Vec<Option<User>>, Option<User>>(&MAYBE, &mut maybe),
      ThreadIndex::ByNick => {
        record.map_ref::<BTreeMap<Utf8Bytes, User>, Utf8Bytes, User>(&BY_NICK, &mut by_nick)
      }
    })?;
    Ok(Self {
      id: finish_field_ref::<u32, _>(id, "Thread.id", at, cx)?,
      owner: finish_field_ref::<User, _>(owner, "Thread.owner", at, cx)?,
      users: finish_field_ref::<Vec<User>, _>(users, "Thread.users", at, cx)?,
      comments: finish_field_ref::<Vec<Comment>, _>(comments, "Thread.comments", at, cx)?,
      by_name: finish_field_ref::<BTreeMap<Utf8Bytes, User>, _>(by_name, "Thread.by_name", at, cx)?,
      maybe,
      by_nick,
      __meta: Meta::new(),
    })
  }
}

impl<'a> PartialDecodeBody<'a, ThreadSelector> for PartialThreadRef<'a> {
  fn partial_decode_body(
    r: &mut Reader<'a>,
    sel: &ThreadSelector,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    let mut part = Self {
      id: None,
      owner: None,
      users: None,
      comments: None,
      by_name: None,
      maybe: None,
      by_nick: None,
      __meta: Meta::new(),
    };
    let wanted = |key| field_of(key).filter(|(field, _)| sel.contains(*field));
    read_fields::<1, _, _>(r, cx, wanted, |field, record| match field {
      ThreadIndex::Id => record.value_ref_through::<u32>(&mut part.id, sel.want_id()),
      ThreadIndex::Owner => record.value_ref_through::<User>(&mut part.owner, sel.want_owner()),
      ThreadIndex::Users => {
        record.list_ref_through::<Vec<User>, User>(&USERS, &mut part.users, sel.want_users())
      }
      ThreadIndex::Comments => record.list_ref_through::<Vec<Comment>, Comment>(
        &COMMENTS,
        &mut part.comments,
        sel.want_comments(),
      ),
      ThreadIndex::ByName => record.map_ref_through::<BTreeMap<Utf8Bytes, User>, Utf8Bytes, User>(
        &BY_NAME,
        &mut part.by_name,
        sel.want_by_name(),
      ),
      ThreadIndex::Maybe => record.list_ref_through::<Vec<Option<User>>, Option<User>>(
        &MAYBE,
        &mut part.maybe,
        sel.want_maybe(),
      ),
      ThreadIndex::ByNick => record.map_ref_through::<BTreeMap<Utf8Bytes, User>, Utf8Bytes, User>(
        &BY_NICK,
        &mut part.by_nick,
        sel.want_by_nick(),
      ),
    })?;
    Ok(part)
  }
}

grost_proto::groto_codec! {
  message [] Thread;
  shapes [] 'a Thread = PartialThread, ThreadRef<'a>, PartialThreadRef<'a>;
}

impl IntoOwnedShape<Groto, Thread> for ThreadRef<'_> {
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto>) -> Result<Thread, DecodeError> {
    Ok(Thread {
      id: IntoOwnedShape::to_owned_shape(&self.id, cx)?,
      owner: IntoOwnedShape::to_owned_shape(&self.owner, cx)?,
      users: IntoOwnedShape::to_owned_shape(&self.users, cx)?,
      comments: IntoOwnedShape::to_owned_shape(&self.comments, cx)?,
      by_name: IntoOwnedShape::to_owned_shape(&self.by_name, cx)?,
      maybe: IntoOwnedShape::to_owned_shape(&self.maybe, cx)?,
      by_nick: IntoOwnedShape::to_owned_shape(&self.by_nick, cx)?,
    })
  }
}

impl IntoOwnedShape<Groto, PartialThread> for PartialThreadRef<'_> {
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto>) -> Result<PartialThread, DecodeError> {
    Ok(PartialThread {
      id: IntoOwnedShape::to_owned_shape(&self.id, cx)?,
      owner: IntoOwnedShape::to_owned_shape(&self.owner, cx)?,
      users: IntoOwnedShape::to_owned_shape(&self.users, cx)?,
      comments: IntoOwnedShape::to_owned_shape(&self.comments, cx)?,
      by_name: IntoOwnedShape::to_owned_shape(&self.by_name, cx)?,
      maybe: IntoOwnedShape::to_owned_shape(&self.maybe, cx)?,
      by_nick: IntoOwnedShape::to_owned_shape(&self.by_nick, cx)?,
    })
  }
}
