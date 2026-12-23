//! Messages, interfaces, enums and unions.

use proc_macro2::Span;
use syn::Ident;

use crate::{
  entry::{Entry, Spanned, Value},
  field::{self, FieldCx, FieldModel, Flavors, Front, inline_capacity},
  layer::TypeShape,
  refusal::{Place, Refusal, RefusalKind, Takes, TypeWordFault},
  rust::Lending,
};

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

/// What the words of a type say.
#[derive(Debug, Clone)]
pub struct TypeOptions<S> {
  flavors: Flavors,
  lazy: Option<S>,
  unknown_inline: Option<Spanned<u32, S>>,
  crate_path: Option<syn::Path>,
  id: Option<Spanned<u32, S>>,
}

impl<S> TypeOptions<S> {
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
}

/// An item as its words describe it.
#[derive(Debug, Clone)]
pub enum ItemModel<S> {
  /// A message.
  Message(MessageModel<S>),
  /// An interface.
  Interface(InterfaceModel<S>),
  /// An enum.
  Enum(EnumModel<S>),
  /// A union.
  Union(UnionModel<S>),
}

/// What a type borrows.
#[derive(Debug, Clone)]
struct Borrowing<S> {
  borrows: Option<S>,
  unreadable: Option<S>,
  lent: Vec<Ident>,
}

/// A message.
#[derive(Debug, Clone)]
pub struct MessageModel<S> {
  options: TypeOptions<S>,
  borrowing: Borrowing<S>,
  fields: Vec<(Ident, FieldModel<S>)>,
}

impl<S> MessageModel<S> {
  /// The first lifetime parameter. `None`: the type owns what it holds.
  pub const fn borrows(&self) -> Option<&S> {
    self.borrowing.borrows.as_ref()
  }

  /// In a type that borrows, the first thing that no input can lend. With one, the type is written
  /// and never read.
  pub const fn unreadable(&self) -> Option<&S> {
    self.borrowing.unreadable.as_ref()
  }

  /// The lifetime parameters that an input has to outlive, for the type to be read from it. Without
  /// their `'`.
  pub fn lent(&self) -> &[Ident] {
    &self.borrowing.lent
  }

  /// The options of the type.
  pub const fn options(&self) -> &TypeOptions<S> {
    &self.options
  }

  /// The fields, in the order they are written.
  pub fn fields(&self) -> &[(Ident, FieldModel<S>)] {
    &self.fields
  }
}

/// An interface.
#[derive(Debug, Clone)]
pub struct InterfaceModel<S> {
  options: TypeOptions<S>,
  fields: Vec<(Ident, FieldModel<S>)>,
  implementors: Vec<Spanned<syn::Path, S>>,
}

impl<S> InterfaceModel<S> {
  /// The options of the type.
  pub const fn options(&self) -> &TypeOptions<S> {
    &self.options
  }

  /// The common fields, in the order they are written.
  pub fn fields(&self) -> &[(Ident, FieldModel<S>)] {
    &self.fields
  }

  /// The types that `implementors(..)` names.
  pub fn implementors(&self) -> &[Spanned<syn::Path, S>] {
    &self.implementors
  }
}

/// An enum.
#[derive(Debug, Clone)]
pub struct EnumModel<S> {
  options: TypeOptions<S>,
  values: Vec<(Ident, Option<Spanned<u32, S>>)>,
  unknown: Option<Ident>,
}

impl<S> EnumModel<S> {
  /// The options of the type.
  pub const fn options(&self) -> &TypeOptions<S> {
    &self.options
  }

  /// The values and their numbers. A number is `None` where no binary flavor is on.
  pub fn values(&self) -> &[(Ident, Option<Spanned<u32, S>>)] {
    &self.values
  }

  /// The `unknown` variant, if the enum is open.
  pub const fn unknown(&self) -> Option<&Ident> {
    self.unknown.as_ref()
  }
}

/// A union.
#[derive(Debug, Clone)]
pub struct UnionModel<S> {
  options: TypeOptions<S>,
  borrowing: Borrowing<S>,
  members: Vec<(Ident, Option<Spanned<u32, S>>)>,
  unknown: Option<Ident>,
}

impl<S> UnionModel<S> {
  /// The first lifetime parameter. `None`: the type owns what it holds.
  pub const fn borrows(&self) -> Option<&S> {
    self.borrowing.borrows.as_ref()
  }

