//! groto, the binary format.

pub mod encoding;
mod flavor;
mod key;
mod leaf;
mod numbers;
mod out;
mod reader;

pub use flavor::{Context, Groto};
pub use key::{Key, MAX_TAG, NULL, NULL_ELEMENT, WireType, identifier};
pub use out::Out;
pub use reader::Reader;
