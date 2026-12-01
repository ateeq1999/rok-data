//! The inputs' rules in the OpenAPI document (engine ADR 0027, amended
//! 2026-11-28): [`ValidationRules`], a `utoipa::Modify`, writes every
//! `#[derive(Input)]` struct's field rules into its component schema and,
//! for a query-parameter struct, into its parameters.
//!
//! ```ignore
//! use rok_data::openapi::ValidationRules;
//!
//! #[derive(utoipa::OpenApi)]
//! #[openapi(components(schemas(SignUp)), modifiers(&ValidationRules))]
//! struct ApiDoc;
//! ```
//!
//! A rule a JSON Schema keyword can say goes in as that keyword
//! (`minLength`, `maximum`, `format`, `enum`, `pattern`; see
//! [`Keyword`]). Two extensions carry what OpenAPI has no field for:
//!
//! - `x-rok-messages`: each keyword's message, the one the server answers;
//! - `x-rok-transforms`: the transforms the server runs first (`trim`,
//!   `lowercase`), in order.

use serde_json::{Map, Value, json};
use utoipa::openapi::extensions::Extensions;
use utoipa::openapi::path::Operation;
use utoipa::openapi::schema::{Object, Schema, SchemaFormat, SchemaType, Type};
use utoipa::openapi::{Array, OpenApi, RefOr};

use crate::validate::{Bound, FieldRules, Keyword};

/// The extension holding each keyword's message.
pub const MESSAGES: &str = "x-rok-messages";

/// The extension listing the transforms, in order.
pub const TRANSFORMS: &str = "x-rok-transforms";

/// Writes every input's field rules into the document: into the component
/// schema named after it (or its `#[schema(as = …)]`), and into the
/// parameters of each operation that takes all of its fields as
/// parameters (an `IntoParams` struct). A generic input isn't registered:
/// its components are named after their type arguments.
#[derive(Debug, Clone, Copy, Default)]
pub struct ValidationRules;

impl utoipa::Modify for ValidationRules {
    fn modify(&self, openapi: &mut OpenApi) {
        for input in inventory::iter::<RegisteredInput> {
            let fields = (input.fields)();
            if fields
                .iter()
                .all(|field| field.rules.is_empty() && field.transforms.is_empty())
            {
                continue;
            }
            apply_to_component(openapi, input.name, &fields);
            for item in openapi.paths.paths.values_mut() {
                let operations = [
                    &mut item.get,
                    &mut item.put,
                    &mut item.post,
                    &mut item.delete,
                    &mut item.options,
                    &mut item.head,
                    &mut item.patch,
                    &mut item.trace,
                ];
                for operation in operations.into_iter().flatten() {
                    apply_to_parameters(operation, &fields);
                }
            }
        }
    }
}

/// An input `#[derive(Input)]` registered for [`ValidationRules`].
#[derive(Debug)]
#[doc(hidden)]
pub struct RegisteredInput {
    /// Its schema name.
    pub name: &'static str,
    /// Its fields' rules.
    pub fields: fn() -> Vec<FieldRules>,
}

inventory::collect!(RegisteredInput);

#[doc(hidden)]
pub use inventory as __inventory;

/// The rules of `fields` on the properties of the component `name`.
fn apply_to_component(openapi: &mut OpenApi, name: &str, fields: &[FieldRules]) {
    let Some(components) = openapi.components.as_mut() else {
        return;
    };
    let Some(RefOr::T(Schema::Object(object))) = components.schemas.get_mut(name) else {
        return;
    };
    for field in fields {
        if let Some(property) = object.properties.get_mut(field.field) {
            apply(property, field);
        }
    }
}

/// The rules of `fields` on `operation`'s parameters, when it takes every
/// one of the fields as a parameter.
fn apply_to_parameters(operation: &mut Operation, fields: &[FieldRules]) {
    let Some(parameters) = operation.parameters.as_mut() else {
        return;
    };
    let taken = |field: &FieldRules| parameters.iter().any(|p| p.name == field.field);
    if !fields.iter().all(taken) {
        return;
    }
    for parameter in parameters.iter_mut() {
        let Some(field) = fields.iter().find(|field| field.field == parameter.name) else {
            continue;
        };
        if let Some(schema) = parameter.schema.as_mut() {
            apply(schema, field);
        }
    }
}

