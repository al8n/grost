//! The layers of a field's type, what may be said of each, and the rules inside one stack of them.

use std::collections::BTreeSet;

use proc_macro2::TokenStream;
use quote::ToTokens;

use crate::{
  entry::{Entry, Spanned, Value},
  field::{Flavors, Front},
  refusal::{Holder, Place, Refusal, RefusalKind, Takes},
};

/// A leaf word: what a layer *is*.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeafWord {
  /// `bytes`.
  Bytes,
  /// `string`.
  String,
  /// `wire = fixed128`.
  Fixed128,
  /// `wire = fixed256`.
  Fixed256,
}

impl LeafWord {
  /// The word as it is written in Rust.
  pub const fn written(self) -> &'static str {
    match self {
      Self::Bytes => "bytes",
      Self::String => "string",
      Self::Fixed128 => "wire = fixed128",
      Self::Fixed256 => "wire = fixed256",
    }
  }
}

/// The singular encoding of a scalar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WireWord {
  /// `wire = varint`.
  Varint,
  /// `wire = fixed32`.
  Fixed32,
  /// `wire = fixed64`.
  Fixed64,
}

/// One layer of a field's type, and what is said of it.
#[derive(Debug, Clone)]
pub struct Layer<S> {
  inside: Inside<S>,
  options: Options<S>,
}

impl<S> Layer<S> {
  /// The layer of what is bytes by its place, at `span`.
  pub(crate) const fn bytes(span: S) -> Self {
    Self {
      inside: Inside::Leaf(Spanned::new(LeafWord::Bytes, span)),
      options: Options::none(),
    }
  }

  /// What the words say the layer is.
  pub const fn inside(&self) -> &Inside<S> {
    &self.inside
  }

  /// What the words say of it.
  pub const fn options(&self) -> &Options<S> {
    &self.options
  }
}

/// What a layer is, as far as the words say.
#[derive(Debug, Clone)]
pub enum Inside<S> {
  /// Nothing is said. The type decides.
  Open,
  /// One value.
  Leaf(Spanned<LeafWord, S>),
  /// A value or nothing.
  Nullable(Box<Layer<S>>),
  /// A list.
  List(Box<Layer<S>>),
  /// A set.
  Set(Box<Layer<S>>),
  /// A map.
  Map(Box<KeyValue<S>>),
}

/// The two layers inside a map.
#[derive(Debug, Clone)]
pub struct KeyValue<S> {
  key: Layer<S>,
  value: Layer<S>,
}

impl<S> KeyValue<S> {
  /// The key.
  pub const fn key(&self) -> &Layer<S> {
    &self.key
  }

  /// The value.
  pub const fn value(&self) -> &Layer<S> {
    &self.value
  }
}

/// The options of a layer.
#[derive(Debug, Clone)]
pub struct Options<S> {
  wire: Option<Spanned<WireWord, S>>,
  packed: Option<S>,
  proxy: Option<Spanned<syn::Path, S>>,
}

impl<S> Options<S> {
  const fn none() -> Self {
    Self {
      wire: None,
      packed: None,
      proxy: None,
    }
  }

  /// `wire = varint`, `fixed32` or `fixed64`.
  pub const fn wire(&self) -> Option<&Spanned<WireWord, S>> {
    self.wire.as_ref()
  }

  /// Where `packed = varint` stands.
  pub const fn packed(&self) -> Option<&S> {
    self.packed.as_ref()
  }

  /// The type that `as` names.
  pub const fn proxy(&self) -> Option<&Spanned<syn::Path, S>> {
    self.proxy.as_ref()
  }
}

/// What a field's type is, as far as the rules about its words ask.
///
/// A derive reads it from Rust's tokens. A schema compiler makes it from the type as the schema has
/// it:
///
/// | The schema | The shape |
/// |---|---|
/// | `[User!]!` | `TypeShape::list(TypeShape::message())` |
/// | `[User!]` | `TypeShape::nullable(TypeShape::list(TypeShape::message()))` |
/// | `T!`, for a type parameter `T` | `TypeShape::parameter("T")` |
/// | `T` | `TypeShape::nullable(TypeShape::parameter("T"))` |
///
/// Each type that may be null is [`nullable`](Self::nullable), under `presence` too. What only Rust
/// adds is left out, such as the `Box` of a type that holds itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeShape(pub(crate) Shape);

