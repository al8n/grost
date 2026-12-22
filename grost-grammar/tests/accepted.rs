//! What is accepted, and the model it gives.

mod common;

use common::{field, first_field, kept, model};
use grost_grammar::{FieldModel, ItemKind, ItemModel, generated_names, inline_capacity};

#[test]
fn each_accepted_field() {
  for (generics, words, ty, expected) in [
    ("", "tag = 1", "u64", "1 _"),
    ("", "tag = 2, wire = fixed64", "u64", "2 _+Fixed64"),
    ("", "tag = 2, wire = fixed64", "Option<u64>", "2 _+Fixed64"),
    ("", "tag = 3, bytes", "Vec<u8>", "3 bytes"),
    (
      "",
      "tag = 4, nullable(list(bytes))",
      "Option<Vec<Vec<u8>>>",
      "4 nullable(list(bytes))",
    ),
    (
      "",
      "tag = 5, list(packed = varint)",
      "Vec<u64>",
      "5 list(_+packed)",
    ),
    ("", "tag = 5, packed = varint", "Vec<u64>", "5 _+packed"),
    (
      "",
      "tag = 5, list, packed = varint",
      "Vec<u64>",
      "5 list(_+packed)",
    ),
    (
      "",
      "tag = 5, nullable, packed = varint",
      "Option<Vec<u64>>",
      "5 nullable(_+packed)",
    ),
    (
      "<T>",
      "tag = 5, packed = varint",
      "TypedIds<T>",
      "5 _+packed",
    ),
    ("<T>", "tag = 5, packed = varint", "Ids<T>", "5 _+packed"),
    (
      "",
      "tag = 6, map(key(packed = varint), value(packed = varint))",
      "HashMap<u32, u64>",
      "6 map(_+packed, _+packed)",
    ),
    (
      "",
      "tag = 7, list(as = UnixMillis)",
      "Vec<Timestamp>",
      "7 list(_+as=UnixMillis)",
    ),
    (
      "",
      "tag = 7, list(as = UnixMillis, packed = varint)",
      "Vec<Timestamp>",
      "7 list(_+packed+as=UnixMillis)",
    ),
    (
      "",
      "tag = 8, stream, list(string)",
      "Vec<Text>",
      "8 list(string) stream",
    ),
    ("<T>", "tag = 8, stream", "Vec<T>", "8 _ stream"),
    (
      "",
      "tag = 9, wire = fixed256",
      "[u8; 32]",
      "9 wire = fixed256",
    ),
    (
      "",
      "tag = 9, wire = fixed128",
      "[u8; 16]",
      "9 wire = fixed128",
    ),
    (
      "",
      "tag = 9, nullable(wire = fixed256)",
      "Option<[u8; 32]>",
      "9 nullable(wire = fixed256)",
    ),
    (
      "",
      "tag = 9, list(wire = fixed256)",
      "Vec<[u8; 32]>",
      "9 list(wire = fixed256)",
    ),
    (
      "",
      "tag = 9, map(key(wire = fixed256))",
      "HashMap<[u8; 32], u32>",
      "9 map(wire = fixed256, _)",
    ),
    (
      "",
      "tag = 9, set(wire = fixed32)",
      "HashSet<u32>",
      "9 set(_+Fixed32)",
    ),
    (
      "",
      "tag = 10, as = Digest, wire = fixed256",
      "foreign::Hash",
      "10 wire = fixed256+as=Digest",
    ),
    (
      "",
      "tag = 11, presence(list(nullable(string)))",
      "Presence<Vec<Option<String>>>",
      "11 list(nullable(string)) presence",
    ),
    (
      "",
      "tag = 11, presence(list), packed = varint",
      "Presence<Vec<u64>>",
      "11 list(_+packed) presence",
    ),
    ("", "skip", "u32", "skip"),
    ("<T>", "skip", "T", "skip"),
    ("", "tag = 1", "u32", "1 _"),
    ("", "tag = 536870911", "u32", "536870911 _"),
    ("", "tag = 0x10,", "u32", "16 _"),
  ] {
    let src = format!("struct S{generics} {{ #[grost({words})] a: {ty} }}");
    assert_eq!(first_field(&src), expected, "{src}");
  }
}

