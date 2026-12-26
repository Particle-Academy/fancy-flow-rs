//! The HOST seam.
//!
//! Two contracts the engine declares and never implements. Core stays
//! framework-free and dependency-free; a host plugs in whatever it actually
//! uses.
//!
//! On AI this engine is a **shuttle, not an engine**: it declares a decision
//! contract and never imports a provider SDK.

use alloc::string::String;
use alloc::vec::Vec;

use crate::schema::FlowGraph;

/// Where workflows live — `subflow` resolves a name through this.
pub trait WorkflowResolver {
    /// Find a workflow by the reference a `subflow` node names.
    fn resolve(&self, reference: &str) -> Option<FlowGraph>;
}

/// A routing decision, with no prompt and no provider.
///
/// One method, deliberately. `llm_router` needs to know WHICH branch, not how
/// the host decided — so a rules engine, a cached classifier and a frontier
/// model all satisfy the same contract, and core never learns which one ran.
pub trait LlmClient {
    /// Legacy port-only decision. Existing hosts may keep implementing it.
    fn choose_route(&self, _input: &str, _routes: &[String]) -> Option<String> {
        None
    }

    /// Choose a route with its explanation and structured context.
    ///
    /// Override this for descriptions, complete inputs and host options. The
    /// default adapts the original port-only client without breaking it.
    fn choose(&self, request: &LlmRouteRequest) -> Option<LlmRouteChoice> {
        let ports = request
            .routes
            .iter()
            .map(|route| route.port.clone())
            .collect::<Vec<_>>();
        self.choose_route(&request.prompt, &ports)
            .map(|port| LlmRouteChoice {
                port,
                reason: String::new(),
            })
    }
}

/// One authored route, including the description a host uses to decide.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LlmRoute {
    /// Output port offered to the client.
    pub port: String,
    /// Optional human-readable route description.
    pub description: Option<String>,
}

/// A provider-free routing request. Core performs no model call.
#[derive(Debug, Clone)]
pub struct LlmRouteRequest {
    /// Authored prompt, or the complete inputs encoded as JSON.
    pub prompt: String,
    /// Every input, including upstream node aliases.
    pub input: fancy_json::Map,
    /// Nonblank routes in authored order.
    pub routes: Vec<LlmRoute>,
    /// Authored options, for example provider/model/system hints for a host.
    pub options: fancy_json::Map,
}

/// A host decision and its explanation, carried with the routed value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LlmRouteChoice {
    /// Requested output port. An unoffered port is routed to the safe fallback.
    pub port: String,
    /// Explanation to retain in the run output.
    pub reason: String,
}

/// A resolver holding a fixed set of workflows — enough for a test, and for a
/// host whose workflows are compiled in.
#[derive(Debug, Default)]
pub struct StaticWorkflowResolver {
    entries: alloc::collections::BTreeMap<String, FlowGraph>,
}

impl StaticWorkflowResolver {
    /// An empty resolver.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a workflow under a reference.
    #[must_use]
    pub fn with(mut self, reference: &str, graph: FlowGraph) -> Self {
        self.entries.insert(String::from(reference), graph);
        self
    }
}

impl WorkflowResolver for StaticWorkflowResolver {
    fn resolve(&self, reference: &str) -> Option<FlowGraph> {
        self.entries.get(reference).cloned()
    }
}

/// The first declared route, always.
///
/// Deterministic by construction, which is what lets a graph containing an
/// `llm_router` run in a test — and on a chain, where a model call is not
/// available and would not be reproducible if it were.
#[derive(Debug, Default)]
pub struct FirstRouteClient;

impl LlmClient for FirstRouteClient {
    fn choose_route(&self, _input: &str, routes: &[String]) -> Option<String> {
        routes.first().cloned()
    }
}

/// The message a host sees when an LLM-backed node has no client.
///
/// **No auto-detection**, deliberately — divergence from the PHP twin, which
/// probes for Prism / laravel-ai with `class_exists()` because that is free in
/// PHP. The Rust equivalent would be a feature flag silently changing
/// behaviour, or a provider the author never named.
#[must_use]
pub fn llm_unavailable_message(node_id: &str) -> String {
    alloc::format!(
        "Node {node_id} needs an LlmClient and none is configured. Core declares the contract \
         and never imports a provider; wire one through ExecutorDeps."
    )
}

/// Every route name declared on a node, in order.
#[must_use]
pub fn declared_routes(routes: Option<&fancy_json::Value>) -> Vec<String> {
    route_definitions(routes)
        .into_iter()
        .map(|route| route.port)
        .collect()
}

/// Read string routes and `{port, description}` routes in authored order.
#[must_use]
pub fn route_definitions(routes: Option<&fancy_json::Value>) -> Vec<LlmRoute> {
    routes
        .and_then(fancy_json::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let port = item
                        .as_str()
                        .or_else(|| item.get("port").and_then(fancy_json::Value::as_str))?
                        .trim();
                    if port.is_empty() {
                        return None;
                    }
                    Some(LlmRoute {
                        port: String::from(port),
                        description: item
                            .get("description")
                            .and_then(fancy_json::Value::as_str)
                            .map(String::from),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}
