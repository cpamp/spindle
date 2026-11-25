//! Messages between the bridge and the app over `platform::rpc`. One call per connection: the
//! client sends a [`Hello`] (the token, always first), then a [`Call`], and reads one [`Reply`].
//! The token is checked before the call is read.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::token::{Caller, Registry};
use crate::platform::rpc::{Client, Conn};

/// A hello is a token and little else.
const MAX_HELLO: usize = 1024;
/// Prompts are capped at 32 KiB; JSON escaping can multiply that.
const MAX_CALL: usize = 256 * 1024;
/// Output reads are capped at 64 KiB of text, escaped.
const MAX_REPLY: usize = 1024 * 1024;
/// Both client frames must arrive promptly; the operation itself may take longer.
const READ_DEADLINE: Duration = Duration::from_secs(5);

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Hello {
    token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Call {
    pub tool: String,
    #[serde(default)]
    pub arguments: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Reply {
    Ok { result: Value },
    Error { message: String },
}

impl Reply {
    pub fn error(message: impl Into<String>) -> Self {
        Self::Error {
            message: message.into(),
        }
    }
}

pub const UNAUTHORIZED: &str = "Organizer MCP access for this session is off or was revoked. \
     Organizer MCP is enabled per agent in the Agent Organizer app and applies from the next launch.";

/// Serves one connection: authenticate, read one call, dispatch, reply.
pub fn serve(conn: &mut Conn, registry: &Registry, dispatch: impl FnOnce(Caller, Call) -> Reply) {
    let caller = conn
        .read_frame(MAX_HELLO, READ_DEADLINE)
        .ok()
        .and_then(|frame| serde_json::from_slice::<Hello>(&frame).ok())
        .and_then(|hello| registry.resolve(&hello.token));
    let Some(caller) = caller else {
        tracing::debug!("rejected an unauthenticated organizer connection");
        let _ = send(conn, &Reply::error(UNAUTHORIZED));
        return;
    };
    let reply = match conn.read_frame(MAX_CALL, READ_DEADLINE) {
        Ok(frame) => match serde_json::from_slice::<Call>(&frame) {
            Ok(call) => dispatch(caller, call),
            Err(_) => Reply::error("Malformed organizer request."),
        },
        Err(e) => {
            tracing::debug!(error = %e, "organizer request not received");
            return;
        }
    };
    let _ = send(conn, &reply);
}

fn send(conn: &mut Conn, reply: &Reply) -> std::io::Result<()> {
    let mut frame = serde_json::to_vec(reply).expect("replies serialize");
    if frame.len() > MAX_REPLY {
        frame = serde_json::to_vec(&Reply::error("The result was too large to return."))
            .expect("replies serialize");
    }
    conn.write_frame(&frame)
}

/// The bridge side: one authenticated call.
pub fn call(endpoint: &str, token: &str, call: &Call) -> std::io::Result<Reply> {
    let mut client = Client::connect(endpoint)?;
    client.write_frame(&serde_json::to_vec(&Hello {
        token: token.into(),
    })?)?;
    client.write_frame(&serde_json::to_vec(call)?)?;
    let frame = client.read_frame(MAX_REPLY)?;
    serde_json::from_slice(&frame).map_err(std::io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::rpc::Server;
    use std::sync::Arc;

    fn server(registry: Arc<Registry>) -> Server {
        Server::start(Arc::new(move |conn: &mut Conn| {
            serve(conn, &registry, |caller, call| Reply::Ok {
                result: serde_json::json!({
                    "agent": caller.agent_id,
                    "tool": call.tool,
                    "arguments": call.arguments,
                }),
            })
        }))
        .unwrap()
    }

    #[test]
    fn authenticated_calls_reach_the_dispatcher() {
        let registry = Arc::new(Registry::default());
        let token = registry.issue("agent-1", 4);
        let server = server(registry.clone());
        let reply = call(
            server.endpoint(),
            token.expose(),
            &Call {
                tool: "get_context".into(),
                arguments: serde_json::json!({ "x": 1 }),
            },
        )
        .unwrap();
        assert_eq!(
            reply,
            Reply::Ok {
                result: serde_json::json!({
                    "agent": "agent-1", "tool": "get_context", "arguments": { "x": 1 }
                })
            }
        );
    }

    #[test]
    fn unknown_revoked_and_missing_tokens_are_rejected() {
        let registry = Arc::new(Registry::default());
        let token = registry.issue("agent-1", 4);
        let server = server(registry.clone());
        let request = Call {
            tool: "get_context".into(),
            arguments: Value::Null,
        };
        for bad in ["", "nope", &"0".repeat(64)] {
            assert_eq!(
                call(server.endpoint(), bad, &request).unwrap(),
                Reply::error(UNAUTHORIZED)
            );
        }
        registry.revoke_session(4);
        assert_eq!(
            call(server.endpoint(), token.expose(), &request).unwrap(),
            Reply::error(UNAUTHORIZED)
        );
        // A call sent first, without a hello, is not a hello.
        let mut client = Client::connect(server.endpoint()).unwrap();
        client
            .write_frame(&serde_json::to_vec(&request).unwrap())
            .unwrap();
        let reply: Reply = serde_json::from_slice(&client.read_frame(MAX_REPLY).unwrap()).unwrap();
        assert_eq!(reply, Reply::error(UNAUTHORIZED));
    }
}
