//! The names that grost generates, and two that are equal.

use crate::{
  item::ItemKind,
  refusal::{Refusal, RefusalKind},
};

/// An item, as far as its names depend on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Named<'m> {
  kind: ItemKind,
  name: &'m str,
  borrows: bool,
}

impl<'m> Named<'m> {
  /// The item called `name`.
  pub const fn new(kind: ItemKind, name: &'m str) -> Self {
    Self {
      kind,
      name,
      borrows: false,
    }
  }

  /// The same item, with a lifetime parameter.
  pub const fn borrowing(mut self) -> Self {
    self.borrows = true;
    self
  }

  /// What the item is.
  pub const fn kind(&self) -> ItemKind {
    self.kind
  }

  /// The item's name.
  pub const fn name(&self) -> &'m str {
    self.name
  }

  /// Whether the type has a lifetime parameter.
  pub const fn borrows(&self) -> bool {
    self.borrows
  }
}

/// The names of a message or a union that borrows, each as what stands before and after the item's
/// own. It has no partial, borrowed or lazy form.
const BORROWING: &[(&str, &str)] = &[("", ""), ("", "Selector"), ("", "Index"), ("", "Encoder")];

/// The names of a message or a union that owns.
const FAMILY: &[(&str, &str)] = &[
  ("", ""),
  ("Partial", ""),
  ("", "Ref"),
  ("Partial", "Ref"),
  ("Lazy", "Ref"),
  ("LazyPartial", "Ref"),
  ("", "JsonRef"),
  ("Partial", "JsonRef"),
  ("Lazy", "JsonRef"),
  ("LazyPartial", "JsonRef"),
  ("", "Selector"),
  ("", "Index"),
  ("", "Encoder"),
];

fn family(base: &str, borrows: bool) -> impl Iterator<Item = String> {
  let names = if borrows { BORROWING } else { FAMILY };
  names
    .iter()
    .map(move |(before, after)| format!("{before}{base}{after}"))
}

/// Every name that grost generates for an item, its own included, under each flavor it knows.
pub fn generated_names(item: Named<'_>) -> Vec<String> {
  let name = item.name.strip_prefix("r#").unwrap_or(item.name);
  let borrows = item.borrows;
  match item.kind {
    ItemKind::Message | ItemKind::Union => family(name, borrows).collect(),
    ItemKind::Interface => family(name, borrows)
      .chain(family(&format!("{name}Dispatch"), borrows))
      .chain([format!("{name}Interface"), format!("{name}Value")])
      .collect(),
    ItemKind::Enum => vec![name.to_owned()],
  }
}

/// Two items that would give one name to two types.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clash<'m> {
  first: &'m str,
  second: &'m str,
  name: String,
}

impl<'m> Clash<'m> {
  /// The item that had the name first.
  pub const fn first(&self) -> &'m str {
    self.first
  }

  /// The item that asks for it again.
  pub const fn second(&self) -> &'m str {
    self.second
  }

  /// The name that both ask for.
  pub fn name(&self) -> &str {
    &self.name
  }

  /// The refusal to report at `span`. A program reports it at both items.
  pub fn refusal<S>(&self, span: S) -> Refusal<S> {
    Refusal::new(RefusalKind::NameClash(self.name.clone()), span)
  }
}

/// The first two items that would give one name to two types.
pub fn name_clash<'m>(items: impl IntoIterator<Item = Named<'m>>) -> Option<Clash<'m>> {
  let mut taken: std::collections::HashMap<String, &str> = std::collections::HashMap::new();
  for named in items {
    let item = named.name;
    for name in generated_names(named) {
      if let Some(&first) = taken.get(&name) {
        return Some(Clash {
          first,
          second: item,
          name,
        });
      }
      taken.insert(name, item);
    }
  }
  None
}
