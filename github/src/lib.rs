//! `kumikit.github`: GitHub REST API tools over `wasi:http` (`api.github.com`), with a
//! fine-grained personal access token from Kumikit's secret store (`github-token`).
//!
//! Built solely with the public `kumikit-plugin` SDK (plugin API 0.6). Tool calls arrive
//! at `rpc.handle` as `tool/<name>`; the tool gateway asks the user before running the
//! tools `plugin.toml` marks `effect = "write"`, so nothing here asks again.

pub mod api;

use kumikit_plugin::{CallContext, Error, ErrorCode, Plugin, ToolResult, http, secrets};
use serde_json::{Value, json};

struct GitHub;

impl Plugin for GitHub {
    fn activate() -> Result<(), Error> {
        Ok(())
    }

    fn deactivate() {}

    fn handle(method: String, params: String, _ctx: CallContext) -> Result<String, Error> {
        match method.strip_prefix("tool/") {
            Some(tool) => call_tool(tool, &params)?.to_json(),
            None => Err(Error::new(
                ErrorCode::NotFound,
                format!("no method {method}"),
            )),
        }
    }
}

fn call_tool(name: &str, input: &str) -> Result<ToolResult, Error> {
    let input: Value = serde_json::from_str(input).unwrap_or_else(|_| json!({}));
    let token = match secrets::get("github-token") {
        Ok(v) => v,
        Err(e) => {
            return Ok(ToolResult::failed(format!(
                "could not read github-token: {}",
                e.message
            )));
        }
    };
    if token.is_none() && matches!(name, "create_pull_request" | "create_issue_comment") {
        return Ok(ToolResult::failed(
            "github-token is not set; configure it in Settings -> GitHub",
        ));
    }
    let req = match api::build_request(name, &input, token.as_deref()) {
        Ok(r) => r,
        Err(e) if e.starts_with("unknown tool:") => {
            return Err(Error::new(ErrorCode::NotFound, e));
        }
        Err(e) => return Ok(ToolResult::failed(e)),
    };
    let resp = match http::send(&req) {
        Ok(r) => r,
        Err(e) => {
            return Ok(ToolResult::failed(format!(
                "GitHub request failed: {}",
                e.message
            )));
        }
    };
    match api::parse_response(name, &resp) {
        Ok((text, structured)) => Ok(ToolResult {
            text,
            structured: structured.map(|v| v.to_string()),
            is_error: false,
        }),
        Err(e) => Ok(ToolResult::failed(e)),
    }
}

kumikit_plugin::export_plugin!(GitHub);

#[cfg(test)]
mod tests {
    use super::*;
    use kumikit_plugin::Caller;

    #[test]
    fn only_tool_names_are_handled() {
        let ctx = CallContext {
            caller: Caller::Client,
            workspace: None,
            thread: None,
            provider: None,
        };
        // A bare tool name is a plugin method, not a gateway call (which the user approved).
        let r = GitHub::handle("create_pull_request".into(), "{}".into(), ctx);
        assert!(matches!(r, Err(e) if e.code == ErrorCode::NotFound));
    }
}
