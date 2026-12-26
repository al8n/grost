//! From a `syn::DeriveInput` to words, and from refusals back to `syn::Error`.

use proc_macro2::{Delimiter, Group, Span, TokenStream, TokenTree};
use syn::{
  Attribute, Data, DeriveInput, Fields, GenericArgument, Ident, Lifetime, Lit, MacroDelimiter,
  Meta, PathArguments, Type, TypePath, TypeReference,
};

use crate::{
  entry::{Entry, MAX_DEPTH, Spanned, Value},
  item::{self, Body, FieldItem, Item, ItemModel, VariantItem, plain},
  layer::{Inside, Layer, LeafWord, Shape, TypeShape},
  refusal::{Refusal, RefusalKind},
};

/// Containers of one element, by the last segment of their path.
const ONE: &[&str] = &[
  "Option", "Presence", "Box", "Rc", "Arc", "Vec", "VecDeque", "SmallVec", "ArrayVec", "BTreeSet",
  "HashSet", "IndexSet",
];
/// Maps, by the last segment of their path.
const TWO: &[&str] = &["BTreeMap", "HashMap", "IndexMap"];

/// The primitive types of a number, and `bool` and `char` with them.
const NUMBERS: &[&str] = &[
  "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128", "isize", "f32",
  "f64", "bool", "char",
];

