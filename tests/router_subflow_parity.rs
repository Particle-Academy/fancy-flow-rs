//! Regression proofs for routing and child workflow consumer contracts.
use std::cell::RefCell;
use std::rc::Rc;

use fancy_flow::capabilities::{
    LlmClient, LlmRouteChoice, LlmRouteRequest, StaticWorkflowResolver,
};
use fancy_flow::nodes::structural::Subflow;
use fancy_flow::nodes::support::ExecutorDeps;
use fancy_flow::registry::builtin;
use fancy_flow::{FlowGraph, FlowRunner, NodeKindRegistry, RunOptions, RunResult};
use fancy_json::Value;

fn json(text: &str) -> Value {
    fancy_json::parse(text).expect("test JSON")
}

fn graph(nodes: &str, edges: &str) -> FlowGraph {
    let mut kinds = NodeKindRegistry::new();
    builtin::register(&mut kinds, true);
    let schema = json(&format!(
        r#"{{"version":1,"graph":{{"nodes":{nodes},"edges":{edges}}}}}"#
    ));
    fancy_flow::import_workflow(&schema, true, &kinds).graph
}

fn run(graph: &FlowGraph, seeds: &str, child: Option<FlowGraph>) -> RunResult {
    let deps = Rc::new(ExecutorDeps::default());
    let mut executors = builtin::executors(&deps);
    if let Some(child) = child {
        executors.bind(
            "subflow",
            Rc::new(Subflow::new(
                Rc::clone(&deps),
                Some(Rc::new(StaticWorkflowResolver::new().with("child", child))),
            )),
        );
    }
    let mut options = RunOptions::new();
    for (id, value) in json(seeds).as_object().expect("seeds object").iter() {
        options
            .initial_inputs
            .insert(id.into(), value.as_object().expect("seed map").clone());
    }
    FlowRunner::new()
        .run(graph, &executors, &options)
        .expect("no host cancellation")
}

#[test]
fn object_routes_use_the_first_declared_port_and_keep_every_input() {
    let graph = graph(
        r#"[{"id":"route","kind":"llm_router","config":{"routes":[{"port":"billing","description":"invoice"},{"port":"help","description":"support"}]}}]"#,
        "[]",
    );
    let result = run(
        &graph,
        r#"{"route":{"in":{"ticket":7},"context":"priority"}}"#,
        None,
    );
    assert!(result.ok);
    assert_eq!(
        result.outputs["route"],
        json(
            r#"{"__port":"billing","value":{"route":"billing","reason":"","input":{"in":{"ticket":7},"context":"priority"}}}"#
        )
    );
}

