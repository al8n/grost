//! What must not compile. Each item has two examples: a twin that compiles, and the case that does
//! not. rustdoc compares the error's code on a nightly compiler only.

/// An `Option` in an `Option` as a type argument. The wire has one null, so it could not tell the
/// two apart.
///
/// ```
/// fn page(_: schema::page::Page<Option<u32>>) {}
/// ```
///
/// ```compile_fail,E0271
/// fn page(_: schema::page::Page<Option<Option<u32>>>) {}
/// ```
pub enum AnOptionInAnOption {}

/// Three states at a type parameter. `Presence` belongs to a labelled field of an input and has no
/// `Shape`.
///
/// ```
/// fn page(_: schema::page::Page<Option<u32>>) {}
/// ```
///
/// ```compile_fail,E0277
/// fn page(_: schema::page::Page<vitrina::Presence<u32>>) {}
/// ```
pub enum APresence {}

/// A foreign type where no label can stand. A newtype has a `Shape`.
///
/// ```
/// use traits::{grost::Param, groto::Groto};
/// fn argument<T: Param<schema::Scope, Groto>>() {}
/// argument::<ids::UserId>();
/// ```
///
/// ```compile_fail,E0277
/// use traits::{grost::Param, groto::Groto};
/// fn argument<T: Param<schema::Scope, Groto>>() {}
/// argument::<clock::Timestamp>();
/// ```
pub enum AForeignTypeWithoutALabel {}

/// A message as the member of a set: a member is a leaf that may be a key.
///
/// ```
/// use std::collections::BTreeSet;
/// use traits::{grost::Param, groto::Groto};
/// fn argument<T: Param<schema::Scope, Groto>>() {}
/// argument::<BTreeSet<u32>>();
/// ```
///
/// ```compile_fail,E0277
/// use std::collections::BTreeSet;
/// use traits::{grost::Param, groto::Groto};
/// fn argument<T: Param<schema::Scope, Groto>>() {}
/// argument::<BTreeSet<schema::comment::Comment>>();
/// ```
pub enum AMessageInASet {}

/// A float as a key or a member: two of its values that are equal can have different bytes, and one
/// is not equal to itself.
///
/// ```
/// use traits::{grost::{Encodable, KeyMarker}, groto::Groto};
/// fn key<K: Encodable<Groto>>() where <K as Encodable<Groto>>::Element: KeyMarker {}
/// key::<u32>();
/// ```
///
/// ```compile_fail,E0277
/// use traits::{grost::{Encodable, KeyMarker}, groto::Groto};
/// fn key<K: Encodable<Groto>>() where <K as Encodable<Groto>>::Element: KeyMarker {}
/// key::<f32>();
/// ```
pub enum AFloatAsAKey {}

/// An encoding that the type does not have.
///
/// ```
/// use core::marker::PhantomData;
/// use traits::{grost::{ScalarMarker, WithWire}, groto::{Fixed64, Varint}};
/// fn field(_: PhantomData<<ScalarMarker<u64, Varint> as WithWire<Fixed64>>::Out>) {}
/// ```
///
/// ```compile_fail,E0277
/// use core::marker::PhantomData;
/// use traits::{grost::{ScalarMarker, WithWire}, groto::{Fixed32, Varint}};
/// fn field(_: PhantomData<<ScalarMarker<u64, Varint> as WithWire<Fixed32>>::Out>) {}
/// ```
pub enum AnEncodingThatTheTypeHasNot {}

/// The short form on a list that holds no integers.
///
/// ```
/// use core::marker::PhantomData;
/// use traits::{grost::{ListMarker, Repacked, ScalarMarker}, groto::{Fixed64, Varint}};
/// fn field(_: PhantomData<<ListMarker<ScalarMarker<u64, Fixed64>> as Repacked<Varint>>::Out>) {}
/// ```
///
/// ```compile_fail,E0277
/// use core::marker::PhantomData;
/// use traits::{grost::{ListMarker, Repacked, StringMarker}, groto::Varint};
/// fn field(_: PhantomData<<ListMarker<StringMarker> as Repacked<Varint>>::Out>) {}
/// ```
pub enum AListWithoutIntegers {}

/// The short form on a map, which has two packed integers. The option names one of them.
///
/// ```
/// use core::marker::PhantomData;
/// use traits::{grost::{MapMarker, ScalarMarker, WithPacked}, groto::{Fixed64, Varint}};
/// type Int = ScalarMarker<u64, Fixed64>;
/// fn field(_: PhantomData<MapMarker<Int, <Int as WithPacked<Varint>>::Out>>) {}
/// ```
///
/// ```compile_fail,E0277
/// use core::marker::PhantomData;
/// use traits::{grost::{MapMarker, Repacked, ScalarMarker}, groto::{Fixed64, Varint}};
/// type Int = ScalarMarker<u64, Fixed64>;
/// fn field(_: PhantomData<<MapMarker<Int, Int> as Repacked<Varint>>::Out>) {}
/// ```
pub enum AMapThatIsRepacked {}

