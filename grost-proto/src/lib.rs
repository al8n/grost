//! The traits and codecs of grost, which turns Rust values into bytes and back.
//!
//! # Features
//!
//! - `std`, on by default: the standard library.
//! - `alloc`: the heap types, without the standard library.
//!
//! The two are independent, and any combination of them builds. With neither, the crate has no heap
//! and exports everything that needs none.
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
pub mod selector;
pub mod shape;
pub mod window;

mod macros;

#[cfg(doctest)]
mod refusals;
#[cfg(all(test, any(feature = "std", feature = "alloc")))]
mod testing;
