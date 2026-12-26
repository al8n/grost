//! Every refusal: its source, the text a user reads, and the tokens it stands at, which `«` and `»`
//! mark.

mod common;

use common::check;
use grost_grammar::{
  Entry, FieldCx, Flavors, ItemKind, Named, Numbered, Refusal, Spanned, TypeCx, TypeOptions,
  TypeShape, Value, field, name_clash, numbers, type_words,
};

const RUST_WORDS: &str = "A field takes: `tag`, `skip`, `stream`, `presence`, `json`, `default`, \
   `borrow`, `keep_source`, `nullable`, `list`, `set`, `map`, `bytes`, `string`, `wire`, `packed` and `as`";
const SCHEMA_WORDS: &str = "A field takes: `tag`, `stream`, `presence`, `inline`, `keepSource`, \
   `args`, `nullable`, `list`, `set`, `map`, `wire` and `packed`";

/// A struct with one field of type `ty`, under `#[grost(words)]`.
fn one(words: &str, ty: &str) -> String {
  format!("struct S {{ #[grost({words})] a: {ty} }}")
}

#[test]
fn row_01_unknown_word() {
  check(
    &one("tag = 1, «bogus»", "u32"),
    &[&format!("unknown word `bogus`. {RUST_WORDS}")],
  );
}

#[test]
fn row_02_bare_name() {
  check(
    &one("tag = 1, «name» = \"a\"", "u32"),
    &["grost has no `name`. A name in JSON is `json(name = \"..\")`"],
  );
}

#[test]
fn row_03_inline_in_rust() {
  check(
    &one("tag = 1, «inline» = 64", "Bytes"),
    &["the field's type says how much it holds inline. Write `packvec::BytesN<64>`"],
  );
}

#[test]
fn row_04_a_word_twice() {
  check(&one("tag = 1, «tag» = 2", "u32"), &["`tag` stands twice"]);
  check(
    &one("tag = 1, wire = fixed256, «wire» = fixed64", "[u8; 32]"),
    &["`wire` stands twice"],
  );
  check(
    &one("tag = 1, map(key, «key»)", "HashMap<u32, u32>"),
    &["`key` stands twice"],
  );
  check(
    "struct S { #[grost(tag = 1)] #[grost(«tag» = 1)] a: u32 }",
    &["`tag` stands twice"],
  );
}

#[test]
fn row_05_no_tag() {
  let text = "the field `a` has no tag, and the binary flavor needs one: `tag = N`";
  check("struct S { #[grost(bytes)] «a»: Vec<u8> }", &[text]);
  check("struct S { «a»: Vec<u8> }", &[text]);
}

#[test]
fn row_06_tag_range() {
  for tag in [
    "0",
    "536870912",
    "-1",
    "99999999999999999999999999999999999999999",
  ] {
    check(
      &one(&format!("tag = «{tag}»"), "u32"),
      &["a tag runs from 1 to 536870911"],
    );
  }
}

#[test]
fn row_07_tag_taken() {
  check(
    "struct S { #[grost(tag = 1)] a: u32, #[grost(tag = «1»)] b: u32 }",
    &["tag 1 belongs to the field `a`"],
  );
}

#[test]
fn row_08_skip_stands_alone() {
  let had =
    "`skip` stands alone. If the field had tag 3 until now, write `reserved(3)` at the type";
  check(&one("skip, «tag» = 3", "u32"), &[had]);
  check(&one("«tag» = 3, skip", "u32"), &[had]);
  check(&one("skip, «bytes», tag = 3", "Vec<u8>"), &[had]);
  check(
    &one("skip, «bogus», «tag» = 3", "u32"),
    &[&format!("unknown word `bogus`. {RUST_WORDS}"), had],
  );
  check(&one("skip, «tag» = 0", "u32"), &["`skip` stands alone"]);
  check(&one("skip, «bytes»", "Vec<u8>"), &["`skip` stands alone"]);
}

#[test]
fn row_09_two_leaf_words() {
  let text = "a layer has one leaf word, and this one has `bytes`";
  check(&one("tag = 1, bytes, «string»", "Vec<u8>"), &[text]);
  check(
    &one("tag = 1, bytes, «wire» = fixed256", "[u8; 32]"),
    &[text],
  );
}

#[test]
fn row_10_integer_word_on_a_leaf() {
  check(
    &one("tag = 1, bytes, «packed» = varint", "Vec<u8>"),
    &["`packed` describes an integer, and this layer is `bytes`"],
  );
  check(
    &one("tag = 1, bytes, «wire» = fixed32", "Vec<u8>"),
    &["`wire` describes an integer, and this layer is `bytes`"],
  );
  check(
    &one("tag = 1, wire = fixed256, «packed» = varint", "[u8; 32]"),
    &["`packed` describes an integer, and this layer is `wire = fixed256`"],
  );
}

#[test]
fn row_11_leaf_beside_as() {
  check(
    &one("tag = 1, «bytes», as = my::Text", "Text"),
    &["the type that `as` names says what it is"],
  );
}

#[test]
fn row_12_unknown_wire() {
  check(
    &one("tag = 1, wire = «fixed16»", "u32"),
    &["`wire` is `varint`, `fixed32`, `fixed64`, `fixed128` or `fixed256`"],
  );
}

#[test]
fn row_13_unknown_packed() {
  check(
    &one("tag = 1, packed = «fixed32»", "Vec<u32>"),
    &["`packed` takes `varint` alone. Without it an integer has its natural width"],
  );
}

#[test]
fn row_14_two_layer_words() {
  check(
    &one("tag = 1, list, «set»", "Vec<u32>"),
    &["a layer is one of `nullable`, `list`, `set` and `map`, and this one is a `list`"],
  );
}

#[test]
fn row_15_a_word_beside_the_layer_that_holds_it() {
  check(
    &one("tag = 1, «wire» = fixed64, list", "Vec<u64>"),
    &["`wire` describes what is inside the list. Write `list(wire = fixed64)`"],
  );
  check(
    &one("tag = 1, «wire» = fixed64, nullable", "Option<u64>"),
    &["`wire` describes what is inside the nullable. Write `nullable(wire = fixed64)`"],
  );
  check(
    &one("tag = 1, «as» = crate::UnixMillis, list", "Vec<Timestamp>"),
    &["`as` describes what is inside the list. Write `list(as = crate::UnixMillis)`"],
  );
  check(
    &one("tag = 1, «bytes», list", "Vec<Vec<u8>>"),
    &["`bytes` describes what is inside the list. Write `list(bytes)`"],
  );
  check(
    &one("tag = 1, «wire» = fixed64, map", "HashMap<u64, u64>"),
    &[
      "`wire` describes what is inside the map. Write `map(key(wire = fixed64))` or \
       `map(value(wire = fixed64))`",
    ],
  );
  check(
    &one("tag = 1, «wire» = fixed64, presence", "Presence<u64>"),
    &["`wire` describes what is inside the presence. Write `presence(wire = fixed64)`"],
  );
}

