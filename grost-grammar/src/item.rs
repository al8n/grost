//! Messages, interfaces, enums and unions.

use std::{collections::BTreeSet, ops::RangeInclusive};

use proc_macro2::Span;
use syn::Ident;

use crate::{
  entry::{Entry, Spanned, Value},
  field::{self, FieldCx, FieldModel, Flavors, Front, SkippedField, inline_capacity},
  layer::{Layer, TypeShape},
  places::{Carrier, Number, Numbered, Places, check},
  refusal::{Opened, Place, Refusal, RefusalKind, Takes, TypeWordFault},
  rust::{Lending, mentions_param, primitive_name},
};

/// What `allocator` on a type says about where the type takes its memory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AllocatorWord {
  /// `#[grost(allocator)]`: owns no memory itself, and is read under every allocator.
  Any,
  /// `#[grost(allocator = A)]`: `A` is a declared type parameter of the item.
  Parameter(Ident),
  /// `#[grost(allocator = crate::Lane)]`: a concrete allocator type.
  Fixed(syn::Path),
}

/// What an item is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
  /// A struct with named fields.
  Message,
  /// A struct of common fields that says `interface`.
  Interface,
  /// An enum whose variants are empty.
  Enum,
  /// An enum whose variants each hold one message.
  Union,
}

/// The type of an enum's numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Repr {
  /// `u8`.
  U8,
  /// `u16`.
  U16,
  /// `u32`, where no word names one.
  #[default]
  U32,
  /// `i8`.
  I8,
  /// `i16`.
  I16,
  /// `i32`.
  I32,
}

impl Repr {
  const ALL: [Self; 6] = [
    Self::U8,
    Self::U16,
    Self::U32,
    Self::I8,
    Self::I16,
    Self::I32,
  ];

  /// The type as it is written.
  pub const fn written(self) -> &'static str {
    match self {
      Self::U8 => "u8",
      Self::U16 => "u16",
      Self::U32 => "u32",
      Self::I8 => "i8",
      Self::I16 => "i16",
      Self::I32 => "i32",
    }
  }

  /// The numbers that the type holds.
  pub const fn range(self) -> RangeInclusive<i64> {
    match self {
      Self::U8 => 0..=u8::MAX as i64,
      Self::U16 => 0..=u16::MAX as i64,
      Self::U32 => 0..=u32::MAX as i64,
      Self::I8 => i8::MIN as i64..=i8::MAX as i64,
      Self::I16 => i16::MIN as i64..=i16::MAX as i64,
      Self::I32 => i32::MIN as i64..=i32::MAX as i64,
    }
  }

  fn from_written(written: &str) -> Option<Self> {
    Self::ALL.into_iter().find(|repr| repr.written() == written)
  }

  /// The types that hold every one of `numbers`.
  pub(crate) fn holding(numbers: impl Iterator<Item = i64> + Clone) -> Vec<Self> {
    Self::ALL
      .into_iter()
      .filter(|repr| numbers.clone().all(|number| repr.range().contains(&number)))
      .collect()
  }
}

/// What the words of a type say.
#[derive(Debug, Clone)]
pub struct TypeOptions<S> {
  pub(crate) front: Front,
  pub(crate) kind: ItemKind,
  pub(crate) name: String,
  pub(crate) flavors: Flavors,
  /// Whether `flavors` was refused. Both flavors then count as on.
  pub(crate) flavors_refused: bool,
  lazy: Option<S>,
  unknown_inline: Option<Spanned<u32, S>>,
  crate_path: Option<syn::Path>,
  id: Option<Spanned<u32, S>>,
  repr: Option<Spanned<Repr, S>>,
  repr_refused: bool,
  pub(crate) reserved: Vec<Spanned<u32, S>>,
  /// Where `reserved` stands, on a type that takes it.
  pub(crate) reserved_at: Option<S>,
  keep_source: Option<S>,
  non_exhaustive: Option<S>,
  allocator: Option<Spanned<AllocatorWord, S>>,
  needs: Vec<Spanned<syn::Path, S>>,
}

impl<S> TypeOptions<S> {
  /// Where a schema opens an enum or a union. Rust has its own word for that.
  pub const fn non_exhaustive(&self) -> Option<&S> {
    self.non_exhaustive.as_ref()
  }

  /// Where `keep_source` stands on the type. It then means each field.
  pub const fn keep_source(&self) -> Option<&S> {
    self.keep_source.as_ref()
  }

  /// The numbers of fields, or of members, that are gone.
  ///
  /// A type that implements an interface reserves, in its first version, the tags that the
  /// interface may yet get: a new field of the interface is a new field of that type too, and with
  /// a low tag it moves the places of the type's own fields. And a reserved number costs a bit for
  /// good, one byte in a selector for each seven places below the highest one that it names. Nothing
  /// checks either, because one version of one type does not show them.
  pub fn reserved(&self) -> &[Spanned<u32, S>] {
    &self.reserved
  }

  /// The type that `repr` names.
  pub const fn repr(&self) -> Option<&Spanned<Repr, S>> {
    self.repr.as_ref()
  }

  /// The type of an enum's numbers, or `None` where `repr` was refused.
  pub(crate) fn repr_of_numbers(&self) -> Option<Repr> {
    match &self.repr {
      Some(repr) => Some(*repr.value()),
      None => (!self.repr_refused).then(Repr::default),
    }
  }

  /// The flavors of the type.
  pub const fn flavors(&self) -> Flavors {
    self.flavors
  }

  /// Where `lazy` stands.
  pub const fn lazy(&self) -> Option<&S> {
    self.lazy.as_ref()
  }

