use std::time::Duration;

use jiff::Timestamp;
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::domain::agent::Id;
use crate::domain::request::{Need, Request};
use crate::paseo::{self, Answer};

const PATIENCE: Duration = Duration::from_secs(30);
const NOT_FOUND: &str = "Error: No agent found matching: ";
const ACCEPTED: &str = "Accepted at ";
const COMPLETED: &str = "completed";

#[derive(Debug)]
pub(crate) struct Chat {
    accepted: Vec<Call>,
}

impl Chat {
    pub(crate) fn of(agent: &Id) -> Result<Self, Error> {
        let args = ["logs", agent.as_str(), "--filter", "tools", "--json"];
        Self::read(agent, &Answer::to(&args, PATIENCE)?)
    }

    fn read(agent: &Id, answer: &Answer) -> Result<Self, Error> {
        if !answer.status.success() && answer.stderr.starts_with(NOT_FOUND.as_bytes()) {
            return Err(Error::AgentDeleted);
        }
        let Logged { agent_id, items } = answer.read()?;
        if agent_id != agent.as_str() {
            return Err(paseo::Error::OtherAgent(agent_id).into());
        }
        Ok(Self {
            accepted: items.into_iter().filter_map(Call::accepted).collect(),
        })
    }

    pub(crate) fn latest_report(&self) -> Option<&Call> {
        let mut newest_first = self.accepted.iter().rev();
        newest_first.find(|call| call.tool == Tool::Report)
    }

    pub(crate) fn last_call_at(&self) -> Option<Timestamp> {
        self.accepted.iter().map(|call| call.at).max()
    }

    pub(crate) fn has_open_request(&self) -> bool {
        let last = self.accepted.last();
        last.is_some_and(|call| call.tool == Tool::Request)
    }

    pub(crate) fn closed_requests(&self) -> Vec<ClosedRequest> {
        let followed = self.accepted.iter().zip(self.accepted.iter().skip(1));
        followed
            .filter(|(call, _)| call.tool == Tool::Request)
            .filter_map(|(call, next)| {
                Some(ClosedRequest {
                    request: call.request().ok()?,
                    closed_at: next.at,
                })
            })
            .collect()
    }

    pub(crate) fn open_request(&self) -> Result<Option<Request>, Error> {
        match self.accepted.last() {
            Some(call) if call.tool == Tool::Request => call.request().map(Some),
            Some(_) | None => Ok(None),
        }
    }
}

#[derive(Debug)]
pub(crate) struct ClosedRequest {
    pub(crate) request: Request,
    pub(crate) closed_at: Timestamp,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Paseo(#[from] paseo::Error),
    #[error("its agent was deleted from Paseo, and the chat with it")]
    AgentDeleted,
    #[error("its latest request could not be understood: {0}")]
    UnclearRequest(serde_json::Error),
}

#[derive(Debug)]
pub(crate) struct Call {
    tool: Tool,
    pub(crate) input: Map<String, Value>,
    pub(crate) at: Timestamp,
}

impl Call {
    fn request(&self) -> Result<Request, Error> {
        let need =
            Need::deserialize(Value::Object(self.input.clone())).map_err(Error::UnclearRequest)?;
        Ok(Request {
            requested_at: self.at,
            need,
        })
    }