#[test]
fn row_16_two_nulls() {
  check(
    &one("tag = 1, nullable(«nullable»)", "Option<Option<u32>>"),
    &["there is one null on the wire. For three states see `presence(..)`"],
  );
}

#[test]
fn row_17_presence_has_a_null() {
  let text = "`presence` has a null of its own";
  check(
    &one("tag = 1, presence(«nullable»)", "Presence<Option<u32>>"),
    &[text],
  );
  check(
    &one("tag = 1, «nullable», presence", "Presence<Option<u32>>"),
    &[text],
  );
}

#[test]
fn row_18_a_field_word_inside_a_layer() {
  let words = [
    ("tag", " = 1"),
    ("skip", ""),
    ("stream", ""),
    ("presence", ""),
    ("json", "()"),
    ("borrow", ""),
    ("default", " = f"),
    ("keep_source", ""),
  ];
  let layers = [
    "list({})",
    "nullable({})",
    "set({})",
    "map({})",
    "map(key({}))",
    "map(value({}))",
    "presence({})",
  ];
  for (word, rest) in words {
    for layer in layers {
      let inside = layer.replace("{}", &format!("«{word}»{rest}"));
      // At the field, `tag = 1` is what every other source needs.
      check(
        &one(&format!("tag = 1, {inside}"), "Vec<u32>"),
        &[&format!(
          "`{word}` stands at the field, and not inside a layer"
        )],
      );
    }
  }
}

#[test]
fn row_19_key_and_value_outside_a_map() {
  for (words, word) in [
    ("list(«key»)", "key"),
    ("«key»", "key"),
    ("«value»", "value"),
    ("map(key(«key»))", "key"),
    ("presence(«value»)", "value"),
    ("«key», presence", "key"),
  ] {
    check(
      &one(&format!("tag = 1, {words}"), "Vec<u32>"),
      &[&format!("`{word}` stands in `map(..)`")],
    );
  }
}

#[test]
fn row_20_stream_of_no_container() {
  let text = "only a list, a set or a map comes as a stream";
  check(&one("tag = 1, «stream», bytes", "Vec<u8>"), &[text]);
  check(
    &one("tag = 1, «stream», wire = fixed256", "[u8; 32]"),
    &[text],
  );
  check(&one("tag = 1, «stream», wire = fixed64", "u64"), &[text]);
  check(
    &one("tag = 1, «stream», nullable(bytes)", "Option<Vec<u8>>"),
    &[text],
  );
}

#[test]
fn row_21_packed_beside_a_map() {
  let text = "a map has two packed elements. Write `map(key(packed = varint))`, \
              `map(value(packed = varint))`, or both";
  for words in ["map", "nullable(map)", "list(map)"] {
    check(
      &one(
        &format!("tag = 1, {words}, «packed» = varint"),
        "HashMap<u32, u64>",
      ),
      &[text],
    );
  }
}

#[test]
fn row_22_a_map_takes_key_and_value() {
  check(
    &one("tag = 1, map(«list»)", "HashMap<u32, u64>"),
    &["a map takes `key(..)` and `value(..)`"],
  );
}

#[test]
fn row_23_a_key_and_an_element_are_leaves() {
  for word in ["nullable", "list", "set", "map"] {
    check(
      &one(&format!("tag = 1, map(key(«{word}»))"), "HashMap<u32, u64>"),
      &["a map's key is a leaf, and is never null"],
    );
    check(
      &one(&format!("tag = 1, set(«{word}»)"), "HashSet<u32>"),
      &["a set's element is a leaf, and is never null"],
    );
  }
}

#[test]
fn row_24_a_word_on_a_type_parameter() {
  let text = "`T` is a type parameter. The type that fills it says how it is sent";
  for ty in ["T", "T::NonNull", "<T as Nullable>::NonNull"] {
    check(
      &format!("struct S<T> {{ #[grost(tag = 1, «bytes»)] a: {ty} }}"),
      &[text],
    );
  }
  check("struct S<T> { #[grost(tag = 1, «list»)] a: T }", &[text]);
  check(
    "struct S<T> { #[grost(tag = 1, «presence»)] a: T }",
    &[text],
  );
  check(
    "struct S<T> { #[grost(tag = 1, «keep_source»)] a: T }",
    &[text],
  );
}

#[test]
fn row_25_stream_on_a_type_parameter() {
  check(
    "struct S<T> { #[grost(tag = 1, «stream»)] a: T }",
    &[
      "`T` is a type parameter. The type that fills it says how it is sent, and in this version a \
       list that fills it is sent in one piece",
    ],
  );
}

#[test]
fn row_26_an_element_that_is_a_type_parameter() {
  let text = |container: &str| {
    format!(
      "the element is the type parameter `T`, which can be any type. If this `{container}` is a \
       container of your own that holds something else, name it by an alias: \
       `type Ids<T> = my::{container}<T>`"
    )
  };
  for (words, ty, container) in [
    ("«packed» = varint", "Vec<T>", "Vec"),
    ("list(«bytes»)", "Vec<T>", "Vec"),
    ("«wire» = fixed64", "Option<T>", "Option"),
    ("«wire» = fixed64", "Box<T>", "Box"),
  ] {
    check(
      &format!("struct S<T> {{ #[grost(tag = 1, {words})] a: {ty} }}"),
      &[&text(container)],
    );
  }
}

#[test]
fn row_27_json_without_the_flavor() {
  check(
    &one("tag = 1, «json»(name = \"x\")", "u32"),
    &["this type has no json flavor. Write `flavors(groto, json)`"],
  );
}

#[test]
fn row_28_a_binary_word_without_a_binary_flavor() {
  let text =
    |word: &str| format!("`{word}` describes the binary form, and this type has no binary flavor");
  for (words, ty, word) in [
    ("«wire» = fixed64", "u64", "wire"),
    ("list(«packed» = varint)", "Vec<u64>", "packed"),
    ("«stream»", "Vec<u64>", "stream"),
    ("«keep_source»", "Vec<Vec<u8>>", "keep_source"),
  ] {
    check(
      &format!("#[grost(flavors(json))] struct S {{ #[grost({words})] a: {ty} }}"),
      &[&text(word)],
    );
  }
  check(
    "#[grost(flavors(json), «unknown_inline» = 64)] struct S {}",
    &[&text("unknown_inline")],
  );
  check(
    "#[grost(flavors(json), «keep_source»)] struct S {}",
    &[&text("keep_source")],
  );
}