/// Reads a derive's input.
///
/// # Errors
///
/// Every refusal of the input, combined into one error, each at its own token.
pub fn parse(input: &DeriveInput) -> syn::Result<ItemModel> {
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
    .map(|param| plain(&param.ident))
    .collect();
  let lifetimes = input
    .generics
    .lifetimes()
    .map(|param| param.lifetime.clone())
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
              shape: TypeShape(shape(&field.ty, &params)),
              ty: field.ty.clone(),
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
            types: variant
              .fields
              .iter()
              .map(|field| field.ty.clone())
              .collect(),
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
      Meta::List(list) if matches!(list.delimiter, MacroDelimiter::Paren(_)) => {
        words.extend(entries(list.tokens.clone(), 0, refusals));
      }
      _ => {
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
      let value = assigned(word.value(), depth, after);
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
  // Inside `json(..)` these two are words like any other, and are kept as they were written.
  if depth == 0 && word.value() == "reserved" {
    return Value::Integers(integers(group.stream()).unwrap_or_default());
  }
  // `allocator` never takes a parenthesized group; leaving it empty keeps one error at `allocator`.
  if depth == 0 && word.value() == "allocator" {
    return Value::Group(Vec::new());
  }
  if depth == 0 && matches!(word.value().as_str(), "implementors" | "needs") {
    let before = refusals.len();
    let mut paths = Vec::new();
    for (part, _) in split_types(group.stream()) {
      let span = part.first().map_or_else(|| group.span(), TokenTree::span);
      match syn::parse2::<syn::Path>(part.into_iter().collect()) {
        Ok(path) => paths.push(Spanned::new(path, span)),
        Err(_) => refusals.push(Refusal::new(RefusalKind::ExpectedValue, span)),
      }
    }
    // A list with no type in it is refused as `implementors()` or `needs()` is, and once.
    if paths.is_empty() {
      refusals.truncate(before);
    }
    return Value::Paths(paths);
  }
  if depth >= MAX_DEPTH {
    refusals.push(Refusal::new(RefusalKind::TooDeep, *word.span()));
    return Value::Group(Vec::new());
  }
  let before = refusals.len();
  let words = entries(group.stream(), depth + 1, refusals);
  // The same for `json(..)` with no word in it.
  if depth == 0 && word.value() == "json" && words.is_empty() {
    refusals.truncate(before);
  }
  Value::Group(words)
}

/// The numbers of a list, or `None` if something in it is no number.
fn integers(tokens: TokenStream) -> Option<Vec<Spanned<i128, Span>>> {
  split(tokens)
    .into_iter()
    .map(|(part, _)| match assigned("reserved", 0, &flatten(part)) {
      Some(Value::Integer(number)) => Some(number),
      _ => None,
    })
    .collect()
}

/// The same as [`split`] for a list of types, in which every `<` opens.
fn split_types(tokens: TokenStream) -> Vec<(Vec<TokenTree>, Option<Span>)> {
  let mut parts = Vec::new();
  let mut part = Vec::new();
  let mut angles = 0usize;
  let mut after_minus = false;
  for token in tokens {
    let mut minus = false;
    if let TokenTree::Punct(punct) = &token {
      match punct.as_char() {
        ',' if angles == 0 => {
          parts.push((std::mem::take(&mut part), Some(punct.span())));
          after_minus = false;
          continue;
        }
        '<' => angles += 1,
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

/// Reads what follows `word =`.
fn assigned(word: &str, depth: usize, tokens: &[TokenTree]) -> Option<Value<Span>> {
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
    [TokenTree::Ident(ident)]
      if !matches!(word, "as" | "crate" | "default") && !(depth == 0 && word == "allocator") =>
    {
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
        .is_some_and(|last| plain(&last.ident) == "NonNull");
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
      let named = params.contains(&plain(&first.ident)) && first.arguments.is_none();
      let whole = match segments.next() {
        None => true,
        Some(next) => plain(&next.ident) == "NonNull" && segments.next().is_none(),
      };
      (named && whole).then(|| plain(&first.ident))
    }
    _ => None,
  }
}

/// As much of `ty` as the rules about type parameters ask for.
fn shape(ty: &Type, params: &[String]) -> Shape {
  if let Some(name) = parameter(ty, params) {
    return Shape::Parameter(name);
  }
  match ty {
    Type::Paren(inner) => shape(&inner.elem, params),
    Type::Group(inner) => shape(&inner.elem, params),
    Type::Reference(reference) => Shape::Pointer(None, Box::new(shape(&reference.elem, params))),
    Type::Array(array) => Shape::List(None, Box::new(shape(&array.elem, params))),
    Type::Slice(slice) => Shape::List(None, Box::new(shape(&slice.elem, params))),
    Type::Path(TypePath {
      qself: None, path, ..
    }) => path.segments.last().map_or(Shape::Other, |last| {
      match (plain(&last.ident).as_str(), cow_lifetime(&last.arguments)) {
        ("Cow", Some(lifetime)) => {
          let held = type_arguments(&last.arguments)
            .first()
            .map_or(Shape::Other, |ty| shape(ty, params));
          Shape::Cow(lifetime.ident == "static", Box::new(held))
        }
        ("String", _) if last.arguments.is_none() => Shape::Text,
        (name, _) => match primitive_name(path).as_deref() {
          Some("str") => Shape::Text,
          Some(primitive) if NUMBERS.contains(&primitive) => Shape::Number,
          _ => container(name, &last.arguments, params),
        },
      }
    }),
    _ => Shape::Other,
  }
}

fn container(name: &str, arguments: &PathArguments, params: &[String]) -> Shape {
  let PathArguments::AngleBracketed(arguments) = arguments else {
    return Shape::Other;
  };
  // Lifetimes and constants are not counted.
  let mut types = arguments.args.iter().filter_map(|argument| match argument {
    GenericArgument::Type(ty) => Some(ty),
    _ => None,
  });
  let Some(first) = types.next() else {
    return Shape::Other;
  };
  if ONE.contains(&name) {
    // `SmallVec<[T; 4]>` is a list of `T`.
    let element = match first {
      Type::Array(array) if matches!(name, "SmallVec" | "ArrayVec") => &*array.elem,
      _ => first,
    };
    let element = Box::new(shape(element, params));
    let name = Some(name.to_owned());
    match name.as_deref() {
      Some("Option" | "Presence") => Shape::Null(name, element),
      Some("Box" | "Rc" | "Arc") => Shape::Pointer(name, element),
      _ => Shape::List(name, element),
    }
  } else if TWO.contains(&name)
    && let Some(second) = types.next()
  {
    let pair = (shape(first, params), shape(second, params));
    Shape::Map(Some(name.to_owned()), Box::new(pair))
  } else {
    Shape::Other
  }
}

/// The first lifetime among the arguments of a path's segment.
fn cow_lifetime(arguments: &PathArguments) -> Option<&Lifetime> {
  let PathArguments::AngleBracketed(arguments) = arguments else {
    return None;
  };
  arguments.args.iter().find_map(|argument| match argument {
    GenericArgument::Lifetime(lifetime) => Some(lifetime),
    _ => None,
  })
}

/// The types among the arguments of a path's segment.
fn type_arguments(arguments: &PathArguments) -> Vec<&Type> {
  let PathArguments::AngleBracketed(arguments) = arguments else {
    return Vec::new();
  };
  arguments
    .args
    .iter()
    .filter_map(|argument| match argument {
      GenericArgument::Type(ty) => Some(ty),
      GenericArgument::AssocType(binding) => Some(&binding.ty),
      _ => None,
    })
    .collect()
}

/// The layer that stands for the type at `index` among the types of a container: what a layer
/// holds, or a map's key and value.
fn held<S>(layer: Option<&Layer<S>>, index: usize) -> Option<&Layer<S>> {
  match (layer?.inside(), index) {
    (Inside::Nullable(inner) | Inside::List(inner) | Inside::Set(inner), 0) => Some(inner),
    (Inside::Map(pair), 0) => Some(pair.key()),
    (Inside::Map(pair), 1) => Some(pair.value()),
    _ => None,
  }
}

/// Where the walk is.
struct Walk<'l, S> {
  layer: Option<&'l Layer<S>>,
  /// Whether an input could lend a reference that stands here. It cannot inside a type that grost
  /// does not know: nothing in the tokens says whether that type can be read by borrowing.
  lends: bool,
  /// Whether `borrow` stands for a `Cow` here.
  borrow: bool,
}

// A derived impl would ask `S` to be `Copy`.
impl<S> Clone for Walk<'_, S> {
  fn clone(&self) -> Self {
    *self
  }
}

impl<S> Copy for Walk<'_, S> {}

/// What an item borrows, gathered field by field.
pub(crate) struct Lending<'n> {
  name: &'n str,
  declared: &'n [Lifetime],
  /// Which of the declared lifetimes an input has to outlive.
  lent: Vec<bool>,
  /// The first thing that no input can lend.
  unreadable: Option<Span>,
  /// The first such thing in the field that is being looked at.
  found: Option<Span>,
}

impl<'n> Lending<'n> {
  pub(crate) fn new(name: &'n str, declared: &'n [Lifetime]) -> Self {
    Self {
      name,
      declared,
      lent: vec![false; declared.len()],
      unreadable: None,
      found: None,
    }
  }

  pub(crate) const fn name(&self) -> &'n str {
    self.name
  }

  pub(crate) const fn unreadable(&self) -> Option<Span> {
    self.unreadable
  }

  /// The lifetimes that an input has to outlive, without their `'`.
  pub(crate) fn lent(&self) -> Vec<Ident> {
    self
      .declared
      .iter()
      .zip(&self.lent)
      .filter(|(_, lent)| **lent)
      .map(|(lifetime, _)| lifetime.ident.clone())
      .collect()
  }

  /// Looks at one field, whose words say `layer`. In a type without a lifetime parameter, gives the
  /// first place where the field borrows, to be refused.
  pub(crate) fn look<S>(
    &mut self,
    ty: &Type,
    layer: Option<&Layer<S>>,
    borrow: bool,
  ) -> Option<Span> {
    self.found = None;
    let at = Walk {
      layer,
      lends: true,
      borrow,
    };
    self.walk(ty, at);
    let found = self.found?;
    if self.declared.is_empty() {
      return Some(found);
    }
    self.unreadable.get_or_insert(found);
    None
  }

  fn refuse(&mut self, span: Span) {
    self.found.get_or_insert(span);
  }

  /// The declared lifetime that `lifetime` is.
  fn index(&self, lifetime: &Lifetime) -> Option<usize> {
    self
      .declared
      .iter()
      .position(|declared| declared.ident == lifetime.ident)
  }

  fn lend(&mut self, lifetime: &Lifetime) {
    if let Some(index) = self.index(lifetime) {
      self.lent[index] = true;
    }
  }

  fn walk<S>(&mut self, ty: &Type, at: Walk<'_, S>) {
    let under_nothing = Walk {
      layer: None,
      borrow: false,
      ..at
    };
    match ty {
      Type::Paren(inner) => self.walk(&inner.elem, at),
      Type::Group(inner) => self.walk(&inner.elem, at),
      Type::Reference(reference) => self.reference(reference, at),
      Type::Array(array) => self.walk(
        &array.elem,
        Walk {
          layer: held(at.layer, 0),
          borrow: false,
          ..at
        },
      ),
      Type::Slice(slice) => self.walk(
        &slice.elem,
        Walk {
          layer: held(at.layer, 0),
          borrow: false,
          ..at
        },
      ),
      Type::Tuple(tuple) => {
        for element in &tuple.elems {
          self.walk(element, under_nothing);
        }
      }
      Type::Path(path) => self.path(path, at),
      _ => {}
    }
  }

  fn reference<S>(&mut self, reference: &TypeReference, at: Walk<'_, S>) {
    let referent = &*reference.elem;
    let bytes = at.layer.is_some_and(
      |layer| matches!(layer.inside(), Inside::Leaf(leaf) if *leaf.value() == LeafWord::Bytes),
    );
    let lendable = is_name(referent, "str")
      || bytes && matches!(referent, Type::Slice(slice) if is_name(&slice.elem, "u8"));
    let index = reference
      .lifetime
      .as_ref()
      .and_then(|lifetime| self.index(lifetime));
    match index {
      Some(index) if at.lends && lendable && reference.mutability.is_none() => {
        self.lent[index] = true;
      }
      _ => self.refuse(reference.and_token.spans[0]),
    }
  }

  /// A lifetime that stands as an argument of a type. `'static` can be lent by no input.
  fn argument(&mut self, lifetime: &Lifetime) {
    if lifetime.ident == "static" {
      self.refuse(lifetime.span());
    } else {
      self.lend(lifetime);
    }
  }

  fn path<S>(&mut self, path: &TypePath, at: Walk<'_, S>) {
    let Some(last) = path.path.segments.last() else {
      return;
    };
    let name = plain(&last.ident);
    let types = type_arguments(&last.arguments);
    let known = path.qself.is_none();

    if known
      && name == "Cow"
      && let Some(lifetime) = cow_lifetime(&last.arguments)
    {
      if at.borrow {
        self.lend(lifetime);
      }
      for ty in types {
        self.walk(
          ty,
          Walk {
            layer: None,
            borrow: false,
            ..at
          },
        );
      }
      return;
    }

    let pointer = known && matches!(name.as_str(), "Box" | "Rc" | "Arc" | "Presence");
    let container =
      known && !types.is_empty() && (ONE.contains(&name.as_str()) || TWO.contains(&name.as_str()));
    if pointer || container {
      self.lifetimes_of(&last.arguments);
      for (index, ty) in types.into_iter().enumerate() {
        let layer = if pointer && index == 0 {
          at.layer
        } else if pointer {
          None
        } else {
          held(at.layer, index)
        };
        // `SmallVec<[T; 4]>` is a list of `T`.
        let ty = match ty {
          Type::Array(array) if index == 0 && matches!(name.as_str(), "SmallVec" | "ArrayVec") => {
            &*array.elem
          }
          _ => ty,
        };
        let borrow = at.borrow && (pointer || name == "Option");
        self.walk(
          ty,
          Walk {
            layer,
            borrow,
            ..at
          },
        );
      }
      return;
    }

    let unknown: Walk<'_, S> = Walk {
      layer: None,
      lends: false,
      borrow: false,
    };
    if let Some(qself) = &path.qself {
      self.walk(&qself.ty, unknown);
    }
    for segment in &path.path.segments {
      self.lifetimes_of(&segment.arguments);
      for ty in type_arguments(&segment.arguments) {
        self.walk(ty, unknown);
      }
    }
  }

  fn lifetimes_of(&mut self, arguments: &PathArguments) {
    let PathArguments::AngleBracketed(arguments) = arguments else {
      return;
    };
    for argument in &arguments.args {
      if let GenericArgument::Lifetime(lifetime) = argument {
        self.argument(lifetime);
      }
    }
  }
}

