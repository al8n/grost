//! Reads any bytes as a list, owned and borrowed. The first byte picks the type. What is read is
//! written again, and has to give the bytes that were read. A refusal stands inside the input. No
//! read takes more memory than its limit.

#![no_main]

mod counting;

use grost_proto::{
  codec::{Decode, Encode},
  context::{Common, DecodeCx, SizeCx, WriteCx},
  enum_leaf,
  enumeration::Enum,
  groto::{
    Context, Groto, Out, Reader,
    encoding::{Fixed8, Fixed16, Fixed32, Fixed128, Varint},
  },
  limits::Limits,
  marker::{BytesMarker, EnumMarker, ListMarker, NullMarker, ScalarMarker, StringMarker, Wire},
  numbers::Numbers,
};
use libfuzzer_sys::fuzz_target;

/// The memory that the elements of one read may take.
const MEMORY: usize = 64 << 10;

/// A closed enum with numbers of 32 bits.
#[derive(Clone, Copy)]
enum Color {
  Red,
  Far,
}

impl Enum for Color {
  type Repr = u32;
  const NAME: &'static str = "Color";

  fn number(self) -> u32 {
    match self {
      Self::Red => 0,
      Self::Far => 300,
    }
  }

  fn from_number(number: u32) -> Option<Self> {
    match number {
      0 => Some(Self::Red),
      300 => Some(Self::Far),
      _ => None,
    }
  }
}
enum_leaf!(Color: Groto);

/// An open enum with numbers that have a sign.
#[derive(Clone, Copy)]
struct Level(i8);

impl Enum for Level {
  type Repr = i8;
  const NAME: &'static str = "Level";

  fn number(self) -> i8 {
    self.0
  }

  fn from_number(number: i8) -> Option<Self> {
    Some(Self(number))
  }
}
enum_leaf!(Level: Groto);

/// Reads the front of `input` as a `T` under `M`.
fn read<'a, M, T>(input: &'a [u8])
where
  M: Wire<Groto>,
  T: Encode<Groto, M> + Decode<'a, Groto, M>,
{
  let limits = Limits::DEFAULT.with_element_memory(MEMORY);
  let context = Context::default().with_common(Common::default().with_limits(limits));
  let mut r = Reader::new(input);

  let before = counting::bytes();
  let value = T::decode(&mut r, &mut DecodeCx::new(&context));
  assert!(counting::bytes() - before <= MEMORY);

  match value {
    Ok(value) => {
      let mut sizes = SizeCx::new(&context);
      let mut written = vec![0; value.encoded_len(&mut sizes)];
      let mut cx = WriteCx::after(sizes).unwrap();
      value.encode(&mut Out::new(&mut written), &mut cx).unwrap();
      cx.finish().unwrap();
      assert_eq!(written, input[..r.offset()]);
    }
    Err(error) => assert!(error.offset() <= input.len()),
  }
}

/// A list of numbers: collected, and as a view.
macro_rules! numbers {
  ($input:ident, $marker:ty, $ty:ty) => {{
    read::<ListMarker<$marker>, Vec<$ty>>($input);
    read::<ListMarker<$marker>, Numbers<'_, $ty>>($input);
  }};
}

fuzz_target!(|data: &[u8]| {
  type U32 = ScalarMarker<u32, Fixed32>;
  type Bool = ScalarMarker<bool, Fixed8>;
  type Texts = NullMarker<StringMarker>;

  let Some((&kind, input)) = data.split_first() else {
    return;
  };
  // The seeds name a type by its number here.
  match kind % 18 {
    0 => numbers!(input, U32, u32),
    1 => numbers!(input, NullMarker<U32>, Option<u32>),
    2 => numbers!(input, ScalarMarker<u32, Varint>, u32),
    3 => numbers!(input, NullMarker<ScalarMarker<i64, Varint>>, Option<i64>),
    4 => numbers!(input, ScalarMarker<i16, Fixed16>, i16),
    5 => numbers!(input, Bool, bool),
    6 => numbers!(input, NullMarker<Bool>, Option<bool>),
    7 => numbers!(input, NullMarker<ScalarMarker<u8, Fixed8>>, Option<u8>),
    8 => numbers!(input, NullMarker<ScalarMarker<char, Varint>>, Option<char>),
    9 => numbers!(input, EnumMarker<Color>, Color),
    10 => numbers!(input, EnumMarker<Level>, Level),
    11 => numbers!(input, NullMarker<EnumMarker<Level>>, Option<Level>),
    12 => numbers!(
      input,
      NullMarker<ScalarMarker<[u8; 16], Fixed128>>,
      Option<[u8; 16]>
    ),
    13 => {
      read::<ListMarker<Texts>, Vec<Option<String>>>(input);
      read::<ListMarker<Texts>, Vec<Option<&str>>>(input);
    }
    14 => {
      read::<ListMarker<StringMarker>, Vec<String>>(input);
      read::<ListMarker<StringMarker>, Vec<&str>>(input);
    }
    15 => {
      read::<ListMarker<BytesMarker>, Vec<Vec<u8>>>(input);
      read::<ListMarker<BytesMarker>, Vec<&[u8]>>(input);
    }
    16 => {
      read::<ListMarker<ListMarker<U32>>, Vec<Vec<u32>>>(input);
      read::<ListMarker<ListMarker<U32>>, Vec<Numbers<'_, u32>>>(input);
    }
    _ => {
      type Lists = NullMarker<ListMarker<Texts>>;
      read::<ListMarker<Lists>, Vec<Option<Vec<Option<String>>>>>(input);
      read::<ListMarker<Lists>, Vec<Option<Vec<Option<&str>>>>>(input);
    }
  }
});
