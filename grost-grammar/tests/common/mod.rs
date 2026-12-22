//! What the test files share.

// Each file is a crate of its own, and uses a part of this.
#![allow(dead_code)]

use grost_grammar::{FieldModel, Inside, ItemModel, KeptField, Layer, parse};
use proc_macro2::{Group, Span, TokenStream, TokenTree};
use quote::ToTokens;
use syn::DeriveInput;

/// Every stream that is `stream` with one token left out, at any depth.
fn omissions(stream: &TokenStream) -> Vec<TokenStream> {
  let tokens: Vec<TokenTree> = stream.clone().into_iter().collect();
  let mut all = Vec::new();
  for (index, token) in tokens.iter().enumerate() {
    let mut without = tokens.clone();
    without.remove(index);
    all.push(without.into_iter().collect());
    if let TokenTree::Group(group) = token {
      for inner in omissions(&group.stream()) {
        let mut changed = tokens.clone();
        changed[index] = TokenTree::Group(Group::new(group.delimiter(), inner));
        all.push(changed.into_iter().collect());
      }
    }
  }
  all
}

/// Parses `src` with each of its tokens left out in turn. A result may be an error, and never a
/// panic.
fn never_panics(src: &str) {
  let tokens: TokenStream = syn::parse_str(src).expect("tokens");
  for variant in omissions(&tokens) {
    if let Ok(input) = syn::parse2::<DeriveInput>(variant) {
      let _ = parse(&input);
    }
  }
}

pub fn parse_src(src: &str) -> syn::Result<ItemModel<Span>> {
  never_panics(src);
  let input: DeriveInput = syn::parse_str(src).unwrap_or_else(|error| panic!("{src}: {error}"));
  parse(&input)
}

pub fn model(src: &str) -> ItemModel<Span> {
  parse_src(src).unwrap_or_else(|error| panic!("{src}: {error}"))
}

/// A source without its `«` and `»`, and the columns that each pair enclosed.
fn unmark(marked: &str) -> (String, Vec<(usize, usize)>) {
  let mut src = String::new();
  let mut marks = Vec::new();
  let (mut column, mut start) = (0, 0);
  for c in marked.chars() {
    match c {
      '«' => start = column,
      '»' => marks.push((start, column)),
      _ => {
        src.push(c);
        column += 1;
      }
    }
  }
  (src, marks)
}

/// The refusals of a source of one line stand at its marks, with these texts, both in the order of
/// the source.
#[track_caller]
pub fn check(marked: &str, texts: &[&str]) {
  let (src, marks) = unmark(marked);
  assert_eq!(marks.len(), texts.len(), "one text for each mark: {marked}");
  let error = match parse_src(&src) {
    Ok(_) => panic!("accepted: {marked}"),
    Err(error) => error,
  };
  let mut found: Vec<((usize, usize), String)> = error
    .into_iter()
    .map(|error| {
      let (start, end) = (error.span().start(), error.span().end());
      assert_eq!((start.line, end.line), (1, 1), "{marked}");
      ((start.column, end.column), error.to_string())
    })
    .collect();
  found.sort();
  let expected: Vec<((usize, usize), String)> = marks
    .into_iter()
    .zip(texts.iter().map(|text| (*text).to_owned()))
    .collect();
  assert_eq!(found, expected, "{marked}");
}

/// The layers as one line: `list(_+packed)`, where `_` is a layer of which no word says what it is.
pub fn layer<S>(layer: &Layer<S>) -> String {
  let mut text = match layer.inside() {
    Inside::Open => "_".to_owned(),
    Inside::Leaf(leaf) => leaf.value().written().to_owned(),
    Inside::Nullable(inner) => format!("nullable({})", self::layer(inner)),
    Inside::List(inner) => format!("list({})", self::layer(inner)),
    Inside::Set(inner) => format!("set({})", self::layer(inner)),
    Inside::Map(pair) => format!(
      "map({}, {})",
      self::layer(pair.key()),
      self::layer(pair.value())
    ),
  };
  let options = layer.options();
  if let Some(wire) = options.wire() {
    text.push_str(&format!("+{:?}", wire.value()));
  }
  if options.packed().is_some() {
    text.push_str("+packed");
  }
  if let Some(proxy) = options.proxy() {
    text.push_str(&format!("+as={}", proxy.value().to_token_stream()));
  }
  text
}

/// The layers of a kept field and the words that stand beside them, without the tag.
pub fn kept<S>(field: &KeptField<S>) -> String {
  let mut text = layer(field.layer());
  if field.stream().is_some() {
    text.push_str(" stream");
  }
  if field.presence().is_some() {
    text.push_str(" presence");
  }
  if !field.json().is_empty() {
    let words: Vec<&str> = field
      .json()
      .iter()
      .map(|entry| entry.word().value().as_str())
      .collect();
    text.push_str(&format!(" json[{}]", words.join(",")));
  }
  text
}

/// A field as one line, with its tag, or `-` for none.
pub fn field<S>(field: &FieldModel<S>) -> String {
  match field {
    FieldModel::Skipped(_) => "skip".to_owned(),
    FieldModel::Kept(field) => {
      let tag = field
        .tag()
        .map_or_else(|| "-".to_owned(), |tag| tag.value().to_string());
      format!("{tag} {}", kept(field))
    }
  }
}

/// The first field of the message that `src` is.
pub fn first_field(src: &str) -> String {
  match model(src) {
    ItemModel::Message(message) => field(&message.fields()[0].1),
    other => panic!("not a message: {other:?}"),
  }
}
