//! groto, the binary format.

mod key;
mod out;
mod reader;

pub use key::{Key, MAX_TAG, NULL, NULL_ELEMENT, WireType, identifier};
pub use out::Out;
pub use reader::Reader;