  /// The handle size of `unknown_inline`.
  pub const fn unknown_inline(&self) -> Option<&Spanned<u32, S>> {
    self.unknown_inline.as_ref()
  }

  /// The path of `crate`.
  pub const fn crate_path(&self) -> Option<&syn::Path> {
    self.crate_path.as_ref()
  }

  /// The type's id.
  pub const fn id(&self) -> Option<&Spanned<u32, S>> {
    self.id.as_ref()
  }

  /// What `allocator` says about where the type takes its memory.
  pub const fn allocator(&self) -> Option<&Spanned<AllocatorWord, S>> {
    self.allocator.as_ref()
  }

  /// The field types whose allocator bounds `needs(..)` carries forward.
  pub fn needs(&self) -> &[Spanned<syn::Path, S>] {
    &self.needs
  }
}

/// An item as its words describe it.
#[derive(Debug, Clone)]
pub enum ItemModel {
  /// A message.
  Message(MessageModel),
  /// An interface.
  Interface(InterfaceModel),
  /// An enum.
  Enum(EnumModel),
  /// A union.
  Union(UnionModel),
}

/// What a type borrows.
#[derive(Debug, Clone)]
struct Borrowing {
  borrows: Option<Span>,
  unreadable: Option<Span>,
  lent: Vec<Ident>,
}

/// A field of a message or an interface.
#[derive(Debug, Clone)]
pub struct Field {
  name: Ident,
  model: FieldModel,
}

impl Field {
  /// The field's name.
  pub const fn name(&self) -> &Ident {
    &self.name
  }

  /// What its words say.
  pub const fn model(&self) -> &FieldModel {
    &self.model
  }
}

/// A value of an enum.
#[derive(Debug, Clone)]
pub struct EnumValue {
  name: Ident,
  number: Option<Spanned<i64, Span>>,
}

impl EnumValue {
  /// The value's name.
  pub const fn name(&self) -> &Ident {
    &self.name
  }

  /// Its number, inside the range of the enum's [`repr`](EnumModel::repr). `None` where no binary
  /// flavor is on.
  pub const fn number(&self) -> Option<&Spanned<i64, Span>> {
    self.number.as_ref()
  }
}

/// A member of a union.
#[derive(Debug, Clone)]
pub struct UnionMember {
  name: Ident,
  number: Option<Spanned<u32, Span>>,
}

impl UnionMember {
  /// The member's name.
  pub const fn name(&self) -> &Ident {
    &self.name
  }

  /// Its number. `None` where no binary flavor is on.
  pub const fn number(&self) -> Option<&Spanned<u32, Span>> {
    self.number.as_ref()
  }
}

/// A message.
#[derive(Debug, Clone)]
pub struct MessageModel {
  options: TypeOptions<Span>,
  borrowing: Borrowing,
  fields: Vec<Field>,
  places: Option<Places>,
}

impl MessageModel {
  /// The places of the fields. `None` where there are fields and none has a tag: a place is then a
  /// position in the source.
  pub const fn places(&self) -> Option<&Places> {
    self.places.as_ref()
  }

  /// The first lifetime parameter. `None`: the type owns what it holds.
  pub const fn borrows(&self) -> Option<&Span> {
    self.borrowing.borrows.as_ref()
  }

  /// In a type that borrows, the first thing that no input can lend. With one, the type is written
  /// and never read.
  pub const fn unreadable(&self) -> Option<&Span> {
    self.borrowing.unreadable.as_ref()
  }

  /// The lifetime parameters that an input has to outlive, for the type to be read from it. Without
  /// their `'`.
  pub fn lent(&self) -> &[Ident] {
    &self.borrowing.lent
  }

  /// The options of the type.
  pub const fn options(&self) -> &TypeOptions<Span> {
    &self.options
  }

  /// The fields, in the order they are written.
  pub fn fields(&self) -> &[Field] {
    &self.fields
  }
}

/// An interface.
#[derive(Debug, Clone)]
pub struct InterfaceModel {
  options: TypeOptions<Span>,
  fields: Vec<Field>,
  implementors: Vec<Spanned<syn::Path, Span>>,
  places: Option<Places>,
}

impl InterfaceModel {
  /// The places of the common fields. `None` where there are fields and none has a tag.
  pub const fn places(&self) -> Option<&Places> {
    self.places.as_ref()
  }

  /// The options of the type.
  pub const fn options(&self) -> &TypeOptions<Span> {
    &self.options
  }

  /// The common fields, in the order they are written.
  pub fn fields(&self) -> &[Field] {
    &self.fields
  }

  /// The types that `implementors(..)` names.
  pub fn implementors(&self) -> &[Spanned<syn::Path, Span>] {
    &self.implementors
  }
}

/// An enum.
#[derive(Debug, Clone)]
pub struct EnumModel {
  options: TypeOptions<Span>,
  values: Vec<EnumValue>,
  unknown: Option<Ident>,
}

impl EnumModel {
  /// The options of the type.
  pub const fn options(&self) -> &TypeOptions<Span> {
    &self.options
  }

  /// The type of the enum's numbers: `u32` where no word names one.
  pub fn repr(&self) -> Repr {
    self
      .options
      .repr
      .as_ref()
      .map_or_else(Repr::default, |repr| *repr.value())
  }

  /// The values, in the order they are written.
  pub fn values(&self) -> &[EnumValue] {
    &self.values
  }

  /// The `unknown` variant, if the enum is open.
  pub const fn unknown(&self) -> Option<&Ident> {
    self.unknown.as_ref()
  }
}

/// A union.
#[derive(Debug, Clone)]
pub struct UnionModel {
  options: TypeOptions<Span>,
  borrowing: Borrowing,
  members: Vec<UnionMember>,
  unknown: Option<Ident>,
  places: Option<Places>,
}