/// Whether `ty` is the single name `name`.
fn is_name(ty: &Type, name: &str) -> bool {
  match ty {
    Type::Paren(inner) => is_name(&inner.elem, name),
    Type::Group(inner) => is_name(&inner.elem, name),
    Type::Path(TypePath {
      qself: None, path, ..
    }) => primitive_name(path).as_deref() == Some(name),
    _ => false,
  }
}

/// The name that `path` gives, without arguments: a single name, or a primitive under its full name,
/// `core::primitive::u32` or `std::primitive::u32`, which generated code writes.
pub(crate) fn primitive_name(path: &syn::Path) -> Option<String> {
  let segments: Vec<&syn::PathSegment> = path.segments.iter().collect();
  let last = match segments.as_slice() {
    [only] if path.leading_colon.is_none() => *only,
    [root, module, last]
      if (root.ident == "core" || root.ident == "std")
        && module.ident == "primitive"
        && root.arguments.is_none()
        && module.arguments.is_none() =>
    {
      *last
    }
    _ => return None,
  };
  last.arguments.is_none().then(|| plain(&last.ident))
}

/// Whether `ty` names the type parameter `param` anywhere inside its tokens.
pub(crate) fn mentions_param(ty: &Type, param: &Ident) -> bool {
  match ty {
    Type::Array(array) => {
      mentions_param(&array.elem, param) || expr_mentions_param(&array.len, param)
    }
    Type::FnPtr(fn_ptr) => {
      fn_ptr
        .inputs
        .iter()
        .any(|arg| mentions_param(&arg.ty, param))
        || return_mentions_param(&fn_ptr.output, param)
    }
    Type::Group(group) => mentions_param(&group.elem, param),
    Type::ImplTrait(impl_trait) => impl_trait
      .bounds
      .iter()
      .any(|bound| bound_mentions_param(bound, param)),
    Type::Macro(mac) => tokens_mention_param(mac.mac.tokens.clone(), param),
    Type::Paren(paren) => mentions_param(&paren.elem, param),
    Type::Path(TypePath { qself, path, .. }) => {
      if qself
        .as_ref()
        .is_some_and(|qself| mentions_param(&qself.ty, param))
      {
        return true;
      }
      if qself.is_none()
        && path.leading_colon.is_none()
        && path
          .segments
          .first()
          .is_some_and(|first| plain(&first.ident) == plain(param) && first.arguments.is_none())
      {
        return true;
      }
      path
        .segments
        .iter()
        .any(|segment| args_mention_param(&segment.arguments, param))
    }
    Type::Ptr(ptr) => mentions_param(&ptr.elem, param),
    Type::Reference(reference) => mentions_param(&reference.elem, param),
    Type::Slice(slice) => mentions_param(&slice.elem, param),
    Type::TraitObject(object) => object
      .bounds
      .iter()
      .any(|bound| bound_mentions_param(bound, param)),
    Type::Tuple(tuple) => tuple.elems.iter().any(|elem| mentions_param(elem, param)),
    Type::Verbatim(tokens) => tokens_mention_param(tokens.clone(), param),
    _ => false,
  }
}

