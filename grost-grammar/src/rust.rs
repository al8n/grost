//! From a `syn::DeriveInput` to words, and from refusals back to `syn::Error`.

use proc_macro2::{Delimiter, Group, Span, TokenStream, TokenTree};
use syn::{
  Attribute, Data, DeriveInput, Fields, GenericArgument, Lit, Meta, PathArguments, Type, TypePath,
};

use crate::{
  entry::{Entry, Spanned, Value},
  item::{self, Body, FieldItem, Item, ItemModel, VariantItem, plain},
  layer::TypeShape,
  refusal::{Refusal, RefusalKind},
};

/// How deeply words may nest. A field's type has a few layers.
const MAX_DEPTH: usize = 32;

/// Containers of one element, by the last segment of their path.
const ONE: &[&str] = &[
  "Option", "Presence", "Box", "Rc", "Arc", "Vec", "VecDeque", "SmallVec", "ArrayVec", "BTreeSet",
  "HashSet", "IndexSet",
];
/// Maps, by the last segment of their path.
const TWO: &[&str] = &["BTreeMap", "HashMap", "IndexMap"];

/// Reads a derive's input.
///
/// # Errors
///
/// Every refusal of the input, combined into one error, each at its own token.
pub fn parse(input: &DeriveInput) -> syn::Result<ItemModel<Span>> {
  let mut refusals = Vec::new();
  let item = take_apart(input, &mut refusals);
  let model = item::read(item, &mut refusals);
  let mut errors = refusals
    .iter()
    .map(|refusal| syn::Error::new(*refusal.span(), refusal));
  match errors.next() {
    Some(mut error) => {
      for next in errors {
        error.combine(next);
      }
      Err(error)
    }
    None => Ok(model),
  }
}

fn take_apart(input: &DeriveInput, refusals: &mut Vec<Refusal<Span>>) -> Item {
  let words = words_of(&input.attrs, refusals);
  let params: Vec<String> = input
    .generics
    .type_params()
    .map(|param| param.ident.to_string())
    .collect();
  let lifetimes = input
    .generics
    .lifetimes()
    .map(|param| param.lifetime.span())
    .collect();
  for param in &input.generics.params {
    let attrs = match param {
      syn::GenericParam::Lifetime(param) => &param.attrs,
      syn::GenericParam::Type(param) => &param.attrs,
      syn::GenericParam::Const(param) => &param.attrs,
    };
    misplaced(attrs, refusals);
  }

  let body = match &input.data {
    Data::Struct(data) => match &data.fields {
      Fields::Named(fields) => Body::Named(
        fields
          .named
          .iter()
          .filter_map(|field| {
            let words = words_of(&field.attrs, refusals);
            field.ident.clone().map(|name| FieldItem {
              name,
              words,
              shape: shape(&field.ty, &params),
            })
          })
          .collect(),
      ),
      _ => Body::Unnamed,
    },
    Data::Enum(data) => Body::Variants(
      data
        .variants
        .iter()
        .map(|variant| {
          let words = words_of(&variant.attrs, refusals);
          for field in &variant.fields {
            misplaced(&field.attrs, refusals);
          }
          let first = variant.fields.iter().next();
          VariantItem {
            name: variant.ident.clone(),
            words,
            holds: variant.fields.len(),
            named: matches!(variant.fields, Fields::Named(_)),
            parameter: first
              .filter(|_| variant.fields.len() == 1)
              .and_then(|field| {
                parameter(&field.ty, &params)
                  .map(|name| (name, syn::spanned::Spanned::span(&field.ty)))
              }),
          }
        })
        .collect(),
    ),
    Data::Union(_) => Body::Unnamed,
  };

  Item {
    name: input.ident.clone(),
    lifetimes,
    params,
    words,
    body,
    non_exhaustive: input
      .attrs
      .iter()
      .any(|attr| attr.path().is_ident("non_exhaustive")),
  }
}

/// Refuses `#[grost(..)]` where nothing reads it.
fn misplaced(attrs: &[Attribute], refusals: &mut Vec<Refusal<Span>>) {
  for attr in attrs {
    if attr.path().is_ident("grost") {
      let span = syn::spanned::Spanned::span(attr.path());
      refusals.push(Refusal::new(RefusalKind::MisplacedAttribute, span));
    }
  }
}

/// The words of every `#[grost(..)]` among `attrs`: two attributes say what one says.
fn words_of(attrs: &[Attribute], refusals: &mut Vec<Refusal<Span>>) -> Vec<Entry<Span>> {
  let mut words = Vec::new();
  for attr in attrs {
    if !attr.path().is_ident("grost") {
      continue;
    }
    match &attr.meta {
      Meta::Path(_) => {}
      Meta::List(list) => words.extend(entries(list.tokens.clone(), 0, refusals)),
      Meta::NameValue(_) => {
        let span = syn::spanned::Spanned::span(attr.path());
        refusals.push(Refusal::new(RefusalKind::AttributeForm, span));
      }
    }
  }
  words
}