impl UnionModel {
  /// The places of the members. `None` where there are members and none has a number.
  pub const fn places(&self) -> Option<&Places> {
    self.places.as_ref()
  }

  /// The first lifetime parameter. `None`: the type owns what it holds.
  pub const fn borrows(&self) -> Option<&Span> {
    self.borrowing.borrows.as_ref()
  }

  /// In a type that borrows, the first thing that no input can lend. With one, the type is written
  /// and never read.
  pub const fn unreadable(&self) -> Option<&Span> {
    self.borrowing.unreadable.as_ref()
  }

  /// The lifetime parameters that an input has to outlive, for the type to be read from it. Without
  /// their `'`.
  pub fn lent(&self) -> &[Ident] {
    &self.borrowing.lent
  }

  /// The options of the type.
  pub const fn options(&self) -> &TypeOptions<Span> {
    &self.options
  }

  /// The members, in the order they are written.
  pub fn members(&self) -> &[UnionMember] {
    &self.members
  }

  /// The `unknown` variant, if the union is open.
  pub const fn unknown(&self) -> Option<&Ident> {
    self.unknown.as_ref()
  }
}

/// A derive's input, taken apart.
pub(crate) struct Item {
  pub(crate) name: Ident,
  /// The lifetime parameters, as they are declared.
  pub(crate) lifetimes: Vec<syn::Lifetime>,
  pub(crate) params: Vec<String>,
  pub(crate) words: Vec<Entry<Span>>,
  pub(crate) body: Body,
  pub(crate) non_exhaustive: bool,
}

pub(crate) enum Body {
  Named(Vec<FieldItem>),
  Variants(Vec<VariantItem>),
  /// A tuple struct, a unit struct or a `union`.
  Unnamed,
}

pub(crate) struct FieldItem {
  pub(crate) name: Ident,
  pub(crate) words: Vec<Entry<Span>>,
  pub(crate) shape: TypeShape,
  pub(crate) ty: syn::Type,
}

pub(crate) struct VariantItem {
  pub(crate) name: Ident,
  pub(crate) words: Vec<Entry<Span>>,
  /// How many things the variant holds.
  pub(crate) holds: usize,
  /// Whether the one thing it holds has a name.
  pub(crate) named: bool,
  /// The types of what it holds.
  pub(crate) types: Vec<syn::Type>,
  /// The type parameter that is all the variant holds, and where it is written.
  pub(crate) parameter: Option<(String, Span)>,
}

/// An identifier without `r#`.
pub(crate) fn plain(ident: &Ident) -> String {
  let name = ident.to_string();
  match name.strip_prefix("r#") {
    Some(name) => name.to_owned(),
    None => name,
  }
}

struct Refusals<'r, S>(&'r mut Vec<Refusal<S>>);

impl<S: Clone> Refusals<'_, S> {
  fn add(&mut self, kind: RefusalKind, span: &S) {
    self.0.push(Refusal::new(kind, span.clone()));
  }

  fn word(&mut self, kind: RefusalKind, entry: &Entry<S>) {
    self.add(kind, entry.word().span());
  }

  fn wrong_value(&mut self, entry: &Entry<S>, takes: Takes) {
    let word = entry.word().value().clone();
    self.word(RefusalKind::WrongValue(word, takes), entry);
  }

  /// A word that takes nothing.
  fn bare(&mut self, entry: &Entry<S>) {
    if !matches!(entry.value(), Value::Bare) {
      self.wrong_value(entry, Takes::Nothing);
    }
  }

  /// A word about the binary form, which a type without a binary flavor does not take.
  fn binary(&mut self, flavors: Flavors, entry: &Entry<S>) -> bool {
    if flavors.groto() {
      return true;
    }
    let word = entry.word().value().clone();
    self.word(RefusalKind::NoBinaryFlavor(word), entry);
    false
  }

  /// A number from `min` to `u32::MAX`, or the refusal that `out` gives of it.
  fn number(
    &mut self,
    entry: &Entry<S>,
    example: u32,
    min: u32,
    out: impl Fn(i128) -> RefusalKind,
  ) -> Option<Spanned<u32, S>> {
    let Value::Integer(number) = entry.value() else {
      self.wrong_value(entry, Takes::Number(example));
      return None;
    };
    match u32::try_from(*number.value()) {
      Ok(value) if value >= min => Some(Spanned::new(value, number.span().clone())),
      _ => {
        self.add(out(*number.value()), number.span());
        None
      }
    }
  }
}

/// What the words of a type are read in.
#[derive(Debug, Clone)]
pub struct TypeCx<S> {
  front: Front,
  kind: ItemKind,
  name: Spanned<String, S>,
  flavors: Flavors,
  borrows: bool,
}

impl<S> TypeCx<S> {
  /// The type called `name`, of the form `kind`, with `flavors`.
  pub const fn new(kind: ItemKind, name: Spanned<String, S>, flavors: Flavors) -> Self {
    Self {
      front: Front::SchemaOutput,
      kind,
      name,
      flavors,
      borrows: false,
    }
  }

  /// A derive's input, and whether it has a lifetime parameter. Its flavors are those that the word
  /// `flavors` names.
  pub(crate) const fn rust(kind: ItemKind, name: Spanned<String, S>, borrows: bool) -> Self {
    Self {
      front: Front::Rust,
      kind,
      name,
      flavors: Flavors::GROTO,
      borrows,
    }
  }

  /// What the type is.
  pub const fn kind(&self) -> ItemKind {
    self.kind
  }

  /// The type's name, and where it stands.
  pub const fn name(&self) -> &Spanned<String, S> {
    &self.name
  }

