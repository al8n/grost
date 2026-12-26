//! The leaves of groto.

// The macros of `scalar` are used by the modules behind it, so it stands first.
#[macro_use]
mod scalar;

mod bytes;
#[cfg(feature = "bytes_1")]
mod bytes_crate;
#[cfg(feature = "cower_0_1")]
mod cower;
mod enumeration;
mod float;
#[cfg(feature = "half_2")]
mod half;
mod integer;
mod packed;
#[cfg(all(test, any(feature = "std", feature = "alloc")))]
mod tests;
mod text;
#[cfg(feature = "uuid_1")]
mod uuid;

pub use enumeration::{enum_decode, enum_encode, enum_encoded_len};