#[test]
fn row_29_a_word_with_the_wrong_value() {
  for (words, text) in [
    ("«tag»", "`tag` takes a number: `tag = 3`"),
    ("«skip» = 1", "`skip` takes no value"),
    ("tag = 1, «stream»(x)", "`stream` takes no value"),
    ("tag = 1, «bytes»(x)", "`bytes` takes no value"),
    ("tag = 1, «wire»", "`wire` takes a word: `wire = varint`"),
    (
      "tag = 1, «packed»",
      "`packed` takes a word: `packed = varint`",
    ),
    ("tag = 1, «as» = 5", "`as` takes a path: `as = some::path`"),
    (
      "tag = 1, «list» = 1",
      "`list` takes nothing, or words in parentheses: `list(..)`",
    ),
    (
      "tag = 1, «presence» = 1",
      "`presence` takes nothing, or words in parentheses: `presence(..)`",
    ),
    (
      "tag = 1, «json» = 1",
      "`json` takes words in parentheses: `json(..)`",
    ),
  ] {
    check(&one(words, "Vec<u8>"), &[text]);
  }
  check(
    "#[grost(interface, «implementors» = 1)] struct S {}",
    &["`implementors` takes types in parentheses: `implementors(User, Post)`"],
  );
  for words in [
    "«reserved»",
    "«reserved»()",
    "«reserved»(a)",
    "«reserved»(3, \"a\")",
  ] {
    check(
      &format!("#[grost({words})] struct S {{}}"),
      &["`reserved` takes numbers in parentheses: `reserved(3, 7)`"],
    );
  }
  check(
    "#[grost(«repr»)] enum E {}",
    &["`repr` takes a word: `repr = i32`"],
  );
  check(
    "#[grost(«repr» = \"i32\")] enum E {}",
    &["`repr` takes a word: `repr = i32`"],
  );
  for words in ["«json»()", "«json»(3)"] {
    check(
      &format!("#[grost(flavors(groto, json))] struct S {{ #[grost(tag = 1, {words})] a: u32 }}"),
      &["`json` takes words in parentheses: `json(..)`"],
    );
  }
  for words in ["«implementors»()", "«implementors»(1)"] {
    check(
      &format!("#[grost(interface, {words})] struct S {{}}"),
      &["`implementors` takes types in parentheses: `implementors(User, Post)`"],
    );
  }
  for value in [
    Value::Word(Spanned::new("i32".to_owned(), 8)),
    Value::Integer(Spanned::new(3, 8)),
    Value::Bare,
  ] {
    let entries = [word("repr", 7, value)];
    assert_eq!(
      schema_type(ItemKind::Enum, &entries),
      [(7, "`repr` takes a string: `repr: \"i32\"`".to_owned())]
    );
  }
  check(
    &one("tag = 1, «default» = 3", "u32"),
    &["`default` takes a path: `default = some::path`"],
  );
  check(
    "#[grost(«crate» = 1)] struct S {}",
    &["`crate` takes a path: `crate = some::path`"],
  );
  check(
    "enum E { #[grost(«number»)] A }",
    &["`number` takes a number: `number = 1`"],
  );
}

#[test]
fn row_31_no_named_fields() {
  let text = "a message has named fields. For a type around one number, see `grost::leaf!`";
  check("struct «Point»(f64, f64);", &[text]);
  check("struct «Unit»;", &[text]);
  check("union «Either» { a: u32 }", &[text]);
}

#[test]
fn row_32_empty_and_full_variants() {
  let text = "an enum has empty variants, and a union has one message in each";
  check(
    "enum E { #[grost(number = 1)] A, #[grost(number = 2)] «B»(X) }",
    &[text],
  );
  check(
    "enum E { #[grost(number = 1)] A(X), #[grost(number = 2)] «B» }",
    &[text],
  );
  check("enum E { #[grost(number = 1)] «A»(X, Y) }", &[text]);
  check("enum E { #[grost(number = 1)] «A» { x: u32 } }", &[text]);
}

#[test]
fn row_33_no_number() {
  let text = "`Red` has no number: `number = N`";
  check("enum E { «Red» }", &[text]);
  check("enum E { «Red»(X) }", &[text]);
}

#[test]
fn row_34_a_number_twice() {
  let text = "number 1 belongs to `Red`";
  check(
    "enum E { #[grost(number = 1)] Red, #[grost(number = «1»)] Green }",
    &[text],
  );
  check(
    "enum E { #[grost(number = 1)] Red(X), #[grost(number = «1»)] Green(Y) }",
    &[text],
  );
}

#[test]
fn row_35_an_enum_number_out_of_range() {
  let range = "a number of `E` runs from 0 to 4294967295, because its numbers are `u32`";
  check(
    "enum E { #[grost(number = «-1»)] A }",
    &[&format!(
      "{range}. `repr = i8`, `repr = i16` or `repr = i32` holds every number of this enum"
    )],
  );
  check("enum E { #[grost(number = «4294967296»)] A }", &[range]);
  check(
    "#[grost(repr = i8)] enum Level { #[grost(number = -1)] A, #[grost(number = «200»)] B }",
    &[
      "a number of `Level` runs from -128 to 127, because its numbers are `i8`. `repr = i16` or \
       `repr = i32` holds every number of this enum",
    ],
  );
}

#[test]
fn row_50_repr_off_an_enum() {
  let text = "`repr` is the type of an enum's numbers, and only an enum has them";
  for src in [
    "#[grost(«repr» = i32)] struct S {}",
    "#[grost(interface, «repr» = i32)] struct S {}",
    "#[grost(«repr» = i32)] enum E { #[grost(number = 1)] A(X) }",
  ] {
    check(src, &[text]);
  }
}

#[test]
fn row_51_no_type_of_numbers() {
  for value in ["u64", "isize"] {
    check(
      &format!("#[grost(repr = «{value}»)] enum E {{ #[grost(number = 1)] A }}"),
      &["the numbers of an enum are `u8`, `u16`, `u32`, `i8`, `i16` or `i32`"],
    );
  }
}

#[test]
fn row_52_an_unknown_variant_of_another_type() {
  for (repr, ty, expected) in [
    ("repr = i32", "u32", "i32"),
    ("", "u8", "u32"),
    ("", "u64", "u32"),
    ("repr = i32", "::core::primitive::u32", "i32"),
  ] {
    check(
      &format!(
        "#[non_exhaustive] #[grost({repr})] enum Level {{ #[grost(unknown)] Unknown(«{ty}») }}"
      ),
      &[&format!(
        "the numbers of `Level` are `{expected}`, so its `unknown` variant holds one `{expected}`"
      )],
    );
  }
}

#[test]
fn row_36_a_member_number_out_of_range() {
  for number in ["0", "-1"] {
    check(
      &format!("enum E {{ #[grost(number = «{number}»)] A(X) }}"),
      &["members are numbered from 1"],
    );
  }
  check(
    "enum E { #[grost(number = «4294967296»)] A(X) }",
    &["a member's number runs from 1 to 4294967295"],
  );
}

#[test]
fn row_37_open_without_unknown() {
  check(
    "#[non_exhaustive] #[grost(repr = i8)] enum «E» { #[grost(number = 1)] A }",
    &[
      "an open enum needs a variant for the numbers it does not list: \
       `#[grost(unknown)] Unknown(i8)`",
    ],
  );
  check(
    "#[non_exhaustive] enum «E» { #[grost(number = 1)] A }",
    &[
      "an open enum needs a variant for the numbers it does not list: \
       `#[grost(unknown)] Unknown(u32)`",
    ],
  );
  check(
    "#[non_exhaustive] enum «E» { #[grost(number = 1)] A(X) }",
    &[
      "an open union needs a variant for the numbers it does not list: \
       `#[grost(unknown)] Unknown(u32, Bytes)`",
    ],
  );
}