/// Splits tokens at the commas that are not inside a group, nor, after a `=`, inside the angle
/// brackets of a path. Gives each part, and the comma that ends it.
fn split(tokens: TokenStream) -> Vec<(Vec<TokenTree>, Option<Span>)> {
  let mut parts = Vec::new();
  let mut part = Vec::new();
  let mut angles = 0usize;
  let mut in_value = false;
  let mut after_minus = false;
  for token in tokens {
    let mut minus = false;
    if let TokenTree::Punct(punct) = &token {
      match punct.as_char() {
        ',' if angles == 0 => {
          parts.push((std::mem::take(&mut part), Some(punct.span())));
          in_value = false;
          continue;
        }
        '=' => in_value = true,
        '<' if in_value => angles += 1,
        // The `>` of `->` closes nothing.
        '>' if !after_minus => angles = angles.saturating_sub(1),
        '-' => minus = punct.spacing() == proc_macro2::Spacing::Joint,
        _ => {}
      }
    }
    after_minus = minus;
    part.push(token);
  }
  if !part.is_empty() {
    parts.push((part, None));
  }
  parts
}

/// Puts the content of a group without delimiters in its place: `macro_rules!` wraps what it
/// substitutes in one.
fn flatten(tokens: Vec<TokenTree>) -> Vec<TokenTree> {
  let mut flat = Vec::with_capacity(tokens.len());
  let mut pending: Vec<std::vec::IntoIter<TokenTree>> = vec![tokens.into_iter()];
  while let Some(last) = pending.last_mut() {
    match last.next() {
      Some(TokenTree::Group(group)) if group.delimiter() == Delimiter::None => {
        pending.push(group.stream().into_iter().collect::<Vec<_>>().into_iter());
      }
      Some(token) => flat.push(token),
      None => {
        pending.pop();
      }
    }
  }
  flat
}

/// Reads `word`, `word = value` and `word(..)`, separated by commas. A part that is none of these is
/// refused and left out, and the others are read.
fn entries(
  tokens: TokenStream,
  depth: usize,
  refusals: &mut Vec<Refusal<Span>>,
) -> Vec<Entry<Span>> {
  let mut entries = Vec::new();
  for (part, comma) in split(tokens) {
    let part = flatten(part);
    let mut rest = part.into_iter();
    let ident = match rest.next() {
      Some(TokenTree::Ident(ident)) => ident,
      Some(other) => {
        refusals.push(Refusal::new(RefusalKind::ExpectedWord, other.span()));
        continue;
      }
      None => {
        if let Some(comma) = comma {
          refusals.push(Refusal::new(RefusalKind::ExpectedWord, comma));
        }
        continue;
      }
    };
    let word = Spanned::new(plain(&ident), ident.span());
    let rest: Vec<TokenTree> = rest.collect();
    if let Some(value) = value(&word, &rest, depth, refusals) {
      entries.push(Entry::new(word, value));
    }
  }
  entries
}

/// Reads what follows a word.
fn value(
  word: &Spanned<String, Span>,
  rest: &[TokenTree],
  depth: usize,
  refusals: &mut Vec<Refusal<Span>>,
) -> Option<Value<Span>> {
  match rest {
    [] => Some(Value::Bare),
    [TokenTree::Group(group)] if group.delimiter() == Delimiter::Parenthesis => {
      Some(grouped(word, group, depth, refusals))
    }
    [TokenTree::Punct(punct), after @ ..] if punct.as_char() == '=' => {
      let value = assigned(word.value(), after);
      if value.is_none() {
        let span = after.first().map_or_else(|| punct.span(), TokenTree::span);
        refusals.push(Refusal::new(RefusalKind::ExpectedValue, span));
      }
      value
    }
    [first, ..] => {
      refusals.push(Refusal::new(RefusalKind::UnexpectedToken, first.span()));
      None
    }
  }
}

fn grouped(
  word: &Spanned<String, Span>,
  group: &Group,
  depth: usize,
  refusals: &mut Vec<Refusal<Span>>,
) -> Value<Span> {
  if word.value() == "implementors" {
    let mut paths = Vec::new();
    for (part, _) in split_types(group.stream()) {
      let span = part.first().map_or_else(|| group.span(), TokenTree::span);
      match syn::parse2::<syn::Path>(part.into_iter().collect()) {
        Ok(path) => paths.push(Spanned::new(path, span)),
        Err(_) => refusals.push(Refusal::new(RefusalKind::ExpectedValue, span)),
      }
    }
    return Value::Paths(paths);
  }
  if depth >= MAX_DEPTH {
    refusals.push(Refusal::new(RefusalKind::TooDeep, *word.span()));
    return Value::Group(Vec::new());
  }
  Value::Group(entries(group.stream(), depth + 1, refusals))
}