fn return_mentions_param(output: &syn::ReturnType, param: &Ident) -> bool {
  match output {
    syn::ReturnType::Default => false,
    syn::ReturnType::Type(_, out) => mentions_param(out, param),
  }
}

fn angle_args_mention_param(args: &syn::AngleBracketedGenericArguments, param: &Ident) -> bool {
  args.args.iter().any(|arg| match arg {
    GenericArgument::Type(ty) => mentions_param(ty, param),
    GenericArgument::Const(expr) => expr_mentions_param(expr, param),
    GenericArgument::AssocType(assoc) => {
      mentions_param(&assoc.ty, param)
        || assoc
          .generics
          .as_ref()
          .is_some_and(|generics| angle_args_mention_param(generics, param))
    }
    GenericArgument::AssocConst(assoc) => {
      assoc
        .generics
        .as_ref()
        .is_some_and(|generics| angle_args_mention_param(generics, param))
        || expr_mentions_param(&assoc.value, param)
    }
    GenericArgument::Constraint(constraint) => {
      constraint
        .bounds
        .iter()
        .any(|bound| bound_mentions_param(bound, param))
        || constraint
          .generics
          .as_ref()
          .is_some_and(|generics| angle_args_mention_param(generics, param))
    }
    _ => false,
  })
}