/// A marker of a user's own. A user names markers and never writes one.
///
/// ```
/// use traits::grost::{Marker, StringMarker};
/// type Mine = StringMarker;
/// fn marker<M: Marker>() {}
/// marker::<Mine>();
/// ```
///
/// ```compile_fail,E0277
/// use traits::grost::Marker;
/// struct Mine;
/// impl Marker for Mine {
///   type Selector = ();
/// }
/// ```
pub enum AMarkerOfAUsersOwn {}

/// An encoding that lives only inside a packed container, at a field. Generated code reads the wire
/// type in a constant, so this fails when the message is compiled.
///
/// ```
/// use traits::{grost::{ScalarMarker, Wire}, groto::{Groto, Varint}};
/// let _ = const { <ScalarMarker<u32, Varint> as Wire<Groto>>::WIRE_TYPE.unwrap() };
/// ```
///
/// ```compile_fail,E0080
/// use traits::{grost::{ScalarMarker, Wire}, groto::{Fixed8, Groto}};
/// let _ = const { <ScalarMarker<u8, Fixed8> as Wire<Groto>>::WIRE_TYPE.unwrap() };
/// ```
pub enum AnEncodingThatNoFieldHas {}

/// The two parts of a list whose zeros are no values. In `[5, null]` the null's slot holds a zero.
///
/// ```
/// use traits::numbers::Numbers;
/// let list: Numbers<'_, Option<u32>> = Numbers::from_slice(&[]);
/// list.parts();
/// ```
///
/// ```compile_fail,E0599
/// use core::num::NonZeroU32;
/// use traits::numbers::Numbers;
/// let list: Numbers<'_, Option<NonZeroU32>> = Numbers::from_slice(&[]);
/// list.parts();
/// ```
pub enum PartsWithoutAZero {}

/// A type that borrows, asked for its partial form. It has one form, its own.
///
/// ```
/// use traits::grost::OwnedShape;
/// fn part(_: <schema::comment::Comment as OwnedShape>::Partial) {}
/// ```
///
/// ```compile_fail,E0277
/// use traits::grost::OwnedShape;
/// fn part(_: <schema::event::Event<'static, 'static> as OwnedShape>::Partial) {}
/// ```
pub enum APartOfABorrow {}

/// The same type, where a function asks for every form.
///
/// ```
/// use traits::{grost::Shape, groto::Groto};
/// fn every_form<T: Shape<Groto>>() {}
/// every_form::<schema::comment::Comment>();
/// ```
///
/// ```compile_fail,E0277
/// use traits::{grost::Shape, groto::Groto};
/// fn every_form<T: Shape<Groto>>() {}
/// every_form::<schema::event::Event<'_, '_>>();
/// ```
pub enum EveryFormOfABorrow {}

/// A type that points to a message, where a function reads by borrowing. The input holds no such
/// message.
///
/// ```
/// use traits::{grost::{Decode, Encodable}, groto::Groto};
/// fn read<'de, T: Encodable<Groto> + Decode<'de, Groto, <T as Encodable<Groto>>::Single>>() {}
/// read::<schema::event::Event<'_, '_>>();
/// ```
///
/// ```compile_fail,E0277
/// use traits::{grost::{Decode, Encodable}, groto::Groto};
/// fn read<'de, T: Encodable<Groto> + Decode<'de, Groto, <T as Encodable<Groto>>::Single>>() {}
/// read::<schema::event::Notice<'_>>();
/// ```
pub enum ReadingAReference {}

/// An input that is gone before what was borrowed from it.
///
/// ```
/// let body = [0x08, 1, 0x12, 1, b'a', 0x1a, 0, 0x23, 1, 0];
/// let event = schema::event::decode(&body, &traits::groto::Context::default()).unwrap();
/// drop(event);
/// ```
///
/// ```compile_fail,E0597
/// let event;
/// {
///   let body = [0x08, 1, 0x12, 1, b'a', 0x1a, 0, 0x23, 1, 0];
///   event = schema::event::decode(&body, &traits::groto::Context::default()).unwrap();
/// }
/// drop(event);
/// ```
pub enum AnInputThatIsGone {}

/// A null behind a reference, inside an `Option`. The reference hides nothing.
///
/// ```
/// fn selected<T: traits::grost::Selectable>() {}
/// selected::<Option<&u32>>();
/// ```
///
/// ```compile_fail,E0271
/// fn selected<T: traits::grost::Selectable>() {}
/// selected::<Option<&Option<u32>>>();
/// ```
pub enum ANullBehindAReference {}

/// A field of a selector. A bit and what stands beside it have to agree, so both are private, and
/// the methods keep them so.
///
/// ```
/// let mut user = schema::user::UserSelector::NONE;
/// user.insert(schema::user::UserIndex::Name);
/// ```
///
/// ```compile_fail,E0616
/// let mut user = schema::user::UserSelector::NONE;
/// user.name = ();
/// ```
pub enum AFieldOfASelector {}

/// The selector of another message, for a field that holds an address.
///
/// ```
/// let mut user = schema::user::UserSelector::NONE;
/// user.set_address(schema::user::AddressSelector::NONE);
/// ```
///
/// ```compile_fail,E0308
/// let mut user = schema::user::UserSelector::NONE;
/// user.set_address(schema::comment::CommentSelector::NONE);
/// ```
pub enum TheSelectorOfAnother {}