#[test]
fn row_38_unknown_on_a_closed_type() {
  check(
    "enum E { #[grost(number = 1)] A, #[grost(«unknown»)] U(u32) }",
    &["this enum is closed. `#[non_exhaustive]` opens it"],
  );
  check(
    "enum E { #[grost(number = 1)] A(X), #[grost(«unknown»)] U(u32, Bytes) }",
    &["this union is closed. `#[non_exhaustive]` opens it"],
  );
}

#[test]
fn row_39_the_wrong_unknown_variant() {
  let an_enum = "an enum has one `unknown` variant, and it holds one `u32`";
  check(
    "#[non_exhaustive] enum E { #[grost(unknown)] A(u32), #[grost(unknown)] «B»(u32) }",
    &[an_enum],
  );
  check(
    "#[non_exhaustive] enum E { #[grost(number = 1)] A, #[grost(unknown)] «U»(u32, u32) }",
    &[an_enum],
  );
  check(
    "#[non_exhaustive] enum E { #[grost(number = 1)] A(X), #[grost(unknown)] «U»(u32) }",
    &["a union has one `unknown` variant, and it holds a `u32` and its bytes"],
  );
}

#[test]
fn row_40_a_parameter_as_a_member() {
  let text = |name: &str| {
    format!(
      "a member is a message. Wrap the parameter in one: `struct Left<{name}> {{ value: {name} }}`"
    )
  };
  check(
    "enum Either<A, B> { #[grost(number = 1)] A(«A»), #[grost(number = 2)] B(«B») }",
    &[&text("A"), &text("B")],
  );
  check(
    "#[grost(interface, implementors(«T»))] struct N<T> { #[grost(tag = 1)] a: u32 }",
    &[&text("T")],
  );
}

#[test]
fn row_41_an_id_out_of_range() {
  for id in ["0", "4294967296"] {
    check(
      &format!("#[grost(id = «{id}»)] struct S {{}}"),
      &["a type's id runs from 1 to 4294967295"],
    );
  }
}

#[test]
fn row_42_a_word_that_the_form_does_not_take() {
  for (src, text) in [
    (
      "#[grost(«id» = 1)] enum E {}",
      "`id` belongs to a message, and an enum has none",
    ),
    (
      "#[grost(«lazy»)] enum E {}",
      "`lazy` asks for the lazy shapes of a message, and an enum has none",
    ),
    (
      "#[grost(«id» = 1)] enum E { #[grost(number = 1)] A(X) }",
      "`id` belongs to a message, and a union has none",
    ),
    (
      "#[grost(interface, «id» = 1)] struct S {}",
      "an interface has no `id`: each message that implements it has its own",
    ),
    (
      "#[grost(«interface»)] enum E {}",
      "`interface` marks a struct of common fields, and not an enum",
    ),
    (
      "#[grost(«implementors»(A))] struct S {}",
      "`implementors(..)` names the types of an interface: write `interface` beside it",
    ),
  ] {
    check(src, &[text]);
  }
}

#[test]
fn row_43_flavors() {
  let text = "the flavors are `groto` and `json`";
  check("#[grost(flavors(«xml»))] struct S {}", &[text]);
  check("#[grost(«flavors»())] struct S {}", &[text]);
  check("#[grost(flavors(groto, «groto»))] struct S {}", &[text]);
}

#[test]
fn row_44_no_handle_size() {
  for (size, text) in [
    (
      "60",
      "`60` is not a handle size. 56 holds 54 bytes inline, and 64 holds 62",
    ),
    ("16", "`16` is not a handle size. 24 holds 22 bytes inline"),
    (
      "9000",
      "`9000` is not a handle size. 8192 holds 8188 bytes inline",
    ),
  ] {
    check(
      &format!("#[grost(unknown_inline = «{size}»)] struct S {{}}"),
      &[text],
    );
  }
}

// From a schema alone. A position is a number that the test picks.

fn word(word: &str, at: usize, value: Value<usize>) -> Entry<usize> {
  Entry::new(Spanned::new(word.to_owned(), at), value)
}

/// The refusals of a schema's words on a field, as positions and texts. `input` says whether the
/// field is one of an input.
fn schema(input: bool, entries: &[Entry<usize>]) -> Vec<(usize, String)> {
  let mut cx = FieldCx::new(0, "a".to_owned(), Flavors::default(), TypeShape::other());
  if input {
    cx = cx.in_input();
  }
  match field(entries, &cx) {
    Ok(_) => Vec::new(),
    Err(refusals) => refusals
      .iter()
      .map(|refusal| (*refusal.span(), refusal.to_string()))
      .collect(),
  }
}

#[test]
fn row_45_presence_off_an_input() {
  let entries = [word("presence", 7, Value::Bare)];
  assert_eq!(
    schema(false, &entries),
    [(7, "only an input says whether a field was given".to_owned())]
  );
  assert!(schema(true, &entries).is_empty());
}

#[test]
fn row_46_inline_in_a_schema() {
  let entries = [word("inline", 7, Value::Integer(Spanned::new(60, 8)))];
  assert_eq!(
    schema(false, &entries),
    [(
      8,
      "`60` is not a handle size. 56 holds 54 bytes inline, and 64 holds 62".to_owned()
    )]
  );
}

#[test]
fn row_47_a_rust_word_in_a_directive() {
  for name in [
    "skip",
    "as",
    "bytes",
    "string",
    "json",
    "borrow",
    "keep_source",
  ] {
    let entries = [word(name, 7, Value::Bare)];
    assert_eq!(
      schema(false, &entries),
      [(7, format!("unknown word `{name}`. {SCHEMA_WORDS}"))]
    );
  }
}

/// What a schema's type says, where the words are right.
fn options(kind: ItemKind, flavors: Flavors, words: &[Entry<usize>]) -> TypeOptions<usize> {
  let name = Spanned::new("Level".to_owned(), 0);
  type_words(words, &TypeCx::new(kind, name, flavors)).expect("right words")
}

/// One with a number from a file, at the number's position.
fn filed(name: &str, number: i64, at: usize) -> Numbered<usize> {
  Numbered::new(name, 0).with_number(Spanned::new(number, at))
}

/// The refusals of `numbers`, as positions and texts.
fn asked(options: &TypeOptions<usize>, items: &[Numbered<usize>]) -> Vec<(usize, String)> {
  match numbers(options, items) {
    Ok(_) => Vec::new(),
    Err(refusals) => refusals
      .iter()
      .map(|refusal| (*refusal.span(), refusal.to_string()))
      .collect(),
  }
}