  /// The flavors of the type.
  pub const fn flavors(&self) -> Flavors {
    self.flavors
  }
}

/// Reads the words of a type. Numbers that a file beside the schema reserves go into the entry
/// `reserved`, with those that the schema writes.
///
/// # Errors
///
/// Every fault that the words have, each at its own position.
pub fn type_words<S: Clone>(
  entries: &[Entry<S>],
  cx: &TypeCx<S>,
) -> Result<TypeOptions<S>, Vec<Refusal<S>>> {
  let mut refusals = Vec::new();
  let read = read_type(entries, cx, &mut refusals);
  if refusals.is_empty() {
    Ok(read.options)
  } else {
    Err(refusals)
  }
}

/// [`type_words`], adding its faults to `refusals`.
pub(crate) fn type_words_into<S: Clone>(
  entries: &[Entry<S>],
  cx: &TypeCx<S>,
  refusals: &mut Vec<Refusal<S>>,
) -> TypeOptions<S> {
  read_type(entries, cx, refusals).options
}

/// The words of a type, as they stand.
struct TypeWords<'e, S> {
  flavors: Option<&'e Entry<S>>,
  lazy: Option<&'e Entry<S>>,
  unknown_inline: Option<&'e Entry<S>>,
  crate_path: Option<&'e Entry<S>>,
  id: Option<&'e Entry<S>>,
  repr: Option<&'e Entry<S>>,
  reserved: Option<&'e Entry<S>>,
  keep_source: Option<&'e Entry<S>>,
  non_exhaustive: Option<&'e Entry<S>>,
  interface: Option<&'e Entry<S>>,
  implementors: Option<&'e Entry<S>>,
  allocator: Option<&'e Entry<S>>,
  needs: Option<&'e Entry<S>>,
}

impl<'e, S: Clone> TypeWords<'e, S> {
  fn sort(words: &'e [Entry<S>], front: Front, out: &mut Refusals<'_, S>) -> Self {
    let mut sorted = Self {
      flavors: None,
      lazy: None,
      unknown_inline: None,
      crate_path: None,
      id: None,
      repr: None,
      reserved: None,
      keep_source: None,
      non_exhaustive: None,
      interface: None,
      implementors: None,
      allocator: None,
      needs: None,
    };
    let rust = front == Front::Rust;
    for entry in words {
      let word = entry.word().value().as_str();
      let slot = match word {
        "flavors" if rust => &mut sorted.flavors,
        "lazy" if rust => &mut sorted.lazy,
        "unknown_inline" if rust => &mut sorted.unknown_inline,
        "unknownInline" if !rust => &mut sorted.unknown_inline,
        "crate" if rust => &mut sorted.crate_path,
        "id" if rust => &mut sorted.id,
        "repr" => &mut sorted.repr,
        "reserved" => &mut sorted.reserved,
        "keep_source" if rust => &mut sorted.keep_source,
        "keepSource" if !rust => &mut sorted.keep_source,
        "nonExhaustive" if !rust => &mut sorted.non_exhaustive,
        "interface" if rust => &mut sorted.interface,
        "implementors" if rust => &mut sorted.implementors,
        "allocator" if rust => &mut sorted.allocator,
        "needs" if rust => &mut sorted.needs,
        _ => {
          let place = if rust { Place::Type } else { Place::SchemaType };
          out.word(RefusalKind::UnknownWord(word.to_owned(), place), entry);
          continue;
        }
      };
      if slot.is_some() {
        out.word(RefusalKind::Twice(word.to_owned()), entry);
      } else {
        *slot = Some(entry);
      }
    }
    sorted
  }

  /// Refuses the words that a type of this form does not take, and drops them.
  fn placed(&mut self, kind: ItemKind, out: &mut Refusals<'_, S>) {
    use TypeWordFault as Fault;

    let mut refuse = |slot: &mut Option<&Entry<S>>, fault: Fault| {
      if let Some(entry) = slot.take() {
        out.word(RefusalKind::MisplacedTypeWord(fault), entry);
      }
    };
    if kind != ItemKind::Enum {
      refuse(&mut self.repr, Fault::ReprOffEnum);
    }
    match kind {
      ItemKind::Message => {
        refuse(&mut self.implementors, Fault::ImplementorsWithoutInterface);
        refuse(&mut self.non_exhaustive, Fault::NonExhaustiveOffEnum);
      }
      ItemKind::Interface => {
        refuse(&mut self.id, Fault::IdOnInterface);
        refuse(&mut self.non_exhaustive, Fault::NonExhaustiveOffEnum);
      }
      ItemKind::Enum => {
        refuse(&mut self.id, Fault::IdOnEnum);
        refuse(&mut self.lazy, Fault::LazyOnEnum);
        refuse(&mut self.reserved, Fault::ReservedOnEnum);
        refuse(&mut self.interface, Fault::InterfaceOnEnum);
        refuse(&mut self.implementors, Fault::ImplementorsWithoutInterface);
        refuse(&mut self.allocator, Fault::AllocatorOnEnum);
        refuse(&mut self.needs, Fault::NeedsOnEnum);
      }
      ItemKind::Union => {
        refuse(&mut self.id, Fault::IdOnUnion);
        refuse(&mut self.interface, Fault::InterfaceOnEnum);
        refuse(&mut self.implementors, Fault::ImplementorsWithoutInterface);
      }
    }
    let union = kind == ItemKind::Union;
    if union || kind == ItemKind::Enum {
      if let Some(entry) = self.keep_source.take() {
        let word = entry.word().value().clone();
        out.word(RefusalKind::KeepSourceMisplaced(word), entry);
      }
      if let Some(entry) = self.unknown_inline.take() {
        let word = entry.word().value().clone();
        out.word(RefusalKind::UnknownInlineMisplaced { word, union }, entry);
      }
    }
  }