fn args_mention_param(arguments: &PathArguments, param: &Ident) -> bool {
  match arguments {
    PathArguments::None => false,
    PathArguments::AngleBracketed(args) => angle_args_mention_param(args, param),
    PathArguments::Parenthesized(args) => {
      args.inputs.iter().any(|arg| mentions_param(&arg.ty, param))
        || return_mentions_param(&args.output, param)
    }
  }
}

fn bound_mentions_param(bound: &syn::TypeParamBound, param: &Ident) -> bool {
  match bound {
    syn::TypeParamBound::Trait(trait_bound) => trait_bound
      .path
      .segments
      .iter()
      .any(|segment| args_mention_param(&segment.arguments, param)),
    syn::TypeParamBound::Verbatim(tokens) => tokens_mention_param(tokens.clone(), param),
    _ => false,
  }
}

/// Whether an expression path names `param` as a type (via `qself`, `param::...`, or generic args).
fn expr_path_mentions_param(qself: Option<&syn::QSelf>, path: &syn::Path, param: &Ident) -> bool {
  if qself.is_some_and(|qself| mentions_param(&qself.ty, param)) {
    return true;
  }
  if qself.is_none()
    && path.leading_colon.is_none()
    && path.segments.len() >= 2
    && path
      .segments
      .first()
      .is_some_and(|first| plain(&first.ident) == plain(param) && first.arguments.is_none())
  {
    return true;
  }
  path
    .segments
    .iter()
    .any(|segment| args_mention_param(&segment.arguments, param))
}

