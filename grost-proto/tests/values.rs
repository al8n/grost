//! Compares the codecs of every type with the reference, a script, on random values: each alone, in
//! lists, sets and maps, and as an entry of a map that comes as a stream, read whole and read by
//! borrowing.
#![cfg(any(feature = "std", feature = "alloc"))]

use std::{
  collections::{BTreeMap, BTreeSet},
  iter,
  process::Command,
  string::String,
  vec,
  vec::Vec,
};

use grost_proto::{
  codec::{Decode, Encode, Whole},
  context::{DecodeCx, SizeCx, WriteCx},
  enum_leaf,
  enumeration::Enum,
  error::DecodeError,
  groto::{
    Context, Groto, Out, Reader,
    encoding::{Fixed8, Fixed16, Fixed32, Fixed64, Fixed128, Fixed256, Varint},
    read_entry,
    stream::{self, StreamIds},
  },
  marker::{
    BytesMarker, EnumMarker, Leaf, ListMarker, MapMarker, NullMarker, ScalarMarker, SetMarker,
    StringMarker, Wire,
  },
  numbers::Numbers,
};

/// How many lines the script makes for each set of groups.
const COUNT: usize = 50_000;

/// Each result that the lines have to bring about, or else the comparison says little.
const RESULTS: [&str; 18] = [
  "ok",
  "UnexpectedEnd",
  "OverlongVarint",
  "IntegerOverflow",
  "LengthMismatch",
  "NullsInEmptyContainer",
  "NoNullInBitmap",
  "NonZeroBitmapPadding",
  "NonZeroNullSlot",
  "InvalidBool",
  "InvalidChar",
  "InvalidUtf8",
  "UnknownEnumValue",
  "InvalidExtension",
  "InvalidTag",
  "InvalidEntry",
  "DuplicateKey",
  "DuplicateElement",
];

/// An enum that the script calls `enum` or `enum/i8`: it lists these numbers, and no other.
macro_rules! closed_enum {
  ($name:ident: $repr:ty, [$($variant:ident = $number:literal),*]) => {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    enum $name {
      $($variant),*
    }

    impl Enum for $name {
      type Repr = $repr;
      const NAME: &'static str = stringify!($name);

      fn number(self) -> $repr {
        match self {
          $(Self::$variant => $number),*
        }
      }

      fn from_number(number: $repr) -> Option<Self> {
        match number {
          $($number => Some(Self::$variant),)*
          _ => None,
        }
      }
    }
    enum_leaf!($name: Groto);
  };
}
closed_enum!(Color: u32, [Red = 0, Green = 1, Blue = 2, Black = 3, Far = 300]);
closed_enum!(Level: i8, [Least = -128, Low = -1, Middle = 0, High = 1, Most = 127]);

/// An enum that the script calls `open`: it keeps every number.
macro_rules! open_enum {
  ($name:ident: $repr:ty) => {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    enum $name {
      A,
      B,
      Unknown($repr),
    }

    impl Enum for $name {
      type Repr = $repr;
      const NAME: &'static str = stringify!($name);

      fn number(self) -> $repr {
        match self {
          Self::A => 0,
          Self::B => 1,
          Self::Unknown(number) => number,
        }
      }

      fn from_number(number: $repr) -> Option<Self> {
        Some(match number {
          0 => Self::A,
          1 => Self::B,
          other => Self::Unknown(other),
        })
      }
    }
    enum_leaf!($name: Groto);
  };
}
open_enum!(Code: u32);
open_enum!(Shade: i8);
open_enum!(Tone: u8);

/// The bytes of a value, by both passes.
fn written<M: Wire<Groto>, T: Encode<Groto, M> + ?Sized>(value: &T) -> Vec<u8> {
  let context = Context::default();
  let mut sizes = SizeCx::new(&context);
  let mut memory = vec![0; value.encoded_len(&mut sizes)];
  let mut cx = WriteCx::after(sizes).unwrap();
  value.encode(&mut Out::new(&mut memory), &mut cx).unwrap();
  cx.finish().unwrap();
  memory
}