  /// Refuses the words that ask for a form that a type with borrowed fields does not have, and
  /// drops them.
  fn owned_forms_alone(&mut self, name: &str, out: &mut Refusals<'_, S>) {
    for slot in [
      &mut self.lazy,
      &mut self.unknown_inline,
      &mut self.interface,
      &mut self.keep_source,
    ] {
      if let Some(entry) = slot.take() {
        let kind = RefusalKind::BorrowedForm {
          word: entry.word().value().clone(),
          name: name.to_owned(),
        };
        out.word(kind, entry);
      }
    }
  }
}

fn flavors<S: Clone>(entry: &Entry<S>, out: &mut Refusals<'_, S>) -> Flavors {
  let Value::Group(words) = entry.value() else {
    out.wrong_value(entry, Takes::Group);
    return Flavors::default();
  };
  if words.is_empty() {
    out.word(RefusalKind::UnknownFlavor, entry);
    return Flavors::default();
  }
  let (mut groto, mut json) = (false, false);
  for word in words {
    let slot = match word.word().value().as_str() {
      "groto" => &mut groto,
      "json" => &mut json,
      _ => {
        out.word(RefusalKind::UnknownFlavor, word);
        continue;
      }
    };
    if *slot {
      out.word(RefusalKind::UnknownFlavor, word);
    }
    *slot = true;
    out.bare(word);
  }
  // A list with no flavor in it has been refused, and the fields are read as if it were not there.
  if groto || json {
    Flavors::of(groto, json)
  } else {
    Flavors::default()
  }
}

/// The type that `repr` names: a word in Rust, a string in a schema.
fn read_repr<S: Clone>(
  entry: &Entry<S>,
  front: Front,
  out: &mut Refusals<'_, S>,
) -> Option<Spanned<Repr, S>> {
  let rust = front == Front::Rust;
  let (written, span) = match entry.value() {
    Value::Word(word) if rust => (word.value(), word.span()),
    Value::Text(text) if !rust => (text.value(), text.span()),
    _ => {
      let takes = if rust {
        Takes::Word("i32")
      } else {
        Takes::Quoted("i32")
      };
      out.wrong_value(entry, takes);
      return None;
    }
  };
  match Repr::from_written(written) {
    Some(repr) => Some(Spanned::new(repr, span.clone())),
    None => {
      out.add(RefusalKind::UnknownRepr, span);
      None
    }
  }
}

/// The numbers that `reserved` names, without those that are refused.
fn read_reserved<S: Clone>(
  entry: &Entry<S>,
  carrier: Carrier,
  out: &mut Refusals<'_, S>,
) -> Vec<Spanned<u32, S>> {
  let numbers = match entry.value() {
    Value::Integers(numbers) if !numbers.is_empty() => numbers,
    _ => {
      out.wrong_value(entry, Takes::Numbers);
      return Vec::new();
    }
  };
  let mut reserved: Vec<Spanned<u32, S>> = Vec::with_capacity(numbers.len());
  let mut seen = BTreeSet::new();
  for number in numbers {
    if let Some(kind) = carrier.out_of_range(*number.value()) {
      out.add(kind, number.span());
    } else if let Ok(value) = u32::try_from(*number.value()) {
      if seen.insert(value) {
        reserved.push(Spanned::new(value, number.span().clone()));
      } else {
        out.add(RefusalKind::ReservedTwice(value), number.span());
      }
    }
  }
  reserved
}

/// The words of a type, read.
struct TypeRead<'e, S> {
  options: TypeOptions<S>,
  implementors: Option<&'e Entry<S>>,
  allocator: Option<&'e Entry<S>>,
  needs: Option<&'e Entry<S>>,
}

fn read_type<'e, S: Clone>(
  entries: &'e [Entry<S>],
  cx: &TypeCx<S>,
  refusals: &mut Vec<Refusal<S>>,
) -> TypeRead<'e, S> {
  let mut out = Refusals(refusals);
  let mut words = TypeWords::sort(entries, cx.front, &mut out);
  words.placed(cx.kind, &mut out);
  if cx.borrows {
    words.owned_forms_alone(cx.name.value(), &mut out);
  }
  let before = out.0.len();
  let listed = words
    .flavors
    .map_or(cx.flavors, |entry| flavors(entry, &mut out));
  let flavors_refused = out.0.len() > before;
  let flavors = if flavors_refused {
    Flavors::GROTO.with(Flavors::JSON)
  } else {
    listed
  };
  let lazy = words.lazy.map(|entry| {
    out.bare(entry);
    entry.word().span().clone()
  });
  let unknown_inline = words.unknown_inline.and_then(|entry| {
    if !out.binary(flavors, entry) {
      return None;
    }
    let size = out.number(entry, 64, 0, RefusalKind::HandleSize)?;
    if inline_capacity(i128::from(*size.value())).is_none() {
      out.add(
        RefusalKind::HandleSize(i128::from(*size.value())),
        size.span(),
      );
      return None;
    }
    Some(size)
  });
  let crate_path = words.crate_path.and_then(|entry| match entry.value() {
    Value::Path(path) => Some(path.value().clone()),
    _ => {
      out.wrong_value(entry, Takes::Path);
      None
    }
  });
  let id = words
    .id
    .and_then(|entry| out.number(entry, 1, 1, |_| RefusalKind::IdRange));
  let keep_source = words.keep_source.and_then(|entry| {
    if !out.binary(flavors, entry) {
      return None;
    }
    out.bare(entry);
    Some(entry.word().span().clone())
  });
  let non_exhaustive = words.non_exhaustive.map(|entry| {
    out.bare(entry);
    entry.word().span().clone()
  });
  if let Some(entry) = words.interface {
    out.bare(entry);
  }
  let repr = words
    .repr
    .and_then(|entry| read_repr(entry, cx.front, &mut out));
  let repr_refused = words.repr.is_some() && repr.is_none();
  let carrier = if cx.kind == ItemKind::Union {
    Carrier::Members
  } else {
    Carrier::Fields
  };
  let reserved = words
    .reserved
    .map_or_else(Vec::new, |entry| read_reserved(entry, carrier, &mut out));
  TypeRead {
    options: TypeOptions {
      front: cx.front,
      kind: cx.kind,
      name: cx.name.value().clone(),
      flavors,
      flavors_refused,
      lazy,
      unknown_inline,
      crate_path,
      id,
      repr,
      repr_refused,
      reserved,
      reserved_at: words.reserved.map(|entry| entry.word().span().clone()),
      keep_source,
      non_exhaustive,
      allocator: None,
      needs: Vec::new(),
    },
    implementors: words.implementors,
    allocator: words.allocator,
    needs: words.needs,
  }
}