/// `field`'s rules on the schema of its property or parameter. A `$ref`
/// (an enum, a nested input) carries its own rules, so it is left alone,
/// as is a composite schema.
fn apply(schema: &mut RefOr<Schema>, field: &FieldRules) {
    match schema {
        RefOr::T(Schema::Object(object)) => apply_to_object(object, field),
        RefOr::T(Schema::Array(array)) => apply_to_array(array, field),
        _ => {}
    }
}

fn apply_to_object(object: &mut Object, field: &FieldRules) {
    let mut messages = Map::new();
    for rule in &field.rules {
        let keyword = &rule.keyword;
        let applied = match keyword {
            Keyword::MinLength(n) => set(&mut object.min_length, count(*n)),
            Keyword::MaxLength(n) => set(&mut object.max_length, count(*n)),
            Keyword::Minimum(bound) if bound.exclusive => {
                set(&mut object.exclusive_minimum, number(*bound))
            }
            Keyword::Minimum(bound) => set(&mut object.minimum, number(*bound)),
            Keyword::Maximum(bound) if bound.exclusive => {
                set(&mut object.exclusive_maximum, number(*bound))
            }
            Keyword::Maximum(bound) => set(&mut object.maximum, number(*bound)),
            Keyword::Format(format) => set(
                &mut object.format,
                SchemaFormat::Custom((*format).to_owned()),
            ),
            Keyword::Enum(values) if is_string(&object.schema_type) => {
                let mut listed: Vec<Value> = values.iter().map(|value| json!(value)).collect();
                // A nullable field takes `null` too, which `enum` must list.
                if is_nullable(&object.schema_type) {
                    listed.push(Value::Null);
                }
                let values = listed;
                set(&mut object.enum_values, values)
            }
            Keyword::Enum(_) => false,
            Keyword::Pattern(pattern) => set(&mut object.pattern, (*pattern).to_owned()),
        };
        if applied {
            messages.insert(keyword.name(false).to_owned(), json!(rule.message));
        }
    }
    extend(
        object.extensions.get_or_insert_with(Extensions::default),
        messages,
        field,
    );
}

fn apply_to_array(array: &mut Array, field: &FieldRules) {
    let mut messages = Map::new();
    for rule in &field.rules {
        let keyword = &rule.keyword;
        let applied = match keyword {
            Keyword::MinLength(n) => set(&mut array.min_items, count(*n)),
            Keyword::MaxLength(n) => set(&mut array.max_items, count(*n)),
            _ => false,
        };
        if applied {
            messages.insert(keyword.name(true).to_owned(), json!(rule.message));
        }
    }
    extend(
        array.extensions.get_or_insert_with(Extensions::default),
        messages,
        field,
    );
}

/// `messages` and `field`'s transforms as the extensions, when there are
/// any.
fn extend(extensions: &mut Extensions, messages: Map<String, Value>, field: &FieldRules) {
    if !messages.is_empty() {
        extensions.insert(MESSAGES.to_owned(), Value::Object(messages));
    }
    if !field.transforms.is_empty() {
        extensions.insert(TRANSFORMS.to_owned(), json!(field.transforms));
    }
}

/// Sets `slot` to `value` unless an earlier rule set it: the first rule of
/// each keyword wins. Whether it was set.
fn set<T>(slot: &mut Option<T>, value: T) -> bool {
    if slot.is_some() {
        return false;
    }
    *slot = Some(value);
    true
}

fn count(n: u64) -> usize {
    usize::try_from(n).unwrap_or(usize::MAX)
}

/// A bound as a JSON number: an integer when it is one (`"minimum": 13`).
fn number(bound: Bound) -> utoipa::Number {
    let value = bound.value;
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    if value.fract() == 0.0 && value.abs() < 9.0e15 {
        return utoipa::Number::Int(value as isize);
    }
    utoipa::Number::Float(value)
}

/// Whether the schema's type is `string` (or `string` or `null`).
fn is_string(ty: &SchemaType) -> bool {
    match ty {
        SchemaType::Type(Type::String) => true,
        SchemaType::Array(types) => types.contains(&Type::String),
        _ => false,
    }
}

/// Whether the schema's type list holds `null`.
fn is_nullable(ty: &SchemaType) -> bool {
    matches!(ty, SchemaType::Array(types) if types.contains(&Type::Null))
}

/// Registers an input for [`ValidationRules`]; `#[derive(Input)]` calls
/// it. Without the `openapi` feature it expands to nothing.
#[doc(hidden)]
#[macro_export]
macro_rules! __register_input {
    ($name:expr, $fields:expr) => {
        $crate::openapi::__inventory::submit! {
            $crate::openapi::RegisteredInput { name: $name, fields: $fields }
        }
    };
}