/// What `decode` says to `bytes`, as the script says it. What it reads is written again, and has to
/// give the bytes that were read.
fn verdict<'a, M, T>(
  bytes: &'a [u8],
  decode: impl FnOnce(&mut Reader<'a>, &mut DecodeCx<'_, Groto>) -> Result<T, DecodeError>,
) -> String
where
  M: Wire<Groto>,
  T: Encode<Groto, M>,
{
  let context = Context::default();
  let mut r = Reader::new(bytes);
  match decode(&mut r, &mut DecodeCx::new(&context)) {
    Ok(value) => {
      let read = r.offset();
      assert_eq!(written::<M, T>(&value), bytes[..read]);
      format!("ok {read}")
    }
    Err(error) => format!("{:?} {}", error.kind(), error.offset()),
  }
}

/// A value of the marker `M` whose borrowed form is its own type: owned, and borrowed.
fn scalar<M, T>(bytes: &[u8]) -> [String; 2]
where
  M: for<'a> Leaf<Groto, Ref<'a> = T> + 'static,
  T: Encode<Groto, M> + for<'de> Decode<'de, Groto, M>,
{
  [
    verdict::<M, T>(bytes, T::decode),
    verdict::<M, T>(bytes, M::decode_ref),
  ]
}

/// A list of elements `M`, owned, and borrowed as a `B`.
fn list<'a, M, O, B>(bytes: &'a [u8]) -> [String; 2]
where
  M: Wire<Groto>,
  O: Encode<Groto, M> + Decode<'a, Groto, M>,
  B: Encode<Groto, ListMarker<M>> + Decode<'a, Groto, ListMarker<M>>,
{
  [
    verdict::<ListMarker<M>, Vec<O>>(bytes, <Vec<O> as Decode<'a, Groto, ListMarker<M>>>::decode),
    verdict::<ListMarker<M>, B>(bytes, <B as Decode<'a, Groto, ListMarker<M>>>::decode),
  ]
}

/// A list of numbers of the element `M`, which may be null where `nullable`. It borrows as a view.
macro_rules! numbers {
  ($bytes:ident, $nullable:ident, $marker:ty, $ty:ty) => {
    if $nullable {
      list::<NullMarker<$marker>, Option<$ty>, Numbers<'_, Option<$ty>>>($bytes)
    } else {
      list::<$marker, $ty, Numbers<'_, $ty>>($bytes)
    }
  };
}

/// What the four decoders of a type say: the type by its name in the script, and the place.
fn says(name: &str, element: bool, bytes: &[u8]) -> [String; 2] {
  // A scalar has a marker behind an identifier and one inside a list.
  macro_rules! by_place {
    ($single:ty, $element:ty, $ty:ty) => {
      if element {
        scalar::<$element, $ty>(bytes)
      } else {
        scalar::<$single, $ty>(bytes)
      }
    };
  }
  type V<S> = ScalarMarker<S, Varint>;
  type X<S> = ScalarMarker<S, Fixed8>;
  type H<S> = ScalarMarker<S, Fixed16>;
  type W<S> = ScalarMarker<S, Fixed32>;
  type D<S> = ScalarMarker<S, Fixed64>;
  type Q<S> = ScalarMarker<S, Fixed128>;
  type O<S> = ScalarMarker<S, Fixed256>;

  match name {
    "[[u32!]!]" => list::<ListMarker<W<u32>>, Vec<u32>, Vec<Numbers<'_, u32>>>(bytes),
    "[[str]]" => list::<
      NullMarker<ListMarker<NullMarker<StringMarker>>>,
      Option<Vec<Option<String>>>,
      Vec<Option<Vec<Option<&str>>>>,
    >(bytes),
    "[[bool]!]" => {
      list::<ListMarker<NullMarker<X<bool>>>, Vec<Option<bool>>, Vec<Numbers<'_, Option<bool>>>>(
        bytes,
      )
    }
    _ if name.starts_with('[') => {
      let inner = &name[1..name.len() - 1];
      let nullable = !inner.ends_with('!');
      match inner.trim_end_matches('!') {
        "bool" => numbers!(bytes, nullable, X<bool>, bool),
        "u8" => numbers!(bytes, nullable, X<u8>, u8),
        "i8" => numbers!(bytes, nullable, X<i8>, i8),
        "u16" => numbers!(bytes, nullable, H<u16>, u16),
        "i16" => numbers!(bytes, nullable, H<i16>, i16),
        "u32" | "u32/fixed32" => numbers!(bytes, nullable, W<u32>, u32),
        "i32" | "i32/fixed32" => numbers!(bytes, nullable, W<i32>, i32),
        "u64" | "u64/fixed64" => numbers!(bytes, nullable, D<u64>, u64),
        "i64" | "i64/fixed64" => numbers!(bytes, nullable, D<i64>, i64),
        "u16/varint" => numbers!(bytes, nullable, V<u16>, u16),
        "i16/varint" => numbers!(bytes, nullable, V<i16>, i16),
        "u32/varint" => numbers!(bytes, nullable, V<u32>, u32),
        "i32/varint" => numbers!(bytes, nullable, V<i32>, i32),
        "u64/varint" => numbers!(bytes, nullable, V<u64>, u64),
        "i64/varint" => numbers!(bytes, nullable, V<i64>, i64),
        "u128" => numbers!(bytes, nullable, Q<u128>, u128),
        "i128" => numbers!(bytes, nullable, Q<i128>, i128),
        "f32" => numbers!(bytes, nullable, W<f32>, f32),
        "f64" => numbers!(bytes, nullable, D<f64>, f64),
        "char" => numbers!(bytes, nullable, V<char>, char),
        "enum" => numbers!(bytes, nullable, EnumMarker<Color>, Color),
        "open" => numbers!(bytes, nullable, EnumMarker<Code>, Code),
        "enum/i8" => numbers!(bytes, nullable, EnumMarker<Level>, Level),
        "open/i8" => numbers!(bytes, nullable, EnumMarker<Shade>, Shade),
        "open/u8" => numbers!(bytes, nullable, EnumMarker<Tone>, Tone),
        "fixed128" => numbers!(bytes, nullable, Q<[u8; 16]>, [u8; 16]),
        "fixed256" => numbers!(bytes, nullable, O<[u8; 32]>, [u8; 32]),
        "str" if nullable => {
          list::<NullMarker<StringMarker>, Option<String>, Vec<Option<&str>>>(bytes)
        }
        "str" => list::<StringMarker, String, Vec<&str>>(bytes),
        "bytes" if nullable => {
          list::<NullMarker<BytesMarker>, Option<Vec<u8>>, Vec<Option<&[u8]>>>(bytes)
        }
        "bytes" => list::<BytesMarker, Vec<u8>, Vec<&[u8]>>(bytes),
        _ => panic!("no list of {name}"),
      }
    }
    "bool" => by_place!(V<bool>, X<bool>, bool),
    "u8" => by_place!(V<u8>, X<u8>, u8),
    "i8" => by_place!(V<i8>, X<i8>, i8),
    "u16" => by_place!(V<u16>, H<u16>, u16),
    "i16" => by_place!(V<i16>, H<i16>, i16),
    "u32" => by_place!(V<u32>, W<u32>, u32),
    "i32" => by_place!(V<i32>, W<i32>, i32),
    "u64" => by_place!(V<u64>, D<u64>, u64),
    "i64" => by_place!(V<i64>, D<i64>, i64),
    "u32/fixed32" => scalar::<W<u32>, u32>(bytes),
    "i32/fixed32" => scalar::<W<i32>, i32>(bytes),
    "u64/fixed64" => scalar::<D<u64>, u64>(bytes),
    "i64/fixed64" => scalar::<D<i64>, i64>(bytes),
    "u16/varint" => scalar::<V<u16>, u16>(bytes),
    "i16/varint" => scalar::<V<i16>, i16>(bytes),
    "u32/varint" => scalar::<V<u32>, u32>(bytes),
    "i32/varint" => scalar::<V<i32>, i32>(bytes),
    "u64/varint" => scalar::<V<u64>, u64>(bytes),
    "i64/varint" => scalar::<V<i64>, i64>(bytes),
    "u128" => scalar::<Q<u128>, u128>(bytes),
    "i128" => scalar::<Q<i128>, i128>(bytes),
    "f32" => scalar::<W<f32>, f32>(bytes),
    "f64" => scalar::<D<f64>, f64>(bytes),
    "char" => scalar::<V<char>, char>(bytes),
    "enum" => scalar::<EnumMarker<Color>, Color>(bytes),
    "open" => scalar::<EnumMarker<Code>, Code>(bytes),
    "enum/i8" => scalar::<EnumMarker<Level>, Level>(bytes),
    "open/i8" => scalar::<EnumMarker<Shade>, Shade>(bytes),
    "open/u8" => scalar::<EnumMarker<Tone>, Tone>(bytes),
    "fixed128" => scalar::<Q<[u8; 16]>, [u8; 16]>(bytes),
    "fixed256" => scalar::<O<[u8; 32]>, [u8; 32]>(bytes),
    "str" => [
      verdict::<StringMarker, String>(bytes, <String as Decode<'_, Groto, StringMarker>>::decode),
      verdict::<StringMarker, &str>(bytes, StringMarker::decode_ref),
    ],
    "bytes" => [
      verdict::<BytesMarker, Vec<u8>>(bytes, <Vec<u8> as Decode<'_, Groto, BytesMarker>>::decode),
      verdict::<BytesMarker, &[u8]>(bytes, BytesMarker::decode_ref),
    ],
    _ => panic!("no type {name}"),
  }
}

/// As [`verdict`], for an owned set or map, which writes its elements in their order and not as they
/// came. So what it writes is as long as what was read, and reads as the same again.
fn verdict_in_order<'a, M, T>(
  bytes: &'a [u8],
  decode: impl FnOnce(&mut Reader<'a>, &mut DecodeCx<'_, Groto>) -> Result<T, DecodeError>,
) -> String
where
  M: Wire<Groto>,
  T: Encode<Groto, M> + for<'b> Decode<'b, Groto, M>,
{
  let context = Context::default();
  let mut r = Reader::new(bytes);
  match decode(&mut r, &mut DecodeCx::new(&context)) {
    Ok(value) => {
      let read = r.offset();
      let once = written::<M, T>(&value);
      assert_eq!(once.len(), read);
      let again = T::decode(&mut Reader::new(&once), &mut DecodeCx::new(&context)).unwrap();
      assert_eq!(written::<M, T>(&again), once);
      format!("ok {read}")
    }
    Err(error) => format!("{:?} {}", error.kind(), error.offset()),
  }
}

/// A set of elements `M`: owned, and borrowed as a `B`.
fn set<'a, M, O, B>(bytes: &'a [u8]) -> [String; 2]
where
  M: Wire<Groto>,
  O: Ord + Encode<Groto, M> + for<'b> Decode<'b, Groto, M>,
  B: Encode<Groto, SetMarker<M>> + Decode<'a, Groto, SetMarker<M>>,
{
  [
    verdict_in_order::<SetMarker<M>, BTreeSet<O>>(
      bytes,
      <BTreeSet<O> as Decode<'a, Groto, SetMarker<M>>>::decode,
    ),
    verdict::<SetMarker<M>, B>(bytes, <B as Decode<'a, Groto, SetMarker<M>>>::decode),
  ]
}

/// A packed map: owned, and borrowed as a list of its entries.
fn packed_map<'a, KM, VM, KO, VO, KB, VB>(bytes: &'a [u8]) -> [String; 2]
where
  KM: Wire<Groto>,
  VM: Wire<Groto>,
  KO: Ord + Encode<Groto, KM> + for<'b> Decode<'b, Groto, KM>,
  VO: Encode<Groto, VM> + for<'b> Decode<'b, Groto, VM>,
  KB: Encode<Groto, KM> + Decode<'a, Groto, KM>,
  VB: Encode<Groto, VM> + Decode<'a, Groto, VM>,
{
  [
    verdict_in_order::<MapMarker<KM, VM>, BTreeMap<KO, VO>>(
      bytes,
      <BTreeMap<KO, VO> as Decode<'a, Groto, MapMarker<KM, VM>>>::decode,
    ),
    verdict::<MapMarker<KM, VM>, Vec<(KB, VB)>>(
      bytes,
      <Vec<(KB, VB)> as Decode<'a, Groto, MapMarker<KM, VM>>>::decode,
    ),
  ]
}

/// One entry of a map that comes as a stream. What is read is written again, as the one entry of a
/// map, and has to give the bytes that were read.
fn one_entry<'a, KM, VM, K, V>(bytes: &'a [u8]) -> String
where
  KM: Wire<Groto>,
  VM: Wire<Groto>,
  K: Encode<Groto, KM> + Decode<'a, Groto, KM>,
  V: Encode<Groto, VM> + Decode<'a, Groto, VM>,
{
  let context = Context::default();
  let mut r = Reader::new(bytes);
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
      let entries = iter::once((&key, &value));
      let len = stream::map_len::<KM, VM, K, V, _, _>(&ids, entries, &Whole, &mut sizes);
      let mut memory = vec![0; len];
      let mut cx = WriteCx::after(sizes).unwrap();
      let entries = iter::once((&key, &value));
      let mut out = Out::new(&mut memory);
      stream::write_map::<KM, VM, K, V, _, _>(&ids, entries, &Whole, &mut out, &mut cx).unwrap();
      cx.finish().unwrap();
      // The identifier of the field stands in front of the entry.
      let head = ids.element().as_bytes().len();
      assert_eq!(memory[head..], bytes[..r.offset()]);
      format!("ok {}", r.offset())
    }
    Err(error) => format!("{:?} {}", error.kind(), error.offset()),
  }
}

