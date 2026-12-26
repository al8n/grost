//! Two programs, one meaning: a directive and the attribute that says the same give one model.

mod common;

use common::{first_field, kept, model};
use grost_grammar::{
  Entry, FieldCx, Flavors, ItemKind, ItemModel, KeptField, Numbered, Repr, Spanned, TypeCx,
  TypeOptions, TypeShape, Value, field, numbers, type_words,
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
  let mut cx = FieldCx::new(0, "a".to_owned(), Flavors::default(), TypeShape::other()).in_input();
  if arguments {
    cx = cx.with_arguments();
  }
  field(&entries(text), &cx).unwrap_or_else(|refusals| panic!("{text}: {refusals:?}"))
}

fn directive(text: &str) -> String {
  kept(&kept_field(text, false))
}

fn schema_type(kind: ItemKind, text: &str) -> TypeOptions<usize> {
  let name = Spanned::new("T".to_owned(), 0);
  let cx = TypeCx::new(kind, name, Flavors::default());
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
  let arguments = [entries("@grost(tag: 1)"), entries("@grost(tag: 2)")];
  let items: Vec<Numbered<usize>> = arguments
    .iter()
    .zip(["first", "after"])
    .map(|(words, name)| Numbered::new(name, 0).with_words(words))
    .collect();
  let orders = kept_field("@grost(tag: 5, args: {reserved: [3]})", true);
  let carts = kept_field("@grost(tag: 6)", true);
  for (field, expected) in [(&orders, &[1, 2, 3][..]), (&carts, &[1, 2][..])] {
    let options = field.args().expect("arguments");
    let places = numbers(options, &items).expect("right").expect("places");
    assert_eq!(places.numbers(), expected);
  }
}

/// The options of a type of an input, whose words are right.
fn type_of(kind: ItemKind, flavors: Flavors, text: &str) -> TypeOptions<usize> {
  let name = Spanned::new("T".to_owned(), 0);
  type_words(&entries(text), &TypeCx::new(kind, name, flavors)).expect("right words")
}

/// What `numbers` says of `items`: the numbers that have places, or each refusal.
fn asked(
  options: &TypeOptions<usize>,
  items: &[Numbered<usize>],
) -> Result<Option<Vec<u32>>, Vec<(usize, String)>> {
  match numbers(options, items) {
    Ok(places) => Ok(places.map(|places| places.numbers().to_vec())),
    Err(refusals) => Err(
      refusals
        .iter()
        .map(|refusal| (*refusal.span(), refusal.to_string()))
        .collect(),
    ),
  }
}

#[test]
fn numbers_of_a_type_with_json_alone() {
  let tagged =
    |name: &str, at: usize, text: &str| Numbered::new(name, at).with_words(&entries(text));
  let plain = type_of(ItemKind::Message, Flavors::JSON, "@grost()");
  assert_eq!(
    asked(
      &plain,
      &[Numbered::new("a", 1), tagged("b", 2, "@grost(tag: 1)")]
    ),
    Err(vec![(
      1,
      "the field `a` has no tag, and `b` has one. Write one at each field, or at none".to_owned()
    )])
  );
  assert_eq!(asked(&plain, &[Numbered::new("a", 1)]), Ok(None));
  let reserving = type_of(ItemKind::Message, Flavors::JSON, "@grost(reserved: [3])");
  let at = *entries("@grost(reserved: [3])")[0].word().span();
  assert_eq!(
    asked(&reserving, &[Numbered::new("a", 1)]),
    Err(vec![(
      at,
      "`reserved` keeps the tags of fields that are gone, and no field of this type has a tag"
        .to_owned()
    )])
  );
}

#[test]
fn numbers_that_are_missing_from_a_schema() {
  for (kind, text) in [
    (
      ItemKind::Message,
      "the field `a` has no tag, and the binary flavor needs one",
    ),
    (ItemKind::Union, "`a` has no number"),
    (ItemKind::Enum, "`a` has no number"),
  ] {
    let options = type_of(kind, Flavors::GROTO, "@grost()");
    assert_eq!(
      asked(&options, &[Numbered::new("a", 1)]),
      Err(vec![(1, text.to_owned())])
    );
  }
}

#[test]
fn a_tag_that_field_refuses_is_refused_once() {
  let options = type_of(ItemKind::Message, Flavors::GROTO, "@grost()");
  for (text, expected) in [
    ("@grost(tag: 0)", "a tag runs from 1 to 536870911"),
    ("@grost(tag: true)", "`tag` takes a number: `tag = 3`"),
  ] {
    let entries = entries(text);
    let cx = FieldCx::new(0, "a".to_owned(), Flavors::default(), TypeShape::number());
    let refusals = field(&entries, &cx).expect_err("refused");
    let found: Vec<String> = refusals.iter().map(ToString::to_string).collect();
    assert_eq!(found, [expected]);
    let items = [Numbered::new("a", 1).with_words(&entries)];
    assert_eq!(asked(&options, &items), Ok(Some(Vec::new())), "{text}");
  }
}

#[test]
fn the_words_of_a_field_win_over_a_file() {
  let options = type_of(ItemKind::Message, Flavors::GROTO, "@grost()");
  let file = Spanned::new(2, 9);
  let words = entries("@grost(tag: 1)");
  for items in [
    [Numbered::new("a", 1)
      .with_words(&words)
      .with_number(file.clone())],
    [Numbered::new("a", 1)
      .with_number(file.clone())
      .with_words(&words)],
  ] {
    assert_eq!(asked(&options, &items), Ok(Some(vec![1])));
  }
}

