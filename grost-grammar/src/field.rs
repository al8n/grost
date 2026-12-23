//! A field: its own words, the layers of its type, and what may stand together.

use proc_macro2::Span;

use crate::{
  entry::{Entry, Spanned, Value, too_deep},
  item::{ItemKind, TypeCx, TypeOptions, type_words_into},
  layer::{
    At, Inside, Layer, LayerWord, LeafWord, Level, Reader, Shape, TypeShape, is_field_word, written,
  },
  refusal::{Refusal, RefusalKind, Takes},
};

/// The greatest tag.
pub(crate) const MAX_TAG: u32 = (1 << 29) - 1;
/// The smallest handle.
pub(crate) const MIN_HANDLE: i128 = 24;
/// The greatest handle.
pub(crate) const MAX_HANDLE: i128 = 8192;

/// How many bytes a handle of `size` bytes holds inline, or `None` if no handle has that size. A
/// handle size is a multiple of 8 from 24 to 8192.
pub fn inline_capacity(size: i128) -> Option<u32> {
  if !(MIN_HANDLE..=MAX_HANDLE).contains(&size) || size % 8 != 0 {
    return None;
  }
  let size = u32::try_from(size).ok()?;
  Some(if size <= 128 { size - 2 } else { size - 4 })
}

/// The program that wrote the words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Front {
  /// A derive, over Rust tokens.
  Rust,
  /// A schema compiler, over a field of an input type.
  SchemaInput,
  /// A schema compiler, over a field of any other type.
  SchemaOutput,
}

/// The flavors of a type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Flavors {
  groto: bool,
  json: bool,
}

impl Flavors {
  /// The binary flavor. A type that names none has this one.
  pub const GROTO: Self = Self::of(true, false);
  /// JSON.
  pub const JSON: Self = Self::of(false, true);

  pub(crate) const fn of(groto: bool, json: bool) -> Self {
    Self { groto, json }
  }

  /// These flavors, and those of `other`.
  pub const fn with(self, other: Self) -> Self {
    Self::of(self.groto || other.groto, self.json || other.json)
  }

  /// Whether the type has the binary flavor.
  pub const fn groto(&self) -> bool {
    self.groto
  }

  /// Whether the type has the json flavor.
  pub const fn json(&self) -> bool {
    self.json
  }
}

impl Default for Flavors {
  /// A type that names no flavor has `groto`.
  fn default() -> Self {
    Self::GROTO
  }
}

/// What a field is read in.
#[derive(Debug, Clone)]
pub struct FieldCx<S> {
  front: Front,
  span: S,
  name: String,
  flavors: Flavors,
  shape: TypeShape,
  /// The name of the type, where it has a lifetime parameter.
  borrowing: Option<String>,
  arguments: bool,
}

impl<S> FieldCx<S> {
  /// The field called `name`, at `span`, of a type with `flavors`, whose type has `shape`. The span
  /// is where a refusal about a word that is missing stands.
  ///
  /// The field is one of a type that is no input, and has no arguments.
  pub const fn new(span: S, name: String, flavors: Flavors, shape: TypeShape) -> Self {
    Self {
      front: Front::SchemaOutput,
      span,
      name,
      flavors,
      shape,
      borrowing: None,
      arguments: false,
    }
  }

  /// A field of a derive's input.
  pub(crate) const fn rust(span: S, name: String, flavors: Flavors, shape: TypeShape) -> Self {
    let mut cx = Self::new(span, name, flavors, shape);
    cx.front = Front::Rust;
    cx
  }

  /// The same field, of an input. An argument is one too. `presence` is right there alone.
  pub const fn in_input(mut self) -> Self {
    self.front = Front::SchemaInput;
    self
  }

  /// The same field, with arguments.
  pub const fn with_arguments(mut self) -> Self {
    self.arguments = true;
    self
  }

  /// The same field, in a type called `name` that has a lifetime parameter.
  pub(crate) fn in_borrowing_type(mut self, name: String) -> Self {
    self.borrowing = Some(name);
    self
  }

  /// The field itself.
  pub const fn span(&self) -> &S {
    &self.span
  }

  /// The field's name.
  pub fn name(&self) -> &str {
    &self.name
  }

