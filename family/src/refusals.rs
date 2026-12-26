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
/// ```compile_fail,E0271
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

/// A `Bookmark` holds a `Global`-only `Url`, so it is read under `Global` alone and refused in an
/// arena.
///
/// ```
/// use grost_family::bookmark::Bookmark;
/// use grost_proto::{alloc::Global, groto::Groto, shape::Shape};
/// fn shapes<T: Shape<Groto, A>, A>() {}
/// shapes::<Bookmark<Global>, Global>();
/// ```
///
/// ```compile_fail,E0277
/// use grost_family::bookmark::Bookmark;
/// use grost_proto::{alloc::Global, groto::Groto, shape::Shape};
/// fn shapes<T: Shape<Groto, A>, A>() {}
/// shapes::<Bookmark<&'static Global>, &'static Global>();
/// ```
pub enum ABookmarkInAnArena {}

/// A generic holder of `Bookmark<A>` must carry `where Url: Shape<Groto, A>` (`needs(Url)`).
///
/// ```
/// use grost_family::{Url, bookmark::Bookmark};
/// use grost_proto::{
///   alloc::Allocator,
///   error::DecodeError,
///   groto::{Context, Groto, decode_in},
///   shape::Shape,
/// };
/// fn read_bookmark<A: Allocator + Clone>(
///   input: &[u8],
///   context: &Context,
///   alloc: A,
/// ) -> Result<Bookmark<A>, DecodeError>
/// where
///   Url: Shape<Groto, A>,
/// {
///   decode_in::<Bookmark<A>, _>(input, context, alloc)
/// }
/// let _ = read_bookmark::<grost_proto::alloc::Global>;
/// ```
///
/// ```compile_fail,E0277
/// use grost_family::bookmark::Bookmark;
/// use grost_proto::{alloc::Allocator, error::DecodeError, groto::{Context, decode_in}};
/// fn read_bookmark<A: Allocator + Clone>(
///   input: &[u8],
///   context: &Context,
///   alloc: A,
/// ) -> Result<Bookmark<A>, DecodeError> {
///   decode_in::<Bookmark<A>, _>(input, context, alloc)
/// }
/// ```
pub enum AHolderOfBookmarkWithoutNeeds {}

/// A message whose default allocator does not implement `Default` compiles cleanly, exposes
/// `decode_in`, and leaves `decode` unavailable.
///
/// ```
/// use grost_proto::alloc::{Allocator, DefaultIn, Global};
/// type Named = &'static Global;
/// #[allow(dead_code, reason = "decode cannot be called on a non-Default allocator")]
/// struct Order<A: Allocator = Named>(Vec<u32, A>);
/// #[allow(dead_code, reason = "decode cannot be called on a non-Default allocator")]
/// impl<A: Allocator + Clone> Order<A> {
///   fn decode_in(_input: &[u8], alloc: A) -> Result<Self, ()> {
///     Ok(Self(Vec::new_in(alloc)))
///   }
/// }
/// #[allow(dead_code, reason = "decode cannot be called on a non-Default allocator")]
/// impl Order<Named>
/// where
///   for<'x> Named: DefaultIn<'x>,
/// {
///   fn decode(input: &[u8]) -> Result<Self, ()> {
///     Self::decode_in(input, <Named as Default>::default())
///   }
/// }
/// let _order: Order = Order::decode_in(&[], &Global).unwrap();
/// ```
///
/// ```compile_fail,E0599
/// use grost_proto::alloc::{Allocator, DefaultIn, Global};
/// type Named = &'static Global;
/// #[allow(dead_code, reason = "decode cannot be called on a non-Default allocator")]
/// struct Order<A: Allocator = Named>(Vec<u32, A>);
/// #[allow(dead_code, reason = "decode cannot be called on a non-Default allocator")]
/// impl<A: Allocator + Clone> Order<A> {
///   fn decode_in(_input: &[u8], alloc: A) -> Result<Self, ()> {
///     Ok(Self(Vec::new_in(alloc)))
///   }
/// }
/// #[allow(dead_code, reason = "decode cannot be called on a non-Default allocator")]
/// impl Order<Named>
/// where
///   for<'x> Named: DefaultIn<'x>,
/// {
///   fn decode(input: &[u8]) -> Result<Self, ()> {
///     Self::decode_in(input, <Named as Default>::default())
///   }
/// }
/// let _order: Order = Order::decode(&[]).unwrap();
/// ```
pub enum ANonDefaultAllocatorHasNoDecode {}

/// `complete()` stands on the default allocator alone; another allocator calls `complete_in`.
///
/// ```
/// use grost_family::trade::PartialTrade;
/// use grost_proto::alloc::Global;
/// let _ = PartialTrade::default().complete();
/// let part: PartialTrade<&'static Global> = PartialTrade {
///   id: Some(1),
///   fills: Some(Vec::new_in(&Global)),
///   marks: Some(Vec::new_in(&Global)),
///   tags: Some(Vec::new_in(&Global)),
///   raw: Some(packvec::Bytes::new_in(&Global)),
///   next: None,
/// };
/// let _ = part.complete_in(&Global).unwrap();
/// ```
///
/// ```compile_fail,E0599
/// use grost_family::trade::PartialTrade;
/// use grost_proto::alloc::Global;
/// let part: PartialTrade<&'static Global> = PartialTrade {
///   id: Some(1),
///   fills: Some(Vec::new_in(&Global)),
///   marks: Some(Vec::new_in(&Global)),
///   tags: Some(Vec::new_in(&Global)),
///   raw: Some(packvec::Bytes::new_in(&Global)),
///   next: None,
/// };
/// let _ = part.complete();
/// ```
pub enum APartialTradeInAnArenaHasNoComplete {}

/// `Default` on a partial shape stands on the default allocator alone, so `PartialTrade::default()`
/// infers `Global` without ambiguity.
///
/// ```
/// use grost_family::trade::PartialTrade;
/// fn empty<T: Default>() -> T {
///   T::default()
/// }
/// let _: PartialTrade = empty();
/// ```
///
/// ```compile_fail,E0277
/// use grost_family::trade::PartialTrade;
/// use grost_proto::alloc::Global;
/// fn empty<T: Default>() -> T {
///   T::default()
/// }
/// let _: PartialTrade<&'static Global> = empty();
/// ```
pub enum ADefaultTradeInAnArena {}

/// `vitrina::Presence<T>` stands at a field and cannot fill a generic parameter of `Page<T>`.
///
/// ```
/// use grost_family::page::Page;
/// use grost_proto::{groto::Groto, shape::Shape};
/// fn every_shape<T: Shape<Groto>>() {}
/// every_shape::<Page<Option<u32>>>();
/// ```
///
/// ```compile_fail,E0277
/// use grost_family::page::Page;
/// use grost_proto::{groto::Groto, shape::Shape};
/// fn every_shape<T: Shape<Groto>>() {}
/// every_shape::<Page<vitrina::Presence<u32>>>();
/// ```
pub enum APageOfPresences {}
