//! `mf-splitter-mcp`: an MCP server on stdin/stdout (JSON-RPC 2.0, one message per line) that the
//! user's own MCP client starts. It is a thin bridge: every tool call goes over the local,
//! authenticated channel (`splitter-bridge`) to the running 3MF Katalog Manager, which owns the
//! models, the checks, the approvals and every run. Without the app (or with AI access switched
//! off) only the tool list is available.
//!
//! The JSON-RPC part is written here instead of using an MCP library: the server needs four
//! methods (`initialize`, `tools/list`, `tools/call`, `ping`), and none of the Rust MCP crates is
//! a dependency of the workspace yet (each would bring an async runtime and more for these few
//! lines).
pub mod tools;

use serde_json::{json, Value};
use splitter_bridge::proto::{DescribeArgs, PlanArgs, ProbeArgs, ProposalArgs, ProposeArgs};
use splitter_bridge::{BridgeClient, Call, CallError, ConnectError, ErrorBody, ErrorCode};
use std::path::PathBuf;

/// Protocol versions this server speaks, newest first.
pub const PROTOCOL_VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];
/// Largest message read from stdin, bytes.
pub const MAX_MESSAGE_BYTES: usize = 1024 * 1024;

/// Where the tool calls go. The real one connects to the app; tests may plug in another.
pub trait Upstream {
    fn call(&mut self, call: Call) -> Result<Value, ToolFailure>;
}

/// Why a tool call did not give an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolFailure {
    /// The app is not running or AI access is off.
    NotRunning,
    /// The bridge folder or the server is not private to this user.
    Untrusted,
    /// The app refused the request.
    Refused(ErrorBody),
    /// Arguments that are not what the tool takes.
    BadArguments,
    Protocol,
}

/// The connection to the app, made on the first call and made again once when it was lost (the
/// app restarted, access was switched off and on). Proposals of a lost connection are gone: the
/// app drops them when a connection ends.
pub struct AppUpstream {
    dir: PathBuf,
    client: Option<BridgeClient>,
}

impl AppUpstream {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir, client: None }
    }

    fn connected(&mut self) -> Result<&mut BridgeClient, ToolFailure> {
        if self.client.is_none() {
            let client = BridgeClient::connect(&self.dir).map_err(|e| match e {
                ConnectError::NotRunning | ConnectError::Io(_) => ToolFailure::NotRunning,
                ConnectError::Untrusted => ToolFailure::Untrusted,
                ConnectError::Refused(code) => ToolFailure::Refused(code.into()),
                ConnectError::Protocol => ToolFailure::Protocol,
            })?;
            self.client = Some(client);
        }
        self.client.as_mut().ok_or(ToolFailure::NotRunning)
    }
}

impl Upstream for AppUpstream {
    fn call(&mut self, call: Call) -> Result<Value, ToolFailure> {
        for attempt in 0..2 {
            let client = self.connected()?;
            match client.call(call.clone()) {
                Ok(value) => return Ok(value),
                Err(CallError::Refused(body)) => {
                    if body.code == ErrorCode::Revoked {
                        self.client = None;
                    }
                    return Err(ToolFailure::Refused(body));
                }
                Err(CallError::Lost) if attempt == 0 => self.client = None,
                Err(CallError::Lost) => {
                    self.client = None;
                    return Err(ToolFailure::NotRunning);
                }
                Err(CallError::Protocol) => {
                    self.client = None;
                    return Err(ToolFailure::Protocol);
                }
            }
        }
        Err(ToolFailure::NotRunning)
    }
}

/// The tool call as a bridge request. Arguments are read strictly; nothing of them is echoed.
pub fn bridge_call(name: &str, arguments: Value) -> Result<Call, ToolFailure> {
    let arguments = if arguments.is_null() {
        json!({})
    } else {
        arguments
    };
    match name {
        tools::DESCRIBE_MODEL => Ok(Call::DescribeModel(
            serde_json::from_value::<DescribeArgs>(arguments)
                .map_err(|_| ToolFailure::BadArguments)?,
        )),
        tools::CHECK_MESH => match arguments.as_object() {
            Some(map) if map.is_empty() => Ok(Call::CheckMesh {}),
            _ => Err(ToolFailure::BadArguments),
        },
        tools::GET_PREVIEW => match arguments.as_object() {
            Some(map) if map.is_empty() => Ok(Call::GetPreview {}),
            _ => Err(ToolFailure::BadArguments),
        },
        tools::PROBE_SURFACE => Ok(Call::ProbeSurface(
            serde_json::from_value::<ProbeArgs>(arguments)
                .map_err(|_| ToolFailure::BadArguments)?,
        )),
        tools::PROPOSE_PLAN => Ok(Call::ProposePlan(PlanArgs {
            plan: serde_json::from_value(arguments).map_err(|_| ToolFailure::BadArguments)?,
        })),
        tools::GET_PROPOSAL_STATUS => Ok(Call::ProposalStatus(
            serde_json::from_value::<ProposalArgs>(arguments)
                .map_err(|_| ToolFailure::BadArguments)?,
        )),
        tools::CANCEL_PROPOSAL => Ok(Call::CancelProposal(
            serde_json::from_value::<ProposalArgs>(arguments)
                .map_err(|_| ToolFailure::BadArguments)?,
        )),
        other => {
            let kind = tools::kind_of_tool(other).ok_or(ToolFailure::BadArguments)?;
            let plan = serde_json::from_value(arguments).map_err(|_| ToolFailure::BadArguments)?;
            Ok(Call::Propose(ProposeArgs { kind, plan }))
        }
    }
}