    fn accepted(item: Value) -> Option<Self> {
        let Item {
            name,
            mcp,
            detail,
            status,
        } = Item::deserialize(item).ok()?;
        let tool = match mcp {
            Some(Mcp { tool }) => Tool::ALL.into_iter().find(|known| known.name() == tool),
            None => Tool::ALL.into_iter().find(|known| known.ends(&name)),
        }?;
        if status != COMPLETED {
            return None;
        }
        Some(Self {
            tool,
            input: detail.input.unwrap_or_default(),
            at: acceptance(&detail.output)?,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    Request,
    RequestDone,
    Report,
}

impl Tool {
    const ALL: [Self; 3] = [Self::Request, Self::RequestDone, Self::Report];

    fn name(self) -> &'static str {
        match self {
            Self::Request => "atelier_request",
            Self::RequestDone => "atelier_request_done",
            Self::Report => "atelier_report",
        }
    }

    fn ends(self, longer_name: &str) -> bool {
        longer_name
            .strip_suffix(self.name())
            .is_some_and(|prefix| !prefix.ends_with(|c: char| c.is_ascii_alphanumeric()))
    }
}

fn acceptance(output: &Value) -> Option<Timestamp> {
    match output {
        Value::String(text) => text.trim().strip_prefix(ACCEPTED)?.parse().ok(),
        Value::Array(parts) => parts.iter().find_map(acceptance),
        Value::Object(fields) => fields.values().find_map(acceptance),
        Value::Null | Value::Bool(_) | Value::Number(_) => None,
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Logged {
    agent_id: String,
    items: Vec<Value>,
}

#[derive(Deserialize)]
struct Item {
    name: String,
    #[serde(default)]
    mcp: Option<Mcp>,
    detail: Detail,
    status: String,
}

#[derive(Deserialize)]
struct Mcp {
    tool: String,
}

#[derive(Deserialize)]
struct Detail {
    #[serde(default)]
    input: Option<Map<String, Value>>,
    #[serde(default)]
    output: Value,
}

#[cfg(test)]
mod tests {
    use std::os::unix::process::ExitStatusExt;
    use std::process::ExitStatus;

    use serde_json::json;

    use super::*;

    const AGENT: &str = "9a41f4ab-21ec-4eee-b0b1-63dd7261e336";
    const TIME: &str = "2026-12-28T17:13:58.898Z";

    fn answer(exit_code: i32, stdout: &str, stderr: &str) -> Result<Chat, Error> {
        let answer = Answer {
            status: ExitStatus::from_raw(exit_code << 8),
            stdout: stdout.into(),
            stderr: stderr.into(),
        };
        Chat::read(&AGENT.parse().unwrap(), &answer)
    }

    fn chat(items: &[Value]) -> Chat {
        let logged = json!({"agentId": AGENT, "items": items});
        answer(0, &logged.to_string(), "").unwrap()
    }

    fn accepted() -> Value {
        json!({"output": format!("{ACCEPTED}{TIME}")})
    }

    fn call(tool: &str, input: &Value, output: &Value) -> Value {
        json!({
            "type": "tool_call",
            "callId": "toolu_1",
            "name": format!("mcp__paseo__{tool}"),
            "mcp": {"server": "paseo", "tool": tool},
            "detail": {"type": "unknown", "input": input, "output": output},
            "status": "completed",
            "error": null,
        })
    }

    fn request(ask: &str) -> Value {
        let input = json!({"kind": "question", "ask": ask});
        call("atelier_request", &input, &accepted())
    }

    fn open_ask(items: &[Value]) -> Option<String> {
        let open = chat(items).open_request().unwrap();
        open.map(|request| request.need.ask.to_string())
    }

    #[test]
    fn the_tools_are_those_of_the_plugin() {
        #[derive(Deserialize)]
        struct Contract {
            tools: Vec<String>,
            accepted: String,
        }
        let contract = include_str!("../../../../plugin/contract.json");
        let contract: Contract = serde_json::from_str(contract).unwrap();
        assert_eq!(contract.tools, Tool::ALL.map(Tool::name));
        assert_eq!(contract.accepted, ACCEPTED);
    }

    #[test]
    fn a_request_that_the_plugin_accepts_is_read_whole() {
        #[derive(Deserialize)]
        struct Contract {
            requests: Vec<Value>,
        }
        let contract = include_str!("../../../../plugin/contract.json");
        let Contract { requests } = serde_json::from_str(contract).unwrap();
        assert!(!requests.is_empty());
        for input in requests {
            let chat = chat(&[call("atelier_request", &input, &accepted())]);
            let Need { kind, ask, link } = chat.open_request().unwrap().unwrap().need;
            let mut read = json!({"kind": kind, "ask": ask});
            if let Some(link) = link {
                read["link"] = json!(link);
            }
            assert_eq!(read, input);
        }
    }

    #[test]
    fn a_call_is_recognised_as_each_provider_shows_it() {
        let text = format!("{ACCEPTED}{TIME}");
        let content = json!({"content": [{"type": "text", "text": text}], "isError": false});
        for output in [accepted(), json!(text), content] {
            let mut item = call("atelier_report", &json!({"summary": "x"}), &output);
            for name in ["mcp__paseo__atelier_report", "paseo.atelier_report"] {
                item["name"] = json!(name);
                let chat = chat(std::slice::from_ref(&item));
                let report = chat.latest_report().unwrap();
                assert_eq!(report.at.to_string(), TIME);
                assert_eq!(report.input["summary"], "x");
            }
            item.as_object_mut().unwrap().remove("mcp");
            assert!(chat(&[item]).latest_report().is_some());
        }
    }

    #[test]
    fn only_an_accepted_call_to_the_tool_itself_counts() {
        let quoted = format!("atelier_report\n{ACCEPTED}{TIME}");
        let refused = json!({"output": "Refused. Correct this"});
        let mut failed = call("atelier_report", &json!({}), &accepted());
        failed["status"] = json!("failed");
        let mut renamed = call("atelier_report", &json!({}), &accepted());
        renamed["mcp"]["tool"] = json!("notes");
        let mut longer = call("not_an_atelier_report", &json!({}), &accepted());
        longer["name"] = json!("fakeatelier_report");
        longer.as_object_mut().unwrap().remove("mcp");
        let chat = chat(&[
            call("atelier_report", &json!({}), &refused),
            call("atelier_report", &json!({}), &Value::Null),
            call("atelier_report", &json!({}), &json!({"output": quoted})),
            failed,
            renamed,
            longer,
            json!({
                "type": "tool_call",
                "name": "Bash",
                "detail": {"type": "shell", "command": "atelier_report", "output": accepted()},
                "status": "completed",
            }),
            json!({"type": "new to us"}),
        ]);
        assert!(chat.accepted.is_empty(), "{chat:?}");
    }

    #[test]
    fn a_request_is_open_until_it_is_answered_replaced_or_followed_by_a_report() {
        #[derive(Deserialize)]
        struct Contract {
            open_requests: Vec<Sequence>,
        }
        #[derive(Deserialize)]
        struct Sequence {
            calls: Vec<Made>,
            open: Option<String>,
        }
        #[derive(Debug, Deserialize)]
        struct Made {
            tool: String,
            ask: Option<String>,
        }
        let contract = include_str!("../../../../plugin/contract.json");
        let Contract { open_requests } = serde_json::from_str(contract).unwrap();
        assert!(!open_requests.is_empty());
        for Sequence { calls, open } in open_requests {
            let items: Vec<_> = calls
                .iter()
                .map(|Made { tool, ask }| {
                    let input = match ask {
                        Some(ask) => json!({"kind": "question", "ask": ask}),
                        None => json!({}),
                    };
                    call(tool, &input, &accepted())
                })
                .collect();
            assert_eq!(open_ask(&items), open, "{calls:?}");
        }
        let mut refused = request("Second?");
        refused["status"] = json!("failed");
        let open = open_ask(&[request("First?"), refused]);
        assert_eq!(open.as_deref(), Some("First?"));
    }

    #[test]
    fn a_closed_request_ended_with_the_next_accepted_call() {
        let at = |minute: u8, mut call: Value| {
            let output = format!("{ACCEPTED}2026-12-28T17:{minute:02}:00Z");
            call["detail"]["output"] = json!(output);
            call
        };
        let done = call("atelier_request_done", &json!({}), &Value::Null);
        let report = call("atelier_report", &json!({}), &Value::Null);
        let chat = chat(&[
            at(1, request("First?")),
            at(2, request("Second?")),
            at(3, done),
            at(4, request("Third?")),
            at(5, report),
            at(6, request("Fourth?")),
        ]);
        let closed: Vec<_> = chat
            .closed_requests()
            .iter()
            .map(|closed| {
                let minute = &closed.closed_at.to_string()[14..16];
                format!("{} {minute}", closed.request.need.ask)
            })
            .collect();
        assert_eq!(closed, ["First? 02", "Second? 03", "Third? 05"]);
    }

    #[test]
    fn a_request_that_is_not_understood_is_an_error_and_not_none() {
        let input = json!({"kind": "dance", "ask": "Shall we?"});
        let chat = chat(&[call("atelier_request", &input, &accepted())]);
        assert!(matches!(chat.open_request(), Err(Error::UnclearRequest(_))));
    }

    #[test]
    fn a_chat_that_cannot_be_read_says_why() {
        let deleted = format!("{NOT_FOUND}{AGENT}\nUse `paseo ls` to list available agents\n");
        assert!(matches!(answer(1, "", &deleted), Err(Error::AgentDeleted)));
        let failed = answer(1, "", "Error: Timeline changed\n").unwrap_err();
        assert!(failed.to_string().contains("Timeline changed"), "{failed}");
        let refusal = r#"{"error":{"code":"DAEMON_UNREACHABLE","message":"No"}}"#;
        assert!(matches!(
            answer(1, "", refusal),
            Err(Error::Paseo(paseo::Error::Refused { .. }))
        ));
        let other = json!({"agentId": "another", "items": []}).to_string();
        assert!(matches!(
            answer(0, &other, ""),
            Err(Error::Paseo(paseo::Error::OtherAgent(_)))
        ));
        for garbled in ["", "what?", "[]", &deleted] {
            assert!(answer(0, garbled, "").is_err(), "{garbled}");
        }
    }
}