  /// The flavors of the type.
  pub const fn flavors(&self) -> Flavors {
    self.flavors
  }

  /// The shape of the field's type.
  pub const fn shape(&self) -> &TypeShape {
    &self.shape
  }
}

/// A field of a derive's input as its words describe it.
#[derive(Debug, Clone)]
#[allow(
  clippy::large_enum_variant,
  reason = "nearly every field is `Kept` and the enum is taken apart at once, so a box would cost an allocation a field and save little"
)]
pub enum FieldModel {
  /// `skip`.
  Skipped(SkippedField),
  /// A field that is sent.
  Kept(KeptField<Span>),
}

/// A field that says `skip`.
#[derive(Debug, Clone)]
pub struct SkippedField {
  span: Span,
}

impl SkippedField {
  pub(crate) const fn new(span: Span) -> Self {
    Self { span }
  }

  /// Where `skip` stands.
  pub const fn span(&self) -> &Span {
    &self.span
  }
}

/// A field that is sent.
#[derive(Debug, Clone)]
pub struct KeptField<S> {
  tag: Option<Spanned<u32, S>>,
  presence: Option<S>,
  stream: Option<S>,
  borrow: Option<S>,
  default: Option<Spanned<syn::Path, S>>,
  keep_source: Option<S>,
  args: Option<TypeOptions<S>>,
  layer: Layer<S>,
  inline: Option<Spanned<u32, S>>,
  json: Vec<Entry<S>>,
}

impl<S> KeptField<S> {
  /// The tag. `None` where none is written: in a schema, whose tags can come from somewhere else, or
  /// where no tagged flavor is on.
  pub const fn tag(&self) -> Option<&Spanned<u32, S>> {
    self.tag.as_ref()
  }

  /// Where `presence` stands.
  pub const fn presence(&self) -> Option<&S> {
    self.presence.as_ref()
  }

  /// Where `stream` stands.
  pub const fn stream(&self) -> Option<&S> {
    self.stream.as_ref()
  }

  /// Where `borrow` stands: a `Cow` is then read as borrowed.
  pub const fn borrow(&self) -> Option<&S> {
    self.borrow.as_ref()
  }

  /// The function that gives the value where no record came.
  pub const fn default(&self) -> Option<&Spanned<syn::Path, S>> {
    self.default.as_ref()
  }

  /// Where `keep_source` stands.
  pub const fn keep_source(&self) -> Option<&S> {
    self.keep_source.as_ref()
  }

  /// The words for the struct of the field's arguments, on every field that has them, whether `args`
  /// is written or not. A schema alone has such fields.
  pub const fn args(&self) -> Option<&TypeOptions<S>> {
    self.args.as_ref()
  }

  /// The layers of the field's type. With `presence`, the layer inside it. From a schema, `nullable`
  /// can be missing where the type may be null.
  pub const fn layer(&self) -> &Layer<S> {
    &self.layer
  }

  /// The handle size. A schema alone gives one.
  pub const fn inline(&self) -> Option<&Spanned<u32, S>> {
    self.inline.as_ref()
  }

  /// The content of `json(..)`, as it was written.
  pub fn json(&self) -> &[Entry<S>] {
    &self.json
  }
}

/// Reads the words of one field, for a program that has its own item. No schema says `skip`, so
/// this gives the field itself.
///
/// # Errors
///
/// Every fault that the words have, each at its own position.
pub fn field<S: Clone>(
  entries: &[Entry<S>],
  cx: &FieldCx<S>,
) -> Result<KeptField<S>, Vec<Refusal<S>>> {
  // Before anything walks the words, or copies them.
  if let Some(deep) = too_deep(entries) {
    let at = deep.word().span().clone();
    return Err(vec![Refusal::new(RefusalKind::TooDeep, at)]);
  }
  let mut refusals = Vec::new();
  let model = read(entries, cx, &mut refusals);
  if refusals.is_empty() {
    Ok(model)
  } else {
    Err(refusals)
  }
}