/// A packed map from `KO` to the values that the script calls `value`. `KM` is the marker of a key
/// inside a packed container.
fn map_from<'a, KM, KO, KB>(value: &str, nullable: bool, bytes: &'a [u8]) -> [String; 2]
where
  KM: Wire<Groto>,
  KO: Ord + Encode<Groto, KM> + for<'b> Decode<'b, Groto, KM>,
  KB: Encode<Groto, KM> + Decode<'a, Groto, KM>,
{
  macro_rules! of {
    ($element:ty, $owned:ty, $borrowed:ty) => {
      if nullable {
        packed_map::<KM, NullMarker<$element>, KO, Option<$owned>, KB, Option<$borrowed>>(bytes)
      } else {
        packed_map::<KM, $element, KO, $owned, KB, $borrowed>(bytes)
      }
    };
  }
  match value {
    "str" => of!(StringMarker, String, &'a str),
    "u32" => of!(ScalarMarker<u32, Fixed32>, u32, u32),
    "u32/varint" => of!(ScalarMarker<u32, Varint>, u32, u32),
    "bool" => of!(ScalarMarker<bool, Fixed8>, bool, bool),
    "char" => of!(ScalarMarker<char, Varint>, char, char),
    "fixed128" => of!(ScalarMarker<[u8; 16], Fixed128>, [u8; 16], [u8; 16]),
    "[u32]" => of!(
      ListMarker<NullMarker<ScalarMarker<u32, Fixed32>>>,
      Vec<Option<u32>>,
      Numbers<'a, Option<u32>>
    ),
    "[str!]" => of!(ListMarker<StringMarker>, Vec<String>, Vec<&'a str>),
    _ => panic!("no value {value}"),
  }
}

/// An entry with a key `KO` and a value that the script calls `value`. `KM` is the marker of a key
/// behind an identifier.
fn entry_from<'a, KM, KO, KB>(value: &str, nullable: bool, bytes: &'a [u8]) -> [String; 2]
where
  KM: Wire<Groto>,
  KO: Encode<Groto, KM> + Decode<'a, Groto, KM>,
  KB: Encode<Groto, KM> + Decode<'a, Groto, KM>,
{
  macro_rules! of {
    ($single:ty, $owned:ty, $borrowed:ty) => {
      if nullable {
        [
          one_entry::<KM, NullMarker<$single>, KO, Option<$owned>>(bytes),
          one_entry::<KM, NullMarker<$single>, KB, Option<$borrowed>>(bytes),
        ]
      } else {
        [
          one_entry::<KM, $single, KO, $owned>(bytes),
          one_entry::<KM, $single, KB, $borrowed>(bytes),
        ]
      }
    };
  }
  match value {
    "str" => of!(StringMarker, String, &'a str),
    "u32" | "u32/varint" => of!(ScalarMarker<u32, Varint>, u32, u32),
    "bool" => of!(ScalarMarker<bool, Varint>, bool, bool),
    "char" => of!(ScalarMarker<char, Varint>, char, char),
    "fixed128" => of!(ScalarMarker<[u8; 16], Fixed128>, [u8; 16], [u8; 16]),
    "[u32]" => of!(
      ListMarker<NullMarker<ScalarMarker<u32, Fixed32>>>,
      Vec<Option<u32>>,
      Numbers<'a, Option<u32>>
    ),
    "[str!]" => of!(ListMarker<StringMarker>, Vec<String>, Vec<&'a str>),
    _ => panic!("no value {value}"),
  }
}

/// What the script calls a set, `{K!}`, a map, `{K:V}`, or an entry of a map, `<K:V>`.
fn container<'a>(name: &str, bytes: &'a [u8]) -> [String; 2] {
  type V<S> = ScalarMarker<S, Varint>;
  type X<S> = ScalarMarker<S, Fixed8>;
  type H<S> = ScalarMarker<S, Fixed16>;
  type W<S> = ScalarMarker<S, Fixed32>;
  type D<S> = ScalarMarker<S, Fixed64>;
  type Q<S> = ScalarMarker<S, Fixed128>;
  type O<S> = ScalarMarker<S, Fixed256>;

  let inner = &name[1..name.len() - 1];
  let (key, value) = match inner.split_once(':') {
    Some((key, value)) => {
      let nullable = !value.ends_with('!');
      let value = value.strip_suffix('!').unwrap_or(value);
      (key, Some((value, nullable)))
    }
    None => (inner.strip_suffix('!').expect("a set has no null"), None),
  };

  // A key: its marker behind an identifier and inside a container, its owned and its borrowed type,
  // and what a set of it borrows as.
  macro_rules! keyed {
    ($single:ty, $element:ty, $owned:ty, $borrowed:ty, $set:ty) => {
      match value {
        None => set::<$element, $owned, $set>(bytes),
        Some((value, nullable)) if name.starts_with('{') => {
          map_from::<$element, $owned, $borrowed>(value, nullable, bytes)
        }
        Some((value, nullable)) => entry_from::<$single, $owned, $borrowed>(value, nullable, bytes),
      }
    };
  }
  macro_rules! number {
    ($single:ty, $element:ty, $ty:ty) => {
      keyed!($single, $element, $ty, $ty, Numbers<'a, $ty>)
    };
  }
  match key {
    "bool" => number!(V<bool>, X<bool>, bool),
    "u8" => number!(V<u8>, X<u8>, u8),
    "i8" => number!(V<i8>, X<i8>, i8),
    "u16" => number!(V<u16>, H<u16>, u16),
    "i16" => number!(V<i16>, H<i16>, i16),
    "u32" => number!(V<u32>, W<u32>, u32),
    "i32" => number!(V<i32>, W<i32>, i32),
    "u64" => number!(V<u64>, D<u64>, u64),
    "i64" => number!(V<i64>, D<i64>, i64),
    "u32/fixed32" => number!(W<u32>, W<u32>, u32),
    "i32/fixed32" => number!(W<i32>, W<i32>, i32),
    "u64/fixed64" => number!(D<u64>, D<u64>, u64),
    "i64/fixed64" => number!(D<i64>, D<i64>, i64),
    "u16/varint" => number!(V<u16>, V<u16>, u16),
    "i16/varint" => number!(V<i16>, V<i16>, i16),
    "u32/varint" => number!(V<u32>, V<u32>, u32),
    "i32/varint" => number!(V<i32>, V<i32>, i32),
    "u64/varint" => number!(V<u64>, V<u64>, u64),
    "i64/varint" => number!(V<i64>, V<i64>, i64),
    "u128" => number!(Q<u128>, Q<u128>, u128),
    "i128" => number!(Q<i128>, Q<i128>, i128),
    "char" => number!(V<char>, V<char>, char),
    "enum" => number!(EnumMarker<Color>, EnumMarker<Color>, Color),
    "open" => number!(EnumMarker<Code>, EnumMarker<Code>, Code),
    "enum/i8" => number!(EnumMarker<Level>, EnumMarker<Level>, Level),
    "open/i8" => number!(EnumMarker<Shade>, EnumMarker<Shade>, Shade),
    "open/u8" => number!(EnumMarker<Tone>, EnumMarker<Tone>, Tone),
    "fixed128" => number!(Q<[u8; 16]>, Q<[u8; 16]>, [u8; 16]),
    "fixed256" => number!(O<[u8; 32]>, O<[u8; 32]>, [u8; 32]),
    "str" => keyed!(StringMarker, StringMarker, String, &'a str, Vec<&'a str>),
    "bytes" => keyed!(BytesMarker, BytesMarker, Vec<u8>, &'a [u8], Vec<&'a [u8]>),
    _ => panic!("no key {key}"),
  }
}

/// Set `GROST_SEED` to the seed that a failure prints, to see it again.
#[test]
#[ignore = "needs python3"]
fn random_values() {
  let seed = std::env::var("GROST_SEED").unwrap_or_else(|_| "1".into());
  let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/reference/values.py");
  let mut seen = [0; RESULTS.len()];
  // Each set of groups has lines of its own, or else the many types of a map would crowd the others
  // out.
  for groups in [&["scalars", "lists"][..], &["sets", "maps", "entries"]] {
    let output = Command::new("python3")
      .args(["-I", script, &seed, &COUNT.to_string()])
      .args(groups)
      .output()
      .expect("python3 starts");
    assert!(
      output.status.success(),
      "seed {seed}: {}",
      String::from_utf8_lossy(&output.stderr)
    );

    let lines = String::from_utf8(output.stdout).expect("the script prints ASCII");
    let mut count = 0;
    for line in lines.lines() {
      let mut parts = line.splitn(4, ' ');
      let mut part = || parts.next().expect("a type, a place, bytes and a result");
      let (name, place, hex, expected) = (part(), part(), part(), part());
      let bytes = bytes(hex);
      let said = if name.starts_with(['{', '<']) {
        container(name, &bytes)
      } else {
        says(name, place == "element", &bytes)
      };
      // A borrowed set and a borrowed map keep what comes twice.
      let checked = if expected.starts_with("Duplicate") && !name.starts_with('<') {
        &said[..1]
      } else {
        &said[..]
      };
      for said in checked {
        assert_eq!(said, expected, "seed {seed}, line: {line}");
      }
      let result = expected.split(' ').next();
      let index = RESULTS.iter().position(|&known| Some(known) == result);
      seen[index.expect("a known result")] += 1;
      count += 1;
    }
    assert_eq!(count, COUNT, "seed {seed}");
  }
  assert!(!seen.contains(&0), "seed {seed}: {RESULTS:?} {seen:?}");
}

/// The bytes that hexadecimal digits stand for. `-` stands for none.
fn bytes(hex: &str) -> Vec<u8> {
  if hex == "-" {
    return Vec::new();
  }
  assert!(hex.len().is_multiple_of(2), "{hex}");
  (0..hex.len())
    .step_by(2)
    .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).expect("two hexadecimal digits"))
    .collect()
}