#[test]
fn rows_34_and_35_from_a_schema() {
  let repr = word("repr", 9, Value::Text(Spanned::new("u8".to_owned(), 10)));
  let options = options(ItemKind::Enum, Flavors::GROTO, &[repr]);
  let items = [
    filed("Low", 1, 1),
    filed("High", 1, 2),
    filed("Top", 300, 3),
  ];
  assert_eq!(
    asked(&options, &items),
    [
      (2, "number 1 belongs to `Low`".to_owned()),
      (
        3,
        "a number of `Level` runs from 0 to 255, because its numbers are `u8`. `repr = u16`, \
         `repr = u32`, `repr = i16` or `repr = i32` holds every number of this enum"
          .to_owned()
      ),
    ]
  );
  assert!(asked(&options, &items[..1]).is_empty());
}

#[test]
fn row_53_a_reserved_number() {
  check(
    "#[grost(reserved(3))] struct S { #[grost(tag = «3»)] a: u32 }",
    &["3 is reserved: a field had it once"],
  );
  check(
    "#[grost(reserved(3))] enum E { #[grost(number = «3»)] A(X) }",
    &["3 is reserved: a member had it once"],
  );
}

#[test]
fn row_54_reserved_twice() {
  check(
    "#[grost(reserved(3, «3»))] struct S {}",
    &["3 stands twice in `reserved`"],
  );
}

#[test]
fn row_55_reserved_out_of_range() {
  for number in ["0", "536870912"] {
    check(
      &format!("#[grost(reserved(«{number}»))] struct S {{}}"),
      &["a tag runs from 1 to 536870911"],
    );
  }
  check(
    "#[grost(reserved(«0»))] enum E { #[grost(number = 1)] A(X) }",
    &["members are numbered from 1"],
  );
  check(
    "#[grost(reserved(«4294967296»))] enum E { #[grost(number = 1)] A(X) }",
    &["a member's number runs from 1 to 4294967295"],
  );
}

#[test]
fn row_56_reserved_on_an_enum() {
  check(
    "#[grost(«reserved»(3))] enum E { #[grost(number = 1)] A }",
    &["an enum's numbers have no places, so nothing has to be reserved"],
  );
}

#[test]
fn row_57_reserved_without_numbers() {
  check(
    "#[grost(flavors(json), «reserved»(3))] struct S { a: u32 }",
    &["`reserved` keeps the tags of fields that are gone, and no field of this type has a tag"],
  );
  check(
    "#[grost(flavors(json), «reserved»(3))] enum E { A(X) }",
    &[
      "`reserved` keeps the numbers of members that are gone, and no member of this type has a \
       number",
    ],
  );
}

#[test]
fn row_58_some_with_a_number_and_some_without() {
  check(
    "#[grost(flavors(json))] struct S { «a»: u32, #[grost(tag = 1)] b: u32 }",
    &["the field `a` has no tag, and `b` has one. Write one at each field, or at none"],
  );
  check(
    "#[grost(flavors(json))] enum E { «A»(X), #[grost(number = 1)] B(Y) }",
    &["the member `A` has no number, and `B` has one. Write one at each member, or at none"],
  );
}

#[test]
fn row_69_a_number_that_a_compiler_adds_out_of_range() {
  let message = options(ItemKind::Message, Flavors::GROTO, &[]);
  let fields = [filed("a", 0, 1), filed("b", 536_870_912, 2)];
  assert_eq!(
    asked(&message, &fields),
    [
      (1, "a tag runs from 1 to 536870911".to_owned()),
      (2, "a tag runs from 1 to 536870911".to_owned()),
    ]
  );
  let union = options(ItemKind::Union, Flavors::GROTO, &[]);
  let members = [filed("A", 0, 3), filed("B", 4_294_967_296, 4)];
  assert_eq!(
    asked(&union, &members),
    [
      (3, "members are numbered from 1".to_owned()),
      (4, "a member's number runs from 1 to 4294967295".to_owned()),
    ]
  );
}

/// The refusals of a schema's words on a type, as positions and texts.
fn schema_type(kind: ItemKind, entries: &[Entry<usize>]) -> Vec<(usize, String)> {
  let name = Spanned::new("T".to_owned(), 0);
  let cx = TypeCx::new(kind, name, Flavors::default());
  match type_words(entries, &cx) {
    Ok(_) => Vec::new(),
    Err(refusals) => refusals
      .iter()
      .map(|refusal| (*refusal.span(), refusal.to_string()))
      .collect(),
  }
}

#[test]
fn row_01_the_words_of_a_type() {
  check(
    "#[grost(«bogus»)] struct S {}",
    &[
      "unknown word `bogus`. A type takes: `flavors`, `lazy`, `unknown_inline`, `crate`, `id`, \
       `repr`, `reserved`, `keep_source`, `interface`, `implementors`, `allocator` and `needs`",
    ],
  );
  let entries = [word("lazy", 7, Value::Bare)];
  assert_eq!(
    schema_type(ItemKind::Message, &entries),
    [(
      7,
      "unknown word `lazy`. A type takes: `reserved`, `unknownInline`, `keepSource`, `repr` and \
       `nonExhaustive`"
        .to_owned()
    )]
  );
}

#[test]
fn row_67_args_on_what_has_none() {
  let entries = [word("args", 7, Value::Group(Vec::new()))];
  for input in [false, true] {
    assert_eq!(
      schema(input, &entries),
      [(7, "`a` has no arguments".to_owned())]
    );
  }
}

#[test]
fn row_68_non_exhaustive_on_a_message() {
  let entries = [word("nonExhaustive", 7, Value::Bare)];
  for kind in [ItemKind::Message, ItemKind::Interface] {
    assert_eq!(
      schema_type(kind, &entries),
      [(7, "`nonExhaustive` opens an enum or a union".to_owned())]
    );
  }
  for kind in [ItemKind::Enum, ItemKind::Union] {
    assert!(schema_type(kind, &entries).is_empty());
  }
}

#[test]
fn row_59_in_a_schema() {
  let entries = [word("keepSource", 7, Value::Bare)];
  assert_eq!(
    schema_type(ItemKind::Union, &entries),
    [(
      7,
      "`keepSource` is a word of a message, or of a field".to_owned()
    )]
  );
}

#[test]
fn row_69_the_tags_of_arguments() {
  let plain = options(ItemKind::Message, Flavors::GROTO, &[]);
  assert_eq!(
    asked(&plain, &[filed("first", 1, 1), filed("after", 1, 2)]),
    [(2, "tag 1 belongs to the field `first`".to_owned())]
  );
  let listed = Value::Integers(vec![Spanned::new(3, 4)]);
  let reserving = options(
    ItemKind::Message,
    Flavors::GROTO,
    &[word("reserved", 9, listed)],
  );
  assert_eq!(
    asked(&reserving, &[filed("last", 3, 3)]),
    [(3, "3 is reserved: a field had it once".to_owned())]
  );
}

#[test]
fn row_43_nothing_else_after_refused_flavors() {
  let text = "the flavors are `groto` and `json`";
  check(
    "#[grost(flavors(«xml»))] struct S { a: u32, b: u32 }",
    &[text],
  );
  check(
    "#[grost(flavors(groto, «xml»))] struct S { #[grost(json(name = \"a\"))] a: u32 }",
    &[text],
  );
}

