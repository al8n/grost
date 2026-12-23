//! The leaves of groto.

// The macros of `scalar` are used by the modules behind it, so it stands first.
#[macro_use]
mod scalar;

mod bytes;
mod float;
mod integer;
#[cfg(all(test, any(feature = "std", feature = "alloc")))]
mod tests;
mod text;
