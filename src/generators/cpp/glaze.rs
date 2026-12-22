use itertools::Itertools;

use crate::generators::GenerationError;

use crate::generators::cpp::symbols::CxxSymbolTable;
use crate::generators::symbols::MemberRef;
use crate::intermediate::{DefinitionRegistry, schema::*};

const TAB: &str = "    ";

const fn get_glz_array_separator(sep: ArraySeparator) -> char {
    match sep {
        ArraySeparator::Comma => ',',
        ArraySeparator::At => '@',
        ArraySeparator::Colon => ':',
        ArraySeparator::Pipe => '|',
    }
}

/// Converts a `DataType` to types recognized by C++ with Glaze.
fn get_glz_mapper(
    //parent_name: &str,
    name: &str,
    datatype: &DataType,
    _registry: &DefinitionRegistry,
) -> Result<String, GenerationError> {
    // TODO(anri): this function does not work recursively.
    match datatype {
        DataType::I32 {
            encoding: NumberEncoding::String,
        }
        | DataType::U32 {
            encoding: NumberEncoding::String,
        }
        | DataType::F32 {
            encoding: NumberEncoding::String,
        }
        | DataType::I64 {
            encoding: NumberEncoding::String,
        } => Ok(format!("glz::quoted_num<&T::{name}>")),

        DataType::F32 {
            encoding: NumberEncoding::Number,
        } => Ok(format!("glz_write_f32(&T::{name})")),
        // DataType::F64 => Ok(format!("glz_write_f64(&T::{name})")),
        DataType::F64 => todo!("We don't know if f64 is 80-bit or not."),
        DataType::Bool {
            encoding: BoolEncoding::String,
        } => Ok(format!("pkg::glaze::bool_as_string<&T::{name}>()")),
        DataType::Bool {
            encoding: BoolEncoding::Int,
        } => Ok(format!("glz::bools_as_numbers<&T::{name}>")),
        DataType::Datetime => Ok(format!("pkg::glaze::datetime<&T::{name}>()")),
        DataType::DatetimeUnix => Ok(format!("pkg::glaze::datetime_unix<&T::{name}>()")),

        DataType::Array {
            size: ArraySize::Fixed(n),
            inner_type: _,
        } => match n.get() {
            1 => Ok(format!("pkg::glaze::single_array<&T::{name}>()")),
            _ => Ok(format!("&T::{name}")),
        },

        DataType::StringArray {
            inner_type: _,
            separator,
            size: ArraySize::Dynamic,
        } => {
            let glz_sep = get_glz_array_separator(*separator);
            Ok(format!(
                "pkg::glaze::array_string<T, &T::{name}, '{glz_sep}'>"
            ))
        }

        DataType::StringArray {
            inner_type: _,
            separator: _,
            size: ArraySize::Fixed(_),
        } => {
            todo!("Fixed-length string arrays are not implemented.");
        }

        // NOTE(arves) => For custom encoding one should override the specific
        // concepts
        _ => Ok(format!("&T::{name}")),
    }
}

const PREAMBLE: &str = "// Auto-generated Glaze definitions
#if __has_include(<glaze/glaze.hpp>)
#include <pkgen_glaze_helpers.hpp>
        ";

const POSTAMBLE: &str = r#"#endif // __has_include(<glaze/glaze.hpp>)"#;

pub(super) fn generate_json_cxx(
    registry: &DefinitionRegistry,
    def: DefinitionRef,
    json: &Json,
    symbol_table: &CxxSymbolTable,
) -> Result<String, GenerationError> {
    let struct_sym = symbol_table.query(def);

    let struct_fqn = struct_sym.fqn();

    let fields: String = json
        .fields_any_order()
        .map(|field| -> Result<String, GenerationError> {
            let field_name = symbol_table.query_field(&MemberRef::JsonField {
                def,
                field: field.index,
            });
            match &field.field_type {
                JsonFieldType::Single(f) => {
                    let mapper = get_glz_mapper(field_name, &f.type_, registry)?;
                    let key: &str = &f.key;

                    Ok(format!("{TAB}{TAB}\"{key}\", {mapper}"))
                }

                JsonFieldType::Variant(_fields) => {
                    todo!("[Glaze] JSON variants are not supported yet")
                }
            }
        })
        .process_results(|mut x| x.join(",\n"))?;

    let content = format!(
        "template <>
struct glz::meta<{struct_fqn}> {{
{TAB}using T = {struct_fqn};
{TAB}static constexpr auto value = object(
{fields}
{TAB});
}};"
    );

    Ok(content)
}

pub(super) fn append_metadata_section<'a>(
    content: &mut String,
    metadata: impl Iterator<Item = &'a str>,
) {
    let metadata: Vec<_> = metadata.into_iter().collect();
    if metadata.is_empty() {
        return;
    }

    content.push_str(PREAMBLE);
    for meta in metadata {
        content.push_str(meta);
        content.push_str("\n\n");
    }
    content.push_str(POSTAMBLE);
}
