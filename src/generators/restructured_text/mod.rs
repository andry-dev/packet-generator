use crate::{
    generators::{GeneratedSource, GenerationError, Generator},
    intermediate::{
        DefinitionRegistry,
        schema::{
            ArraySeparator, ArraySize, BoolEncoding, DataType, Definition, DefinitionEncoding,
            DefinitionRef, JsonFieldType,
            NumberEncoding::{self, Number},
        },
    },
};

use std::{convert, fmt::Write};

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

        let mut result = Vec::with_capacity(registry.definition_count());

        for def_ref in definitions {
            let def = registry.get(def_ref);

            let file = GeneratedSource {
                filename: format!("{initial_filename}/{}.rst", def.name()).into(),
                content: generate_restructured_text(registry, (def, def_ref))?,
            };

            result.push(file);
        }

        println!("{result:?}");

        Ok(result)
    }
}

fn generate_restructured_text(
    registry: &DefinitionRegistry,
    (def, def_ref): (&Definition, DefinitionRef),
) -> Result<String, GenerationError> {
    let mut content = String::new();

    match def {
        Definition::Json(json) => {
            let restructured_doc = &json.doc;

            let _ignored = writeln!(
                content,
                "JSON: {}\n{}\n\n{}\n\n\n",
                json.name,
                "=".repeat("JSON: ".len() + json.name.len()),
                restructured_doc
            );

            for field in json.fields_sorted() {
                let field_name = stringcase::title_case(&field.name);

                let _ignored = writeln!(
                    content,
                    "Field: {}\n{}\n",
                    field_name,
                    "-".repeat("Field: ".len() + field_name.len())
                );

                let restructured_field_doc = &field.doc;

                match &field.field_type {
                    JsonFieldType::Single(f) => {
                        let datatype = convert_datatype(registry, &f.type_);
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
                            let datatype = convert_datatype(registry, &f.type_);

                            let _ignored = writeln!(
                                content,
                                "* {}
   * Key: {}
   * Type: {}",
                                f.name, f.key, datatype,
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

            let _ignored = writeln!(
                content,
                "{ENUM_HEADER}{}\n{}\n\n{}\n\n\n",
                int_enum.name,
                "=".repeat(ENUM_HEADER.len() + int_enum.name.len()),
                restructured_doc
            );

            for variant in int_enum.sorted_variants() {
                const VARIANT_HEADER: &str = "Variant: ";

                let variant_name = stringcase::pascal_case(&variant.name);

                let _ignored = writeln!(
                    content,
                    "{VARIANT_HEADER}{variant_name}\n{}\n\n",
                    "-".repeat(VARIANT_HEADER.len() + variant_name.len()),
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

                let variant_name = stringcase::pascal_case(&variant.name);

                let _ignored = writeln!(
                    content,
                    "{VARIANT_HEADER}{variant_name}
{}

* Value: {}

{}\n",
                    "-".repeat(VARIANT_HEADER.len() + variant_name.len()),
                    variant.value,
                    variant.doc
                );
            }
        }
    }

    Ok(content)
}

fn convert_datatype(registry: &DefinitionRegistry, datatype: &DataType) -> String {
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
                convert_datatype(registry, key),
                convert_datatype(registry, value)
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

            let datatype = convert_datatype(registry, inner_type);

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
            let datatype = convert_datatype(registry, inner_type);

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
            let other_definition = registry.get(*definition);

            let definition_name = stringcase::title_case(other_definition.name());
            let definition_path = other_definition.name();

            match encoding {
                DefinitionEncoding::Native => {
                    format!("`{} <{}.rst>`_", definition_name, definition_path)
                }

                DefinitionEncoding::String => {
                    format!(
                        "`{} <{}.rst>`_ (as string)",
                        definition_name, definition_path
                    )
                }
            }
        }

        DataType::Unknown { encoding: _, name } => {
            unreachable!("unexpected unknown definition {name}")
        }
    }
}
