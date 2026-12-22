use crate::{
    generators::{
        GeneratedSource, GenerationError, Generator,
        symbols::{MemberRef, Symbol, SymbolTable},
    },
    intermediate::{
        DefinitionRegistry,
        schema::{
            ArraySeparator, ArraySize, BoolEncoding, DataType, Definition, DefinitionEncoding,
            DefinitionRef, JsonFieldType, NumberEncoding,
        },
    },
};

use std::{fmt::Write, sync::Arc};

#[derive(Debug, Clone)]
struct RestData {
    title: Arc<str>,
    filename: Arc<str>,
}

impl Symbol<RestData> {
    #[must_use]
    pub fn title(&self) -> &str {
        &self.extra().title
    }

    #[must_use]
    pub fn filename(&self) -> &str {
        &self.extra().filename
    }
}

type RestSymbolTable = SymbolTable<RestData>;

impl RestSymbolTable {
    #[must_use]
    pub fn new(registry: &DefinitionRegistry) -> Self {
        let mut table = Self::with_capacity(registry.definition_count());

        for def_ref in registry.all_definitions() {
            let def = registry.get(def_ref);

            table.insert_type(
                def_ref,
                def.name().into(),
                RestData {
                    title: stringcase::title_case(def.name()).into(),
                    filename: format!("{}.rst", def.name()).into(),
                },
            );

            match def {
                Definition::Json(json) => {
                    for field in json.fields_any_order() {
                        table.insert_field(
                            MemberRef::JsonField {
                                def: def_ref,
                                field: field.index,
                            },
                            stringcase::title_case(&field.name).into(),
                        );

                        if let JsonFieldType::Variant(variants) = &field.field_type {
                            for variant in variants {
                                table.insert_field(
                                    MemberRef::JsonFieldVariant {
                                        def: def_ref,
                                        field: field.index,
                                        variant: variant.index,
                                    },
                                    stringcase::title_case(&variant.name).into(),
                                );
                            }
                        }
                    }
                }

                Definition::IntEnum(int_enum) => {
                    for variant in int_enum.sorted_variants() {
                        table.insert_field(
                            MemberRef::IntEnumVariant {
                                def: def_ref,
                                variant: variant.index,
                            },
                            stringcase::title_case(&variant.name).into(),
                        );
                    }
                }

                Definition::StringEnum(string_enum) => {
                    for variant in string_enum.sorted_variants() {
                        table.insert_field(
                            MemberRef::StringEnumVariant {
                                def: def_ref,
                                variant: variant.index,
                            },
                            stringcase::title_case(&variant.name).into(),
                        );
                    }
                }
            }
        }

        table
    }
}

#[derive(Debug, Clone, Default)]
pub struct RestructuredTextGenerator {
    namespace: Option<String>,
    _no_touchy: (),
}

impl RestructuredTextGenerator {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            namespace: None,
            _no_touchy: (),
        }
    }

    #[must_use]
    pub fn with_namespace(mut self, namespace: impl Into<String>) -> Self {
        self.namespace = Some(namespace.into());
        self
    }
}

impl Generator for RestructuredTextGenerator {
    fn generate(
        &self,
        registry: &crate::intermediate::DefinitionRegistry,
        initial_filename: &str,
    ) -> Result<Vec<super::GeneratedSource>, super::GenerationError> {
        let definitions = registry.all_definitions();

        let symbols = RestSymbolTable::new(registry);

        let mut result = Vec::with_capacity(registry.definition_count());

        for def_ref in definitions {
            let def = registry.get(def_ref);

            let symbol = symbols.query(def_ref);

            let file = GeneratedSource {
                filename: format!("{initial_filename}/{}", symbol.filename()).into(),
                content: generate_restructured_text(registry, &symbols, (def, def_ref, symbol))?,
            };

            result.push(file);
        }

        println!("{result:?}");

        Ok(result)
    }
}