#[test]
fn a_member_that_is_a_parameter() {
  let options = type_of(ItemKind::Union, Flavors::GROTO, "@grost()");
  let member = Numbered::new("A", 1)
    .with_number(Spanned::new(1, 2))
    .with_parameter(Spanned::new("A".to_owned(), 3));
  assert_eq!(
    asked(&options, &[member]),
    Err(vec![(3, "a member is a message".to_owned())])
  );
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

/// The word at each position, at any depth.
fn words_by_position(entries: &[Entry<usize>]) -> Vec<(usize, String)> {
  let mut words = Vec::new();
  for entry in entries {
    words.push((*entry.word().span(), entry.word().value().clone()));
    if let Value::Group(inner) = entry.value() {
      words.extend(words_by_position(inner));
    }
  }
  words
}

/// What `text` is refused for on a field of an input whose type has `shape`: each word and text.
fn refused(shape: TypeShape, text: &str) -> Vec<(String, String)> {
  let entries = entries(text);
  let words = words_by_position(&entries);
  let cx = FieldCx::new(0, "a".to_owned(), Flavors::default(), shape).in_input();
  match field(&entries, &cx) {
    Ok(_) => Vec::new(),
    Err(refusals) => refusals
      .iter()
      .map(|refusal| {
        let (_, word) = words
          .iter()
          .find(|(at, _)| at == refusal.span())
          .expect("a word");
        (word.clone(), refusal.to_string())
      })
      .collect(),
  }
}

#[test]
fn a_schema_words_are_judged_at_their_level() {
  type S = TypeShape;

  const PARAMETER: &str = "`T` is a type parameter. The type that fills it says how it is sent";
  const ELEMENT: &str = "the element is the type parameter `T`, which can be any type";
  const STREAMED: &str = "`T` is a type parameter. The type that fills it says how it is sent, and \
     in this version a list that fills it is sent in one piece";
  const NO_STREAM: &str = "only a list, a set or a map comes as a stream";
  const KEEPS: &str = "only a list, a set or a map keeps its source";
  const COPIED: &str = "such a list is copied in one go already";
  const EACH: &str = "each message of such a list is copied in one go already";

  let parameter = || S::parameter("T");
  let maybe = || S::nullable(parameter());
  let items = || S::nullable(S::list(maybe()));
  let rows = |value| S::nullable(S::map(S::text(), value));
  let cases: [(TypeShape, &str, &str, &str); 24] = [
    (maybe(), "@grost(wire: FIXED64)", "wire", PARAMETER),
    (maybe(), "@grost(wire: FIXED256)", "wire", PARAMETER),
    (maybe(), "@grost(list: {})", "list", PARAMETER),
    (maybe(), "@grost(keepSource: true)", "keepSource", PARAMETER),
    (maybe(), "@grost(stream: true)", "stream", STREAMED),
    (maybe(), "@grost(presence: true)", "", ""),
    (parameter(), "@grost(presence: true)", "presence", PARAMETER),
    (items(), "@grost(list: {wire: FIXED64})", "wire", ELEMENT),
    (
      items(),
      "@grost(nullable: {list: {wire: FIXED64}})",
      "wire",
      ELEMENT,
    ),
    (
      items(),
      "@grost(presence: {list: {wire: FIXED64}})",
      "wire",
      ELEMENT,
    ),
    (items(), "@grost(packed: VARINT)", "packed", ELEMENT),
    (items(), "@grost(stream: true)", "", ""),
    (
      rows(maybe()),
      "@grost(map: {value: {packed: VARINT}})",
      "packed",
      ELEMENT,
    ),
    (
      rows(items()),
      "@grost(map: {value: {list: {wire: FIXED64}}})",
      "wire",
      ELEMENT,
    ),
    (
      S::nullable(S::text()),
      "@grost(stream: true)",
      "stream",
      NO_STREAM,
    ),
    (
      S::nullable(S::text()),
      "@grost(keepSource: true)",
      "keepSource",
      KEEPS,
    ),
    (
      S::nullable(S::message()),
      "@grost(keepSource: true)",
      "keepSource",
      KEEPS,
    ),
    (
      S::nullable(S::list(S::nullable(S::number()))),
      "@grost(keepSource: true)",
      "keepSource",
      COPIED,
    ),
    (
      S::list(S::message()),
      "@grost(keepSource: true)",
      "keepSource",
      EACH,
    ),
    (
      S::nullable(S::list(S::text())),
      "@grost(keepSource: true)",
      "",
      "",
    ),
    (
      S::nullable(S::list(S::number())),
      "@grost(list: {packed: VARINT})",
      "",
      "",
    ),
    (
      S::nullable(S::list(S::number())),
      "@grost(wire: FIXED256)",
      "",
      "",
    ),
    (S::nullable(S::other()), "@grost(wire: FIXED64)", "", ""),
    (S::nullable(parameter()), "@grost(nullable: {})", "", ""),
  ];
  for (shape, text, word, expected) in cases {
    let found = refused(shape.clone(), text);
    let expected: Vec<(String, String)> = if word.is_empty() {
      Vec::new()
    } else {
      vec![(word.to_owned(), expected.to_owned())]
    };
    assert_eq!(found, expected, "{text} on {shape:?}");
  }
}

#[test]
fn schema_type_options_have_no_allocator_or_needs() {
  let options = schema_type(ItemKind::Message, "@grost(reserved: [1])");
  assert!(options.allocator().is_none());
  assert!(options.needs().is_empty());
}