/// If `path` is a bare declared type parameter of the item, returns its identifier.
fn declared_param(path: &syn::Path, params: &[String]) -> Option<Ident> {
  if path.leading_colon.is_some() || path.segments.len() != 1 {
    return None;
  }
  let only = path.segments.first()?;
  (only.arguments.is_none() && params.contains(&plain(&only.ident))).then(|| only.ident.clone())
}

fn read_allocator(
  entry: Option<&Entry<Span>>,
  params: &[String],
  out: &mut Refusals<'_, Span>,
) -> Option<Spanned<AllocatorWord, Span>> {
  let entry = entry?;
  match entry.value() {
    Value::Bare => Some(Spanned::new(AllocatorWord::Any, *entry.word().span())),
    Value::Path(path) => {
      let word = match declared_param(path.value(), params) {
        Some(ident) => AllocatorWord::Parameter(ident),
        None => AllocatorWord::Fixed(path.value().clone()),
      };
      Some(Spanned::new(word, *path.span()))
    }
    _ => {
      out.wrong_value(entry, Takes::Allocator);
      None
    }
  }
}

fn read_needs(
  entry: Option<&Entry<Span>>,
  had_allocator: bool,
  allocator: Option<&Spanned<AllocatorWord, Span>>,
  params: &[String],
  out: &mut Refusals<'_, Span>,
) -> Vec<Spanned<syn::Path, Span>> {
  let Some(entry) = entry else {
    return Vec::new();
  };
  if !had_allocator {
    out.word(
      RefusalKind::MisplacedTypeWord(TypeWordFault::NeedsWithoutAllocator),
      entry,
    );
    return Vec::new();
  }
  if let Some(allocator) = allocator
    && matches!(allocator.value(), AllocatorWord::Fixed(_))
  {
    out.word(
      RefusalKind::MisplacedTypeWord(TypeWordFault::NeedsWithFixedAllocator),
      entry,
    );
    return Vec::new();
  }
  let paths = match entry.value() {
    Value::Paths(paths) if !paths.is_empty() => paths,
    _ => {
      out.wrong_value(entry, Takes::Types);
      return Vec::new();
    }
  };
  for path in paths {
    let mut segments = path.value().segments.iter();
    if path.value().leading_colon.is_none()
      && let Some(first) = segments.next()
      && params.contains(&plain(&first.ident))
      && segments
        .next()
        .is_none_or(|next| plain(&next.ident) == "NonNull")
      && segments.next().is_none()
    {
      out.add(RefusalKind::ParameterNeed(plain(&first.ident)), path.span());
    }
  }
  paths.clone()
}

fn implementors(
  entry: Option<&Entry<Span>>,
  params: &[String],
  out: &mut Refusals<'_, Span>,
) -> Vec<Spanned<syn::Path, Span>> {
  let Some(entry) = entry else {
    return Vec::new();
  };
  let paths = match entry.value() {
    Value::Paths(paths) if !paths.is_empty() => paths,
    _ => {
      out.wrong_value(entry, Takes::Types);
      return Vec::new();
    }
  };
  for path in paths {
    let mut segments = path.value().segments.iter();
    if path.value().leading_colon.is_none()
      && let Some(first) = segments.next()
      && params.contains(&plain(&first.ident))
      && segments
        .next()
        .is_none_or(|next| plain(&next.ident) == "NonNull")
    {
      let kind = RefusalKind::ParameterMember(plain(&first.ident), true);
      out.add(kind, path.span());
    }
  }
  paths.clone()
}

fn fields(
  items: Vec<FieldItem>,
  flavors: Flavors,
  lending: &mut Lending<'_>,
  borrows: bool,
  refusals: &mut Vec<Refusal<Span>>,
) -> (Vec<Field>, Vec<Numbered<Span>>) {
  let mut numbered = Vec::with_capacity(items.len());
  let mut fields = Vec::with_capacity(items.len());
  for item in items {
    let name = plain(&item.name);
    let span = item.name.span();
    let skipped = item.words.iter().any(|word| word.word().value() == "skip");
    if skipped && let Some(at) = field::skip(&item.words, flavors, refusals) {
      fields.push(Field {
        name: item.name,
        model: FieldModel::Skipped(SkippedField::new(at)),
      });
      continue;
    }
    let mut cx = FieldCx::rust(span, name.clone(), flavors, item.shape);
    if borrows {
      cx = cx.in_borrowing_type(lending.name().to_owned());
    }
    let model = field::read(&item.words, &cx, refusals);
    if let Some(found) = lending.look(&item.ty, Some(model.layer()), model.borrow().is_some()) {
      let kind = RefusalKind::BorrowsWithoutLifetime(lending.name().to_owned());
      refusals.push(Refusal::new(kind, found));
    }
    numbered.push(Numbered::new(name, span).with_words(&item.words));
    fields.push(Field {
      name: item.name,
      model: FieldModel::Kept(model),
    });
  }
  (fields, numbered)
}