/// A [`TypeShape`]. Rust's tokens give a name to a null, a pointer, a list or a map; a schema gives
/// none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Shape {
  /// A type parameter, by its name.
  Parameter(String),
  /// What may be null, such as an `Option`.
  Null(Option<String>, Box<Shape>),
  /// What stands for what it holds: a `Box`, or a reference.
  Pointer(Option<String>, Box<Shape>),
  /// A list or a set. An array and a slice have no name.
  List(Option<String>, Box<Shape>),
  /// A map, with its key and its value.
  Map(Option<String>, Box<(Shape, Shape)>),
  /// A `Cow`, whether its lifetime is `'static`, and what it holds.
  Cow(bool, Box<Shape>),
  /// A number, a `bool`, a `char`, an enum or another opaque value.
  Number,
  /// A string, or bytes.
  Text,
  /// A message, a union or an interface.
  Message,
  /// Anything else. No rule says anything of it.
  Other,
}

impl TypeShape {
  /// A type parameter, by its name.
  pub fn parameter(name: impl Into<String>) -> Self {
    Self(Shape::Parameter(name.into()))
  }

  /// What may be null.
  pub fn nullable(inner: Self) -> Self {
    Self(Shape::Null(None, Box::new(inner.0)))
  }

  /// A list, or a set.
  pub fn list(element: Self) -> Self {
    Self(Shape::List(None, Box::new(element.0)))
  }

  /// A map.
  pub fn map(key: Self, value: Self) -> Self {
    Self(Shape::Map(None, Box::new((key.0, value.0))))
  }

  /// A number, a `bool`, a `char`, an enum, or an opaque value such as a UUID.
  pub const fn number() -> Self {
    Self(Shape::Number)
  }

  /// A string, or bytes.
  pub const fn text() -> Self {
    Self(Shape::Text)
  }

  /// A message, a union or an interface.
  pub const fn message() -> Self {
    Self(Shape::Message)
  }

  /// A type that the schema names and does not describe. No rule says anything of it.
  pub const fn other() -> Self {
    Self(Shape::Other)
  }
}

/// Where a word looks in a field's type.
///
/// A word passes some of what stands around the type that it describes. A pointer or a `Cow` is
/// passed by every word. A null or a list without a name, which is a schema's or an array's, is
/// passed as one with a name is, but leaves no name for a text to show; a null, a pointer and a
/// `Cow` without a name leave no trace at all.
#[derive(Debug, Clone, Copy)]
pub(crate) struct At<'t> {
  shape: &'t Shape,
  /// Whether a container has been entered.
  contained: bool,
  /// The nearest container that has a name.
  container: Option<&'t str>,
}

const OTHER: &Shape = &Shape::Other;

impl<'t> At<'t> {
  pub(crate) const fn field(shape: &'t TypeShape) -> Self {
    Self {
      shape: &shape.0,
      contained: false,
      container: None,
    }
  }

  /// A place that no rule about type parameters judges.
  pub(crate) const fn unjudged() -> Self {
    Self {
      shape: OTHER,
      contained: false,
      container: None,
    }
  }

  /// Into a list or a map.
  fn contain(self, name: Option<&'t str>, shape: &'t Shape) -> Self {
    Self {
      shape,
      contained: true,
      container: name.or(self.container),
    }
  }

  /// Into a null, a pointer or a `Cow`.
  fn wrapped(self, name: Option<&'t str>, shape: &'t Shape) -> Self {
    match name {
      Some(_) => self.contain(name, shape),
      None => Self { shape, ..self },
    }
  }

