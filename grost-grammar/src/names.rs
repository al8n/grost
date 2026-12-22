//! The names that grost generates, and two that are equal.

use crate::{
  item::ItemKind,
  refusal::{Refusal, RefusalKind},
};

/// The names of a message or a union, each as what stands before and after the item's own.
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

fn family(base: &str) -> impl Iterator<Item = String> {
  FAMILY
    .iter()
    .map(move |(before, after)| format!("{before}{base}{after}"))
}

/// Every name that grost generates for an item, its own included, under each flavor it knows.
pub fn generated_names(kind: ItemKind, name: &str) -> Vec<String> {
  let name = name.strip_prefix("r#").unwrap_or(name);
  match kind {
    ItemKind::Message | ItemKind::Union => family(name).collect(),
    ItemKind::Interface => family(name)
      .chain(family(&format!("{name}Dispatch")))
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
pub fn name_clash<'m>(items: impl IntoIterator<Item = (ItemKind, &'m str)>) -> Option<Clash<'m>> {
  let mut taken: std::collections::HashMap<String, &str> = std::collections::HashMap::new();
  for (kind, item) in items {
    for name in generated_names(kind, item) {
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
