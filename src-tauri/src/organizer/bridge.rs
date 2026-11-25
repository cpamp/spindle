//! `agent-organizer organizer-mcp`: the stdio MCP server a CLI runs from its session's MCP
//! configuration. It speaks MCP (newline-delimited JSON-RPC 2.0) on stdin/stdout and forwards each
//! tool call to the running app with the session's token. It never opens the database or starts
//! the app. Diagnostics go to stderr; stdout carries only protocol messages.
//!
//! Only the server half of MCP that the organizer needs is implemented: `initialize`, `ping`,
//! `tools/list` and `tools/call` (decisions D69).

use std::io::{BufRead, Read, Write};

use serde_json::{Value, json};

use super::protocol::{self, Call, Reply};
use super::{ENDPOINT_VAR, EXPANDED_ENDPOINT_VAR, EXPANDED_TOKEN_VAR, TOKEN_VAR, tools};

pub const SUBCOMMAND: &str = "organizer-mcp";

/// Newest first; the client's version is accepted if listed, else the newest is offered.
const PROTOCOL_VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];
/// Longer lines are rejected without being parsed.
const MAX_LINE: usize = 1024 * 1024;

/// Where to reach the app, from the launch environment.
pub struct Connection {
    endpoint: String,
    token: String,
}

impl Connection {
    /// The inherited variable, else the one Claude Code expanded from its configuration. An
    /// unexpanded `${…}` placeholder doesn't count.
    pub fn from_env(get: impl Fn(&str) -> Option<String>) -> Option<Self> {
        let pick = |primary: &str, fallback: &str| {
            [primary, fallback]
                .into_iter()
                .filter_map(&get)
                .find(|v| !v.is_empty() && !v.starts_with("${"))
        };
        Some(Self {
            endpoint: pick(ENDPOINT_VAR, EXPANDED_ENDPOINT_VAR)?,
            token: pick(TOKEN_VAR, EXPANDED_TOKEN_VAR)?,
        })
    }
}

/// Runs the server until stdin closes. Returns the process exit code.
pub fn run() -> i32 {
    let connection = Connection::from_env(|name| std::env::var(name).ok());
    if connection.is_none() {
        eprintln!(
            "organizer-mcp: no Organizer MCP credential in this session; every call will fail"
        );
    }
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let forward = |call: &Call| {
        match &connection {
        Some(c) => protocol::call(&c.endpoint, &c.token, call).unwrap_or_else(|e| {
            Reply::error(format!(
                "The Agent Organizer app isn't reachable ({e}). It may have been closed or restarted; restart this agent from the app."
            ))
        }),
        None => Reply::error(protocol::UNAUTHORIZED),
    }
    };
    let mut line = Vec::new();
    let mut input = stdin.lock();
    loop {
        line.clear();
        match (&mut input)
            .take(MAX_LINE as u64 + 1)
            .read_until(b'\n', &mut line)
        {
            Ok(0) => return 0,
            Ok(_) => {}
            Err(e) => {
                eprintln!("organizer-mcp: reading stdin failed: {e}");
                return 1;
            }
        }
        let response = if line.len() > MAX_LINE {
            if !line.ends_with(b"\n") && !skip_line(&mut input) {
                return 1;
            }
            Some(error(Value::Null, -32600, "Message too large"))
        } else if line.iter().all(u8::is_ascii_whitespace) {
            None
        } else {
            handle_line(&line, &forward)
        };
        if let Some(response) = response {
            let mut text = serde_json::to_vec(&response).expect("responses serialize");
            text.push(b'\n');
            if out.write_all(&text).and_then(|()| out.flush()).is_err() {
                return 1;
            }
        }
    }
}

/// Discards input up to and including the next newline. False at end of input or on error.
fn skip_line(input: &mut impl BufRead) -> bool {
    loop {
        let buf = match input.fill_buf() {
            Ok([]) | Err(_) => return false,
            Ok(buf) => buf,
        };
        if let Some(end) = buf.iter().position(|&b| b == b'\n') {
            input.consume(end + 1);
            return true;
        }
        let len = buf.len();
        input.consume(len);
    }
}

/// One JSON-RPC message in; the response, if it needs one (requests do, notifications don't).
pub fn handle_line(line: &[u8], forward: &dyn Fn(&Call) -> Reply) -> Option<Value> {
    let message: Value = match serde_json::from_slice(line) {
        Ok(message) => message,
        Err(_) => return Some(error(Value::Null, -32700, "Parse error")),
    };
    let Some(method) = message.get("method").and_then(Value::as_str) else {
        // A response or something else we never asked for.
        return None;
    };
    let id = message.get("id").cloned()?;
    let params = message.get("params").cloned().unwrap_or(Value::Null);
    Some(match method {
        "initialize" => {
            let requested = params.get("protocolVersion").and_then(Value::as_str);
            let version = PROTOCOL_VERSIONS
                .into_iter()
                .find(|v| Some(*v) == requested)
                .unwrap_or(PROTOCOL_VERSIONS[0]);
            result(
                id,
                json!({
                    "protocolVersion": version,
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": super::SERVER_NAME, "version": env!("CARGO_PKG_VERSION") },
                    "instructions": tools::INSTRUCTIONS,
                }),
            )
        }
        "ping" => result(id, json!({})),
        "tools/list" => result(id, json!({ "tools": tools::definitions() })),
        "tools/call" => {
            let Some(name) = params.get("name").and_then(Value::as_str) else {
                return Some(error(id, -32602, "Missing tool name"));
            };
            if !tools::ALL.contains(&name) {
                return Some(error(id, -32602, &format!("Unknown tool: {name}")));
            }
            let arguments = params
                .get("arguments")
                .cloned()
                .filter(|a| !a.is_null())
                .unwrap_or_else(|| json!({}));
            let reply = forward(&Call {
                tool: name.into(),
                arguments,
            });
            let (text, is_error) = match reply {
                Reply::Ok { result } => (
                    serde_json::to_string_pretty(&result).expect("values serialize"),
                    false,
                ),
                Reply::Error { message } => (message, true),
            };
            result(
                id,
                json!({ "content": [{ "type": "text", "text": text }], "isError": is_error }),
            )
        }
        _ => error(id, -32601, &format!("Method not found: {method}")),
    })
}

