//! Two programs, one meaning: a directive and the attribute that says the same give one model.

mod common;

use common::{first_field, kept, model};
use grost_grammar::{
  Carrier, Entry, FieldCx, FieldModel, Flavors, Front, ItemKind, ItemModel, KeptField, Repr,
  Spanned, TypeCx, TypeOptions, TypeShape, Value, field, places, type_words,
};

/// Reads `name: value, ..` up to the `}` or `)` that closes it. A position is the number of
/// characters that were left.
fn read(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Vec<Entry<usize>> {
  let mut entries = Vec::new();
  loop {
    skip(chars, " ,");
    let at = chars.clone().count();
    let name = name(chars);
    if name.is_empty() {
      chars.next();
      return entries;
    }
    skip(chars, " :");
    let value = match chars.peek() {
      Some('{') => {
        chars.next();
        Value::Group(read(chars))
      }
      Some('[') => {
        chars.next();
        let mut numbers: Vec<Spanned<i128, usize>> = Vec::new();
        loop {
          skip(chars, " ,");
          let Ok(number) = self::name(chars).parse::<i128>() else {
            break;
          };
          numbers.push(Spanned::new(number, at));
        }
        chars.next();
        Value::Integers(numbers)
      }
      Some('"') => {
        chars.next();
        let text = self::name(chars);
        chars.next();
        Value::Text(Spanned::new(text, at))
      }
      // A word's value is in capitals in a schema, and in lower case in a model.
      _ => {
        let word = self::name(chars).to_ascii_lowercase();
        match word.parse() {
          Ok(number) => Value::Integer(Spanned::new(number, at)),
          Err(_) if word == "true" => Value::Bare,
          Err(_) => Value::Word(Spanned::new(word, at)),
        }
      }
    };
    entries.push(Entry::new(Spanned::new(name, at), value));
  }
}

fn skip(chars: &mut std::iter::Peekable<std::str::Chars<'_>>, over: &str) {
  while chars.next_if(|c| over.contains(*c)).is_some() {}
}

fn name(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> String {
  let mut name = String::new();
  while let Some(c) = chars.next_if(char::is_ascii_alphanumeric) {
    name.push(c);
  }
  name
}

fn entries(text: &str) -> Vec<Entry<usize>> {
  let words = text.strip_prefix("@grost(").expect("a directive");
  read(&mut words.chars().peekable())
}

/// The field of an input that `text` stands at.
fn kept_field(text: &str, arguments: bool) -> KeptField<usize> {
  let mut cx = FieldCx::new(
    Front::SchemaInput,
    0,
    "a".to_owned(),
    Flavors::default(),
    TypeShape::Other,
  );
  if arguments {
    cx = cx.with_arguments();
  }
  match field(&entries(text), &cx) {
    Ok(FieldModel::Kept(field)) => field,
    other => panic!("{text}: {other:?}"),
  }
}

fn directive(text: &str) -> String {
  kept(&kept_field(text, false))
}

fn schema_type(kind: ItemKind, text: &str) -> TypeOptions<usize> {
  let name = Spanned::new("T".to_owned(), 0);
  let cx = TypeCx::new(Front::SchemaOutput, kind, name, Flavors::default(), false);
  type_words(&entries(text), &cx).unwrap_or_else(|refusals| panic!("{text}: {refusals:?}"))
}

/// What the words of a type say, as one line.
fn said<S>(options: &TypeOptions<S>) -> String {
  let reserved: Vec<u32> = options
    .reserved()
    .iter()
    .map(|number| *number.value())
    .collect();
  format!(
    "reserved {reserved:?}, inline {:?}, keep_source {}, repr {:?}",
    options.unknown_inline().map(|size| *size.value()),
    options.keep_source().is_some(),
    options.repr().map(|repr| *repr.value()),
  )
}

/// The options of the message or enum that `src` is.
fn rust_type(src: &str) -> String {
  match model(src) {
    ItemModel::Message(message) => said(message.options()),
    ItemModel::Enum(found) => format!(
      "reserved [], inline None, keep_source false, repr {:?}",
      Some(found.repr())
    ),
    other => panic!("{src}: {other:?}"),
  }
}

#[test]
fn a_directive_and_an_attribute_say_the_same_of_a_type() {
  for (schema, rust) in [
    ("@grost(reserved: [3, 7])", "reserved(3, 7)"),
    ("@grost(unknownInline: 64)", "unknown_inline = 64"),
    ("@grost(keepSource: true)", "keep_source"),
  ] {
    let options = schema_type(ItemKind::Message, schema);
    let src = format!("#[grost({rust})] struct S {{}}");
    assert_eq!(said(&options), rust_type(&src), "{schema}");
  }
  let options = schema_type(ItemKind::Enum, "@grost(repr: \"i32\")");
  assert_eq!(options.repr().map(|repr| *repr.value()), Some(Repr::I32));
  assert_eq!(said(&options), rust_type("#[grost(repr = i32)] enum E {}"));
}

#[test]
fn a_tag_and_keep_source_are_read_as_in_rust() {
  let tagged = kept_field("@grost(tag: 3)", false);
  assert_eq!(tagged.tag().map(|tag| *tag.value()), Some(3));
  assert_eq!(first_field("struct S { #[grost(tag = 3)] a: u64 }"), "3 _");
  assert!(
    kept_field("@grost(keepSource: true)", false)
      .keep_source()
      .is_some()
  );
  // A schema's tags can come from somewhere else.
  assert!(kept_field("@grost(stream: true)", false).tag().is_none());
  // An argument is a field of an input.
  assert!(
    kept_field("@grost(presence: true)", false)
      .presence()
      .is_some()
  );
}

#[test]
fn the_arguments_of_two_fields_have_tags_of_their_own() {
  let arguments = [
    kept_field("@grost(tag: 1)", false),
    kept_field("@grost(tag: 2)", false),
  ];
  let orders = kept_field("@grost(tag: 5, args: {reserved: [3]})", true);
  let carts = kept_field("@grost(tag: 6, args: {})", true);
  for (field, numbers) in [(&orders, &[1, 2, 3][..]), (&carts, &[1, 2][..])] {
    let tags = arguments
      .iter()
      .zip(["first", "after"])
      .map(|(argument, name)| (name, argument.tag().expect("a tag")));
    let options = field.args().expect("arguments");
    let found = places(Carrier::Fields, tags, options.reserved()).expect("places");
    assert_eq!(found.numbers(), numbers);
  }
}

#[test]
fn a_directive_and_an_attribute_give_one_model() {
  for (schema, rust, ty) in [
    ("@grost(keepSource: true)", "keep_source", "Vec<String>"),
    ("@grost(packed: VARINT)", "packed = varint", "Vec<u64>"),
    (
      "@grost(map: {key: {packed: VARINT}})",
      "map(key(packed = varint))",
      "HashMap<u64, u64>",
    ),
    ("@grost(wire: FIXED64)", "wire = fixed64", "u64"),
    ("@grost(stream: true)", "stream", "Vec<u64>"),
    (
      "@grost(list: {wire: FIXED256})",
      "list(wire = fixed256)",
      "Vec<[u8; 32]>",
    ),
    (
      "@grost(presence: {list: {packed: VARINT}})",
      "presence(list(packed = varint))",
      "Presence<Vec<u64>>",
    ),
  ] {
    let src = format!("struct S {{ #[grost(tag = 1, {rust})] a: {ty} }}");
    assert_eq!(
      format!("1 {}", directive(schema)),
      first_field(&src),
      "{schema}"
    );
  }
}