/// The tag that a `tag` word gives, or why it gives none and where that is said.
pub(crate) fn read_tag<S: Clone>(entry: &Entry<S>) -> Result<Spanned<u32, S>, (RefusalKind, S)> {
  let Value::Integer(number) = entry.value() else {
    let word = entry.word().value().clone();
    let kind = RefusalKind::WrongValue(word, Takes::Number(3));
    return Err((kind, entry.word().span().clone()));
  };
  match u32::try_from(*number.value()) {
    Ok(tag @ 1..=MAX_TAG) => Ok(Spanned::new(tag, number.span().clone())),
    _ => Err((RefusalKind::TagRange, number.span().clone())),
  }
}

/// The words that stand at the field alone.
struct Own<'e, S> {
  tag: Option<&'e Entry<S>>,
  stream: Option<&'e Entry<S>>,
  presence: Option<&'e Entry<S>>,
  json: Option<&'e Entry<S>>,
  borrow: Option<&'e Entry<S>>,
  default: Option<&'e Entry<S>>,
  keep_source: Option<&'e Entry<S>>,
  args: Option<&'e Entry<S>>,
  inline: Option<&'e Entry<S>>,
}

/// Reads a field's words, adding its faults to `refusals`. The model is meaningful only if it added
/// none.
pub(crate) fn read<S: Clone>(
  entries: &[Entry<S>],
  cx: &FieldCx<S>,
  refusals: &mut Vec<Refusal<S>>,
) -> KeptField<S> {
  let mut reader = Reader {
    front: cx.front,
    flavors: cx.flavors,
    refusals,
  };
  let rust = cx.front == Front::Rust;
  let mut own = Own {
    tag: None,
    stream: None,
    presence: None,
    json: None,
    borrow: None,
    default: None,
    keep_source: None,
    args: None,
    inline: None,
  };
  let mut rest = Vec::new();
  for entry in entries {
    let word = entry.word().value().as_str();
    let slot = match word {
      "tag" => &mut own.tag,
      "json" if rust => &mut own.json,
      "borrow" if rust => &mut own.borrow,
      "default" => &mut own.default,
      "keep_source" if rust => &mut own.keep_source,
      "keepSource" if !rust => &mut own.keep_source,
      "args" if !rust => &mut own.args,
      "stream" => &mut own.stream,
      "presence" => &mut own.presence,
      "inline" if !rust => &mut own.inline,
      _ => {
        rest.push(entry);
        continue;
      }
    };
    if slot.is_some() {
      reader.refuse_word(RefusalKind::Twice(word.to_owned()), entry);
    } else {
      *slot = Some(entry);
    }
  }

  let presence = own.presence.and_then(|entry| match entry.value() {
    Value::Bare | Value::Group(_) => {
      if cx.front == Front::SchemaOutput {
        reader.refuse_word(RefusalKind::PresenceOffInput, entry);
      }
      Some(entry)
    }
    _ => {
      reader.wrong_value(entry, Takes::Layers);
      None
    }
  });

  let at = At::field(&cx.shape);
  let (layer, at) = match presence {
    Some(presence) => {
      let at = match at.pointed().refusal() {
        Some(kind) => {
          reader.refuse_word(kind, presence);
          At::unjudged()
        }
        None => at.inside(LayerWord::Nullable),
      };
      (under_presence(&mut reader, presence, &rest, at), at)
    }
    None => (reader.layer(&rest, Level::Field, at), at),
  };

  let stream = own.stream.and_then(|entry| {
    if !matches!(entry.value(), Value::Bare) {
      reader.wrong_value(entry, Takes::Nothing);
      return None;
    }
    if !reader.binary(entry) {
      return None;
    }
    let passed = at.passing();
    if passed.single() || !may_stream(&layer) {
      reader.refuse_word(RefusalKind::StreamOfNoContainer, entry);
    }
    if let Some(name) = passed.parameter() {
      reader.refuse_word(RefusalKind::StreamParameter(name.to_owned()), entry);
    }
    Some(entry.word().span().clone())
  });

  let borrow = own.borrow.and_then(|entry| {
    if !matches!(entry.value(), Value::Bare) {
      reader.wrong_value(entry, Takes::Nothing);
      return None;
    }
    match cow(&cx.shape.0) {
      Some(false) => Some(entry.word().span().clone()),
      Some(true) => {
        reader.refuse_word(RefusalKind::BorrowOfStaticCow, entry);
        None
      }
      None => {
        reader.refuse_word(RefusalKind::BorrowOfNoCow, entry);
        None
      }
    }
  });

  let default = own.default.and_then(|entry| {
    if !rust {
      reader.refuse_word(RefusalKind::SchemaDefault, entry);
      return None;
    }
    let Value::Path(path) = entry.value() else {
      reader.wrong_value(entry, Takes::Path);
      return None;
    };
    if own.presence.is_some() {
      reader.refuse_word(RefusalKind::DefaultBesidePresence, entry);
      return None;
    }
    if let Some(name) = At::field(&cx.shape).pointed().parameter() {
      reader.refuse_word(RefusalKind::DefaultOfParameter(name.to_owned()), entry);
      return None;
    }
    Some(Spanned::new(
      path.value().clone(),
      entry.word().span().clone(),
    ))
  });

  let keep_source = own.keep_source.and_then(|entry| {
    if !matches!(entry.value(), Value::Bare) {
      reader.wrong_value(entry, Takes::Nothing);
      return None;
    }
    if let Some(name) = &cx.borrowing {
      let kind = RefusalKind::BorrowedForm {
        word: entry.word().value().clone(),
        name: name.clone(),
      };
      reader.refuse_word(kind, entry);
      return None;
    }
    if !reader.binary(entry) {
      return None;
    }
    if let Some(kind) = keeps_nothing(&layer, &cx.shape) {
      reader.refuse_word(kind, entry);
      return None;
    }
    Some(entry.word().span().clone())
  });

  let written_args = own.args.and_then(|entry| {
    if !cx.arguments {
      reader.refuse_word(RefusalKind::NoArguments(cx.name.clone()), entry);
      return None;
    }
    let Value::Group(words) = entry.value() else {
      reader.wrong_value(entry, Takes::Group);
      return None;
    };
    Some(words.as_slice())
  });
  // The arguments are the fields of a message of their own, which has its words whether `args` is
  // written or not.
  let args = cx.arguments.then(|| {
    let type_cx = TypeCx::new(
      ItemKind::Message,
      Spanned::new(cx.name.clone(), cx.span.clone()),
      cx.flavors,
    );
    type_words_into(written_args.unwrap_or_default(), &type_cx, reader.refusals)
  });

  let json = own.json.map_or_else(Vec::new, |entry| {
    let words = match entry.value() {
      Value::Group(words) if !words.is_empty() => words,
      _ => {
        reader.wrong_value(entry, Takes::Group);
        return Vec::new();
      }
    };
    if !cx.flavors.json() {
      reader.refuse_word(RefusalKind::NoJsonFlavor, entry);
    }
    words.clone()
  });

  // A missing tag is for `numbers` to refuse.
  let tag = own.tag.and_then(|entry| match read_tag(entry) {
    Ok(tag) => Some(tag),
    Err((kind, at)) => {
      reader.refuse(kind, &at);
      None
    }
  });

  let inline = own.inline.and_then(|entry| {
    let Value::Integer(number) = entry.value() else {
      reader.wrong_value(entry, Takes::Number(64));
      return None;
    };
    match u32::try_from(*number.value()) {
      Ok(size) if inline_capacity(*number.value()).is_some() => {
        Some(Spanned::new(size, number.span().clone()))
      }
      _ => {
        reader.refuse(RefusalKind::HandleSize(*number.value()), number.span());
        None
      }
    }
  });

  KeptField {
    tag,
    presence: presence.map(|entry| entry.word().span().clone()),
    stream,
    borrow,
    default,
    keep_source,
    args,
    layer,
    inline,
    json,
  }
}