  /// Goes past the pointers and `Cow`s here, past the nulls if `nulls`, and past the lists if
  /// `lists`.
  fn past(mut self, nulls: bool, lists: bool) -> Self {
    loop {
      self = match self.shape {
        Shape::Pointer(name, inner) => self.wrapped(name.as_deref(), inner),
        Shape::Cow(_, inner) => self.wrapped(None, inner),
        Shape::Null(name, inner) if nulls => self.wrapped(name.as_deref(), inner),
        Shape::List(name, inner) if lists => self.contain(name.as_deref(), inner),
        _ => return self,
      };
    }
  }

  /// Where `as` and `default` look, and `nullable` and `presence`.
  pub(crate) fn pointed(self) -> Self {
    self.past(false, false)
  }

  /// Where a leaf word, `wire`, `stream`, `keep_source`, `list`, `set` and `map` look.
  pub(crate) fn passing(self) -> Self {
    self.past(true, false)
  }

  /// Where the short form of `packed` looks.
  fn through(self) -> Self {
    self.past(true, true)
  }

  /// Where the layer word looks.
  fn layer_word(self, word: LayerWord) -> Self {
    match word {
      LayerWord::Nullable => self.pointed(),
      LayerWord::List | LayerWord::Set | LayerWord::Map => self.passing(),
    }
  }

  /// Inside a `nullable`, a `list` or a `set`. `presence` stands where `nullable` does. Where the
  /// type is not what the word says, nothing inside is judged.
  pub(crate) fn inside(self, word: LayerWord) -> Self {
    let at = self.layer_word(word);
    match (word, at.shape) {
      (LayerWord::Nullable, Shape::Null(name, inner)) => at.wrapped(name.as_deref(), inner),
      (LayerWord::List | LayerWord::Set, Shape::List(name, inner)) => {
        at.contain(name.as_deref(), inner)
      }
      _ => Self { shape: OTHER, ..at },
    }
  }

  /// Inside a `map`: its key and its value.
  fn pair(self) -> (Self, Self) {
    let at = self.layer_word(LayerWord::Map);
    match at.shape {
      Shape::Map(name, pair) => (
        at.contain(name.as_deref(), &pair.0),
        at.contain(name.as_deref(), &pair.1),
      ),
      _ => (Self::unjudged(), Self::unjudged()),
    }
  }

  /// The type parameter that stands here.
  pub(crate) fn parameter(self) -> Option<&'t str> {
    match self.shape {
      Shape::Parameter(name) => Some(name),
      _ => None,
    }
  }

  /// The refusal of a word that describes the type here, if it is a type parameter.
  pub(crate) fn refusal(self) -> Option<RefusalKind> {
    let name = self.parameter()?;
    Some(if self.contained {
      RefusalKind::ElementParameter {
        name: name.to_owned(),
        container: self.container.map(String::from),
      }
    } else {
      RefusalKind::Parameter(name.to_owned())
    })
  }

  /// Whether what stands here is one value: a number, a text or a message.
  pub(crate) const fn single(self) -> bool {
    matches!(self.shape, Shape::Number | Shape::Text | Shape::Message)
  }

  pub(crate) const fn shape(self) -> &'t Shape {
    self.shape
  }
}

/// The words that describe a layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LayerWord {
  Nullable,
  List,
  Set,
  Map,
}

impl LayerWord {
  pub(crate) const fn written(self) -> &'static str {
    match self {
      Self::Nullable => "nullable",
      Self::List => "list",
      Self::Set => "set",
      Self::Map => "map",
    }
  }

  pub(crate) fn from_word(word: &str) -> Option<Self> {
    match word {
      "nullable" => Some(Self::Nullable),
      "list" => Some(Self::List),
      "set" => Some(Self::Set),
      "map" => Some(Self::Map),
      _ => None,
    }
  }
}

/// The level of a stack of layers that is being read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Level {
  Field,
  Presence,
  Nullable,
  List,
  Set,
  Key,
  Value,
}

