//! Reads any bytes as a list, a set, a map or one entry of a map, owned and borrowed. The first byte
//! picks the type. What is read is written again, and has to give the bytes that were read; an owned
//! set or map writes them in its own order, and has to give as many. A refusal stands inside the
//! input. No read takes more memory than its limit.

#![no_main]

mod counting;

use std::{
  collections::{BTreeMap, BTreeSet},
  iter,
};

use grost_proto::{
  codec::{Decode, Encode, Whole},
  context::{Common, DecodeCx, SizeCx, WriteCx},
  enum_leaf,
  enumeration::Enum,
  groto::{
    Context, Groto, Out, Reader,
    encoding::{Fixed8, Fixed16, Fixed32, Fixed128, Varint},
    read_entry,
    stream::{self, StreamIds},
  },
  limits::Limits,
  marker::{
    BytesMarker, EnumMarker, ListMarker, MapMarker, NullMarker, ScalarMarker, SetMarker,
    StringMarker, Wire,
  },
  numbers::Numbers,
};
use libfuzzer_sys::fuzz_target;

/// The memory that the elements of one read may take.
const MEMORY: usize = 64 << 10;

/// A closed enum with numbers of 32 bits.
#[derive(Debug, Clone, Copy)]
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
#[derive(Debug, Clone, Copy)]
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

/// Reads the front of `input` as an owned set or map, which writes its elements in their order and
/// not as they came.
fn read_tree<'a, M, T>(input: &'a [u8])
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
      assert_eq!(written.len(), r.offset());
    }
    Err(error) => assert!(error.offset() <= input.len()),
  }
}

/// Reads the front of `input` as one entry of a map that comes as a stream, and writes it again as the
/// one entry of a map.
fn read_one<'a, KM, VM, K, V>(input: &'a [u8])
where
  KM: Wire<Groto>,
  VM: Wire<Groto>,
  K: Encode<Groto, KM> + Decode<'a, Groto, KM>,
  V: Encode<Groto, VM> + Decode<'a, Groto, VM>,
{
  let context = Context::default();
  let mut r = Reader::new(input);
  let read = read_entry::<KM, VM, K, V>(
    &mut r,
    &mut DecodeCx::new(&context),
    <K as Decode<'a, Groto, KM>>::decode,
    <V as Decode<'a, Groto, VM>>::decode,
    <V as Decode<'a, Groto, VM>>::null,
  );
  match read {
    Ok((key, value)) => {
      let ids = StreamIds::map(1);
      let mut sizes = SizeCx::new(&context);
      let entry = iter::once((&key, &value));
      let mut written =
        vec![0; stream::map_len::<KM, VM, K, V, _, _>(&ids, entry, &Whole, &mut sizes)];
      let mut cx = WriteCx::after(sizes).unwrap();
      let entry = iter::once((&key, &value));
      let mut out = Out::new(&mut written);
      stream::write_map::<KM, VM, K, V, _, _>(&ids, entry, &Whole, &mut out, &mut cx).unwrap();
      cx.finish().unwrap();
      assert_eq!(
        written[ids.element().as_bytes().len()..],
        input[..r.offset()]
      );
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
  match kind % 24 {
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
    17 => {
      type Lists = NullMarker<ListMarker<Texts>>;
      read::<ListMarker<Lists>, Vec<Option<Vec<Option<String>>>>>(input);
      read::<ListMarker<Lists>, Vec<Option<Vec<Option<&str>>>>>(input);
    }
    18 => {
      read_tree::<SetMarker<U32>, BTreeSet<u32>>(input);
      read::<SetMarker<U32>, Numbers<'_, u32>>(input);
    }
    19 => {
      read_tree::<SetMarker<StringMarker>, BTreeSet<String>>(input);
      read::<SetMarker<StringMarker>, Vec<&str>>(input);
    }
    20 => {
      type Map = MapMarker<StringMarker, NullMarker<U32>>;
      read_tree::<Map, BTreeMap<String, Option<u32>>>(input);
      read::<Map, Vec<(&str, Option<u32>)>>(input);
    }
    21 => {
      type Map = MapMarker<ScalarMarker<u32, Varint>, ListMarker<StringMarker>>;
      read_tree::<Map, BTreeMap<u32, Vec<String>>>(input);
      read::<Map, Vec<(u32, Vec<&str>)>>(input);
    }
    22 => {
      type Number = NullMarker<ScalarMarker<u32, Varint>>;
      read_one::<StringMarker, Number, String, Option<u32>>(input);
      read_one::<StringMarker, Number, &str, Option<u32>>(input);
    }
    _ => {
      type Number = ScalarMarker<u32, Varint>;
      read_one::<Number, ListMarker<U32>, u32, Vec<u32>>(input);
      read_one::<Number, ListMarker<U32>, u32, Numbers<'_, u32>>(input);
    }
  }
});
