use crate::domain::questions::Questions;
use crate::paseo::chat::Chat;
use crate::paseo::inspect::Permission;

const QUESTION_TOOLS: [&str; 5] = [
    "AskUserQuestion",
    "request_user_input",
    "request_user_input_async",
    "question",
    "Question",
];
const PREFIXES_OF_QUESTIONS: [&str; 2] = ["Pi ", "OMP "];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Prompt {
    pub(crate) id: String,
    pub(crate) wants: Wants,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Wants {
    Permission { tool: String },
    Answer(Option<Questions>),
}

impl Prompt {
    pub(crate) fn all(pending: Vec<Permission>, chat: &Chat) -> Vec<Self> {
        let mut running: Vec<_> = chat.running().iter().collect();
        let prompt = |Permission { id, tool }| Self {
            id,
            wants: match call_that_asks(&tool) {
                None => Wants::Permission { tool },
                Some(name) => {
                    let call = running.iter().position(|call| call.name == name);
                    let call = call.map(|place| running.remove(place));
                    Wants::Answer(call.and_then(|call| call.questions.clone()))
                }
            },
        };
        pending.into_iter().map(prompt).collect()
    }
}

fn call_that_asks(tool: &str) -> Option<&str> {
    let mut prefixes = PREFIXES_OF_QUESTIONS.iter();
    let after_prefix = prefixes.find_map(|prefix| tool.strip_prefix(prefix));
    after_prefix.or_else(|| QUESTION_TOOLS.contains(&tool).then_some(tool))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn running(name: &str, asked: &str) -> Value {
        let input = json!({"questions": [{"question": asked}]});
        json!({"name": name, "status": "running", "detail": {"input": input}})
    }

    fn shown(tools: &[&str], calls: &[Value]) -> Vec<String> {
        let pending = tools.iter().map(|tool| Permission {
            id: "one".to_owned(),
            tool: (*tool).to_owned(),
        });
        let prompts = Prompt::all(pending.collect(), &Chat::with(calls));
        let wants = prompts.into_iter().map(|prompt| match prompt.wants {
            Wants::Permission { tool } => format!("permission: {tool}"),
            Wants::Answer(None) => "question".to_owned(),
            Wants::Answer(Some(questions)) => questions.first,
        });
        wants.collect()
    }

    #[test]
    fn a_prompt_is_a_question_if_paseo_names_it_as_one() {
        let questions = [
            "AskUserQuestion",
            "request_user_input",
            "request_user_input_async",
            "question",
            "Question",
            "Pi ask_user",
            "Pi select",
            "OMP ask",
            "OMP confirm",
        ];
        assert_eq!(shown(&questions, &[]), ["question"; 9]);
        let calls = [running("Bash", "Red?"), running("Pipe", "Red?")];
        assert_eq!(
            shown(&["Bash", "Pipe"], &calls),
            ["permission: Bash", "permission: Pipe"]
        );
    }

    #[test]
    fn a_question_gets_the_text_of_the_next_running_call_of_its_own_tool() {
        let calls = [
            running("request_user_input", "Red?"),
            running("ask_user_question", "Large?"),
            running("request_user_input", "Bold?"),
        ];
        let tools = [
            "request_user_input_async",
            "request_user_input",
            "Pi ask_user_question",
            "request_user_input",
            "request_user_input",
        ];
        let expected = ["question", "Red?", "Large?", "Bold?", "question"];
        assert_eq!(shown(&tools, &calls), expected);
    }
}
