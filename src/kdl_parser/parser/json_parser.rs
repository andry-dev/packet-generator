use std::{borrow::Cow, collections::HashSet, sync::Arc};

use kdl::{KdlNode, KdlValue};
use miette::{Severity, SourceSpan};

use crate::kdl_parser::{
    Diagnostic, Diagnostics, ParsingError, SourceInfo,
    parser::{ErrorContext, KdlDocumentUtilsExt, KdlNodeUtilsExt, type_parser::generic_parse},
    schema::{
        DataType, JsonDefinition, JsonExample, JsonField, JsonFieldType, JsonSingleField,
        JsonVariantField,
    },
};

const TYPE_PROPERTY: &str = "type";

const HASH_CHILD: &str = "hash";
const DOC_CHILD: &str = "doc";
const KEY_CHILD: &str = "key";

const EXAMPLE_CHILD: &str = "example";
const EXAMPLE_NAME_PROPERTY: &str = "name";
const EXAMPLE_SHOULD_FAIL_PROPERTY: &str = "should-fail";

const FIELD_DEFINITION: &str = "field";
const VARIANT_DEFINITION: &str = "one-of";
const VARIANT_FIELD_DEFINITION: &str = "variant";

pub fn parse_data_definition(
    definition: &KdlNode,
    source_code: &Arc<SourceInfo>,
    index: usize,
) -> Result<JsonDefinition, ParsingError> {
    let name = definition.extract_argument_string(
        0,
        ErrorContext {
            source_info: Arc::clone(source_code),
            context: "definition".into(),
            not_found_help: Some("add a name to the definition".into()),
            wrong_type_help: Some("give it a name as a string".into()),
        },
    )?;

    let data_children = definition.children().ok_or_else(|| {
        ParsingError::from(Diagnostic {
            message: "JSON definition has no children".to_owned(),
            severity: Severity::Error,
            source_info: Arc::clone(source_code),
            span: definition.span(),
            help: Some(format!(
                "specify children `{HASH_CHILD}`, `{DOC_CHILD}` and some `{FIELD_DEFINITION}`s"
            )),
            label: None,
            related: vec![],
        })
    })?;

    let hash = data_children
        .get(HASH_CHILD)
        .map(|node| {
            node.extract_argument_string(
                0,
                ErrorContext {
                    source_info: Arc::clone(source_code),
                    context: "JSON definition `{name}`".into(),
                    not_found_help: None,
                    wrong_type_help: None,
                },
            )
        })
        .transpose()?
        .map(ToOwned::to_owned);

    let doc = data_children
        .extract_child_node(
            DOC_CHILD,
            ErrorContext {
                source_info: Arc::clone(source_code),
                context: format!("JSON definition `{name}`").into(),
                not_found_help: Some(format!("specify child `{DOC_CHILD} \"Example\"`").into()),
                wrong_type_help: None,
            },
        )?
        .extract_argument_string(
            0,
            ErrorContext {
                source_info: Arc::clone(source_code),
                context: format!("JSON definition `{name}`").into(),
                not_found_help: Some(format!("specify child `{DOC_CHILD} \"Example\"`").into()),
                wrong_type_help: None,
            },
        )?;

    let examples: Vec<JsonExample> = data_children
        .nodes()
        .iter()
        .filter(|&node| node.name().value() == EXAMPLE_CHILD)
        .map(|node| parse_example(node, source_code))
        .collect::<Result<Vec<JsonExample>, ParsingError>>()?;

    // Check that all the examples have a name if more than one example is
    // provided.
    // Moreover, check that the names do not collide.
    //
    // This is needed for the E2E roundtrip tests, otherwise we don't know how
    // to name the tests.
    if examples.len() > 1 {
        let mut diagnostics = Diagnostics::new();

        let mut seen_names = HashSet::new();

        for example in &examples {
            // The example does not have a name.
            if example.name.is_none() {
                diagnostics.push(Diagnostic::error(
                    Arc::clone(source_code),
                    example.span,
                    format!(
                        "JSON definition {} has multiple examples, but this one does not have a name",
                        name
                    ),
                ).with_help(format!(
                    "name the example with `{EXAMPLE_NAME_PROPERTY}=\"some name here\"`"
                )));
            }

            // The example's name is not fresh.
            if let Some(ref name) = example.name {
                if !seen_names.insert(name) {
                    diagnostics.push(Diagnostic::error(
                    Arc::clone(source_code),
                    example.span,
                    format!("conflicting example names: an example was already defined with name `{}`", name),
                ).with_help("name the example differently"));
                }
            }
        }

        if diagnostics.has_errors() {
            return Err(ParsingError::Diagnostics { diagnostics });
        }
    }

    let fields: Vec<JsonField> = data_children
        .nodes()
        .iter()
        .enumerate()
        .filter_map(|(index, node)| {
            if node.name().value() != FIELD_DEFINITION {
                return None;
            }

            macro_rules! make_error {
                ($string:expr) => {
                    make_error!($string,)
                };

                ($string:expr, $($args:expr),*) => {
                    Diagnostic::error(
                        Arc::clone(source_code),
                        node.span(),
                        format!($string, $($args),*),
                    )
                };
            }

            // We have to parse a field if it has one of these structures:
            //
            // field name type="foo" {
            //   // Parse as a normal field definition.
            // }
            //
            // field name one-of {
            //   // Parse as a variant definition.
            // }
            //
            // For diagnostics, it's better to check the last argument.

            let field_name = match node.extract_argument_string(
                0,
                ErrorContext {
                    source_info: Arc::clone(source_code),
                    context: format!("field definition in JSON {name}").into(),
                    not_found_help: Some("add a name to the field".into()),
                    wrong_type_help: None,
                },
            ) {
                Ok(name) => name,
                Err(e) => return Some(Err(e)),
            };

            let entries = node.entries();
            if entries.len() <= 1 {
                return Some(Err(make_error!(
                    "field definition `{name}::{field_name}` must have at least one argument/property other than its name"
                )
                .with_help(format!(
                    "add either `{TYPE_PROPERTY}=\"foo\"` or `{VARIANT_DEFINITION}`"
                ))
                .into()));
            }


            let Some(last_entry) = entries.last() else {
                unreachable!("the last property exists because it must, at least, be the name.")
            };

            if last_entry.name().is_none() {
                // Not a property, must be an argument like `one-of`.
                if last_entry.value().as_string().is_some_and(|name| name == VARIANT_DEFINITION) {
                    return Some(parse_variant(node, field_name, source_code, name, index))
                }

                return Some(Err(Diagnostic::error(Arc::clone(source_code),
                            last_entry.span(),
                            format!("unrecognized property `{}` in field definition `{name}::{field_name}`", last_entry)).into()));
            }

            Some(parse_field(node, field_name, source_code, name, index))
        })
        .collect::<Result<Vec<JsonField>, ParsingError>>()?;

    Ok(JsonDefinition {
        index,
        source_info: Arc::clone(source_code),
        span: definition.span(),
        name: name.into(),
        doc: doc.into(),
        hash,
        fields,
        examples,
    })
}

