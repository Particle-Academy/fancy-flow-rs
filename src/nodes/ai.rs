//! AI executors.
//!
//! On AI this engine is a **shuttle, not an engine**: core declares client
//! contracts and never imports a provider SDK. An adapter takes its dependency
//! behind a feature, never here.

use alloc::rc::Rc;
use alloc::string::ToString;

use fancy_json::{Map, Value};

use crate::error::RunAborted;
use crate::nodes::support::clients::{CompletionClient, ToolClient, VectorStore};
use crate::nodes::support::expr;
use crate::runtime::{ExecutionContext, Port};

/// `llm_call` — a free-form completion.
pub struct LlmCall {
    client: Rc<dyn CompletionClient>,
}

impl LlmCall {
    /// Bind the executor to a client.
    #[must_use]
    pub fn new(client: Rc<dyn CompletionClient>) -> Self {
        Self { client }
    }
}

impl crate::executors::Executor for LlmCall {
    fn execute(&self, ctx: &mut ExecutionContext<'_>) -> Result<Value, RunAborted> {
        let template = ctx
            .option("prompt")
            .cloned()
            .unwrap_or_else(|| Value::from(""));
        let prompt = expr::text(Some(&expr::evaluate_in(Some(&template), ctx.inputs())));

        // Every option the peers forward, and ONLY the ones actually set —
        // `??` semantics, so an absent key never reaches the adapter as null.
        let mut options = Map::new();
        for key in [
            "provider",
            "model",
            "system",
            "temperature",
            "max_tokens",
            "tools",
            "response_schema",
        ] {
            if let Some(value) = ctx.option(key) {
                options.insert(key, value.clone());
            }
        }

        let model = ctx.option_string("model", "model");
        let node_id = ctx.node().id.clone();
        ctx.emit(crate::runtime::RunEvent::log(
            crate::runtime::LogLevel::Info,
            &alloc::format!("llm_call -> {model}"),
            Some(&node_id),
        ));

        Ok(self.client.complete(&prompt, &options))
    }
}

/// `llm_router` — route to one of several named branches.
///
/// Core, not marketplace, and it introduces no third-party dependency: the
/// decision is a `choose_route` contract the host implements. The offline
/// default takes the FIRST declared route, which is deterministic and is what
/// makes a graph containing one runnable in a test.
///
/// Renamed from `llm_branch`. That rename is survivable only because every
/// previous spelling stays registered as an alias.
pub struct LlmRouter {
    client: Rc<dyn crate::capabilities::LlmClient>,
}

impl LlmRouter {
    /// Bind routing to a host-supplied client without importing a provider.
    #[must_use]
    pub fn new(client: Rc<dyn crate::capabilities::LlmClient>) -> Self {
        Self { client }
    }
}

impl Default for LlmRouter {
    fn default() -> Self {
        Self::new(Rc::new(crate::capabilities::FirstRouteClient))
    }
}

impl crate::executors::Executor for LlmRouter {
    fn execute(&self, ctx: &mut ExecutionContext<'_>) -> Result<Value, RunAborted> {
        let routes = crate::capabilities::route_definitions(ctx.option("routes"));
        if routes.is_empty() {
            return Err(ctx.abort("llm_router has no routes configured"));
        }
        let request = crate::capabilities::LlmRouteRequest {
            prompt: ctx.option("prompt").and_then(Value::as_str).map_or_else(
                || fancy_json::to_string(&Value::Object(ctx.inputs().clone())),
                ToString::to_string,
            ),
            input: ctx.inputs().clone(),
            routes,
            options: ctx.config().clone(),
        };
        let choice = self.client.choose(&request);
        let mut port = choice
            .as_ref()
            .map_or_else(String::new, |choice| choice.port.clone());
        let mut reason = choice.map_or_else(String::new, |choice| choice.reason);
        if !request.routes.iter().any(|route| route.port == port) {
            let safe = if ctx.option("fallback") == Some(&Value::Bool(false)) {
                request.routes[0].port.clone()
            } else {
                "fallback".to_string()
            };
            let node_id = ctx.node().id.clone();
            ctx.emit(crate::runtime::RunEvent::log(crate::runtime::LogLevel::Warn,
                &alloc::format!("llm_router: model returned \"{port}\", which is not a declared route. Routing to \"{safe}\"."), Some(&node_id)));
            if reason.is_empty() {
                reason = alloc::format!("unrecognised route \"{port}\"");
            }
            port = safe;
        }

        // The ENVELOPE, matching the PHP and Python twins and the TypeScript
        // contract: `{ route, reason, input }` on the chosen port, not the bare
        // input passed through.
        //
        // This crate returned `Port::branch(&port, ctx.input_or_all())` until
        // the shared kind-declaration-surface table was pointed at it. Three
        // runtimes emitted an envelope and this one emitted the input, so
        // `{{ in.route }}` after a router resolved on every peer and to nothing
        // here -- silently, because an unresolved path is an empty string.
        //
        // `only`, not `branch`: the peers activate exactly the chosen port.
        let mut out = Map::new();
        out.insert("route", Value::from(port.as_str()));
        out.insert("reason", Value::from(reason));
        out.insert("input", Value::Object(ctx.inputs().clone()));

        Ok(Port::only(&port, Value::Object(out)))
    }
}

use alloc::string::String;

/// `tool_use` — invoke a named tool with resolved args.
pub struct ToolUse {
    tools: Rc<dyn ToolClient>,
}

impl ToolUse {
    /// Bind the executor to a tool backend.
    #[must_use]
    pub fn new(tools: Rc<dyn ToolClient>) -> Self {
        Self { tools }
    }
}

impl crate::executors::Executor for ToolUse {
    fn execute(&self, ctx: &mut ExecutionContext<'_>) -> Result<Value, RunAborted> {
        let tool = ctx.option_string("tool", "");
        let resolved = expr::evaluate_in(ctx.option("args"), ctx.inputs());

        // A non-object argument is wrapped under `value` rather than passed
        // through, so a tool always receives a map and never has to type-check
        // what the expression happened to resolve to.
        let args = if resolved.as_object().is_some() {
            resolved
        } else {
            let mut wrapped = Map::new();
            wrapped.insert("value", resolved);
            Value::Object(wrapped)
        };

        Ok(self.tools.invoke(&tool, &args))
    }
}

/// `embed_search` — embed a query and search a vector store.
pub struct EmbedSearch {
    vectors: Rc<dyn VectorStore>,
}

impl EmbedSearch {
    /// Bind the executor to a vector store.
    #[must_use]
    pub fn new(vectors: Rc<dyn VectorStore>) -> Self {
        Self { vectors }
    }
}

impl crate::executors::Executor for EmbedSearch {
    fn execute(&self, ctx: &mut ExecutionContext<'_>) -> Result<Value, RunAborted> {
        let template = ctx
            .option("query")
            .cloned()
            .unwrap_or_else(|| Value::from(""));
        let query = expr::text(Some(&expr::evaluate_in(Some(&template), ctx.inputs())));
        // `topK`, not `limit`. The config key is part of the authored document.
        let top_k =
            usize::try_from(ctx.option("topK").and_then(Value::as_i64).unwrap_or(5)).unwrap_or(5);

        let matches = self.vectors.search(&query, top_k);

        // `{query, matches}` and nothing else — no count. A shared golden pins
        // the shape, and an extra key fails it.
        let mut out = Map::new();
        out.insert("query", Value::from(query.as_str()));
        out.insert("matches", Value::Array(matches));
        Ok(Value::Object(out))
    }
}