#[test]
fn row_48_two_items_and_one_name() {
  let cases = [
    (
      Named::new(ItemKind::Message, "User"),
      Named::new(ItemKind::Message, "UserJson"),
      "UserJsonRef",
    ),
    (
      Named::new(ItemKind::Interface, "Node"),
      Named::new(ItemKind::Message, "NodeDispatch"),
      "NodeDispatch",
    ),
  ];
  for (first, second, name) in cases {
    let clash = name_clash([first, second]).expect("a clash");
    assert_eq!(
      (clash.first(), clash.second(), clash.name()),
      (first.name(), second.name(), name)
    );
    // A program reports it at both names.
    for at in [1, 2] {
      let refusal: Refusal<usize> = clash.refusal(at);
      assert_eq!(*refusal.span(), at);
      assert_eq!(
        refusal.to_string(),
        format!("both would give a type the name `{name}`")
      );
    }
  }
  assert_eq!(
    name_clash([
      Named::new(ItemKind::Message, "User"),
      Named::new(ItemKind::Enum, "Role"),
    ]),
    None
  );
}

#[test]
fn row_49_a_form_that_borrowed_fields_do_not_have() {
  let text = |word: &str| {
    format!(
      "`{word}` asks for a form that a type with borrowed fields does not have. Write `Event` with \
       owned fields: grost generates it from that type"
    )
  };
  for (words, word) in [
    ("«lazy»", "lazy"),
    ("«unknown_inline» = 64", "unknown_inline"),
    ("«interface»", "interface"),
    ("«keep_source»", "keep_source"),
  ] {
    check(
      &format!("#[grost({words})] struct Event<'a> {{ #[grost(tag = 1)] a: &'a str }}"),
      &[&text(word)],
    );
  }
  check(
    "struct Event<'a> { #[grost(tag = 1, «keep_source»)] a: Vec<&'a str> }",
    &[&text("keep_source")],
  );
}

#[test]
fn row_59_keep_source_on_an_enum_or_a_union() {
  let text = "`keep_source` is a word of a message, or of a field";
  check("#[grost(«keep_source»)] enum E {}", &[text]);
  check(
    "#[grost(«keep_source»)] enum E { #[grost(number = 1)] A(X) }",
    &[text],
  );
}

#[test]
fn row_60_keep_source_on_what_is_no_list() {
  for (words, ty) in [
    ("«keep_source»", "u32"),
    ("«keep_source»", "Option<String>"),
    ("«keep_source», bytes", "Vec<u8>"),
    ("«keep_source», wire = fixed256", "[u8; 32]"),
    ("«keep_source», nullable(bytes)", "Option<Vec<u8>>"),
    ("«keep_source»", "Box<bool>"),
    ("«keep_source»", "Cow<'static, str>"),
  ] {
    check(
      &one(&format!("tag = 1, {words}"), ty),
      &["only a list, a set or a map keeps its source"],
    );
  }
}

#[test]
fn row_61_keep_source_on_a_list_that_is_copied() {
  for (words, ty) in [
    ("«keep_source»", "Vec<u32>"),
    ("«keep_source»", "BTreeSet<u64>"),
    ("«keep_source»", "Option<Vec<f32>>"),
    ("«keep_source»", "[u8; 4]"),
    ("«keep_source», list(wire = fixed256)", "Vec<[u8; 32]>"),
  ] {
    check(
      &one(&format!("tag = 1, {words}"), ty),
      &["such a list is copied in one go already"],
    );
  }
}

#[test]
fn row_62_default_where_it_cannot_stand() {
  let beside = "with a default nothing is absent. Write `Option` in the place of `Presence`";
  for words in ["«default» = f, presence", "presence(list), «default» = f"] {
    check(
      &one(&format!("tag = 1, {words}"), "Presence<Vec<u64>>"),
      &[beside],
    );
  }
  let parameter = "`T` is a type parameter. Only a field whose type is known here has a default";
  for ty in ["T", "Box<T>", "T::NonNull"] {
    check(
      &format!("struct S<T> {{ #[grost(tag = 1, «default» = f)] a: {ty} }}"),
      &[parameter],
    );
  }
}

#[test]
fn row_66_default_in_a_directive() {
  let entries = [word("default", 7, Value::Integer(Spanned::new(3, 8)))];
  assert_eq!(
    schema(true, &entries),
    [(
      7,
      "a schema writes a default behind the type: `first: i32! = 10`".to_owned()
    )]
  );
}

#[test]
fn row_63_a_borrow_in_a_type_without_a_lifetime() {
  let text = "`Config` has no lifetime, and this borrows. Write a type that owns, such as `String`, \
              or give the type a lifetime: `Config<'a>`, and `'a` here";
  for ty in [
    "«&»'static str",
    "Vec<«&»'static str>",
    "Address<«'static»>",
    "HashMap<«&»'static str, &'static str>",
  ] {
    check(
      &format!("struct Config {{ #[grost(tag = 1)] a: {ty} }}"),
      &[text],
    );
  }
  check(
    "enum Config { #[grost(number = 1)] A(«&»'static User) }",
    &[text],
  );
}

#[test]
fn row_64_borrow_without_a_cow() {
  for ty in ["String", "&'a str", "Vec<Cow<'a, str>>"] {
    check(
      &format!("struct S<'a> {{ #[grost(tag = 1, «borrow»)] a: {ty} }}"),
      &["`borrow` stands on a field that holds a `Cow`, which owns what is read without the word"],
    );
  }
}

#[test]
fn row_65_borrow_of_a_static_cow() {
  check(
    &one("tag = 1, «borrow»", "Cow<'static, str>"),
    &[
      "a `Cow<'static, ..>` has no lifetime to borrow for. Write `Cow<'a, ..>`, with a lifetime of \
       the type",
    ],
  );
}

#[test]
fn row_24_behind_a_reference_and_a_cow() {
  let text = "`T` is a type parameter. The type that fills it says how it is sent";
  for ty in ["&'a T", "Cow<'a, T>"] {
    check(
      &format!("struct S<'a, T> {{ #[grost(tag = 1, «bytes»)] a: {ty} }}"),
      &[text],
    );
  }
}

#[test]
fn row_25_and_62_behind_a_reference() {
  check(
    "struct S<'a, T> { #[grost(tag = 1, «stream»)] a: &'a T }",
    &[
      "`T` is a type parameter. The type that fills it says how it is sent, and in this version a \
       list that fills it is sent in one piece",
    ],
  );
  check(
    "struct S<'a, T> { #[grost(tag = 1, «default» = f)] a: &'a T }",
    &["`T` is a type parameter. Only a field whose type is known here has a default"],
  );
}