fn parse_example(
    node: &KdlNode,
    source_code: &Arc<SourceInfo>,
) -> Result<JsonExample, ParsingError> {
    let example_name: Option<String> = node
        .get(EXAMPLE_NAME_PROPERTY)
        .and_then(|v| v.as_string())
        .map(ToOwned::to_owned);

    let should_fail = node
        .get(EXAMPLE_SHOULD_FAIL_PROPERTY)
        .and_then(KdlValue::as_bool)
        .unwrap_or_default();

    let content = node
        .extract_argument_string(
            0,
            ErrorContext {
                // TODO(anri): Improve diagnostics here.
                source_info: Arc::clone(source_code),
                context: Cow::Borrowed("example definition"),
                not_found_help: None,
                wrong_type_help: None,
            },
        )?
        .to_owned();

    Ok(JsonExample {
        name: example_name,
        content,
        should_fail,
        span: node.span(),
    })
}

fn parse_field(
    node: &KdlNode,
    field_name: &str,
    source_code: &Arc<SourceInfo>,
    data_name: &str,
    index: usize,
) -> Result<JsonField, ParsingError> {
    let datatype = parse_datatype(node, field_name, source_code, data_name)?;

    let children = node.extract_children(ErrorContext {
        source_info: Arc::clone(source_code),
        context: "field definition".into(),
        not_found_help: Some(format!("specify children `{KEY_CHILD}`, `{DOC_CHILD}`").into()),
        wrong_type_help: None,
    })?;

    let is_optional_node = children
        .get("optional")
        .map(|c| {
            c.extract_argument_bool(
                0,
                ErrorContext {
                    source_info: Arc::clone(source_code),
                    context: format!("field definition `{data_name}::{field_name}`").into(),
                    not_found_help: None,
                    wrong_type_help: None,
                },
            )
        })
        .transpose()?
        .unwrap_or(false);

    let key_node = children.extract_child_node(
        "key",
        ErrorContext {
            source_info: Arc::clone(source_code),
            context: format!("field definition `{data_name}::{field_name}`").into(),
            not_found_help: Some(format!("specify child `{KEY_CHILD} \"foobar\"`").into()),
            wrong_type_help: None,
        },
    )?;

    let key = key_node
        .extract_argument_string(
            0,
            ErrorContext {
                source_info: Arc::clone(source_code),
                context: format!("field definition `{data_name}::{field_name}`").into(),
                not_found_help: None,
                wrong_type_help: None,
            },
        )
        .map(ToOwned::to_owned)?;

    let doc = children
        .extract_child_node(
            DOC_CHILD,
            ErrorContext {
                source_info: Arc::clone(source_code),
                context: format!("field definition `{data_name}::{field_name}`").into(),
                not_found_help: Some(format!("specify child `{DOC_CHILD} \"Example\"`").into()),
                wrong_type_help: None,
            },
        )?
        .extract_argument_string(
            0,
            ErrorContext {
                source_info: Arc::clone(source_code),
                context: format!("field definition `{data_name}::{field_name}`").into(),
                not_found_help: None,
                wrong_type_help: None,
            },
        )?;

    let field_type = JsonFieldType::Single(JsonSingleField {
        key,
        optional: is_optional_node,
        r#type: datatype,
    });

    Ok(JsonField {
        index,
        source_info: Arc::clone(source_code),
        span: node.span(),
        name: field_name.to_owned(),
        doc: doc.to_owned(),
        field_type,
    })
}

