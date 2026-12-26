//! Offline host capabilities supplied by a shared graph-run row.

use fancy_flow::capabilities::{
    LlmClient, LlmRouteChoice, LlmRouteRequest, StaticWorkflowResolver,
};
use fancy_flow::nodes::structural::Subflow;
use fancy_flow::nodes::support::ExecutorDeps;
use fancy_flow::registry::builtin;
use fancy_flow::{ExecutorRegistry, NodeKindRegistry};
use fancy_json::Value;
use std::rc::Rc;

struct Choice(LlmRouteChoice);
impl LlmClient for Choice {
    fn choose(&self, _request: &LlmRouteRequest) -> Option<LlmRouteChoice> {
        Some(self.0.clone())
    }
}

pub fn executors(input: &Value, kinds: &NodeKindRegistry) -> Result<ExecutorRegistry, String> {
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
                fancy_flow::import_workflow(schema, true, kinds).graph,
            );
        }
        executors.bind(
            "subflow",
            Rc::new(Subflow::new(Rc::clone(&deps), Some(Rc::new(resolver)))),
        );
    }
    Ok(executors)
}