fn block_mentions_param(block: &syn::Block, param: &Ident) -> bool {
  block.stmts.iter().any(|stmt| match stmt {
    syn::Stmt::Local(local) => {
      pat_mentions_param(&local.pat, param)
        || local.init.as_ref().is_some_and(|init| {
          expr_mentions_param(&init.expr, param)
            || init
              .diverge
              .as_ref()
              .is_some_and(|(_, diverge)| expr_mentions_param(diverge, param))
        })
    }
    syn::Stmt::Expr(expr, _) => expr_mentions_param(expr, param),
    syn::Stmt::Macro(mac) => tokens_mention_param(mac.mac.tokens.clone(), param),
    syn::Stmt::Item(_) => false,
  })
}

fn pat_mentions_param(pat: &syn::Pat, param: &Ident) -> bool {
  match pat {
    syn::Pat::Const(pat) => block_mentions_param(&pat.block, param),
    syn::Pat::Guard(pat) => {
      pat_mentions_param(&pat.pat, param) || expr_mentions_param(&pat.guard, param)
    }
    syn::Pat::Ident(pat) => pat
      .subpat
      .as_ref()
      .is_some_and(|(_, sub)| pat_mentions_param(sub, param)),
    syn::Pat::Macro(mac) => tokens_mention_param(mac.mac.tokens.clone(), param),
    syn::Pat::Or(pat) => pat.cases.iter().any(|case| pat_mentions_param(case, param)),
    syn::Pat::Paren(pat) => pat_mentions_param(&pat.pat, param),
    syn::Pat::Path(pat) => expr_path_mentions_param(pat.qself.as_ref(), &pat.path, param),
    syn::Pat::Range(pat) => {
      pat
        .start
        .as_deref()
        .is_some_and(|start| expr_mentions_param(start, param))
        || pat
          .end
          .as_deref()
          .is_some_and(|end| expr_mentions_param(end, param))
    }
    syn::Pat::Reference(pat) => pat_mentions_param(&pat.pat, param),
    syn::Pat::Slice(pat) => pat.elems.iter().any(|elem| pat_mentions_param(elem, param)),
    syn::Pat::Struct(pat) => {
      expr_path_mentions_param(pat.qself.as_ref(), &pat.path, param)
        || pat
          .fields
          .iter()
          .any(|field| pat_mentions_param(&field.pat, param))
    }
    syn::Pat::Tuple(pat) => pat.elems.iter().any(|elem| pat_mentions_param(elem, param)),
    syn::Pat::TupleStruct(pat) => {
      expr_path_mentions_param(pat.qself.as_ref(), &pat.path, param)
        || pat.elems.iter().any(|elem| pat_mentions_param(elem, param))
    }
    syn::Pat::Type(pat) => pat_mentions_param(&pat.pat, param) || mentions_param(&pat.ty, param),
    syn::Pat::Verbatim(tokens) => tokens_mention_param(tokens.clone(), param),
    _ => false,
  }
}