/// The words of one variant.
struct VariantWords<'e> {
  number: Option<&'e Entry<Span>>,
  unknown: Option<&'e Entry<Span>>,
}

fn variant_words<'e>(
  item: &'e VariantItem,
  place: Place,
  out: &mut Refusals<'_, Span>,
) -> VariantWords<'e> {
  let mut sorted = VariantWords {
    number: None,
    unknown: None,
  };
  for entry in &item.words {
    let word = entry.word().value().as_str();
    let slot = match word {
      "number" => &mut sorted.number,
      "unknown" => &mut sorted.unknown,
      _ => {
        out.word(RefusalKind::UnknownWord(word.to_owned(), place), entry);
        continue;
      }
    };
    if slot.is_some() {
      out.word(RefusalKind::Twice(word.to_owned()), entry);
    } else {
      *slot = Some(entry);
    }
  }
  sorted
}

/// What a variant holds, as far as it matters for what the enum is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Holds {
  Nothing,
  One,
  Other,
}

fn holds(item: &VariantItem) -> Holds {
  match item.holds {
    0 => Holds::Nothing,
    1 if !item.named => Holds::One,
    _ => Holds::Other,
  }
}

/// Whether the variant says `unknown`.
fn is_unknown(item: &VariantItem) -> bool {
  item
    .words
    .iter()
    .any(|word| word.word().value() == "unknown")
}

fn kind_of_variants(variants: &[VariantItem]) -> ItemKind {
  match variants.iter().find(|variant| !is_unknown(variant)) {
    Some(first) if holds(first) == Holds::Nothing => ItemKind::Enum,
    Some(_) => ItemKind::Union,
    None if variants.iter().any(|variant| variant.holds == 2) => ItemKind::Union,
    None => ItemKind::Enum,
  }
}

/// Refuses the first variant that differs from the first one.
fn unmixed(variants: &[VariantItem], out: &mut Refusals<'_, Span>) {
  let mut counted = variants.iter().filter(|variant| !is_unknown(variant));
  let Some(first) = counted.next() else {
    return;
  };
  let reference = holds(first);
  let odd = if reference == Holds::Other {
    Some(first)
  } else {
    counted.find(|variant| holds(variant) != reference)
  };
  if let Some(variant) = odd {
    out.add(RefusalKind::MixedVariants, &variant.name.span());
  }
}

struct Variants {
  /// The members of a union.
  members: Vec<UnionMember>,
  /// The values of an enum.
  values: Vec<EnumValue>,
  unknown: Option<Ident>,
  /// Both again, as far as their numbers go.
  numbered: Vec<Numbered<Span>>,
}

/// What `entry` gives as the number of a variant. Its range is looked at with all the others.
fn variant_number(entry: &Entry<Span>, out: &mut Refusals<'_, Span>) -> Number<Span> {
  let Value::Integer(number) = entry.value() else {
    out.wrong_value(entry, Takes::Number(1));
    return Number::Refused;
  };
  // What does not fit in an `i64` is out of every range either way.
  let value = i64::try_from(*number.value()).unwrap_or(if number.value().is_negative() {
    i64::MIN
  } else {
    i64::MAX
  });
  Number::Given(Spanned::new(value, *number.span()))
}

/// The primitive integer that `ty` is, as it is written.
fn primitive_integer(ty: &syn::Type) -> Option<String> {
  const INTEGERS: &[&str] = &[
    "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128", "isize",
  ];
  match ty {
    syn::Type::Paren(inner) => primitive_integer(&inner.elem),
    syn::Type::Group(inner) => primitive_integer(&inner.elem),
    syn::Type::Path(path) if path.qself.is_none() => {
      let name = primitive_name(&path.path)?;
      INTEGERS.contains(&name.as_str()).then_some(name)
    }
    _ => None,
  }
}

fn variants(
  items: &[VariantItem],
  item: &Item,
  options: &TypeOptions<Span>,
  out: &mut Refusals<'_, Span>,
) -> Variants {
  let union = options.kind == ItemKind::Union;
  let repr = options.repr_of_numbers();
  let opened = if union {
    Opened::Union
  } else {
    Opened::Enum(repr.unwrap_or_default())
  };
  let range = repr.unwrap_or_default().range();
  let place = if union { Place::Member } else { Place::Value };
  unmixed(items, out);
  let mut members = Vec::new();
  let mut values = Vec::new();
  let mut numbered = Vec::new();
  let mut unknown = None;
  for variant in items {
    let words = variant_words(variant, place, out);
    if let Some(entry) = words.unknown {
      out.bare(entry);
      if let Some(number) = words.number {
        out.word(RefusalKind::NumberOnUnknownVariant, number);
      }
      if !item.non_exhaustive {
        out.word(RefusalKind::UnknownOnClosed { union }, entry);
      }
      let expected = if union { 2 } else { 1 };
      if unknown.is_some() || variant.holds != expected || variant.named {
        out.add(
          RefusalKind::UnknownVariantShape(opened),
          &variant.name.span(),
        );
      } else if let Opened::Enum(_) = opened
        && let Some(repr) = repr
        && let Some(ty) = variant.types.first()
        && primitive_integer(ty).is_some_and(|found| found != repr.written())
      {
        let kind = RefusalKind::UnknownVariantType {
          name: plain(&item.name),
          repr,
        };
        out.add(kind, &syn::spanned::Spanned::span(ty));
      }
      unknown = unknown.or_else(|| Some(variant.name.clone()));
      continue;
    }
    let number = words
      .number
      .map_or(Number::Missing, |entry| variant_number(entry, out));
    let given = match &number {
      Number::Given(number) => Some(number.clone()),
      _ => None,
    };
    let mut one =
      Numbered::new(plain(&variant.name), variant.name.span()).with_read(number.clone());
    if union && let Some((name, span)) = &variant.parameter {
      one = one.with_parameter(Spanned::new(name.clone(), *span));
    }
    numbered.push(one);
    let name = variant.name.clone();
    if union {
      members.push(UnionMember {
        name,
        number: given.and_then(|number| {
          let value = u32::try_from(*number.value())
            .ok()
            .filter(|value| *value >= 1)?;
          Some(Spanned::new(value, *number.span()))
        }),
      });
    } else {
      values.push(EnumValue {
        name,
        number: given.filter(|number| range.contains(number.value())),
      });
    }
  }
  if item.non_exhaustive && unknown.is_none() {
    out.add(RefusalKind::NoUnknownVariant(opened), &item.name.span());
  }
  Variants {
    members,
    values,
    unknown,
    numbered,
  }
}

