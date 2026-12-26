//! The traits and codecs of grost, which turns Rust values into bytes and back.
//!
//! # Features
//!
//! - `std`, on by default: the standard library (adds `HashMap` and `HashSet`).
//! - `alloc`: the heap types, without the standard library.
//! - `arrayvec_0_7`: codecs for `arrayvec::ArrayVec<T, N>`, core-only and read under every
//!   allocator.
//! - `bytes_1`: codecs for `bytes::Bytes`, read under `Global` alone.
//! - `cower_0_1`: codecs for `cower::Cow<'_, str, P>` and `cower::Cow<'_, [u8], P>`, read under
//!   the allocator of the policy's owned type.
//! - `half_2`: codecs for `half::f16`, core-only and read under every allocator.
//! - `indexmap_2`: codecs for `indexmap::IndexMap<K, V, S>` and `indexmap::IndexSet<T, S>`, read
//!   under `Global` alone.
//! - `smallvec_1`: codecs for `smallvec::SmallVec<[T; N]>`, read under `Global` alone.
//! - `triomphe_0_1`: codecs for `triomphe::Arc<T>`, `triomphe::Arc<str>`, and `triomphe::Arc<[T]>`,
//!   read under `Global` alone.
//! - `uuid_1`: codecs for `uuid::Uuid`, core-only and read under every allocator.
//!
//! `std` and `alloc` are independent, and any combination of features builds. With neither tier,
//! the crate has no heap and exports everything that needs none.
//!
//! # Texts and bytes
//!
//! A text is a `packvec::Utf8Bytes` and bytes are a `packvec::Bytes` unless a type says otherwise. A
//! short one stands in the handle itself, up to 30 bytes on a 64-bit target. `String`, `Box<str>`,
//! `Rc<str>`, `Arc<str>` and `Cow<'_, str>` are texts too, and `Vec<u8>` is bytes under the label
//! `bytes`.
#![cfg_attr(not(feature = "std"), no_std)]
#![cfg_attr(docsrs, feature(doc_cfg))]
#![cfg_attr(docsrs, allow(unused_attributes))]
#![deny(missing_docs, unsafe_code)]

// Code that needs the heap writes `std::vec::Vec`, and without `std` that name is `alloc`. The lint
// is allowed because it looks at one build at a time, and a build may have no such code.
#[cfg(all(not(feature = "std"), feature = "alloc"))]
#[allow(unused_extern_crates)]
extern crate alloc as std;

#[cfg(feature = "std")]
extern crate std;

pub mod alloc;
pub mod codec;
pub mod context;
pub mod enumeration;
pub mod error;
pub mod flavor;
pub mod groto;
pub mod limits;
pub mod marker;
pub mod narrow;
pub mod numbers;
pub mod proxy;
pub mod selector;
pub mod shape;
pub mod window;

mod macros;

#[cfg(doctest)]
mod refusals;
#[cfg(all(test, any(feature = "std", feature = "alloc")))]
mod testing;
