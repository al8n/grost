//! ```text
//! type User { id: u32! = 1   name: string! = 2   nick: string = 3   admin: bool! = 4 }
//! ```

use grost_proto::{
  context::DecodeCx,
  error::{CompleteError, DecodeError, Edited},
  groto::{
    DecodeBody, Groto, Key, Meta, PartialDecodeBody, Pass, Reader, SingleOf, ValueOf, Whole,
    WriteFields,
    field::{Form, Head, finish_field, finish_field_ref, null_element, read_fields},
  },
  limits::Budget,
  narrow::{complete_field, keep_field},
  shape::{Complete, IntoOwnedShape, Keep, Message, Never, OwnedShape, Selectable, ascending},
};
use packvec::Utf8Bytes;

/// Somebody.
#[derive(Debug, Clone, PartialEq)]
pub struct User {
  /// The number of the user.
  pub id: u32,
  /// The name.
  pub name: Utf8Bytes,
  /// What friends say.
  pub nick: Option<Utf8Bytes>,
  /// Whether the user may do everything.
  pub admin: bool,
}

/// A part of a [`User`]. A field is `None` where it was not wanted, and where it was not there.
#[derive(Debug, Clone, PartialEq)]
pub struct PartialUser {
  /// The number of the user.
  pub id: Option<u32>,
  /// The name.
  pub name: Option<Utf8Bytes>,
  /// What friends say.
  pub nick: Option<Utf8Bytes>,
  /// Whether the user may do everything.
  pub admin: Option<bool>,
}

/// A [`User`] that borrows from its input.
pub struct UserRef<'a> {
  id: u32,
  name: &'a str,
  nick: Option<&'a str>,
  admin: bool,
  __meta: Meta<'a>,
}

/// A part of a [`User`] that borrows from its input.
pub struct PartialUserRef<'a> {
  id: Option<u32>,
  name: Option<&'a str>,
  nick: Option<&'a str>,
  admin: Option<bool>,
  __meta: Meta<'a>,
}