/// The answer of `get_preview`: the picture as an image block and its figures as text. Anything
/// that is not a bounded base64 picture is not passed on.
fn preview_result(value: Value) -> Result<Value, ToolFailure> {
    let Value::Object(mut figures) = value else {
        return Err(ToolFailure::Protocol);
    };
    let png = match figures.remove("png") {
        Some(Value::String(png)) => png,
        _ => return Err(ToolFailure::Protocol),
    };
    let base64 = !png.is_empty()
        && png.len() <= tools::MAX_PREVIEW_BASE64
        && png.len() % 4 == 0
        && png
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='));
    if !base64 {
        return Err(ToolFailure::Protocol);
    }
    let text =
        serde_json::to_string_pretty(&Value::Object(figures)).unwrap_or_else(|_| "{}".into());
    Ok(json!({
        "content": [
            {"type": "image", "data": png, "mimeType": "image/png"},
            {"type": "text", "text": text}
        ],
        "isError": false
    }))
}

/// A tool result: the answer as JSON text, or an error the AI can act on (code, refused fields,
/// a fixed hint).
fn tool_result(name: &str, outcome: Result<Value, ToolFailure>) -> Value {
    let outcome = match outcome {
        Ok(value) if name == tools::GET_PREVIEW => match preview_result(value) {
            Ok(answer) => return answer,
            Err(failure) => Err(failure),
        },
        other => other,
    };
    let (body, is_error) = match outcome {
        Ok(value) => (value, false),
        Err(failure) => {
            let body = match failure {
                ToolFailure::NotRunning => json!({
                    "error": "not_running",
                    "hint": "The 3MF Katalog Manager is not running, or AI access (MCP) is \
                switched off in its settings. Ask the user to start the app and switch it on."
                }),
                ToolFailure::Untrusted => json!({
                    "error": "untrusted",
                    "hint": "The app's bridge folder or server is not private to this user; the \
                connection was refused."
                }),
                ToolFailure::BadArguments => json!({
                    "error": "bad_arguments",
                    "hint": "The arguments do not match the tool's input schema."
                }),
                ToolFailure::Protocol => json!({
                    "error": "protocol",
                    "hint": "The app answered something unexpected."
                }),
                ToolFailure::Refused(body) => {
                    let mut out = json!({
                        "error": body.code.as_str(),
                        "hint": tools::error_hint(body.code),
                    });
                    if !body.issues.is_empty() {
                        out["issues"] = json!(body.issues);
                    }
                    out
                }
            };
            (body, true)
        }
    };
    let text = serde_json::to_string_pretty(&body).unwrap_or_else(|_| "{}".into());
    json!({"content": [{"type": "text", "text": text}], "isError": is_error})
}

fn rpc_error(id: Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

fn rpc_result(id: Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

/// Handles one JSON-RPC message; returns the answer to write (none for notifications).
pub fn handle_message(upstream: &mut dyn Upstream, line: &str) -> Option<Value> {
    let Ok(message) = serde_json::from_str::<Value>(line) else {
        return Some(rpc_error(Value::Null, -32700, "Parse error"));
    };
    let Some(object) = message.as_object() else {
        return Some(rpc_error(Value::Null, -32600, "Invalid Request"));
    };
    let id = object.get("id").cloned();
    let method = object.get("method").and_then(Value::as_str);
    if object.get("jsonrpc").and_then(Value::as_str) != Some("2.0") || method.is_none() {
        // A response or garbage: answer only if it carried an id.
        return id.map(|id| rpc_error(id, -32600, "Invalid Request"));
    }
    let id = match id {
        // Notifications (no id) get no answer, whatever they are.
        None => return None,
        Some(id) if id.is_string() || id.is_number() => id,
        Some(_) => return Some(rpc_error(Value::Null, -32600, "Invalid Request")),
    };
    let params = object.get("params").cloned().unwrap_or(Value::Null);
    Some(match method.unwrap_or_default() {
        "initialize" => {
            let asked = params.get("protocolVersion").and_then(Value::as_str);
            let version = PROTOCOL_VERSIONS
                .iter()
                .find(|v| Some(**v) == asked)
                .copied()
                .unwrap_or(PROTOCOL_VERSIONS[0]);
            rpc_result(
                id,
                json!({
                    "protocolVersion": version,
                    "capabilities": {"tools": {"listChanged": false}},
                    "serverInfo": {
                        "name": "mf-splitter-mcp",
                        "title": "3MF Katalog splitter",
                        "version": env!("CARGO_PKG_VERSION")
                    },
                    "instructions": tools::INSTRUCTIONS
                }),
            )
        }
        "ping" => rpc_result(id, json!({})),
        "tools/list" => rpc_result(id, tools::tool_list()),
        "tools/call" => {
            let Some(name) = params.get("name").and_then(Value::as_str) else {
                return Some(rpc_error(id, -32602, "Invalid params"));
            };
            let known = [
                tools::DESCRIBE_MODEL,
                tools::CHECK_MESH,
                tools::GET_PROPOSAL_STATUS,
                tools::CANCEL_PROPOSAL,
                tools::PROBE_SURFACE,
                tools::PROPOSE_PLAN,
                tools::GET_PREVIEW,
            ]
            .contains(&name)
                || tools::kind_of_tool(name).is_some();
            if !known {
                return Some(rpc_error(id, -32602, "Unknown tool"));
            }
            let arguments = params.get("arguments").cloned().unwrap_or(Value::Null);
            let outcome = bridge_call(name, arguments).and_then(|call| upstream.call(call));
            rpc_result(id, tool_result(name, outcome))
        }
        _ => rpc_error(id, -32601, "Method not found"),
    })
}

#[cfg(test)]
mod tests;