#[test]
fn json_is_kept_as_it_was_written() {
  let src = "#[grost(flavors(groto, json))] struct S { \
             #[grost(tag = 12, json(name = \"createdAt\", alias = \"created_at\"))] created: i64 }";
  assert_eq!(first_field(src), "12 _ json[name,alias]");
}

#[test]
fn a_type_with_json_alone_needs_no_tag() {
  let src = "#[grost(flavors(json))] struct S { a: u32 }";
  assert_eq!(first_field(src), "- _");
}

#[test]
fn two_attributes_say_what_one_says() {
  let two = "struct S { #[grost(tag = 3)] #[grost(bytes)] a: Vec<u8> }";
  let bare = "struct S { #[grost] #[grost()] #[grost(tag = 3, bytes)] a: Vec<u8> }";
  assert_eq!(first_field(two), "3 bytes");
  assert_eq!(first_field(bare), "3 bytes");
}

/// `macro_rules!` wraps what it substitutes in a group without delimiters.
#[test]
fn a_substituted_value_is_read() {
  use proc_macro2::{Delimiter, Group};
  let tag = Group::new(Delimiter::None, quote::quote!(3));
  let input: syn::DeriveInput = syn::parse2(quote::quote!(
    struct S {
      #[grost(tag = #tag)]
      a: u32,
    }
  ))
  .expect("an item");
  let ItemModel::Message(message) = grost_grammar::parse(&input).expect("accepted") else {
    panic!("not a message");
  };
  assert_eq!(field(&message.fields()[0].1), "3 _");
}

#[test]
fn a_message_and_its_options() {
  let model = model(
    "#[grost(lazy, unknown_inline = 64, crate = ::my::grost, id = 7)] \
     struct S { #[grost(tag = 1)] r#type: u32, #[grost(skip)] b: u32 }",
  );
  let ItemModel::Message(message) = model else {
    panic!("not a message");
  };
  let options = message.options();
  assert!(options.flavors().groto() && !options.flavors().json());
  assert!(options.lazy().is_some());
  assert_eq!(options.unknown_inline().map(|size| *size.value()), Some(64));
  assert_eq!(options.id().map(|id| *id.value()), Some(7));
  assert!(options.crate_path().is_some());
  let fields: Vec<String> = message
    .fields()
    .iter()
    .map(|(name, model)| format!("{name}: {}", field(model)))
    .collect();
  assert_eq!(fields, ["r#type: 1 _", "b: skip"]);
  match &message.fields()[0].1 {
    FieldModel::Kept(first) => assert_eq!(kept(first), "_"),
    FieldModel::Skipped(_) => panic!("kept"),
  }
}

#[test]
fn an_interface_and_its_implementors() {
  let model = model(
    "#[grost(interface, implementors(User, crate::Post<u8, u16>))] \
     struct Node { #[grost(tag = 1)] id: u64 }",
  );
  let ItemModel::Interface(interface) = model else {
    panic!("not an interface");
  };
  assert_eq!(interface.implementors().len(), 2);
  assert_eq!(interface.fields().len(), 1);
}

#[test]
fn what_an_enum_is() {
  for (src, union, numbers, unknown) in [
    ("enum E {}", false, 0, false),
    (
      "enum E { #[grost(number = 0)] A, #[grost(number = 4294967295)] B = 7 }",
      false,
      2,
      false,
    ),
    (
      "enum E { #[grost(number = 1)] A(X), #[grost(number = 4294967295)] B(Y) }",
      true,
      2,
      false,
    ),
    (
      "#[non_exhaustive] enum E { #[grost(unknown)] U(u32) }",
      false,
      0,
      true,
    ),
    (
      "#[non_exhaustive] enum E { #[grost(unknown)] U(u32, Bytes) }",
      true,
      0,
      true,
    ),
    (
      "#[non_exhaustive] enum E { #[grost(unknown)] U(u32), #[grost(number = 1)] A }",
      false,
      1,
      true,
    ),
    ("#[grost(flavors(json))] enum E { A, B }", false, 2, false),
  ] {
    match model(src) {
      ItemModel::Enum(found) => {
        assert!(!union, "{src}");
        assert_eq!(found.values().len(), numbers, "{src}");
        assert_eq!(found.unknown().is_some(), unknown, "{src}");
      }
      ItemModel::Union(found) => {
        assert!(union, "{src}");
        assert_eq!(found.members().len(), numbers, "{src}");
        assert_eq!(found.unknown().is_some(), unknown, "{src}");
      }
      other => panic!("{src}: {other:?}"),
    }
  }
}