/// Whether a const expression structurally references type parameter `param`, ignoring field and
/// method names.
fn expr_mentions_param(expr: &syn::Expr, param: &Ident) -> bool {
  match expr {
    syn::Expr::Array(expr) => expr
      .elems
      .iter()
      .any(|elem| expr_mentions_param(elem, param)),
    syn::Expr::Assign(expr) => {
      expr_mentions_param(&expr.left, param) || expr_mentions_param(&expr.right, param)
    }
    syn::Expr::Async(expr) => block_mentions_param(&expr.block, param),
    syn::Expr::Await(expr) => expr_mentions_param(&expr.base, param),
    syn::Expr::Binary(expr) => {
      expr_mentions_param(&expr.left, param) || expr_mentions_param(&expr.right, param)
    }
    syn::Expr::Block(expr) => block_mentions_param(&expr.block, param),
    syn::Expr::Break(expr) => expr
      .expr
      .as_deref()
      .is_some_and(|inner| expr_mentions_param(inner, param)),
    syn::Expr::Call(expr) => {
      expr_mentions_param(&expr.func, param)
        || expr.args.iter().any(|arg| expr_mentions_param(arg, param))
    }
    syn::Expr::Cast(expr) => {
      expr_mentions_param(&expr.expr, param) || mentions_param(&expr.ty, param)
    }
    syn::Expr::Closure(expr) => {
      expr.inputs.iter().any(|pat| pat_mentions_param(pat, param))
        || return_mentions_param(&expr.output, param)
        || expr_mentions_param(&expr.body, param)
    }
    syn::Expr::Const(expr) => block_mentions_param(&expr.block, param),
    syn::Expr::Field(expr) => expr_mentions_param(&expr.base, param),
    syn::Expr::ForLoop(expr) => {
      pat_mentions_param(&expr.pat, param)
        || expr_mentions_param(&expr.expr, param)
        || block_mentions_param(&expr.body, param)
    }
    syn::Expr::Group(expr) => expr_mentions_param(&expr.expr, param),
    syn::Expr::If(expr) => {
      expr_mentions_param(&expr.cond, param)
        || block_mentions_param(&expr.then_branch, param)
        || expr
          .else_branch
          .as_ref()
          .is_some_and(|(_, branch)| expr_mentions_param(branch, param))
    }
    syn::Expr::Index(expr) => {
      expr_mentions_param(&expr.expr, param) || expr_mentions_param(&expr.index, param)
    }
    syn::Expr::Let(expr) => {
      pat_mentions_param(&expr.pat, param) || expr_mentions_param(&expr.expr, param)
    }
    syn::Expr::Loop(expr) => block_mentions_param(&expr.body, param),
    syn::Expr::Macro(mac) => tokens_mention_param(mac.mac.tokens.clone(), param),
    syn::Expr::Match(expr) => {
      expr_mentions_param(&expr.expr, param)
        || expr
          .arms
          .iter()
          .any(|arm| pat_mentions_param(&arm.pat, param) || expr_mentions_param(&arm.body, param))
    }
    syn::Expr::MethodCall(expr) => {
      expr_mentions_param(&expr.receiver, param)
        || expr
          .turbofish
          .as_ref()
          .is_some_and(|args| angle_args_mention_param(args, param))
        || expr.args.iter().any(|arg| expr_mentions_param(arg, param))
    }
    syn::Expr::Paren(expr) => expr_mentions_param(&expr.expr, param),
    syn::Expr::Path(expr) => expr_path_mentions_param(expr.qself.as_ref(), &expr.path, param),
    syn::Expr::Range(expr) => {
      expr
        .start
        .as_deref()
        .is_some_and(|start| expr_mentions_param(start, param))
        || expr
          .end
          .as_deref()
          .is_some_and(|end| expr_mentions_param(end, param))
    }
    syn::Expr::RawAddr(expr) => expr_mentions_param(&expr.expr, param),
    syn::Expr::Reference(expr) => expr_mentions_param(&expr.expr, param),
    syn::Expr::Repeat(expr) => {
      expr_mentions_param(&expr.expr, param) || expr_mentions_param(&expr.len, param)
    }
    syn::Expr::Return(expr) => expr
      .expr
      .as_deref()
      .is_some_and(|inner| expr_mentions_param(inner, param)),
    syn::Expr::Struct(expr) => {
      expr_path_mentions_param(expr.qself.as_ref(), &expr.path, param)
        || expr
          .fields
          .iter()
          .any(|field| expr_mentions_param(&field.expr, param))
        || expr
          .rest
          .as_deref()
          .is_some_and(|rest| expr_mentions_param(rest, param))
    }
    syn::Expr::Try(expr) => expr_mentions_param(&expr.expr, param),
    syn::Expr::TryBlock(expr) => block_mentions_param(&expr.block, param),
    syn::Expr::Tuple(expr) => expr
      .elems
      .iter()
      .any(|elem| expr_mentions_param(elem, param)),
    syn::Expr::Unary(expr) => expr_mentions_param(&expr.expr, param),
    syn::Expr::Unsafe(expr) => block_mentions_param(&expr.block, param),
    syn::Expr::Verbatim(tokens) => tokens_mention_param(tokens.clone(), param),
    syn::Expr::While(expr) => {
      expr_mentions_param(&expr.cond, param) || block_mentions_param(&expr.body, param)
    }
    syn::Expr::Yield(expr) => expr
      .expr
      .as_deref()
      .is_some_and(|inner| expr_mentions_param(inner, param)),
    _ => false,
  }
}

