//! Every `example` on an expression field is one the engine can evaluate.
//!
//! People and agents copy an example verbatim. One the resolver cannot walk
//! gives the node null and reports nothing, which is how agents building a
//! workflow in the lab sent a tool no arguments. Same guard as the TypeScript,
//! PHP and Python catalogues.

use fancy_flow::nodes::support::expr::resolve_path;
use fancy_flow::registry::{builtin, ConfigField};
use fancy_json::{Map, Value};

fn walk(fields: &[ConfigField], kind: &str, found: &mut Vec<(String, String)>) {
    for field in fields {
        if field.field_type == "expression" {
            if let Some(example) = &field.example {
                found.push((format!("{kind}.{}", field.key), example.clone()));
            }
        }
        walk(&field.fields, kind, found);
    }
}

fn examples() -> Vec<(String, String)> {
    let mut found = Vec::new();
    for kind in builtin::kinds() {
        let bare = kind.name.rsplit('/').next().unwrap_or_default().to_string();
        walk(&kind.config_schema, &bare, &mut found);
    }
    found
}

#[test]
fn every_expression_example_resolves() {
    let mut payload = Map::new();
    for key in ["first", "user"] {
        payload.insert(key.to_string(), Value::from("value"));
    }
    let mut context = Map::new();
    context.insert("in".to_string(), Value::Object(payload));
    let context = Value::Object(context);

    for (field, example) in examples() {
        let path = example
            .strip_prefix("{{")
            .and_then(|rest| rest.strip_suffix("}}"))
            .unwrap_or_else(|| panic!("{field}: {example} is not one expression"));
        assert!(
            resolve_path(path, &context).is_some(),
            "{field}: the engine cannot evaluate {example}"
        );
    }
}

#[test]
fn it_finds_the_fields_it_claims_to_check() {
    let names: Vec<String> = examples().into_iter().map(|(field, _)| field).collect();
    for expected in ["transform.value", "transform.expression"] {
        assert!(
            names.iter().any(|name| name == expected),
            "{expected} is missing"
        );
    }
}
