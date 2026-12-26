//! A shared graph-run consumer used by tests and the branch-fixture example.

use fancy_flow::capabilities::{
    LlmClient, LlmRouteChoice, LlmRouteRequest, StaticWorkflowResolver,
};
use fancy_flow::nodes::structural::Subflow;
use fancy_flow::nodes::support::ExecutorDeps;
use fancy_flow::registry::builtin;
use fancy_flow::{FlowRunner, NodeKindRegistry, RunOptions};
use fancy_json::{Map, Value};
use std::rc::Rc;

struct Choice(LlmRouteChoice);
impl LlmClient for Choice {
    fn choose(&self, _request: &LlmRouteRequest) -> Option<LlmRouteChoice> {
        Some(self.0.clone())
    }
}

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
    let mut deps = ExecutorDeps::default();
    if let Some(choice) = input.get("routeChoice") {
        deps.router = Rc::new(Choice(LlmRouteChoice {
            port: choice
                .get("port")
                .and_then(Value::as_str)
                .ok_or("choice port")?
                .into(),
            reason: choice
                .get("reason")
                .and_then(Value::as_str)
                .unwrap_or("")
                .into(),
        }));
    }
    let deps = Rc::new(deps);
    let mut executors = builtin::executors(&deps);
    if let Some(workflows) = input.get("workflows").and_then(Value::as_object) {
        let mut resolver = StaticWorkflowResolver::new();
        for (reference, schema) in workflows.iter() {
            resolver = resolver.with(
                reference,
                fancy_flow::import_workflow(schema, true, &kinds).graph,
            );
        }
        executors.bind(
            "subflow",
            Rc::new(Subflow::new(Rc::clone(&deps), Some(Rc::new(resolver)))),
        );
    }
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