/// What the walk over the fields found.
fn borrowing(lending: Lending<'_>, item: &Item) -> Borrowing {
  Borrowing {
    borrows: item.lifetimes.first().map(syn::Lifetime::span),
    unreadable: lending.unreadable(),
    lent: lending.lent(),
  }
}

/// Reads an item, adding its faults to `refusals`. The model is meaningful only if it added none.
pub(crate) fn read(mut item: Item, refusals: &mut Vec<Refusal<Span>>) -> ItemModel {
  let mut out = Refusals(refusals);
  let entries = std::mem::take(&mut item.words);
  let kind = match &item.body {
    Body::Variants(items) => kind_of_variants(items),
    _ if entries
      .iter()
      .any(|entry| entry.word().value() == "interface") =>
    {
      ItemKind::Interface
    }
    _ => ItemKind::Message,
  };
  let name = plain(&item.name);
  let cx = TypeCx::rust(
    kind,
    Spanned::new(name.clone(), item.name.span()),
    !item.lifetimes.is_empty(),
  );
  let TypeRead {
    mut options,
    implementors: implementors_word,
    allocator: allocator_word,
    needs: needs_word,
  } = read_type(&entries, &cx, out.0);
  options.allocator = read_allocator(allocator_word, &item.params, &mut out);
  options.needs = read_needs(
    needs_word,
    allocator_word.is_some(),
    options.allocator.as_ref(),
    &item.params,
    &mut out,
  );
  let flavors = options.flavors;
  let body = std::mem::replace(&mut item.body, Body::Unnamed);
  let mut lending = Lending::new(&name, &item.lifetimes);

  match body {
    Body::Variants(items) => {
      let read = variants(&items, &item, &options, &mut out);
      if kind == ItemKind::Union {
        if let Some(allocator) = &options.allocator
          && let AllocatorWord::Parameter(param) = allocator.value()
        {
          let used = items
            .iter()
            .flat_map(|variant| &variant.types)
            .any(|ty| mentions_param(ty, param));
          if !used {
            out.add(
              RefusalKind::UnusedAllocatorParameter(plain(param), Carrier::Members),
              allocator.span(),
            );
          }
        }
        for variant in &items {
          let unknown = is_unknown(variant);
          for (index, ty) in variant.types.iter().enumerate() {
            // What stands second in the `unknown` variant is bytes by its place, so an input can
            // lend it.
            let bytes =
              (unknown && index == 1).then(|| Layer::bytes(syn::spanned::Spanned::span(ty)));
            if let Some(span) = lending.look(ty, bytes.as_ref(), false) {
              out.add(RefusalKind::BorrowsWithoutLifetime(name.clone()), &span);
            }
          }
        }
        let places = check(&options, &read.numbered, out.0);
        ItemModel::Union(UnionModel {
          places,
          borrowing: borrowing(lending, &item),
          options,
          members: read.members,
          unknown: read.unknown,
        })
      } else {
        check(&options, &read.numbered, out.0);
        ItemModel::Enum(EnumModel {
          options,
          values: read.values,
          unknown: read.unknown,
        })
      }
    }
    body => {
      let implementors = implementors(implementors_word, &item.params, &mut out);
      let (fields, numbered) = match body {
        Body::Named(items) => {
          if let Some(allocator) = &options.allocator
            && let AllocatorWord::Parameter(param) = allocator.value()
          {
            let used = items.iter().any(|field| {
              let skipped = field.words.iter().any(|word| word.word().value() == "skip");
              !skipped && mentions_param(&field.ty, param)
            });
            if !used {
              out.add(
                RefusalKind::UnusedAllocatorParameter(plain(param), Carrier::Fields),
                allocator.span(),
              );
            }
          }
          let borrows = !item.lifetimes.is_empty();
          fields(items, flavors, &mut lending, borrows, out.0)
        }
        _ => {
          out.add(RefusalKind::NoNamedFields, &item.name.span());
          (Vec::new(), Vec::new())
        }
      };
      let places = check(&options, &numbered, out.0);
      if kind == ItemKind::Interface {
        ItemModel::Interface(InterfaceModel {
          options,
          fields,
          implementors,
          places,
        })
      } else {
        ItemModel::Message(MessageModel {
          borrowing: borrowing(lending, &item),
          options,
          fields,
          places,
        })
      }
    }
  }
}