grost_proto::borrowed_shape! {
  ['a] UserRef<'a> as "UserRef" {
    /// The number of the user.
    id -> u32 = copy,
    /// The name.
    name -> &'a str = copy,
    /// What friends say.
    nick -> Option<&'a str> = copy,
    /// Whether the user may do everything.
    admin -> bool = copy,
  }
}

grost_proto::borrowed_shape! {
  ['a] PartialUserRef<'a> as "PartialUserRef" {
    /// The number of the user. `None` where it was not wanted, and where it was not there.
    id -> Option<u32> = copy,
    /// The name. `None` where it was not wanted, and where it was not there.
    name -> Option<&'a str> = copy,
    /// What friends say. `None` where it was not wanted, and where it was not there.
    nick -> Option<&'a str> = copy,
    /// Whether the user may do everything. `None` where it was not wanted, and where it was not there.
    admin -> Option<bool> = copy,
  }
}

grost_proto::message_selector! {
  /// What is wanted of a [`User`].
  tagged pub UserSelector [] UserIndex 1 {
    id want_id set_id: <u32 as Selectable>::Selector = Id 0,
    name want_name set_name: <Utf8Bytes as Selectable>::Selector = Name 1,
    nick want_nick set_nick: <Option<Utf8Bytes> as Selectable>::Selector = Nick 2,
    admin want_admin set_admin: <bool as Selectable>::Selector = Admin 3,
  }
}

impl Selectable for User {
  type Selector = UserSelector;
  type Null = Never;
}

impl Message for User {
  type Index = UserIndex;
  const NAME: &'static str = "User";
  const TAGS: &'static [u32] = ascending(&[1, 2, 3, 4]);

  fn selects(sel: &Self::Selector, field: UserIndex) -> bool {
    sel.contains(field)
  }
}

impl OwnedShape for User {
  type Partial = PartialUser;
  type PartialValue = PartialUser;
}

impl Complete for User {
  fn into_partial(self, budget: &mut Budget) -> Result<Self::Partial, CompleteError> {
    Ok(PartialUser {
      id: Complete::into_partial_value(self.id, budget)?,
      name: Complete::into_partial_value(self.name, budget)?,
      nick: Complete::into_partial_value(self.nick, budget)?,
      admin: Complete::into_partial_value(self.admin, budget)?,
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
      id: complete_field::<u32, _>(partial.id, "User.id", budget)?,
      name: complete_field::<Utf8Bytes, _>(partial.name, "User.name", budget)?,
      nick: complete_field::<Option<Utf8Bytes>, _>(partial.nick, "User.nick", budget)?,
      admin: complete_field::<bool, _>(partial.admin, "User.admin", budget)?,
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
  [] User, PartialUser {
    id, name, nick, admin,
  }
}

impl Keep<UserSelector> for PartialUser {
  #[deny(unused_variables)]
  fn keep(&mut self, sel: &UserSelector) -> Result<(), Edited> {
    let Self {
      id,
      name,
      nick,
      admin,
    } = self;
    keep_field(id, sel.want_id())?;
    keep_field(name, sel.want_name())?;
    keep_field(nick, sel.want_nick())?;
    keep_field(admin, sel.want_admin())?;
    Ok(())
  }
}

impl Keep<UserSelector> for PartialUserRef<'_> {
  #[deny(unused_variables)]
  fn keep(&mut self, sel: &UserSelector) -> Result<(), Edited> {
    let Self {
      id,
      name,
      nick,
      admin,
      __meta: _,
    } = self;
    keep_field(id, sel.want_id())?;
    keep_field(name, sel.want_name())?;
    keep_field(nick, sel.want_nick())?;
    keep_field(admin, sel.want_admin())?;
    Ok(())
  }
}

const ID: Head = Head::field::<SingleOf<u32>>(1);
const NAME: Head = Head::field::<SingleOf<Utf8Bytes>>(2);
const NICK: Head = Head::field::<SingleOf<Option<Utf8Bytes>>>(3);
const ADMIN: Head = Head::field::<SingleOf<bool>>(4);

/// Which field a record belongs to, and in which form. `None`: an unknown field.
#[inline(always)]
fn field_of(key: Key) -> Option<(UserIndex, Form)> {
  const ID_VALUE: u32 = ID.identifier();
  const NAME_VALUE: u32 = NAME.identifier();
  const NICK_VALUE: u32 = NICK.identifier();
  const ADMIN_VALUE: u32 = ADMIN.identifier();
  match key.identifier() {
    ID_VALUE => Some((UserIndex::Id, Form::Value)),
    NAME_VALUE => Some((UserIndex::Name, Form::Value)),
    NICK_VALUE => Some((UserIndex::Nick, Form::Value)),
    ADMIN_VALUE => Some((UserIndex::Admin, Form::Value)),
    _ => null_element(key, User::TAGS, UserIndex::at),
  }
}

impl Whole for User {
  type Selector = UserSelector;
}

impl WriteFields<UserSelector> for User {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &UserSelector, to: &mut P) -> Result<(), P::Stop> {
    let Self {
      id,
      name,
      nick,
      admin,
    } = self;
    to.field::<SingleOf<u32>, _>(&ID, Some(id), sel.want_id())?;
    to.field::<SingleOf<Utf8Bytes>, _>(&NAME, Some(name), sel.want_name())?;
    to.field::<SingleOf<Option<Utf8Bytes>>, _>(&NICK, Some(nick), sel.want_nick())?;
    to.field::<SingleOf<bool>, _>(&ADMIN, Some(admin), sel.want_admin())?;
    Ok(())
  }
}

impl Whole for PartialUser {
  type Selector = UserSelector;
}

impl WriteFields<UserSelector> for PartialUser {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &UserSelector, to: &mut P) -> Result<(), P::Stop> {
    let Self {
      id,
      name,
      nick,
      admin,
    } = self;
    to.field::<ValueOf<u32>, _>(&ID, id.as_ref(), sel.want_id())?;
    to.field::<ValueOf<Utf8Bytes>, _>(&NAME, name.as_ref(), sel.want_name())?;
    to.field::<ValueOf<Option<Utf8Bytes>>, _>(&NICK, nick.as_ref(), sel.want_nick())?;
    to.field::<ValueOf<bool>, _>(&ADMIN, admin.as_ref(), sel.want_admin())?;
    Ok(())
  }
}

impl Whole for UserRef<'_> {
  type Selector = UserSelector;
}

impl WriteFields<UserSelector> for UserRef<'_> {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &UserSelector, to: &mut P) -> Result<(), P::Stop> {
    let Self {
      id,
      name,
      nick,
      admin,
      __meta: _,
    } = self;
    to.field::<SingleOf<u32>, _>(&ID, Some(id), sel.want_id())?;
    to.field::<SingleOf<Utf8Bytes>, _>(&NAME, Some(name), sel.want_name())?;
    to.field::<SingleOf<Option<Utf8Bytes>>, _>(&NICK, Some(nick), sel.want_nick())?;
    to.field::<SingleOf<bool>, _>(&ADMIN, Some(admin), sel.want_admin())?;
    Ok(())
  }
}