fn generate_restructured_text(
    _registry: &DefinitionRegistry,
    symbols: &RestSymbolTable,
    (def, def_ref, symbol): (&Definition, DefinitionRef, &Symbol<RestData>),
) -> Result<String, GenerationError> {
    let mut content = String::new();

    match def {
        Definition::Json(json) => {
            let restructured_doc = &json.doc;

            let json_name = symbol.title();

            let _ignored = writeln!(
                content,
                "JSON: {}\n{}\n\n{}\n\n\n",
                json_name,
                "=".repeat("JSON: ".len() + json_name.len()),
                restructured_doc
            );

            for field in json.fields_sorted() {
                let field_title = symbols.query_field(&MemberRef::JsonField {
                    def: def_ref,
                    field: field.index,
                });

                let _ignored = writeln!(
                    content,
                    "Field: {}\n{}\n",
                    field_title,
                    "-".repeat("Field: ".len() + field_title.len())
                );

                let restructured_field_doc = &field.doc;

                match &field.field_type {
                    JsonFieldType::Single(f) => {
                        let datatype = convert_datatype(symbols, &f.type_);
                        let _ignored = writeln!(
                            content,
                            "* Key: {}
* Type: {}",
                            f.key, datatype
                        );
                        if f.optional {
                            content.push_str("* *Optional*\n");
                        }
                    }

                    JsonFieldType::Variant(fields) => {
                        content.push_str("Can only be one of *these* possible types:\n\n");

                        for f in fields {
                            let datatype = convert_datatype(symbols, &f.type_);

                            let title = symbols.query_field(&MemberRef::JsonFieldVariant {
                                def: def_ref,
                                field: field.index,
                                variant: f.index,
                            });

                            let _ignored = writeln!(
                                content,
                                "* {}
   * Key: {}
   * Type: {}",
                                title, f.key, datatype,
                            );
                        }
                    }
                }

                content.push('\n');

                let _ignored = writeln!(content, "{restructured_field_doc}\n");
            }
        }

        Definition::IntEnum(int_enum) => {
            const ENUM_HEADER: &str = "Enum: ";

            let restructured_doc = &int_enum.doc;

            let def_title = symbol.title();

            let _ignored = writeln!(
                content,
                "{ENUM_HEADER}{}\n{}\n\n{}\n\n\n",
                def_title,
                "=".repeat(ENUM_HEADER.len() + def_title.len()),
                restructured_doc
            );

            for variant in int_enum.sorted_variants() {
                const VARIANT_HEADER: &str = "Variant: ";

                let variant_title = symbols.query_field(&MemberRef::IntEnumVariant {
                    def: def_ref,
                    variant: variant.index,
                });

                let _ignored = writeln!(
                    content,
                    "{VARIANT_HEADER}{variant_title}\n{}\n\n",
                    "-".repeat(VARIANT_HEADER.len() + variant_title.len()),
                );

                if let Some(value) = variant.value {
                    let _ignored = writeln!(content, "* Value: {value}\n\n");
                }

                let _ignored = writeln!(content, "{}\n", variant.doc);
            }
        }

        Definition::StringEnum(string_enum) => {
            const ENUM_HEADER: &str = "String Enum: ";

            let restructured_doc = &string_enum.doc;

            let _ignored = writeln!(
                content,
                "{ENUM_HEADER}{}\n{}\n\n{}\n\n\n",
                string_enum.name,
                "=".repeat(ENUM_HEADER.len() + string_enum.name.len()),
                restructured_doc
            );

            for variant in string_enum.sorted_variants() {
                const VARIANT_HEADER: &str = "Variant: ";

                let variant_title = symbols.query_field(&MemberRef::StringEnumVariant {
                    def: def_ref,
                    variant: variant.index,
                });

                let _ignored = writeln!(
                    content,
                    "{VARIANT_HEADER}{variant_title}
{}

* Value: {}

{}\n",
                    "-".repeat(VARIANT_HEADER.len() + variant_title.len()),
                    variant.value,
                    variant.doc
                );
            }
        }
    }

    Ok(content)
}

fn convert_datatype(symbols: &RestSymbolTable, datatype: &DataType) -> String {
    match datatype {
        DataType::I32 {
            encoding: NumberEncoding::Number,
        } => String::from("i32"),

        DataType::I32 {
            encoding: NumberEncoding::String,
        } => String::from("i32 as string"),

        DataType::U32 {
            encoding: NumberEncoding::Number,
        } => String::from("u32"),

        DataType::U32 {
            encoding: NumberEncoding::String,
        } => String::from("u32 as string"),

        DataType::I64 {
            encoding: NumberEncoding::String,
        } => String::from("i64"),

        DataType::I64 {
            encoding: NumberEncoding::Number,
        } => String::from("i64 as string"),

        DataType::U64 {
            encoding: NumberEncoding::Number,
        } => String::from("u64"),
        DataType::U64 {
            encoding: NumberEncoding::String,
        } => String::from("u64 as string"),

        DataType::F32 {
            encoding: NumberEncoding::Number,
        } => String::from("f32"),
        DataType::F32 {
            encoding: NumberEncoding::String,
        } => String::from("f32 as string"),

        DataType::F64 => String::from("f64"),
        DataType::Bool {
            encoding: BoolEncoding::Bool,
        } => String::from("boolean"),
        DataType::Bool {
            encoding: BoolEncoding::Int,
        } => String::from("boolean as integer"),
        DataType::Bool {
            encoding: BoolEncoding::String,
        } => String::from("boolean as string"),

        DataType::String => String::from("string"),
        DataType::Datetime => String::from("datetime"),
        DataType::DatetimeUnix => String::from("datetime (UNIX timestamp)"),
        DataType::Map { key, value } => {
            format!(
                "{} => ({})",
                convert_datatype(symbols, key),
                convert_datatype(symbols, value)
            )
        }

        DataType::StringArray {
            inner_type,
            separator,
            size,
        } => {
            let separator = match separator {
                ArraySeparator::Comma => ",",
                ArraySeparator::At => "@",
                ArraySeparator::Pipe => "|",
                ArraySeparator::Colon => ":",
            };

            let datatype = convert_datatype(symbols, inner_type);

            match size {
                ArraySize::Dynamic => {
                    format!("string[{} {separator}]", datatype)
                }

                ArraySize::Fixed(non_zero) => {
                    format!("string[{} {separator} {non_zero}]", datatype)
                }
            }
        }

        DataType::Array { inner_type, size } => {
            let datatype = convert_datatype(symbols, inner_type);

            match size {
                ArraySize::Dynamic => {
                    format!("[{}]", datatype)
                }

                ArraySize::Fixed(non_zero) => {
                    format!("[{}; {non_zero}]", datatype)
                }
            }
        }

        DataType::Definition {
            encoding,
            definition,
        } => {
            let other_symbol = symbols.query(*definition);

            match encoding {
                DefinitionEncoding::Native => {
                    format!("`{} <{}>`_", other_symbol.title(), other_symbol.filename())
                }

                DefinitionEncoding::String => {
                    format!(
                        "`{} <{}.rst>`_ (as string)",
                        other_symbol.title(),
                        other_symbol.filename()
                    )
                }
            }
        }

        DataType::Unknown { encoding: _, name } => {
            unreachable!("unexpected unknown definition {name}")
        }
    }
}
