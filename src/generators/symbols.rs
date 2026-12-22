use std::{collections::HashMap, sync::Arc};

use crate::intermediate::schema::DefinitionRef;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum MemberRef {
    JsonField {
        def: DefinitionRef,
        field: usize,
    },

    JsonFieldVariant {
        def: DefinitionRef,
        field: usize,
        variant: usize,
    },

    IntEnumVariant {
        def: DefinitionRef,
        variant: usize,
    },

    StringEnumVariant {
        def: DefinitionRef,
        variant: usize,
    },
}

#[derive(Clone, Debug)]
pub struct Symbol<Extra> {
    raw: Arc<str>,
    extra: Extra,
}

impl<Extra> Symbol<Extra> {
    pub fn raw(&self) -> &str {
        &self.raw
    }

    pub const fn extra(&self) -> &Extra {
        &self.extra
    }
}

#[derive(Clone, Debug)]
pub struct SymbolTable<Extra> {
    // namespace: Option<&'a String>,
    types: HashMap<DefinitionRef, Symbol<Extra>>,
    fields: HashMap<MemberRef, Arc<str>>,
}

impl<Extra> SymbolTable<Extra> {
    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            types: HashMap::with_capacity(capacity),
            fields: HashMap::with_capacity(capacity),
        }
    }

    pub fn insert_type(&mut self, def: DefinitionRef, name: Arc<str>, extra: Extra) {
        self.types.insert(def, Symbol { raw: name, extra });
    }

    pub fn insert_field(&mut self, member: MemberRef, name: Arc<str>) {
        self.fields.insert(member, name);
    }

    #[must_use]
    pub fn query(&self, def: DefinitionRef) -> &Symbol<Extra> {
        if let Some(sym) = self.types.get(&def) {
            sym
        } else {
            unreachable!("The definition `{def:?}` must've been added to the registry!");
        }
    }

    #[must_use]
    pub fn query_field(&self, member: &MemberRef) -> &str {
        if let Some(sym) = self.fields.get(member).map(AsRef::as_ref) {
            sym
        } else {
            unreachable!("The field {member:?} must've been added to the registry!",);
        }
    }
}