impl Whole for PartialUserRef<'_> {
  type Selector = UserSelector;
}

impl WriteFields<UserSelector> for PartialUserRef<'_> {
  #[deny(unused_variables)]
  fn write_fields<P: Pass>(&self, sel: &UserSelector, to: &mut P) -> Result<(), P::Stop> {
    let Self {
      id,
      name,
      nick,
      admin,
      __meta: _,
    } = self;
    to.field::<ValueOf<u32>, _>(&ID, id.as_ref(), sel.want_id())?;
    to.field::<ValueOf<Utf8Bytes>, _>(&NAME, name.as_ref(), sel.want_name())?;
    to.field::<ValueOf<Option<Utf8Bytes>>, _>(&NICK, nick.as_ref(), sel.want_nick())?;
    to.field::<ValueOf<bool>, _>(&ADMIN, admin.as_ref(), sel.want_admin())?;
    Ok(())
  }
}

impl User {
  /// `old` is what an earlier body of the message gave.
  #[deny(unused_variables)]
  fn __read(
    old: Option<Self>,
    r: &mut Reader<'_>,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    let at = r.offset();
    let mut id = None;
    let mut name = None;
    let mut nick = None;
    let mut admin = None;
    if let Some(Self {
      id: old_id,
      name: old_name,
      nick: old_nick,
      admin: old_admin,
    }) = old
    {
      id = Some(old_id);
      name = Some(old_name);
      nick = Some(old_nick);
      admin = Some(old_admin);
    }
    read_fields::<1, _, _>(r, cx, field_of, |field, record| match field {
      UserIndex::Id => record.value::<SingleOf<u32>, _>(&mut id),
      UserIndex::Name => record.value::<SingleOf<Utf8Bytes>, _>(&mut name),
      UserIndex::Nick => record.value::<SingleOf<Option<Utf8Bytes>>, _>(&mut nick),
      UserIndex::Admin => record.value::<SingleOf<bool>, _>(&mut admin),
    })?;
    Ok(Self {
      id: finish_field::<SingleOf<u32>, _, _>(id, "User.id", at, cx)?,
      name: finish_field::<SingleOf<Utf8Bytes>, _, _>(name, "User.name", at, cx)?,
      nick: finish_field::<SingleOf<Option<Utf8Bytes>>, _, _>(nick, "User.nick", at, cx)?,
      admin: finish_field::<SingleOf<bool>, _, _>(admin, "User.admin", at, cx)?,
    })
  }
}

impl<'de> DecodeBody<'de> for User {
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

impl<'de> PartialDecodeBody<'de, UserSelector> for PartialUser {
  fn partial_decode_body(
    r: &mut Reader<'de>,
    sel: &UserSelector,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    Self::default().partial_merge_body(r, sel, cx)
  }

