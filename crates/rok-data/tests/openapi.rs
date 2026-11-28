//! The inputs' rules in the OpenAPI document (engine ADR 0027, amended
//! 2026-11-28): a hand-written body's and query struct's `#[rok(…)]`
//! rules, messages and transforms, written by
//! `rok_data::openapi::ValidationRules`.
#![cfg(feature = "openapi")]

use rok_data::Input;
use rok_data::openapi::ValidationRules;
use serde_json::{Value, json};
use utoipa::OpenApi;

/// A hand-written body.
#[derive(Debug, serde::Deserialize, Input, utoipa::ToSchema)]
#[allow(dead_code)]
struct SignUp {
    #[rok(
        transform(trim, lowercase),
        validate(email(message = "email must be an email address"))
    )]
    email: String,
    #[rok(validate(length(
        min = 8,
        max = 128,
        message = "{field} must be {min} to {max} characters"
    )))]
    password: String,
    #[rok(validate(range(min = 13, max = 120)))]
    age: Option<i32>,
    #[rok(validate(one_of(values = ["SA", "AE"])))]
    country: Option<String>,
    #[rok(validate(starts_with = "@", alpha_numeric(underscores)))]
    handle: String,
    #[rok(validate(non_empty))]
    tags: Vec<String>,
    /// Rules only the server can check.
    #[rok(validate(iban, credit_card, jwt, coordinates, custom = no_spaces))]
    account: String,
}

fn no_spaces(value: &str) -> Result<(), String> {
    if value.contains(' ') {
        Err("no spaces".to_owned())
    } else {
        Ok(())
    }
}

/// A hand-written query-parameter struct.
#[derive(Debug, serde::Deserialize, Input, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
#[allow(dead_code)]
struct SearchQuery {
    #[rok(transform(trim), validate(length(min = 2)))]
    q: String,
    #[rok(validate(range(exclusive_min = 0, max = 100)))]
    per_page: Option<i64>,
}

/// A body named in the document by its `#[schema(as = …)]`.
#[derive(Debug, serde::Deserialize, Input, utoipa::ToSchema)]
#[schema(as = auth::Login)]
#[allow(dead_code)]
struct LoginBody {
    #[rok(validate(length(min = 1)))]
    password: String,
}

#[utoipa::path(get, path = "/search", params(SearchQuery), responses((status = 200)))]
#[allow(dead_code)]
async fn search() {}

#[utoipa::path(get, path = "/other", params(("q" = String, Query)), responses((status = 200)))]
#[allow(dead_code)]
async fn other() {}

#[derive(OpenApi)]
#[openapi(
    paths(search, other),
    components(schemas(SignUp, LoginBody)),
    modifiers(&ValidationRules)
)]
struct ApiDoc;

fn document() -> Value {
    serde_json::to_value(ApiDoc::openapi()).unwrap()
}

fn property(name: &str, field: &str) -> Value {
    document()["components"]["schemas"][name]["properties"][field].clone()
}

#[test]
fn a_bodys_rules_messages_and_transforms_reach_its_schema() {
    let email = property("SignUp", "email");
    assert_eq!(email["format"], "email");
    assert_eq!(
        email["x-rok-messages"],
        json!({"format": "email must be an email address"})
    );
    assert_eq!(email["x-rok-transforms"], json!(["trim", "lowercase"]));

    let password = property("SignUp", "password");
    assert_eq!(password["minLength"], 8);
    assert_eq!(password["maxLength"], 128);
    let message = "password must be 8 to 128 characters";
    assert_eq!(
        password["x-rok-messages"],
        json!({"minLength": message, "maxLength": message})
    );
    assert!(password.get("x-rok-transforms").is_none(), "{password}");

    // The built-in message when the rule has none of its own.
    let age = property("SignUp", "age");
    assert_eq!(
        (age["minimum"].clone(), age["maximum"].clone()),
        (json!(13), json!(120))
    );
    assert_eq!(
        age["x-rok-messages"]["minimum"],
        "must be between 13 and 120"
    );

    // A nullable field's `enum` takes `null` too.
    assert_eq!(
        property("SignUp", "country")["enum"],
        json!(["SA", "AE", null])
    );

    let handle = property("SignUp", "handle");
    assert_eq!(handle["pattern"], "^@");
    assert_eq!(
        handle["x-rok-messages"]["pattern"],
        "handle must start with @"
    );

    let tags = property("SignUp", "tags");
    assert_eq!(tags["minItems"], 1);
    assert_eq!(
        tags["x-rok-messages"],
        json!({"minItems": "must not be empty"})
    );
}

#[test]
fn server_only_rules_stay_off_the_document() {
    let account = property("SignUp", "account");
    assert_eq!(
        account,
        json!({"type": "string", "description": "Rules only the server can check."})
    );
}

#[test]
fn a_query_structs_rules_reach_its_parameters() {
    let document = document();
    let parameters = &document["paths"]["/search"]["get"]["parameters"];
    let schema = |name: &str| {
        parameters
            .as_array()
            .unwrap()
            .iter()
            .find(|parameter| parameter["name"] == name)
            .unwrap()["schema"]
            .clone()
    };
    let q = schema("q");
    assert_eq!(q["minLength"], 2);
    assert_eq!(
        q["x-rok-messages"],
        json!({"minLength": "length must be at least 2"})
    );
    assert_eq!(q["x-rok-transforms"], json!(["trim"]));
    let per_page = schema("per_page");
    assert_eq!(per_page["exclusiveMinimum"], 0);
    assert_eq!(per_page["maximum"], 100);
    // An operation that doesn't take the struct keeps its parameter as is.
    let other = &document["paths"]["/other"]["get"]["parameters"][0]["schema"];
    assert_eq!(*other, json!({"type": "string"}));
}

#[test]
fn a_renamed_schema_takes_its_rules_under_its_name() {
    assert_eq!(property("auth.Login", "password")["minLength"], 1);
}