#[test]
fn row_26_behind_a_reference_and_a_null() {
  check(
    "struct S<'a, T> { #[grost(tag = 1, «packed» = varint)] a: &'a [T] }",
    &["the element is the type parameter `T`, which can be any type"],
  );
  for (words, ty, container) in [
    ("«bytes»", "Option<T>", "Option"),
    ("list(«wire» = fixed64)", "Option<Vec<T>>", "Vec"),
    (
      "map(value(«wire» = fixed64))",
      "Option<HashMap<u32, T>>",
      "HashMap",
    ),
  ] {
    check(
      &format!("struct S<T> {{ #[grost(tag = 1, {words})] a: {ty} }}"),
      &[&format!(
        "the element is the type parameter `T`, which can be any type. If this `{container}` is a \
         container of your own that holds something else, name it by an alias: \
         `type Ids<T> = my::{container}<T>`"
      )],
    );
  }
}

#[test]
fn row_20_stream_of_one_value() {
  for ty in ["u32", "Option<String>"] {
    check(
      &one("tag = 1, «stream»", ty),
      &["only a list, a set or a map comes as a stream"],
    );
  }
}

#[test]
fn row_61_through_a_null() {
  for (words, ty) in [
    ("«keep_source»", "Vec<Option<u32>>"),
    ("«keep_source»", "Vec<::core::primitive::u32>"),
    (
      "«keep_source», list(nullable(wire = fixed256))",
      "Vec<Option<[u8; 32]>>",
    ),
  ] {
    check(
      &one(&format!("tag = 1, {words}"), ty),
      &["such a list is copied in one go already"],
    );
  }
}

#[test]
fn row_71_a_list_of_messages_keeps_nothing() {
  let cx = FieldCx::new(
    0,
    "a".to_owned(),
    Flavors::default(),
    TypeShape::list(TypeShape::message()),
  );
  let entries = [word("keepSource", 7, Value::Bare)];
  let refusals = field(&entries, &cx).expect_err("refused");
  let found: Vec<(usize, String)> = refusals
    .iter()
    .map(|refusal| (*refusal.span(), refusal.to_string()))
    .collect();
  assert_eq!(
    found,
    [(
      7,
      "each message of such a list is copied in one go already".to_owned()
    )]
  );
}

#[test]
fn row_70_unknown_inline_on_what_has_no_fields() {
  let text = |word: &str, kind: &str| {
    format!("`{word}` is about the fields that a message does not know, and {kind} has no fields")
  };
  check(
    "#[grost(«unknown_inline» = 64)] enum E {}",
    &[&text("unknown_inline", "an enum")],
  );
  check(
    "#[grost(«unknown_inline» = 64)] enum E { #[grost(number = 1)] A(X) }",
    &[&text("unknown_inline", "a union")],
  );
  let entries = [word(
    "unknownInline",
    7,
    Value::Integer(Spanned::new(64, 8)),
  )];
  assert_eq!(
    schema_type(ItemKind::Union, &entries),
    [(7, text("unknownInline", "a union"))]
  );
}

#[test]
fn row_72_an_attribute_without_parentheses() {
  let text = "`grost` takes words in parentheses: `#[grost(..)]`";
  check("struct S { #[«grost»] #[grost(tag = 1)] a: u32 }", &[text]);
  check(
    "struct S { #[«grost»[tag = 2]] #[grost(tag = 1)] a: u32 }",
    &[text],
  );
  check(
    "struct S { #[«grost»{tag = 2}] #[grost(tag = 1)] a: u32 }",
    &[text],
  );
}

/// `groups` words, each of which opens a group around the next. A word's position is its depth.
fn nested(groups: usize) -> Vec<Entry<usize>> {
  let mut inner = Vec::new();
  for depth in (0..groups).rev() {
    inner = vec![word("list", depth, Value::Group(inner))];
  }
  inner
}

#[test]
fn row_73_words_that_nest_too_deeply() {
  assert!(schema(false, &nested(32)).is_empty());
  assert_eq!(
    schema(false, &nested(33)),
    [(32, "the words nest too deeply".to_owned())]
  );
}

// What the rows leave to be said.

#[test]
fn every_mistake_of_a_field_is_reported() {
  check(
    &one("tag = «0», bytes, «string»", "Vec<u8>"),
    &[
      "a tag runs from 1 to 536870911",
      "a layer has one leaf word, and this one has `bytes`",
    ],
  );
}

#[test]
fn words_that_are_no_words() {
  check(&one("tag = 1, «3»", "u32"), &["expected a word"]);
  check(&one("tag = 1,«,» bytes", "Vec<u8>"), &["expected a word"]);
  check(
    &one("tag = 1, bytes «1», «bogus»", "Vec<u8>"),
    &[
      "expected `,` after a word and its value",
      &format!("unknown word `bogus`. {RUST_WORDS}"),
    ],
  );
  check(
    &one("tag = 1, wire «=»", "u32"),
    &["expected a value: a number, a string, a word or a path"],
  );
  check(
    "struct S { #[«grost» = \"x\"] #[grost(tag = 1)] a: u32 }",
    &["`grost` takes words in parentheses: `#[grost(..)]`"],
  );
  check(
    "struct S<#[«grost»] T> {}",
    &["`#[grost(..)]` stands on a type, a field or a variant"],
  );
  check(
    "enum E { #[grost(number = 1)] A(#[«grost»] X) }",
    &["`#[grost(..)]` stands on a type, a field or a variant"],
  );
  check(
    "#[non_exhaustive] enum E { #[grost(unknown, «number» = 1)] U(u32) }",
    &["the `unknown` variant has no number"],
  );
}

#[test]
fn words_nest_no_deeper_than_a_type() {
  let words = |groups: usize| format!("tag = 1, {}{}", "list(".repeat(groups), ")".repeat(groups));
  assert!(common::parse_src(&one(&words(32), "u32")).is_ok());
  assert!(common::parse_src(&one(&words(33), "u32")).is_err());
  let words = format!("tag = 1, {}{}", "list(".repeat(40), ")".repeat(40));
  let error = common::parse_src(&one(&words, "u32")).expect_err("too deep");
  assert_eq!(error.to_string(), "the words nest too deeply");
}

