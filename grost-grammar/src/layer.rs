//! The layers of a field's type, what may be said of each, and the rules inside one stack of them.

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

/// As much of a field's type as the rules about type parameters ask for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeShape {
  /// A type parameter, by its name.
  Parameter(String),
  /// A container of one element: its name, where it has one, and the element. An array and a slice
  /// have none.
  One(Option<String>, Box<TypeShape>),
  /// A map: its name, where it has one, and the key and the value.
  Two(Option<String>, Box<(TypeShape, TypeShape)>),
  /// A `Cow`, and whether its lifetime is `'static`.
  Cow {
    /// Whether the lifetime is `'static`.
    fixed: bool,
  },
  /// A primitive integer or float, `bool` or `char`, written as such.
  Number,
  /// `String` or `str`, written as such.
  Text,
  /// Anything else. No rule says anything of it.
  Other,
}

/// Containers that hand every word to what they hold.
const POINTERS: &[&str] = &["Box", "Rc", "Arc"];
/// Containers that hand an option of a scalar, or a `stream`, to what they hold.
pub(crate) const PASSING: &[&str] = &["Box", "Rc", "Arc", "Option", "Presence"];

/// Where the reader is in a field's type.
#[derive(Debug, Clone, Copy)]
pub(crate) struct At<'t> {
  shape: &'t TypeShape,
  /// Whether a container has been entered.
  contained: bool,
  /// The nearest container that has a name.
  container: Option<&'t str>,
}

const OTHER: &TypeShape = &TypeShape::Other;

impl<'t> At<'t> {
  pub(crate) const fn field(shape: &'t TypeShape) -> Self {
    Self {
      shape,
      contained: false,
      container: None,
    }
  }

  fn enter(self, name: &'t Option<String>, shape: &'t TypeShape) -> Self {
    Self {
      shape,
      contained: true,
      container: name.as_deref().or(self.container),
    }
  }

  /// A place that no rule about type parameters judges.
  pub(crate) const fn unjudged() -> Self {
    Self::field(OTHER)
  }

  /// Goes through the containers of one element whose name `through` accepts.
  fn peel(mut self, through: impl Fn(Option<&str>) -> bool) -> Self {
    while let TypeShape::One(name, element) = self.shape {
      if !through(name.as_deref()) {
        break;
      }
      self = self.enter(name, element);
    }
    self
  }

  fn peel_pointers(self) -> Self {
    self.peel(|name| name.is_some_and(|name| POINTERS.contains(&name)))
  }

  fn peel_passing(self) -> Self {
    self.peel(|name| name.is_some_and(|name| PASSING.contains(&name)))
  }

  /// The element of a container of one, behind any pointers.
  pub(crate) fn element(self) -> Self {
    let at = self.peel_pointers();
    match at.shape {
      TypeShape::One(name, element) => at.enter(name, element),
      _ => Self { shape: OTHER, ..at },
    }
  }

  fn pair(self) -> (Self, Self) {
    let at = self.peel_pointers();
    match at.shape {
      TypeShape::Two(name, pair) => (at.enter(name, &pair.0), at.enter(name, &pair.1)),
      _ => {
        let other = Self { shape: OTHER, ..at };
        (other, other)
      }
    }
  }

  /// The refusal of a word that describes the type here, if it is a type parameter.
  fn refusal(self) -> Option<RefusalKind> {
    let TypeShape::Parameter(name) = self.shape else {
      return None;
    };
    Some(if self.contained {
      RefusalKind::ElementParameter {
        name: name.clone(),
        container: self.container.map(String::from),
      }
    } else {
      RefusalKind::Parameter(name.clone())
    })
  }

  /// The parameter that a `stream` here would be about.
  pub(crate) fn stream_parameter(self) -> Option<&'t str> {
    match self.peel_passing().shape {
      TypeShape::Parameter(name) => Some(name),
      _ => None,
    }
  }

  /// The parameter that is the type here, behind any pointers.
  pub(crate) fn pointed_parameter(self) -> Option<&'t str> {
    match self.peel_pointers().shape {
      TypeShape::Parameter(name) => Some(name),
      _ => None,
    }
  }

  pub(crate) fn parameter_refusal(self) -> Option<RefusalKind> {
    self.peel_pointers().refusal()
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
    let mut seen: Vec<&str> = Vec::new();
    let rust = self.front == Front::Rust;
    for &entry in entries {
      let word = entry.word().value().as_str();
      if seen.contains(&word) {
        self.refuse_word(RefusalKind::Twice(word.to_owned()), entry);
        continue;
      }
      seen.push(word);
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
    if !self.binary(entry) {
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
          let element = at.peel(|_| true);
          self.not_a_parameter(element, packed);
        }
        inside = whole.inside;
      }
      inside
    } else if let Some((leaf, entry)) = leaf {
      self.not_a_parameter(at.peel_pointers(), entry);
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
        && self.not_a_parameter(at.peel_passing(), entry)
      {
        options.wire = Some(Spanned::new(wire, entry.word().span().clone()));
      }
      if let Some((path, entry)) = sorted.proxy
        && self.not_a_parameter(at.peel_pointers(), entry)
      {
        options.proxy = Some(Spanned::new(path.clone(), entry.word().span().clone()));
      }
      if let Some(entry) = sorted.packed
        && self.not_a_parameter(at.peel(|_| true), entry)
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
    let at = if self.not_a_parameter(at.peel_pointers(), entry) {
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
        at.element(),
      ))),
      LayerWord::List => Inside::List(Box::new(self.layer(&entries, Level::List, at.element()))),
      LayerWord::Set => Inside::Set(Box::new(self.layer(&entries, Level::Set, at.element()))),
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
