//! Two programs, one meaning: a directive and the attribute that says the same give one model.

mod common;

use common::{first_field, kept};
use grost_grammar::{Entry, FieldCx, FieldModel, Flavors, Front, Spanned, TypeShape, Value, field};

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
    let value = if chars.peek() == Some(&'{') {
      chars.next();
      Value::Group(read(chars))
    } else {
      // A word's value is in capitals in a schema, and in lower case in a model.
      match self::name(chars).to_ascii_lowercase().as_str() {
        "true" => Value::Bare,
        word => Value::Word(Spanned::new(word.to_owned(), at)),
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

fn directive(text: &str) -> String {
  let words = text.strip_prefix("@grost(").expect("a directive");
  let entries = read(&mut words.chars().peekable());
  let cx = FieldCx::new(
    Front::SchemaInput,
    0,
    "a".to_owned(),
    Flavors::default(),
    TypeShape::Other,
  );
  match field(&entries, &cx) {
    Ok(FieldModel::Kept(field)) => kept(&field),
    other => panic!("{text}: {other:?}"),
  }
}

#[test]
fn a_directive_and_an_attribute_give_one_model() {
  for (schema, rust, ty) in [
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
