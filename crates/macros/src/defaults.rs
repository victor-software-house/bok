//! Declarative syntactic default tables loaded from `src/assets/defaults.toml`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use toml_edit::{Document, Item};

use crate::assets::DEFAULTS_TOML;

/// Syntactic category of a non-generic leaf type name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LeafClass {
    /// Rust `bool` primitive.
    Bool,
    /// Built-in `Copy` primitive or std value type.
    CopyPrim,
    /// Owned `String`.
    OwnedString,
    /// Owned `PathBuf`.
    OwnedPath,
}

/// Syntactic category of a generic collection container for `#[bok(iter)]` and
/// `#[bok(iter_into)]`.
#[cfg(feature = "with")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ContainerArity {
    Sequence,
    Map,
}

/// Parsed declarative defaults table from `src/assets/defaults.toml`.
pub(crate) struct MacroDefaults {
    leaves: BTreeMap<String, LeafClass>,
    #[cfg(feature = "with")]
    containers: BTreeMap<String, ContainerArity>,
    reserved_bare: BTreeSet<String>,
}

impl MacroDefaults {
    /// Returns the shared declarative defaults table, parsed once per process.
    pub(crate) fn get() -> &'static Self {
        static TABLE: LazyLock<MacroDefaults> = LazyLock::new(MacroDefaults::load);
        &TABLE
    }

    pub(crate) fn leaf_class(&self, name: &str) -> Option<LeafClass> {
        self.leaves.get(name).copied()
    }

    #[cfg(feature = "with")]
    pub(crate) fn container_arity(&self, name: &str) -> Option<ContainerArity> {
        self.containers.get(name).copied()
    }

    pub(crate) fn is_reserved_bare(&self, name: &str) -> bool {
        self.reserved_bare.contains(name)
    }

    fn load() -> Self {
        let Ok(doc) = Document::parse(DEFAULTS_TOML) else {
            return Self::empty();
        };
        let mut leaves = BTreeMap::new();
        for (key, class) in [
            ("bool", LeafClass::Bool),
            ("copy", LeafClass::CopyPrim),
            ("owned_string", LeafClass::OwnedString),
            ("owned_path", LeafClass::OwnedPath),
        ] {
            for name in string_list(&doc, "leaves", key) {
                leaves.insert(name, class);
            }
        }

        #[cfg(feature = "with")]
        let mut containers = BTreeMap::new();
        #[cfg(feature = "with")]
        for (key, arity) in [
            ("sequence", ContainerArity::Sequence),
            ("map", ContainerArity::Map),
        ] {
            for name in string_list(&doc, "containers", key) {
                containers.insert(name, arity);
            }
        }

        let reserved_bare = string_list(&doc, "identifiers", "reserved_bare")
            .into_iter()
            .collect();

        Self {
            leaves,
            #[cfg(feature = "with")]
            containers,
            reserved_bare,
        }
    }

    fn empty() -> Self {
        Self {
            leaves: BTreeMap::new(),
            #[cfg(feature = "with")]
            containers: BTreeMap::new(),
            reserved_bare: BTreeSet::new(),
        }
    }
}

fn string_list(doc: &Document<&'static str>, section: &str, key: &str) -> Vec<String> {
    let Some(table) = doc.get(section).and_then(Item::as_table_like) else {
        return Vec::new();
    };
    let Some(array) = table.get(key).and_then(Item::as_array) else {
        return Vec::new();
    };
    array
        .iter()
        .filter_map(|entry| entry.as_str().map(str::to_owned))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{ContainerArity, LeafClass, MacroDefaults};

    #[test]
    fn loads_embedded_defaults_toml_tables() {
        let table = MacroDefaults::get();
        assert_eq!(table.leaf_class("bool"), Some(LeafClass::Bool));
        assert_eq!(table.leaf_class("Duration"), Some(LeafClass::CopyPrim));
        assert_eq!(table.leaf_class("String"), Some(LeafClass::OwnedString));
        assert_eq!(table.leaf_class("PathBuf"), Some(LeafClass::OwnedPath));
        assert_eq!(table.container_arity("Vec"), Some(ContainerArity::Sequence));
        assert_eq!(table.container_arity("BTreeMap"), Some(ContainerArity::Map));
        assert!(table.is_reserved_bare("self"));
        assert!(table.is_reserved_bare("_"));
        assert!(!table.is_reserved_bare("label"));
    }
}