#[test]
fn allocator_and_needs_refusals() {
  let wrong_alloc = "`allocator` takes nothing, a type parameter, or a path: `allocator`, \
                     `allocator = A`, or `allocator = some::Lane`";
  let wrong_needs = "`needs` takes types in parentheses: `needs(User, Post)`";
  let alloc_on_enum = "`allocator` is for a type that may hold memory, and an enum is read under \
                       every allocator already";
  let needs_on_enum = "`needs(..)` carries allocator bounds forward, and an enum is read under \
                       every allocator already";
  let needs_without = "`needs(..)` carries allocator bounds forward: write `allocator` or \
                       `allocator = A` beside it";
  let needs_fixed = "`needs(..)` carries bounds over an allocator parameter, and this type names \
                     a fixed allocator";

  // Duplicate `allocator` or `needs` is refused at the second word.
  check(
    "#[grost(allocator, «allocator»)] struct S {}",
    &["`allocator` stands twice"],
  );
  check(
    "#[grost(allocator = A)] #[grost(«allocator» = B)] struct S<A, B> { #[grost(tag = 1)] x: Vec<u32, A> }",
    &["`allocator` stands twice"],
  );
  check(
    "#[grost(allocator, needs(Url), «needs»(Other))] struct S { #[grost(tag = 1)] u: Url }",
    &["`needs` stands twice"],
  );
  check(
    "#[grost(allocator, needs(Url))] #[grost(«needs»(Other))] struct S { #[grost(tag = 1)] u: Url }",
    &["`needs` stands twice"],
  );

  // Wrong value shapes on `allocator` (one error per mistake, no cascading on `needs`).
  for bad in [
    "«allocator» = 1",
    "«allocator» = \"A\"",
    "«allocator»()",
    "«allocator»(A)",
    "«allocator»(1)",
  ] {
    check(&format!("#[grost({bad})] struct S<A> {{}}"), &[wrong_alloc]);
  }
  check(
    "#[grost(«allocator» = 1, needs(Url))] struct S { #[grost(tag = 1)] u: Url }",
    &[wrong_alloc],
  );
  check(
    "#[grost(allocator «=»)] struct S {}",
    &["expected a value: a number, a string, a word or a path"],
  );

  // `allocator` and `needs` on an enum.
  check(
    "#[grost(«allocator»)] enum E { #[grost(number = 0)] A }",
    &[alloc_on_enum],
  );
  check(
    "#[grost(«allocator» = A)] enum E<A> { #[grost(number = 0)] A }",
    &[alloc_on_enum],
  );
  check(
    "#[grost(«needs»(Url))] enum E { #[grost(number = 0)] A }",
    &[needs_on_enum],
  );
  check(
    "#[grost(«allocator», «needs»(Url))] enum E {}",
    &[alloc_on_enum, needs_on_enum],
  );

  // `allocator = A` where no kept field or union member mentions `A`.
  let unused_field =
    "no field takes memory from `A`. Take the parameter away, and write `#[grost(allocator)]`";
  let unused_member =
    "no member takes memory from `A`. Take the parameter away, and write `#[grost(allocator)]`";
  check("#[grost(allocator = «A»)] struct S<A> {}", &[unused_field]);
  check(
    "#[grost(allocator = «A»)] struct S<A> { #[grost(tag = 1)] id: u32 }",
    &[unused_field],
  );
  check(
    "#[grost(allocator = «A»)] struct S<A> { #[grost(tag = 1)] id: u32, #[grost(skip)] m: PhantomData<A> }",
    &[unused_field],
  );
  check(
    "#[grost(allocator = «A»)] struct S<A> { #[grost(tag = 1)] x: Vec<u32, my::A> }",
    &[unused_field],
  );
  check(
    "#[grost(allocator = «A»)] struct S<A> { #[grost(tag = 1)] x: buf!(my::A) }",
    &[unused_field],
  );
  check(
    "#[grost(allocator = «A»)] struct M<A> { \
     #[grost(tag = 1)] data: [u8; SIZES.A], \
     #[grost(skip)] marker: core::marker::PhantomData<A> }",
    &[unused_field],
  );
  check(
    "#[grost(allocator = «A»)] struct M<A> { #[grost(tag = 1)] data: [u8; Sizes { A: 4 }.A] }",
    &[unused_field],
  );
  check(
    "#[grost(allocator = «A»)] struct M<A> { #[grost(tag = 1)] data: [u8; foo.A()] }",
    &[unused_field],
  );
  check(
    "#[grost(interface, allocator = «A», implementors(Foo<A>))] struct N<A> { #[grost(tag = 1)] id: u64 }",
    &[unused_field],
  );
  check(
    "#[grost(allocator = «A»)] enum U<A> { #[grost(number = 1)] First(Foo) }",
    &[unused_member],
  );
  check(
    "#[grost(allocator = «A»)] #[non_exhaustive] enum U<A> { #[grost(unknown)] Unknown(u32, Bytes) }",
    &[unused_member],
  );

  // `needs(..)` without `allocator` or beside a fixed allocator.
  check(
    "#[grost(«needs»(Url))] struct S { #[grost(tag = 1)] u: Url }",
    &[needs_without],
  );
  check("#[grost(«needs»())] struct S {}", &[needs_without]);
  check(
    "#[grost(allocator = Lane, «needs»(Url))] struct S { #[grost(tag = 1)] u: Url }",
    &[needs_fixed],
  );
  check(
    "#[grost(allocator = crate::Lane, «needs»(Url))] struct S { #[grost(tag = 1)] u: Url }",
    &[needs_fixed],
  );

  // Wrong value shapes and invalid items in `needs(..)`.
  for bad in ["«needs»", "«needs» = Url", "«needs»()", "«needs»(1)"] {
    check(
      &format!("#[grost(allocator, {bad})] struct S {{}}"),
      &[wrong_needs],
    );
  }
  check(
    "#[grost(allocator, needs(Url, «1»))] struct S {}",
    &["expected a value: a number, a string, a word or a path"],
  );

  // Bare type parameters inside `needs(..)`.
  check(
    "#[grost(allocator = A, needs(«T»))] struct S<T, A> { #[grost(tag = 1)] x: Vec<T, A> }",
    &[
      "`T` is a type parameter. `needs(..)` names concrete field types, not parameters of this type",
    ],
  );
  check(
    "#[grost(allocator = A, needs(«A»))] struct S<A> { #[grost(tag = 1)] x: Vec<u32, A> }",
    &[
      "`A` is a type parameter. `needs(..)` names concrete field types, not parameters of this type",
    ],
  );
  check(
    "#[grost(allocator = A, needs(«T»::NonNull))] struct S<T, A> { #[grost(tag = 1)] x: Vec<T, A> }",
    &[
      "`T` is a type parameter. `needs(..)` names concrete field types, not parameters of this type",
    ],
  );
  check(
    "#[grost(allocator, needs(«r#A»))] struct S<A> { #[grost(tag = 1)] x: u32 }",
    &[
      "`A` is a type parameter. `needs(..)` names concrete field types, not parameters of this type",
    ],
  );
  check(
    "#[grost(allocator, needs(«r#T»::r#NonNull))] struct S<T> { #[grost(tag = 1)] x: u32 }",
    &[
      "`T` is a type parameter. `needs(..)` names concrete field types, not parameters of this type",
    ],
  );
  check(
    "#[grost(allocator = «r#A»)] struct S<A> { #[grost(tag = 1)] x: u32 }",
    &[unused_field],
  );

  // Schema `type_words` rejects `allocator` and `needs` as unknown words.
  for name in ["allocator", "needs"] {
    let entries = [word(name, 7, Value::Bare)];
    assert_eq!(
      schema_type(ItemKind::Message, &entries),
      [(
        7,
        format!(
          "unknown word `{name}`. A type takes: `reserved`, `unknownInline`, `keepSource`, `repr` \
           and `nonExhaustive`"
        )
      )]
    );
  }
}