fn result(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn handle(message: Value, forward: &dyn Fn(&Call) -> Reply) -> Option<Value> {
        handle_line(message.to_string().as_bytes(), forward)
    }

    fn unreachable_forward(_: &Call) -> Reply {
        panic!("not forwarded")
    }

    #[test]
    fn initializes_with_a_supported_version() {
        let response = handle(
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize",
                    "params": { "protocolVersion": "2025-03-26", "capabilities": {}, "clientInfo": { "name": "t", "version": "1" } } }),
            &unreachable_forward,
        )
        .unwrap();
        assert_eq!(response["id"], 1);
        assert_eq!(response["result"]["protocolVersion"], "2025-03-26");
        assert!(response["result"]["capabilities"]["tools"].is_object());
        let newer = handle(
            json!({ "jsonrpc": "2.0", "id": "x", "method": "initialize", "params": { "protocolVersion": "2099-01-01" } }),
            &unreachable_forward,
        )
        .unwrap();
        assert_eq!(newer["result"]["protocolVersion"], PROTOCOL_VERSIONS[0]);
        assert_eq!(newer["id"], "x");
    }

    #[test]
    fn notifications_get_no_response() {
        assert_eq!(
            handle(
                json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
                &unreachable_forward
            ),
            None
        );
        assert_eq!(
            handle(
                json!({ "jsonrpc": "2.0", "id": 3, "result": {} }),
                &unreachable_forward
            ),
            None
        );
    }

    #[test]
    fn lists_tools_and_rejects_unknown_methods() {
        let list = handle(
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
            &unreachable_forward,
        )
        .unwrap();
        assert_eq!(
            list["result"]["tools"].as_array().unwrap().len(),
            tools::ALL.len()
        );
        let unknown = handle(
            json!({ "jsonrpc": "2.0", "id": 4, "method": "resources/list" }),
            &unreachable_forward,
        )
        .unwrap();
        assert_eq!(unknown["error"]["code"], -32601);
        let bad = handle_line(b"{not json", &unreachable_forward).unwrap();
        assert_eq!(bad["error"]["code"], -32700);
    }

    #[test]
    fn forwards_allowlisted_tool_calls_only() {
        let seen = RefCell::new(Vec::new());
        let forward = |call: &Call| {
            seen.borrow_mut().push(call.clone());
            if call.tool == tools::STOP_AGENT {
                Reply::error("Not found: agent 'x'.")
            } else {
                Reply::Ok {
                    result: json!({ "ok": true }),
                }
            }
        };
        let ok = handle(
            json!({ "jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": { "name": "get_context" } }),
            &forward,
        )
        .unwrap();
        assert_eq!(ok["result"]["isError"], false);
        assert_eq!(
            serde_json::from_str::<Value>(ok["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap(),
            json!({ "ok": true })
        );
        let failed = handle(
            json!({ "jsonrpc": "2.0", "id": 6, "method": "tools/call",
                    "params": { "name": "stop_agent", "arguments": { "agentId": "x" } } }),
            &forward,
        )
        .unwrap();
        assert_eq!(failed["result"]["isError"], true);
        assert_eq!(
            failed["result"]["content"][0]["text"],
            "Not found: agent 'x'."
        );
        let unknown = handle(
            json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": { "name": "delete_everything" } }),
            &forward,
        )
        .unwrap();
        assert_eq!(unknown["error"]["code"], -32602);
        let seen = seen.into_inner();
        assert_eq!(seen.len(), 2);
        assert_eq!(seen[0].arguments, json!({}));
        assert_eq!(seen[1].arguments, json!({ "agentId": "x" }));
    }

    #[test]
    fn credentials_come_from_inherited_or_expanded_variables() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |name: &str| {
                pairs
                    .iter()
                    .find(|(k, _)| *k == name)
                    .map(|(_, v)| v.to_string())
            }
        };
        let inherited = Connection::from_env(env(&[
            (ENDPOINT_VAR, "/e"),
            (TOKEN_VAR, "t"),
            (EXPANDED_ENDPOINT_VAR, "${AGENT_ORGANIZER_MCP_ENDPOINT}"),
            (EXPANDED_TOKEN_VAR, "${AGENT_ORGANIZER_MCP_TOKEN}"),
        ]))
        .unwrap();
        assert_eq!((&*inherited.endpoint, &*inherited.token), ("/e", "t"));
        let expanded = Connection::from_env(env(&[
            (EXPANDED_ENDPOINT_VAR, "/x"),
            (EXPANDED_TOKEN_VAR, "u"),
        ]))
        .unwrap();
        assert_eq!((&*expanded.endpoint, &*expanded.token), ("/x", "u"));
        assert!(
            Connection::from_env(env(&[
                (EXPANDED_ENDPOINT_VAR, "${AGENT_ORGANIZER_MCP_ENDPOINT}"),
                (EXPANDED_TOKEN_VAR, "${AGENT_ORGANIZER_MCP_TOKEN}"),
            ]))
            .is_none()
        );
    }
}