  /// In a type that borrows, the first thing that no input can lend. With one, the type is written
  /// and never read.
  pub const fn unreadable(&self) -> Option<&S> {
    self.borrowing.unreadable.as_ref()
  }

  /// The lifetime parameters that an input has to outlive, for the type to be read from it. Without
  /// their `'`.
  pub fn lent(&self) -> &[Ident] {
    &self.borrowing.lent
  }

  /// The options of the type.
  pub const fn options(&self) -> &TypeOptions<S> {
    &self.options
  }

  /// The members and their numbers. A number is `None` where no binary flavor is on.
  pub fn members(&self) -> &[(Ident, Option<Spanned<u32, S>>)] {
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

struct Refusals<'r>(&'r mut Vec<Refusal<Span>>);

impl Refusals<'_> {
  fn add(&mut self, kind: RefusalKind, span: Span) {
    self.0.push(Refusal::new(kind, span));
  }

  fn word(&mut self, kind: RefusalKind, entry: &Entry<Span>) {
    self.add(kind, *entry.word().span());
  }

  fn wrong_value(&mut self, entry: &Entry<Span>, takes: Takes) {
    let word = entry.word().value().clone();
    self.word(RefusalKind::WrongValue(word, takes), entry);
  }

  /// A word that takes nothing.
  fn bare(&mut self, entry: &Entry<Span>) {
    if !matches!(entry.value(), Value::Bare) {
      self.wrong_value(entry, Takes::Nothing);
    }
  }

  /// A number from `min` to `u32::MAX`, or the refusal that `out` gives of it.
  fn number(
    &mut self,
    entry: &Entry<Span>,
    example: u32,
    min: u32,
    out: impl Fn(i128) -> RefusalKind,
  ) -> Option<Spanned<u32, Span>> {
    let Value::Integer(number) = entry.value() else {
      self.wrong_value(entry, Takes::Number(example));
      return None;
    };
    match u32::try_from(*number.value()) {
      Ok(value) if value >= min => Some(Spanned::new(value, *number.span())),
      _ => {
        self.add(out(*number.value()), *number.span());
        None
      }
    }
  }
}

/// The words of a type, before the form of the type is known.
#[derive(Default)]
struct TypeWords<'e> {
  flavors: Option<&'e Entry<Span>>,
  lazy: Option<&'e Entry<Span>>,
  unknown_inline: Option<&'e Entry<Span>>,
  crate_path: Option<&'e Entry<Span>>,
  id: Option<&'e Entry<Span>>,
  interface: Option<&'e Entry<Span>>,
  implementors: Option<&'e Entry<Span>>,
}