/// Reads the words of a field of a derive's input that says `skip`, which `entries` do. Gives where
/// it says so.
pub(crate) fn skip<S: Clone>(
  entries: &[Entry<S>],
  flavors: Flavors,
  refusals: &mut Vec<Refusal<S>>,
) -> Option<S> {
  let mut reader = Reader {
    front: Front::Rust,
    flavors,
    refusals,
  };
  // The tag that the field had, if the words still say it.
  let tag = entries
    .iter()
    .filter(|entry| entry.word().value() == "tag")
    .find_map(|entry| read_tag(entry).ok())
    .map(|tag| *tag.value());
  let mut skip: Option<&Entry<S>> = None;
  let mut beside = false;
  for entry in entries {
    let word = entry.word().value().as_str();
    if word == "skip" {
      if skip.is_some() {
        reader.refuse_word(RefusalKind::Twice(word.to_owned()), entry);
      } else if !matches!(entry.value(), Value::Bare) {
        reader.wrong_value(entry, Takes::Nothing);
      }
      skip = skip.or(Some(entry));
    } else if !is_field_word(word, reader.front) {
      reader.unknown(entry, Level::Field);
    } else if !beside {
      reader.refuse_word(RefusalKind::SkipNotAlone(tag), entry);
      beside = true;
    }
  }
  skip.map(|entry| entry.word().span().clone())
}