/// Whether opaque `tokens` names `param` anywhere outside a path tail (`::param`) or member
/// access (`.param`).
fn tokens_mention_param(tokens: TokenStream, param: &Ident) -> bool {
  let name = plain(param);
  let mut pending = vec![(tokens.into_iter(), false, false, false, false)];
  while let Some((iter, after_colon, after_double_colon, after_dot_joint, after_member_dot)) =
    pending.last_mut()
  {
    let Some(token) = iter.next() else {
      pending.pop();
      continue;
    };
    let mut colon = false;
    let mut double_colon = false;
    let mut dot_joint = false;
    let mut member_dot = false;
    match token {
      TokenTree::Ident(ident) => {
        if !*after_double_colon && !*after_member_dot && plain(&ident) == name {
          return true;
        }
      }
      TokenTree::Punct(punct) if punct.as_char() == ':' => {
        if *after_colon {
          double_colon = true;
        } else if punct.spacing() == proc_macro2::Spacing::Joint {
          colon = true;
        }
      }
      TokenTree::Punct(punct) if punct.as_char() == '.' => {
        if punct.spacing() == proc_macro2::Spacing::Joint {
          dot_joint = true;
        } else if !*after_dot_joint {
          member_dot = true;
        }
      }
      TokenTree::Group(group) => {
        *after_colon = false;
        *after_double_colon = false;
        *after_dot_joint = false;
        *after_member_dot = false;
        pending.push((group.stream().into_iter(), false, false, false, false));
        continue;
      }
      _ => {}
    }
    *after_colon = colon;
    *after_double_colon = double_colon;
    *after_dot_joint = dot_joint;
    *after_member_dot = member_dot;
  }
  false
}