/// The same as [`split`] for a list of types, in which every `<` opens.
fn split_types(tokens: TokenStream) -> Vec<(Vec<TokenTree>, Option<Span>)> {
  let mut parts = Vec::new();
  let mut part = Vec::new();
  let mut angles = 0usize;
  for token in tokens {
    if let TokenTree::Punct(punct) = &token {
      match punct.as_char() {
        ',' if angles == 0 => {
          parts.push((std::mem::take(&mut part), Some(punct.span())));
          continue;
        }
        '<' => angles += 1,
        '>' => angles = angles.saturating_sub(1),
        _ => {}
      }
    }
    part.push(token);
  }
  if !part.is_empty() {
    parts.push((part, None));
  }
  parts
}

/// Reads what follows `word =`.
fn assigned(word: &str, tokens: &[TokenTree]) -> Option<Value<Span>> {
  match tokens {
    [TokenTree::Punct(minus), TokenTree::Literal(literal)] if minus.as_char() == '-' => {
      let Value::Integer(number) = literal_value(literal.clone())? else {
        return None;
      };
      let span = minus.span().join(literal.span()).unwrap_or(literal.span());
      Some(Value::Integer(Spanned::new(
        number.value().saturating_neg(),
        span,
      )))
    }
    [TokenTree::Literal(literal)] => literal_value(literal.clone()),
    [] => None,
    [TokenTree::Ident(ident)] if word != "as" && word != "crate" => {
      Some(Value::Word(Spanned::new(plain(ident), ident.span())))
    }
    [first, ..] => {
      let path = syn::parse2::<syn::Path>(tokens.iter().cloned().collect()).ok()?;
      Some(Value::Path(Spanned::new(path, first.span())))
    }
  }
}

fn literal_value(literal: proc_macro2::Literal) -> Option<Value<Span>> {
  let span = literal.span();
  match syn::parse2::<Lit>(TokenTree::Literal(literal).into()).ok()? {
    Lit::Int(number) => {
      let value = number.base10_parse::<i128>().unwrap_or_else(|_| {
        // Too large for any word, on whichever side of zero.
        if number.base10_digits().starts_with('-') {
          i128::MIN
        } else {
          i128::MAX
        }
      });
      Some(Value::Integer(Spanned::new(value, span)))
    }
    Lit::Str(text) => Some(Value::Text(Spanned::new(text.value(), span))),
    _ => None,
  }
}

/// The type parameter that `ty` names: `T`, `T::NonNull` or `<T as ..>::NonNull`.
fn parameter(ty: &Type, params: &[String]) -> Option<String> {
  match ty {
    Type::Paren(inner) => parameter(&inner.elem, params),
    Type::Group(inner) => parameter(&inner.elem, params),
    Type::Path(TypePath {
      qself: Some(qself),
      path,
      ..
    }) => {
      let projected = path
        .segments
        .last()
        .is_some_and(|last| last.ident == "NonNull");
      if projected {
        parameter(&qself.ty, params)
      } else {
        None
      }
    }
    Type::Path(TypePath {
      qself: None, path, ..
    }) if path.leading_colon.is_none() => {
      let mut segments = path.segments.iter();
      let first = segments.next()?;
      let named = params.contains(&first.ident.to_string()) && first.arguments.is_none();
      let whole = match segments.next() {
        None => true,
        Some(next) => next.ident == "NonNull" && segments.next().is_none(),
      };
      (named && whole).then(|| plain(&first.ident))
    }
    _ => None,
  }
}

/// As much of `ty` as the rules about type parameters ask for.
fn shape(ty: &Type, params: &[String]) -> TypeShape {
  if let Some(name) = parameter(ty, params) {
    return TypeShape::Parameter(name);
  }
  match ty {
    Type::Paren(inner) => shape(&inner.elem, params),
    Type::Group(inner) => shape(&inner.elem, params),
    Type::Array(array) => TypeShape::One(None, Box::new(shape(&array.elem, params))),
    Type::Slice(slice) => TypeShape::One(None, Box::new(shape(&slice.elem, params))),
    Type::Path(TypePath {
      qself: None, path, ..
    }) => path.segments.last().map_or(TypeShape::Other, |last| {
      container(&plain(&last.ident), &last.arguments, params)
    }),
    _ => TypeShape::Other,
  }
}

fn container(name: &str, arguments: &PathArguments, params: &[String]) -> TypeShape {
  let PathArguments::AngleBracketed(arguments) = arguments else {
    return TypeShape::Other;
  };
  // Lifetimes and constants are not counted.
  let mut types = arguments.args.iter().filter_map(|argument| match argument {
    GenericArgument::Type(ty) => Some(ty),
    _ => None,
  });
  let Some(first) = types.next() else {
    return TypeShape::Other;
  };
  if ONE.contains(&name) {
    // `SmallVec<[T; 4]>` is a list of `T`.
    let element = match first {
      Type::Array(array) if matches!(name, "SmallVec" | "ArrayVec") => &*array.elem,
      _ => first,
    };
    TypeShape::One(Some(name.to_owned()), Box::new(shape(element, params)))
  } else if TWO.contains(&name)
    && let Some(second) = types.next()
  {
    let pair = (shape(first, params), shape(second, params));
    TypeShape::Two(Some(name.to_owned()), Box::new(pair))
  } else {
    TypeShape::Other
  }
}