/// Whether a word is one that some place of a field takes.
pub(crate) fn is_field_word(word: &str, front: Front) -> bool {
  match word {
    "tag" | "stream" | "presence" | "default" | "nullable" | "list" | "set" | "map" | "key"
    | "value" | "wire" | "packed" => true,
    "skip" | "json" | "borrow" | "keep_source" | "bytes" | "string" | "as" => front == Front::Rust,
    "inline" | "keepSource" | "args" => front != Front::Rust,
    _ => false,
  }
}

/// A word and its value as they are written in Rust.
pub(crate) fn written<S>(entry: &Entry<S>) -> String {
  let word = entry.word().value();
  match entry.value() {
    Value::Word(value) => format!("{word} = {}", value.value()),
    Value::Path(path) => format!("{word} = {}", path_text(path.value())),
    Value::Integer(value) => format!("{word} = {}", value.value()),
    _ => word.clone(),
  }
}

/// A path without the spaces that printing its tokens puts in.
fn path_text(path: &syn::Path) -> String {
  let tokens: TokenStream = path.to_token_stream();
  let spaced = tokens.to_string();
  let mut text = String::with_capacity(spaced.len());
  let mut chars = spaced.chars().peekable();
  let in_word = |c: char| c.is_alphanumeric() || c == '_';
  while let Some(c) = chars.next() {
    if c == ' ' {
      let after_comma = text.ends_with(',');
      let between_words = text.ends_with(in_word) && chars.peek().copied().is_some_and(in_word);
      if !after_comma && !between_words {
        continue;
      }
    }
    text.push(c);
  }
  text
}

