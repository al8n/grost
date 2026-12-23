//! What must not compile. Each item has two examples: a twin that compiles, and the case that does
//! not. rustdoc compares the error's code on a nightly compiler only.

/// An `Option` in an `Option` fills no type parameter. The format has one null.
///
/// ```
/// use grost_family::page::Page;
/// use grost_proto::{groto::Groto, shape::Shape};
/// fn every_shape<T: Shape<Groto>>() {}
/// every_shape::<Page<Option<u32>>>();
/// ```
///
/// ```compile_fail,E0271
/// use grost_family::page::Page;
/// use grost_proto::{groto::Groto, shape::Shape};
/// fn every_shape<T: Shape<Groto>>() {}
/// every_shape::<Page<Option<Option<u32>>>>();
/// ```
pub enum AnOptionInAnOption {}

/// A type that no schema has.
///
/// ```
/// use grost_family::{page::Page, user::User};
/// use grost_proto::{groto::Groto, shape::Shape};
/// fn every_shape<T: Shape<Groto>>() {}
/// every_shape::<Page<User>>();
/// ```
///
/// ```compile_fail,E0277
/// use grost_family::page::Page;
/// use grost_proto::{groto::Groto, shape::Shape};
/// struct NotInTheSchema;
/// fn every_shape<T: Shape<Groto>>() {}
/// every_shape::<Page<NotInTheSchema>>();
/// ```
pub enum ATypeThatIsNotInTheSchema {}

/// Every shape of a page of borrows. It is written, and not read.
///
/// ```
/// use grost_family::page::Page;
/// use grost_proto::{groto::Groto, shape::{Encodable, Shape}};
/// fn every_shape<T: Shape<Groto>>() {}
/// fn written<T: Encodable<Groto>>() {}
/// every_shape::<Page<Option<String>>>();
/// written::<Page<&str>>();
/// ```
///
/// ```compile_fail,E0277
/// use grost_family::page::Page;
/// use grost_proto::{groto::Groto, shape::{Encodable, Shape}};
/// fn every_shape<T: Shape<Groto>>() {}
/// every_shape::<Page<&str>>();
/// ```
pub enum EveryShapeOfAPageOfBorrows {}

/// A set of messages. The element of a set is taken whole or not at all, and is a leaf.
///
/// ```
/// use std::collections::BTreeSet;
/// use grost_proto::{groto::Groto, shape::Shape};
/// fn read(_: <BTreeSet<u32> as Shape<Groto>>::Ref<'static>) {}
/// ```
///
/// ```compile_fail,E0277
/// use std::collections::BTreeSet;
/// use grost_family::user::User;
/// use grost_proto::{groto::Groto, shape::Shape};
/// fn read(_: <BTreeSet<User> as Shape<Groto>>::Ref<'static>) {}
/// ```
pub enum ASetOfMessages {}

/// A borrowed shape that somebody else makes. Its fields are private.
///
/// ```
/// use grost_family::user::User;
/// fn renumber(user: User) -> User {
///   User { id: 1, ..user }
/// }
/// ```
///
/// ```compile_fail,E0451
/// use grost_family::user::UserRef;
/// fn renumber(user: UserRef<'_>) -> UserRef<'_> {
///   UserRef { id: 1, ..user }
/// }
/// ```
pub enum ABorrowedShapeThatSomebodyElseMakes {}