  fn partial_merge_body(
    mut self,
    r: &mut Reader<'de>,
    sel: &UserSelector,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    let wanted = |key| field_of(key).filter(|(field, _)| sel.contains(*field));
    read_fields::<1, _, _>(r, cx, wanted, |field, record| match field {
      UserIndex::Id => record.value_through::<ValueOf<u32>, _>(&mut self.id, sel.want_id()),
      UserIndex::Name => {
        record.value_through::<ValueOf<Utf8Bytes>, _>(&mut self.name, sel.want_name())
      }
      UserIndex::Nick => {
        record.value_through::<ValueOf<Option<Utf8Bytes>>, _>(&mut self.nick, sel.want_nick())
      }
      UserIndex::Admin => {
        record.value_through::<ValueOf<bool>, _>(&mut self.admin, sel.want_admin())
      }
    })?;
    Ok(self)
  }
}

impl<'a> DecodeBody<'a> for UserRef<'a> {
  fn decode_body(r: &mut Reader<'a>, cx: &mut DecodeCx<'_, Groto>) -> Result<Self, DecodeError> {
    let at = r.offset();
    let mut id = None;
    let mut name = None;
    let mut nick = None;
    let mut admin = None;
    read_fields::<1, _, _>(r, cx, field_of, |field, record| match field {
      UserIndex::Id => record.value_ref::<u32>(&mut id),
      UserIndex::Name => record.value_ref::<Utf8Bytes>(&mut name),
      UserIndex::Nick => record.value_ref::<Option<Utf8Bytes>>(&mut nick),
      UserIndex::Admin => record.value_ref::<bool>(&mut admin),
    })?;
    Ok(Self {
      id: finish_field_ref::<u32, _>(id, "User.id", at, cx)?,
      name: finish_field_ref::<Utf8Bytes, _>(name, "User.name", at, cx)?,
      nick: finish_field_ref::<Option<Utf8Bytes>, _>(nick, "User.nick", at, cx)?,
      admin: finish_field_ref::<bool, _>(admin, "User.admin", at, cx)?,
      __meta: Meta::new(),
    })
  }
}

impl<'a> PartialDecodeBody<'a, UserSelector> for PartialUserRef<'a> {
  fn partial_decode_body(
    r: &mut Reader<'a>,
    sel: &UserSelector,
    cx: &mut DecodeCx<'_, Groto>,
  ) -> Result<Self, DecodeError> {
    let mut part = Self {
      id: None,
      name: None,
      nick: None,
      admin: None,
      __meta: Meta::new(),
    };
    let wanted = |key| field_of(key).filter(|(field, _)| sel.contains(*field));
    read_fields::<1, _, _>(r, cx, wanted, |field, record| match field {
      UserIndex::Id => record.value_ref_through::<u32>(&mut part.id, sel.want_id()),
      UserIndex::Name => record.value_ref_through::<Utf8Bytes>(&mut part.name, sel.want_name()),
      UserIndex::Nick => {
        record.value_ref_through::<Option<Utf8Bytes>>(&mut part.nick, sel.want_nick())
      }
      UserIndex::Admin => record.value_ref_through::<bool>(&mut part.admin, sel.want_admin()),
    })?;
    Ok(part)
  }
}

grost_proto::groto_codec! {
  message [] User;
  shapes [] 'a User = PartialUser, UserRef<'a>, PartialUserRef<'a>;
}

impl IntoOwnedShape<Groto, User> for UserRef<'_> {
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto>) -> Result<User, DecodeError> {
    Ok(User {
      id: IntoOwnedShape::to_owned_shape(&self.id, cx)?,
      name: IntoOwnedShape::to_owned_shape(&self.name, cx)?,
      nick: IntoOwnedShape::to_owned_shape(&self.nick, cx)?,
      admin: IntoOwnedShape::to_owned_shape(&self.admin, cx)?,
    })
  }
}

impl IntoOwnedShape<Groto, PartialUser> for PartialUserRef<'_> {
  fn to_owned_shape(&self, cx: &mut DecodeCx<'_, Groto>) -> Result<PartialUser, DecodeError> {
    Ok(PartialUser {
      id: IntoOwnedShape::to_owned_shape(&self.id, cx)?,
      name: IntoOwnedShape::to_owned_shape(&self.name, cx)?,
      nick: IntoOwnedShape::to_owned_shape(&self.nick, cx)?,
      admin: IntoOwnedShape::to_owned_shape(&self.admin, cx)?,
    })
  }
}