impl<'e> TypeWords<'e> {
  fn sort(words: &'e [Entry<Span>], out: &mut Refusals<'_>) -> Self {
    let mut sorted = Self::default();
    for entry in words {
      let word = entry.word().value().as_str();
      let slot = match word {
        "flavors" => &mut sorted.flavors,
        "lazy" => &mut sorted.lazy,
        "unknown_inline" => &mut sorted.unknown_inline,
        "crate" => &mut sorted.crate_path,
        "id" => &mut sorted.id,
        "interface" => &mut sorted.interface,
        "implementors" => &mut sorted.implementors,
        _ => {
          let kind = RefusalKind::UnknownWord(word.to_owned(), Place::Type);
          out.word(kind, entry);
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
}

fn flavors(entry: Option<&Entry<Span>>, out: &mut Refusals<'_>) -> Flavors {
  let Some(entry) = entry else {
    return Flavors::default();
  };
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
    Flavors::new(groto, json)
  } else {
    Flavors::default()
  }
}

/// Refuses the words that ask for a form that a type with borrowed fields does not have, and drops
/// them.
fn owned_forms_alone(words: &mut TypeWords<'_>, name: &str, out: &mut Refusals<'_>) {
  for slot in [
    &mut words.lazy,
    &mut words.unknown_inline,
    &mut words.interface,
  ] {
    if let Some(entry) = slot.take() {
      let word = entry.word().value().clone();
      let kind = RefusalKind::BorrowedForm {
        word,
        name: name.to_owned(),
      };
      out.word(kind, entry);
    }
  }
}

fn options(words: &TypeWords<'_>, flavors: Flavors, out: &mut Refusals<'_>) -> TypeOptions<Span> {
  let lazy = words.lazy.map(|entry| {
    out.bare(entry);
    *entry.word().span()
  });
  let unknown_inline = words.unknown_inline.and_then(|entry| {
    if !flavors.groto() {
      let word = entry.word().value().clone();
      out.word(RefusalKind::NoBinaryFlavor(word), entry);
      return None;
    }
    let size = out.number(entry, 64, 0, RefusalKind::HandleSize)?;
    if inline_capacity(i128::from(*size.value())).is_none() {
      out.add(
        RefusalKind::HandleSize(i128::from(*size.value())),
        *size.span(),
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
  TypeOptions {
    flavors,
    lazy,
    unknown_inline,
    crate_path,
    id,
  }
}

/// Refuses a word of a type that its form does not take.
fn placed(words: &TypeWords<'_>, kind: ItemKind, out: &mut Refusals<'_>) {
  use TypeWordFault as Fault;

  let mut refuse = |entry: Option<&Entry<Span>>, fault: Fault| {
    if let Some(entry) = entry {
      out.word(RefusalKind::MisplacedTypeWord(fault), entry);
    }
  };
  match kind {
    ItemKind::Message => refuse(words.implementors, Fault::ImplementorsWithoutInterface),
    ItemKind::Interface => refuse(words.id, Fault::IdOnInterface),
    ItemKind::Enum => {
      refuse(words.id, Fault::IdOnEnum);
      refuse(words.lazy, Fault::LazyOnEnum);
      refuse(words.interface, Fault::InterfaceOnEnum);
      refuse(words.implementors, Fault::ImplementorsWithoutInterface);
    }
    ItemKind::Union => {
      refuse(words.id, Fault::IdOnUnion);
      refuse(words.interface, Fault::InterfaceOnEnum);
      refuse(words.implementors, Fault::ImplementorsWithoutInterface);
    }
  }
}

fn implementors(
  entry: Option<&Entry<Span>>,
  params: &[String],
  out: &mut Refusals<'_>,
) -> Vec<Spanned<syn::Path, Span>> {
  let Some(entry) = entry else {
    return Vec::new();
  };
  let Value::Paths(paths) = entry.value() else {
    out.wrong_value(entry, Takes::Types);
    return Vec::new();
  };
  for path in paths {
    let mut segments = path.value().segments.iter();
    if path.value().leading_colon.is_none()
      && let Some(first) = segments.next()
      && params.contains(&first.ident.to_string())
      && segments.next().is_none_or(|next| next.ident == "NonNull")
    {
      let kind = RefusalKind::ParameterMember(plain(&first.ident));
      out.add(kind, *path.span());
    }
  }
  paths.clone()
}

fn fields(
  items: Vec<FieldItem>,
  flavors: Flavors,
  lending: &mut Lending<'_>,
  refusals: &mut Vec<Refusal<Span>>,
) -> Vec<(Ident, FieldModel<Span>)> {
  let mut tags: Vec<(u32, String)> = Vec::new();
  let mut fields = Vec::with_capacity(items.len());
  for item in items {
    let name = plain(&item.name);
    let cx = FieldCx::new(
      Front::Rust,
      item.name.span(),
      name.clone(),
      flavors,
      item.shape,
    );
    let model = field::read(&item.words, &cx, refusals);
    if let FieldModel::Kept(kept) = &model
      && let Some(span) = lending.look(&item.ty, Some(kept.layer()), kept.borrow().is_some())
    {
      let kind = RefusalKind::BorrowsWithoutLifetime(lending.name().to_owned());
      refusals.push(Refusal::new(kind, span));
    }
    if let FieldModel::Kept(kept) = &model
      && let Some(tag) = kept.tag()
    {
      match tags.iter().find(|(taken, _)| taken == tag.value()) {
        Some((taken, owner)) => {
          let kind = RefusalKind::TagTaken(*taken, owner.clone());
          refusals.push(Refusal::new(kind, *tag.span()));
        }
        None => tags.push((*tag.value(), name)),
      }
    }
    fields.push((item.name, model));
  }
  fields
}

/// The words of one variant.
struct VariantWords<'e> {
  number: Option<&'e Entry<Span>>,
  unknown: Option<&'e Entry<Span>>,
}

fn variant_words<'e>(
  item: &'e VariantItem,
  place: Place,
  out: &mut Refusals<'_>,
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
fn unmixed(variants: &[VariantItem], out: &mut Refusals<'_>) {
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
    out.add(RefusalKind::MixedVariants, variant.name.span());
  }
}

struct Variants {
  numbers: Vec<(Ident, Option<Spanned<u32, Span>>)>,
  unknown: Option<Ident>,
}

fn variants(
  items: &[VariantItem],
  kind: ItemKind,
  item: &Item,
  flavors: Flavors,
  out: &mut Refusals<'_>,
) -> Variants {
  let union = kind == ItemKind::Union;
  let place = if union { Place::Member } else { Place::Value };
  unmixed(items, out);
  let mut numbers = Vec::new();
  let mut taken: Vec<(u32, String)> = Vec::new();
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
          RefusalKind::UnknownVariantShape { union },
          variant.name.span(),
        );
      }
      unknown = unknown.or_else(|| Some(variant.name.clone()));
      continue;
    }
    if union && let Some((name, span)) = &variant.parameter {
      out.add(RefusalKind::ParameterMember(name.clone()), *span);
    }
    let number = match words.number {
      Some(entry) => {
        let min = u32::from(union);
        out.number(entry, 1, min, |number| match (union, number < 1) {
          (false, _) => RefusalKind::EnumNumberRange,
          (true, true) => RefusalKind::MemberNumberZero,
          (true, false) => RefusalKind::MemberNumberRange,
        })
      }
      None => {
        if flavors.groto() {
          let kind = RefusalKind::MissingNumber(plain(&variant.name));
          out.add(kind, variant.name.span());
        }
        None
      }
    };
    if let Some(number) = &number {
      match taken.iter().find(|(used, _)| used == number.value()) {
        Some((used, owner)) => {
          let kind = RefusalKind::NumberTaken(*used, owner.clone());
          out.add(kind, *number.span());
        }
        None => taken.push((*number.value(), plain(&variant.name))),
      }
    }
    numbers.push((variant.name.clone(), number));
  }
  if item.non_exhaustive && unknown.is_none() {
    out.add(RefusalKind::NoUnknownVariant { union }, item.name.span());
  }
  Variants { numbers, unknown }
}

/// What the walk over the fields found.
fn borrowing(lending: Lending<'_>, item: &Item) -> Borrowing<Span> {
  Borrowing {
    borrows: item.lifetimes.first().map(syn::Lifetime::span),
    unreadable: lending.unreadable(),
    lent: lending.lent(),
  }
}

/// Reads an item, adding its faults to `refusals`. The model is meaningful only if it added none.
pub(crate) fn read(mut item: Item, refusals: &mut Vec<Refusal<Span>>) -> ItemModel<Span> {
  let mut out = Refusals(refusals);
  let entries = std::mem::take(&mut item.words);
  let mut words = TypeWords::sort(&entries, &mut out);
  let interface = words.interface.is_some();
  if !item.lifetimes.is_empty() {
    owned_forms_alone(&mut words, &plain(&item.name), &mut out);
  }
  let flavors = flavors(words.flavors, &mut out);
  let options = options(&words, flavors, &mut out);
  let body = std::mem::replace(&mut item.body, Body::Unnamed);
  let name = plain(&item.name);
  let mut lending = Lending::new(&name, &item.lifetimes);

  match body {
    Body::Variants(items) => {
      let kind = kind_of_variants(&items);
      placed(&words, kind, &mut out);
      let read = variants(&items, kind, &item, flavors, &mut out);
      if kind == ItemKind::Union {
        for variant in &items {
          for ty in &variant.types {
            if let Some(span) = lending.look::<Span>(ty, None, false) {
              out.add(RefusalKind::BorrowsWithoutLifetime(name.clone()), span);
            }
          }
        }
        ItemModel::Union(UnionModel {
          borrowing: borrowing(lending, &item),
          options,
          members: read.numbers,
          unknown: read.unknown,
        })
      } else {
        ItemModel::Enum(EnumModel {
          options,
          values: read.numbers,
          unknown: read.unknown,
        })
      }
    }
    body => {
      if let Some(entry) = words.interface {
        out.bare(entry);
      }
      let kind = if interface {
        ItemKind::Interface
      } else {
        ItemKind::Message
      };
      placed(&words, kind, &mut out);
      let implementors = implementors(words.implementors, &item.params, &mut out);
      let fields = match body {
        Body::Named(items) => fields(items, flavors, &mut lending, out.0),
        _ => {
          out.add(RefusalKind::NoNamedFields, item.name.span());
          Vec::new()
        }
      };
      if interface {
        ItemModel::Interface(InterfaceModel {
          options,
          fields,
          implementors,
        })
      } else {
        ItemModel::Message(MessageModel {
          borrowing: borrowing(lending, &item),
          options,
          fields,
        })
      }
    }
  }
}