/// Reads the layers of a field that has `presence`: they stand inside it. The short form of
/// `packed` is the one word that may stand beside it.
fn under_presence<S: Clone>(
  reader: &mut Reader<'_, S>,
  presence: &Entry<S>,
  beside: &[&Entry<S>],
  at: At<'_>,
) -> Layer<S> {
  let mut entries: Vec<&Entry<S>> = match presence.value() {
    Value::Group(entries) => entries.iter().collect(),
    _ => Vec::new(),
  };
  for &entry in beside {
    let word = entry.word().value().as_str();
    if word == "packed" {
      entries.push(entry);
    } else if word == "nullable" {
      reader.refuse_word(RefusalKind::NullableInPresence, entry);
    } else if word == "key" || word == "value" {
      reader.refuse_word(RefusalKind::OutsideMap(word.to_owned()), entry);
    } else if is_field_word(word, reader.front) {
      let inner = written(entry);
      reader.refuse_word(
        RefusalKind::DescribesInside {
          word: word.to_owned(),
          layer: "presence",
          written: format!("presence({inner})"),
        },
        entry,
      );
    } else {
      reader.unknown(entry, Level::Field);
    }
  }
  reader.layer(&entries, Level::Presence, at)
}

/// The `Cow` that a field holds, itself or in an `Option`, and whether its lifetime is `'static`.
/// On a `Presence` the word stays refused.
fn cow(shape: &Shape) -> Option<bool> {
  match shape {
    Shape::Cow(fixed, _) => Some(*fixed),
    Shape::Null(Some(name), inner) if name == "Option" => cow(inner),
    _ => None,
  }
}

/// Why `keep_source` would gain nothing on a field, if it would not. An element that may be null
/// counts as what it is without the null, in the type and among the words.
fn keeps_nothing<S>(mut layer: &Layer<S>, shape: &TypeShape) -> Option<RefusalKind> {
  while let Inside::Nullable(inner) = layer.inside() {
    layer = inner;
  }
  if matches!(layer.inside(), Inside::Leaf(_)) {
    return Some(RefusalKind::KeepsNothing);
  }
  let at = At::field(shape).passing();
  match at.shape() {
    Shape::Parameter(name) => Some(RefusalKind::Parameter(name.clone())),
    Shape::Number | Shape::Text | Shape::Message | Shape::Cow(..) => {
      Some(RefusalKind::KeepsNothing)
    }
    shape => {
      let mut inner = match layer.inside() {
        Inside::List(element) | Inside::Set(element) => Some(&**element),
        _ => None,
      };
      while let Some(Inside::Nullable(null)) = inner.map(Layer::inside) {
        inner = Some(null);
      }
      let fixed = matches!(
        inner.map(Layer::inside),
        Some(Inside::Leaf(leaf)) if matches!(leaf.value(), LeafWord::Fixed128 | LeafWord::Fixed256)
      );
      let mut element = match shape {
        Shape::List(_, element) => &**element,
        _ => &Shape::Other,
      };
      while let Shape::Null(_, null) = element {
        element = null;
      }
      if fixed || *element == Shape::Number {
        Some(RefusalKind::CopiedAlready)
      } else {
        (*element == Shape::Message).then_some(RefusalKind::CopiedEach)
      }
    }
  }
}

/// Whether the words leave it possible that the layer is a list, a set or a map.
fn may_stream<S>(layer: &Layer<S>) -> bool {
  match layer.inside() {
    Inside::Open => layer.options().wire().is_none(),
    Inside::Leaf(_) => false,
    Inside::Nullable(inner) => may_stream(inner),
    Inside::List(_) | Inside::Set(_) | Inside::Map(_) => true,
  }
}
