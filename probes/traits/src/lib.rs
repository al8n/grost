//! The trait layer, the containers and the binary flavor: what every other crate here builds on.
//!
//! A probe: it asks the compiler whether the traits hold together. Nothing in it ships.
mod compose;
pub mod grost;
pub mod groto;
pub mod groto_lazy;
pub mod groto_leaves;
pub mod labelled;
mod leaves;
pub mod shapes;
