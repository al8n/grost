//! The trait layer, the containers and the binary flavor: what every other crate here builds on.
//!
//! A probe: it asks the compiler whether the traits hold together. Nothing in it ships.
mod compose;
pub mod foreign;
pub mod grost;
pub mod groto;
pub mod groto_lazy;
mod groto_leaves;
mod groto_numbers;
pub mod labelled;
mod leaves;
pub mod selector;
pub mod selector_bytes;
pub mod shapes;

pub use numbers;