/// The words that one level holds, sorted by what they are.
struct Sorted<'e, S> {
  layers: Vec<(LayerWord, &'e Entry<S>)>,
  leaves: Vec<(LeafWord, &'e Entry<S>)>,
  wire: Option<(WireWord, &'e Entry<S>)>,
  packed: Option<&'e Entry<S>>,
  proxy: Option<(&'e syn::Path, &'e Entry<S>)>,
}

/// Reads the words of a field into layers, and gathers every fault it finds.
pub(crate) struct Reader<'r, S> {
  pub(crate) front: Front,
  pub(crate) flavors: Flavors,
  pub(crate) refusals: &'r mut Vec<Refusal<S>>,
}

impl<S: Clone> Reader<'_, S> {
  pub(crate) fn refuse(&mut self, kind: RefusalKind, span: &S) {
    self.refusals.push(Refusal::new(kind, span.clone()));
  }

  pub(crate) fn refuse_word(&mut self, kind: RefusalKind, entry: &Entry<S>) {
    self.refuse(kind, entry.word().span());
  }

  pub(crate) fn wrong_value(&mut self, entry: &Entry<S>, takes: Takes) {
    let word = entry.word().value().clone();
    self.refuse_word(RefusalKind::WrongValue(word, takes), entry);
  }

  /// The refusal of a word that does not stand at `level`.
  pub(crate) fn unknown(&mut self, entry: &Entry<S>, level: Level) {
    let word = entry.word().value().as_str();
    let rust = self.front == Front::Rust;
    let kind = match word {
      "name" if rust && level == Level::Field => RefusalKind::BareName,
      "inline" if rust => {
        let size = match entry.value() {
          Value::Integer(size) => Some(*size.value()),
          _ => None,
        };
        RefusalKind::InlineInRust(size)
      }
      _ => {
        let place = match (rust, level) {
          (true, Level::Field) => Place::RustField,
          (false, Level::Field) => Place::SchemaField,
          (true, _) => Place::RustLayer,
          (false, _) => Place::SchemaLayer,
        };
        RefusalKind::UnknownWord(word.to_owned(), place)
      }
    };
    self.refuse_word(kind, entry);
  }

  /// Refuses a word about the binary form where the type has no binary flavor.
  pub(crate) fn binary(&mut self, entry: &Entry<S>) -> bool {
    if self.flavors.groto() {
      return true;
    }
    let word = entry.word().value().clone();
    self.refuse_word(RefusalKind::NoBinaryFlavor(word), entry);
    false
  }

  fn sort<'e>(&mut self, entries: &[&'e Entry<S>], level: Level) -> Sorted<'e, S> {
    let mut sorted = Sorted {
      layers: Vec::new(),
      leaves: Vec::new(),
      wire: None,
      packed: None,
      proxy: None,
    };
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let rust = self.front == Front::Rust;
    for &entry in entries {
      let word = entry.word().value().as_str();
      if !seen.insert(word) {
        self.refuse_word(RefusalKind::Twice(word.to_owned()), entry);
        continue;
      }
      if let Some(layer) = LayerWord::from_word(word) {
        match entry.value() {
          Value::Bare | Value::Group(_) => sorted.layers.push((layer, entry)),
          _ => self.wrong_value(entry, Takes::Layers),
        }
        continue;
      }
      match word {
        "bytes" | "string" if rust => {
          let leaf = if word == "bytes" {
            LeafWord::Bytes
          } else {
            LeafWord::String
          };
          match entry.value() {
            Value::Bare => sorted.leaves.push((leaf, entry)),
            _ => self.wrong_value(entry, Takes::Nothing),
          }
        }
        "wire" => self.sort_wire(entry, &mut sorted),
        "packed" => {
          if !self.binary(entry) {
            continue;
          }
          match entry.value() {
            Value::Word(value) if value.value() == "varint" => sorted.packed = Some(entry),
            Value::Word(value) => self.refuse(RefusalKind::UnknownPacked, value.span()),
            _ => self.wrong_value(entry, Takes::Word("varint")),
          }
        }
        "as" if rust => match entry.value() {
          Value::Path(path) => sorted.proxy = Some((path.value(), entry)),
          _ => self.wrong_value(entry, Takes::Path),
        },
        "key" | "value" => {
          self.refuse_word(RefusalKind::OutsideMap(word.to_owned()), entry);
        }
        "tag" | "skip" | "json" | "borrow" | "keep_source" if rust && level != Level::Field => {
          self.refuse_word(RefusalKind::FieldWordInLayer(word.to_owned()), entry);
        }
        "tag" | "inline" | "keepSource" | "args" if !rust && level != Level::Field => {
          self.refuse_word(RefusalKind::FieldWordInLayer(word.to_owned()), entry);
        }
        "stream" | "presence" | "default" if level != Level::Field => {
          self.refuse_word(RefusalKind::FieldWordInLayer(word.to_owned()), entry);
        }
        _ => self.unknown(entry, level),
      }
    }
    sorted
  }

  fn sort_wire<'e>(&mut self, entry: &'e Entry<S>, sorted: &mut Sorted<'e, S>) {
    // `fixed128` and `fixed256` say what an array is, as `bytes` does, and nothing about the binary
    // form.
    let label = matches!(
      entry.value(),
      Value::Word(value) if matches!(value.value().as_str(), "fixed128" | "fixed256")
    );
    if !label && !self.binary(entry) {
      return;
    }
    let Value::Word(value) = entry.value() else {
      self.wrong_value(entry, Takes::Word("varint"));
      return;
    };
    match value.value().as_str() {
      "varint" => sorted.wire = Some((WireWord::Varint, entry)),
      "fixed32" => sorted.wire = Some((WireWord::Fixed32, entry)),
      "fixed64" => sorted.wire = Some((WireWord::Fixed64, entry)),
      "fixed128" => sorted.leaves.push((LeafWord::Fixed128, entry)),
      "fixed256" => sorted.leaves.push((LeafWord::Fixed256, entry)),
      _ => self.refuse(RefusalKind::UnknownWire, value.span()),
    }
  }

  /// Refuses `entry` if the type at `at` is a type parameter.
  fn not_a_parameter(&mut self, at: At<'_>, entry: &Entry<S>) -> bool {
    match at.refusal() {
      Some(kind) => {
        self.refuse_word(kind, entry);
        false
      }
      None => true,
    }
  }

  /// Reads one level of a stack of layers, and everything below it.
  pub(crate) fn layer(&mut self, entries: &[&Entry<S>], level: Level, at: At<'_>) -> Layer<S> {
    let mut sorted = self.sort(entries, level);

    // A map's key and a set's element are leaves, and never null.
    let holder = match level {
      Level::Key => Some(Holder::Key),
      Level::Set => Some(Holder::Element),
      _ => None,
    };
    if let Some(holder) = holder {
      for (_, entry) in sorted.layers.drain(..) {
        self.refuse_word(RefusalKind::NotALeaf(holder), entry);
      }
    }
    let null = match level {
      Level::Nullable => Some(RefusalKind::NullableInNullable),
      Level::Presence => Some(RefusalKind::NullableInPresence),
      _ => None,
    };
    if let Some(kind) = null {
      sorted.layers.retain(|(word, entry)| {
        let nullable = *word == LayerWord::Nullable;
        if nullable {
          self.refuse_word(kind.clone(), entry);
        }
        !nullable
      });
    }

    let mut layers = sorted.layers.into_iter();
    let layer = layers.next();
    if let Some((first, _)) = layer {
      for (_, entry) in layers {
        self.refuse_word(RefusalKind::TwoLayerWords(first.written()), entry);
      }
    }
    let mut leaves = sorted.leaves.into_iter();
    let leaf = leaves.next();
    if let Some((first, _)) = leaf {
      for (_, entry) in leaves {
        self.refuse_word(RefusalKind::TwoLeafWords(first), entry);
      }
    }

    let mut options = Options::none();
    let inside = if let Some((word, entry)) = layer {
      // Each of these describes what the layer holds, and is written inside it.
      let beside = leaf
        .map(|(_, entry)| entry)
        .into_iter()
        .chain(sorted.wire.map(|(_, entry)| entry))
        .chain(sorted.proxy.map(|(_, entry)| entry));
      for other in beside {
        self.describes_inside(other, word);
      }
      let mut inside = self.enter(word, entry, at);
      if let Some(packed) = sorted.packed {
        let mut whole = Layer {
          inside,
          options: Options::none(),
        };
        if self.push_packed(&mut whole, packed) {
          self.not_a_parameter(at.through(), packed);
        }
        inside = whole.inside;
      }
      inside
    } else if let Some((leaf, entry)) = leaf {
      self.not_a_parameter(at.passing(), entry);
      let on_leaf = |word: &'static str| RefusalKind::IntegerWordOnLeaf(word, leaf);
      if let Some(packed) = sorted.packed {
        self.refuse_word(on_leaf("packed"), packed);
      }
      if let Some((_, wire)) = sorted.wire {
        self.refuse_word(on_leaf("wire"), wire);
      }
      if let Some((path, proxy)) = sorted.proxy {
        if matches!(leaf, LeafWord::Bytes | LeafWord::String) {
          self.refuse_word(RefusalKind::LeafBesideProxy, entry);
        } else {
          options.proxy = Some(Spanned::new(path.clone(), proxy.word().span().clone()));
        }
      }
      Inside::Leaf(Spanned::new(leaf, entry.word().span().clone()))
    } else {
      if let Some((wire, entry)) = sorted.wire
        && self.not_a_parameter(at.passing(), entry)
      {
        options.wire = Some(Spanned::new(wire, entry.word().span().clone()));
      }
      if let Some((path, entry)) = sorted.proxy
        && self.not_a_parameter(at.pointed(), entry)
      {
        options.proxy = Some(Spanned::new(path.clone(), entry.word().span().clone()));
      }
      if let Some(entry) = sorted.packed
        && self.not_a_parameter(at.through(), entry)
      {
        options.packed = Some(entry.word().span().clone());
      }
      Inside::Open
    };
    Layer { inside, options }
  }

  pub(crate) fn describes_inside(&mut self, entry: &Entry<S>, layer: LayerWord) {
    let inner = written(entry);
    let written = match layer {
      LayerWord::Map => format!("map(key({inner}))` or `map(value({inner}))"),
      _ => format!("{}({inner})", layer.written()),
    };
    self.refuse_word(
      RefusalKind::DescribesInside {
        word: entry.word().value().clone(),
        layer: layer.written(),
        written,
      },
      entry,
    );
  }

  /// Reads what a layer word holds.
  fn enter(&mut self, word: LayerWord, entry: &Entry<S>, at: At<'_>) -> Inside<S> {
    let at = if self.not_a_parameter(at.layer_word(word), entry) {
      at
    } else {
      // One refusal of the word is enough: what stands inside it is not judged by the parameter.
      At::unjudged()
    };
    let entries: Vec<&Entry<S>> = match entry.value() {
      Value::Group(entries) => entries.iter().collect(),
      _ => Vec::new(),
    };
    match word {
      LayerWord::Nullable => Inside::Nullable(Box::new(self.layer(
        &entries,
        Level::Nullable,
        at.inside(word),
      ))),
      LayerWord::List => Inside::List(Box::new(self.layer(&entries, Level::List, at.inside(word)))),
      LayerWord::Set => Inside::Set(Box::new(self.layer(&entries, Level::Set, at.inside(word)))),
      LayerWord::Map => Inside::Map(Box::new(self.map(&entries, at))),
    }
  }

  fn map(&mut self, entries: &[&Entry<S>], at: At<'_>) -> KeyValue<S> {
    let mut key: Option<&Entry<S>> = None;
    let mut value: Option<&Entry<S>> = None;
    for &entry in entries {
      let word = entry.word().value().as_str();
      let slot = match word {
        "key" => &mut key,
        "value" => &mut value,
        "stream" | "presence" | "default" => {
          self.refuse_word(RefusalKind::FieldWordInLayer(word.to_owned()), entry);
          continue;
        }
        "tag" | "skip" | "json" | "borrow" | "keep_source" | "inline" | "keepSource" | "args"
          if is_field_word(word, self.front) =>
        {
          self.refuse_word(RefusalKind::FieldWordInLayer(word.to_owned()), entry);
          continue;
        }
        _ if is_field_word(word, self.front) => {
          self.refuse_word(RefusalKind::MapTakesKeyAndValue, entry);
          continue;
        }
        _ => {
          self.unknown(entry, Level::Value);
          continue;
        }
      };
      if slot.is_some() {
        self.refuse_word(RefusalKind::Twice(word.to_owned()), entry);
      } else if matches!(entry.value(), Value::Bare | Value::Group(_)) {
        *slot = Some(entry);
      } else {
        self.wrong_value(entry, Takes::Layers);
      }
    }
    let (key_at, value_at) = at.pair();
    KeyValue {
      key: self.side(key, Level::Key, key_at),
      value: self.side(value, Level::Value, value_at),
    }
  }

  fn side(&mut self, entry: Option<&Entry<S>>, level: Level, at: At<'_>) -> Layer<S> {
    let entries: Vec<&Entry<S>> = match entry.map(Entry::value) {
      Some(Value::Group(entries)) => entries.iter().collect(),
      _ => Vec::new(),
    };
    self.layer(&entries, level, at)
  }

  /// Puts the short form of `packed` on the innermost layer that is written.
  fn push_packed(&mut self, layer: &mut Layer<S>, entry: &Entry<S>) -> bool {
    match &mut layer.inside {
      Inside::Nullable(inner) | Inside::List(inner) | Inside::Set(inner) => {
        self.push_packed(inner, entry)
      }
      Inside::Map(_) => {
        self.refuse_word(RefusalKind::PackedBesideMap, entry);
        false
      }
      Inside::Leaf(leaf) => {
        let kind = RefusalKind::IntegerWordOnLeaf("packed", *leaf.value());
        self.refuse_word(kind, entry);
        false
      }
      Inside::Open => {
        if layer.options.packed.is_some() {
          self.refuse_word(RefusalKind::Twice("packed".to_owned()), entry);
          false
        } else {
          layer.options.packed = Some(entry.word().span().clone());
          true
        }
      }
    }
  }
}