/// The text of the refusal of `words` on a field of type `ty` in `struct S<generics>`.
fn refused(generics: &str, words: &str, ty: &str) -> String {
  let src = format!("struct S<{generics}> {{ #[grost(tag = 1, {words})] a: {ty} }}");
  match common::parse_src(&src) {
    Ok(_) => panic!("accepted: {src}"),
    Err(error) => error.to_string(),
  }
}

fn element_of(container: &str) -> String {
  format!(
    "the element is the type parameter `T`, which can be any type. If this `{container}` is a \
     container of your own that holds something else, name it by an alias: \
     `type Ids<T> = my::{container}<T>`"
  )
}

#[test]
fn a_parameter_is_found_behind_every_container_that_grost_knows() {
  for name in [
    "Option", "Presence", "Box", "Rc", "Arc", "Vec", "VecDeque", "SmallVec", "ArrayVec",
    "BTreeSet", "HashSet", "IndexSet",
  ] {
    let found = refused("T", "packed = varint", &format!("{name}<T>"));
    assert_eq!(found, element_of(name));
  }
  for name in ["BTreeMap", "HashMap", "IndexMap"] {
    let found = refused("T", "map(key(bytes))", &format!("{name}<T, u32>"));
    assert_eq!(found, element_of(name));
  }
  for (generics, words, ty, container) in [
    ("T", "packed = varint", "ArrayVec<T, 16>", "ArrayVec"),
    ("T", "packed = varint", "SmallVec<[T; 4]>", "SmallVec"),
    (
      "K, T, H",
      "map(value(bytes))",
      "HashMap<K, T, H>",
      "HashMap",
    ),
    ("T", "list(bytes)", "Box<[T]>", "Box"),
    ("T", "packed = varint", "std::vec::Vec<T>", "Vec"),
    ("T", "packed = varint", "Option<Vec<T>>", "Vec"),
  ] {
    assert_eq!(refused(generics, words, ty), element_of(container), "{ty}");
  }
  assert_eq!(
    refused("T", "packed = varint", "[T; 4]"),
    "the element is the type parameter `T`, which can be any type"
  );
}

#[test]
fn nothing_is_said_of_a_type_that_grost_does_not_know() {
  for (words, ty) in [
    ("packed = varint", "Ring<T>"),
    ("list(bytes)", "Ring<T>"),
    ("packed = varint", "T::Item"),
    ("wire = fixed64", "Vec<T>"),
    ("bytes", "Vec<T>"),
    ("list", "Vec<T>"),
  ] {
    let src = format!("struct S<T> {{ #[grost(tag = 1, {words})] a: {ty} }}");
    model(&src);
  }
}

#[test]
fn handle_sizes() {
  for (size, holds) in [
    (24, 22),
    (32, 30),
    (56, 54),
    (64, 62),
    (128, 126),
    (136, 132),
    (8192, 8188),
  ] {
    assert_eq!(inline_capacity(size), Some(holds), "{size}");
  }
  for size in [0, 16, 23, 60, 8191, 8200, -8] {
    assert_eq!(inline_capacity(size), None, "{size}");
  }
}

#[test]
fn the_names_that_an_item_takes() {
  assert_eq!(
    generated_names(ItemKind::Message, "User"),
    [
      "User",
      "PartialUser",
      "UserRef",
      "PartialUserRef",
      "LazyUserRef",
      "LazyPartialUserRef",
      "UserJsonRef",
      "PartialUserJsonRef",
      "LazyUserJsonRef",
      "LazyPartialUserJsonRef",
      "UserSelector",
      "UserIndex",
      "UserEncoder",
    ]
  );
  assert_eq!(
    generated_names(ItemKind::Union, "User"),
    generated_names(ItemKind::Message, "User")
  );
  let interface = generated_names(ItemKind::Interface, "Node");
  assert_eq!(interface.len(), 28);
  for name in [
    "Node",
    "NodeDispatch",
    "PartialNodeDispatch",
    "NodeDispatchRef",
    "NodeInterface",
    "NodeValue",
  ] {
    assert!(interface.iter().any(|found| found == name), "{name}");
  }
  assert_eq!(generated_names(ItemKind::Enum, "r#Role"), ["Role"]);
}