fn parse_variant(
    node: &KdlNode,
    variant_name: &str,
    source_code: &Arc<SourceInfo>,
    data_name: &str,
    index: usize,
) -> Result<JsonField, ParsingError> {
    if node.entry(TYPE_PROPERTY).is_some() {
        return Err(Diagnostic::error(
            Arc::clone(source_code),
            node.span(),
            format!(
                "field definition of variant type cannot contain `{}` argument",
                TYPE_PROPERTY
            ),
        )
        .into());
    }

    let children = node.extract_children(ErrorContext {
        source_info: Arc::clone(source_code),
        context: "variant definition".into(),
        not_found_help: Some(format!("specify children `{DOC_CHILD}`").into()),
        wrong_type_help: None,
    })?;

    let doc = children
        .extract_child_node(
            DOC_CHILD,
            ErrorContext {
                source_info: Arc::clone(source_code),
                context: format!("field definition `{data_name}::{variant_name}`").into(),
                not_found_help: Some(format!("specify child `{DOC_CHILD} \"Example\"`").into()),
                wrong_type_help: None,
            },
        )?
        .extract_argument_string(
            0,
            ErrorContext {
                source_info: Arc::clone(source_code),
                context: format!("field definition `{data_name}::{variant_name}`").into(),
                not_found_help: None,
                wrong_type_help: None,
            },
        )?;

    let variant_fields = node
        .iter_children()
        .enumerate()
        .filter(|(_index, variant_field)| variant_field.name().value() == VARIANT_FIELD_DEFINITION)
        .map(|(index, variant_field)| -> Result<_, ParsingError> {
            let field_name = variant_field.extract_argument_string(
                0,
                ErrorContext {
                    source_info: Arc::clone(source_code),
                    context: format!(
                        "variant field definition in JSON `{data_name}::{variant_name}`"
                    )
                    .into(),
                    not_found_help: Some("add a name to the variant field".into()),
                    wrong_type_help: None,
                },
            )?;

            let datatype = parse_datatype(
                variant_field,
                field_name,
                source_code,
                &format!("{data_name}::{variant_name}"),
            )?;

            let children = variant_field.extract_children(ErrorContext {
                source_info: Arc::clone(source_code),
                context: format!(
                    "variant field definition `{data_name}::{variant_name}::{field_name}`"
                )
                .into(),
                not_found_help: Some(
                    format!("specify children `{DOC_CHILD}` and `{KEY_CHILD}`").into(),
                ),
                wrong_type_help: None,
            })?;

            let key_node = children.extract_child_node(
                "key",
                ErrorContext {
                    source_info: Arc::clone(source_code),
                    context: format!(
                        "variant field definition `{data_name}::{variant_name}::{field_name}`"
                    )
                    .into(),
                    not_found_help: Some(format!("specify child `{KEY_CHILD} \"foobar\"`").into()),
                    wrong_type_help: None,
                },
            )?;

            let key = key_node
                .extract_argument_string(
                    0,
                    ErrorContext {
                        source_info: Arc::clone(source_code),
                        context: format!(
                            "field definition `{data_name}::{variant_name}::{field_name}`"
                        )
                        .into(),
                        not_found_help: None,
                        wrong_type_help: None,
                    },
                )
                .map(ToOwned::to_owned)?;

            Ok(JsonVariantField {
                name: field_name.to_owned(),
                index,
                key,
                span: variant_field.span(),
                r#type: datatype,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;

    let field_type = JsonFieldType::Variant(variant_fields);

    Ok(JsonField {
        index,
        source_info: Arc::clone(source_code),
        span: node.span(),
        name: variant_name.to_owned(),
        doc: doc.to_owned(),
        field_type,
    })
}

fn parse_datatype(
    node: &KdlNode,
    node_name: &str,
    source_code: &Arc<SourceInfo>,
    parent_node_name: &str,
) -> Result<DataType, ParsingError> {
    let datatype_entry =
                    node.entry(TYPE_PROPERTY).ok_or_else(|| -> ParsingError {
                            ParsingError::from(Diagnostic {
                                message: format!(
                                    "property `{TYPE_PROPERTY}` not provided for JSON variant field definition `{parent_node_name}::{node_name}`",
                                ),
                                severity: Severity::Error,
                                source_info: Arc::clone(source_code),
                                span: node.span(),
                                help: Some(format!("specify `{TYPE_PROPERTY}=\"...\"`.")),
                                label: None,
                                related: vec![],
                            })
                })?;

    let datatype_str = datatype_entry.value().as_string().ok_or_else(|| ParsingError::from(Diagnostic{
                        message: format!(
                            "property `{TYPE_PROPERTY}`, of JSON variant field definition `{parent_node_name}::{node_name}`, is not a string",
                        ),
                        severity: Severity::Error,
                        source_info: Arc::clone(source_code),
                        span: datatype_entry.span(),
                        help: Some(format!("specify `{TYPE_PROPERTY}=\"...\"`.")),
                        label: None,
                        related: vec![],
                    }))?;

    let entry_span = datatype_entry.span();
    let value_repr = datatype_entry
        .format()
        .map(|f| f.value_repr.as_str())
        .unwrap_or_default();
    let value_span = SourceSpan::from(
        (entry_span.offset() + entry_span.len() - value_repr.len())
            ..(entry_span.offset() + entry_span.len()),
    );

    generic_parse(datatype_str, source_code, value_span)
}