fn subflow(mode: &str, mapping: &str) -> RunResult {
    let child = graph(r#"[{"id":"entry","kind":"manual_trigger"}]"#, "[]");
    let parent = graph(
        &format!(
            r#"[{{"id":"start","kind":"manual_trigger"}},{{"id":"reuse","kind":"subflow","outputs":[{{"id":"stream"}},{{"id":"out"}}],"config":{{"workflow":"child","mode":"{mode}"{mapping}}}}},{{"id":"out","kind":"output"}}]"#
        ),
        r#"[{"id":"one","source":"start","target":"reuse"},{"id":"two","source":"reuse","sourceHandle":"stream","target":"out","targetHandle":"in"}]"#,
    );
    run(&parent, r#"{"start":{"ticket":7}}"#, Some(child))
}

fn published(result: &RunResult) -> Vec<&str> {
    result
        .events
        .iter()
        .filter(|event| event.kind == "node-output" && event.node_id.as_deref() == Some("reuse"))
        .filter_map(|event| event.port_id.as_deref())
        .collect()
}

#[test]
fn subflow_output_mode_wraps_child_outputs_and_seeds_unmapped_inputs() {
    let result = subflow("output", "");
    assert!(result.ok);
    assert_eq!(published(&result), ["out"]);
    assert_eq!(
        result.outputs["reuse"],
        json(r#"{"__port":"out","value":{"entry":{"in":{"ticket":7},"start":{"ticket":7}}}}"#)
    );
    assert!(
        !result.outputs.contains_key("out"),
        "output mode must not activate stream"
    );
}

#[test]
fn subflow_stream_mode_wraps_child_outputs_on_stream() {
    let result = subflow("stream", "");
    assert!(result.ok);
    assert_eq!(published(&result), ["stream"]);
    assert_eq!(
        result.outputs["reuse"],
        json(r#"{"__port":"stream","value":{"entry":{"in":{"ticket":7},"start":{"ticket":7}}}}"#)
    );
    assert!(result.outputs.contains_key("out"));
}

#[test]
fn subflow_both_mode_keeps_bare_outputs_and_activates_both_ports() {
    let result = subflow("both", "");
    assert!(result.ok);
    assert_eq!(published(&result), ["stream", "out"]);
    assert_eq!(
        result.outputs["reuse"],
        json(r#"{"entry":{"in":{"ticket":7},"start":{"ticket":7}}}"#)
    );
    assert!(result.outputs.contains_key("out"));
}

#[test]
fn subflow_explicit_mapping_replaces_inherited_inputs() {
    let result = subflow(
        "output",
        r#", "inputs":{"entry":{"in":"mapped","only":true}}"#,
    );
    assert!(result.ok);
    assert_eq!(
        result.outputs["reuse"],
        json(r#"{"__port":"out","value":{"entry":{"in":"mapped","only":true}}}"#)
    );
}

#[test]
fn input_aliases_never_replace_seeded_keys_or_widen_named_handles() {
    let graph = graph(
        r#"[{"id":"start","kind":"manual_trigger"},{"id":"plain","kind":"llm_router","config":{"routes":["a"]}},{"id":"named","kind":"llm_router","config":{"routes":["a"]}}]"#,
        r#"[{"id":"one","source":"start","target":"plain"},{"id":"two","source":"start","target":"named","targetHandle":"custom"}]"#,
    );
    let result = run(
        &graph,
        r#"{"start":{"ticket":9},"plain":{"start":"seed"}}"#,
        None,
    );
    assert_eq!(
        result.outputs["plain"]
            .get("value")
            .unwrap()
            .get("input")
            .unwrap(),
        &json(r#"{"in":{"ticket":9},"start":"seed"}"#)
    );
    assert_eq!(
        result.outputs["named"]
            .get("value")
            .unwrap()
            .get("input")
            .unwrap(),
        &json(r#"{"custom":{"ticket":9}}"#)
    );
}

#[test]
fn an_active_handleless_edge_is_addressable_by_its_source_id() {
    let graph = graph(
        r#"[{"id":"start","kind":"manual_trigger"},{"id":"read","kind":"transform","config":{"expression":"{{ start }}"}}]"#,
        r#"[{"id":"one","source":"start","target":"read"}]"#,
    );
    let result = run(&graph, r#"{"start":{"ticket":9}}"#, None);
    assert_eq!(result.outputs["read"], json(r#"{"ticket":9}"#));
}

#[test]
fn a_router_without_routes_refuses_instead_of_inventing_default() {
    let graph = graph(r#"[{"id":"route","kind":"llm_router"}]"#, "[]");
    let result = run(&graph, "{}", None);
    assert!(!result.ok);
    assert_eq!(
        result.error.as_deref(),
        Some("llm_router has no routes configured")
    );
}

struct ChoosingClient {
    seen: Rc<RefCell<Vec<LlmRouteRequest>>>,
    port: String,
}

impl LlmClient for ChoosingClient {
    fn choose(&self, request: &LlmRouteRequest) -> Option<LlmRouteChoice> {
        self.seen.borrow_mut().push(request.clone());
        Some(LlmRouteChoice {
            port: self.port.clone(),
            reason: "host decision".into(),
        })
    }
}

fn host_routing(port: &str, fallback: bool) -> (RunResult, Vec<LlmRouteRequest>) {
    let graph = graph(
        &format!(
            r#"[{{"id":"route","kind":"llm_router","config":{{"routes":[{{"port":"billing","description":"invoice"}},{{"port":"help","description":"support"}}],"prompt":"ticket decision","provider":"host","fallback":{fallback}}}}}]"#
        ),
        "[]",
    );
    let seen = Rc::new(RefCell::new(Vec::new()));
    let deps = ExecutorDeps {
        router: Rc::new(ChoosingClient {
            seen: Rc::clone(&seen),
            port: port.into(),
        }),
        ..ExecutorDeps::default()
    };
    let mut options = RunOptions::new();
    options.initial_inputs.insert(
        "route".into(),
        json(r#"{"in":7,"context":"priority"}"#)
            .as_object()
            .unwrap()
            .clone(),
    );
    let result = FlowRunner::new()
        .run(&graph, &builtin::executors(&deps), &options)
        .unwrap();
    let requests = seen.borrow().clone();
    (result, requests)
}

#[test]
fn an_injected_client_receives_descriptions_and_preserves_its_reason() {
    let (result, requests) = host_routing("help", true);
    assert_eq!(requests.len(), 1);
    assert_eq!(
        requests[0].routes[1].description.as_deref(),
        Some("support")
    );
    assert_eq!(requests[0].prompt, "ticket decision");
    assert_eq!(
        requests[0].options.get("provider"),
        Some(&Value::from("host"))
    );
    assert_eq!(
        Value::Object(requests[0].input.clone()),
        json(r#"{"in":7,"context":"priority"}"#)
    );
    assert_eq!(
        result.outputs["route"],
        json(
            r#"{"__port":"help","value":{"route":"help","reason":"host decision","input":{"in":7,"context":"priority"}}}"#
        )
    );
}

#[test]
fn an_unoffered_client_choice_uses_fallback_and_warns() {
    let (result, _) = host_routing("invented", true);
    assert_eq!(
        result.outputs["route"].get("__port"),
        Some(&Value::from("fallback"))
    );
    assert!(result
        .events
        .iter()
        .any(|event| event.level == Some(fancy_flow::runtime::LogLevel::Warn)));
}

#[test]
fn disabled_fallback_uses_the_first_declared_route_and_warns() {
    let (result, _) = host_routing("invented", false);
    assert_eq!(
        result.outputs["route"].get("__port"),
        Some(&Value::from("billing"))
    );
    assert!(result
        .events
        .iter()
        .any(|event| event.level == Some(fancy_flow::runtime::LogLevel::Warn)));
}

#[test]
fn legacy_port_only_clients_are_still_used() {
    struct LegacyClient;
    impl LlmClient for LegacyClient {
        fn choose_route(&self, _input: &str, routes: &[String]) -> Option<String> {
            routes.get(1).cloned()
        }
    }
    let graph = graph(
        r#"[{"id":"route","kind":"llm_router","config":{"routes":["a","b"]}}]"#,
        "[]",
    );
    let deps = ExecutorDeps {
        router: Rc::new(LegacyClient),
        ..ExecutorDeps::default()
    };
    let result = FlowRunner::new()
        .run(&graph, &builtin::executors(&deps), &RunOptions::new())
        .unwrap();
    assert_eq!(
        result.outputs["route"].get("__port"),
        Some(&Value::from("b"))
    );
}
