//! A shared graph-run consumer used by tests and the branch-fixture example.

use fancy_flow::registry::builtin;
use fancy_flow::{FlowRunner, NodeKindRegistry, RunOptions};
use fancy_json::{Map, Value};

#[path = "graph_host.rs"]
mod graph_host;

/// Run the actual runtime with deterministic host capabilities from a row.
pub fn run_case(input: &Value) -> Result<Value, String> {
    let mut kinds = NodeKindRegistry::new();
    builtin::register(&mut kinds, true);
    let imported = fancy_flow::import_workflow(
        input.get("schema").ok_or("case has no schema")?,
        true,
        &kinds,
    );
    let mut options = RunOptions::new();
    if let Some(seeds) = input.get("initialInputs").and_then(Value::as_object) {
        for (node_id, seeded) in seeds.iter() {
            options.initial_inputs.insert(
                node_id.into(),
                seeded.as_object().cloned().unwrap_or_default(),
            );
        }
    }
    let executors = graph_host::executors(input, &kinds)?;
    let result = FlowRunner::new()
        .run(&imported.graph, &executors, &options)
        .map_err(|error| error.reason)?;
    let mut out = Map::new();
    out.insert("ok", Value::Bool(result.ok));
    if result.ok {
        let mut outputs = Map::new();
        for (id, value) in result.outputs {
            outputs.insert(id, value);
        }
        out.insert("outputs", Value::Object(outputs));
    } else {
        out.insert("error", Value::from(result.error.unwrap_or_default()));
    }
    Ok(Value::Object(out))
}
