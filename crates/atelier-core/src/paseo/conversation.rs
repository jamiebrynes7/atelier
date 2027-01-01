use serde::Deserialize;
use serde_json::Value;

use crate::domain::agent::Id;
use crate::paseo::chat::{Error, Logged};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Message {
    pub(crate) author: Author,
    pub(crate) text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Author {
    User,
    Agent,
}

impl Message {
    pub(crate) fn last_of(agent: &Id, count: usize) -> Result<Vec<Self>, Error> {
        let mut messages = Self::joined(Logged::of(agent, "text")?.items);
        Ok(messages.split_off(messages.len().saturating_sub(count)))
    }

    fn joined(items: Vec<Value>) -> Vec<Self> {
        let mut messages: Vec<Self> = Vec::new();
        for item in items {
            let message = match Item::deserialize(item) {
                Ok(Item::UserMessage { text }) => Self {
                    author: Author::User,
                    text,
                },
                Ok(Item::AssistantMessage { text }) => Self {
                    author: Author::Agent,
                    text,
                },
                Err(_) => continue,
            };
            match messages.last_mut() {
                Some(last) if last.author == Author::Agent && message.author == Author::Agent => {
                    last.text.push_str("\n\n");
                    last.text.push_str(&message.text);
                }
                _ => messages.push(message),
            }
        }
        messages
    }
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Item {
    UserMessage { text: String },
    AssistantMessage { text: String },
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn an_answer_in_several_parts_is_one_message_and_other_items_are_none() {
        let items = vec![
            json!({"type": "user_message", "text": "Start"}),
            json!({"type": "assistant_message", "text": "I look"}),
            json!({"type": "tool_call", "name": "Bash"}),
            json!({"type": "assistant_message", "text": "Started"}),
            json!({"type": "user_message", "text": "Good"}),
            json!({"type": "user_message", "text": "Go on"}),
        ];
        let message = |author, text: &str| Message {
            author,
            text: text.to_owned(),
        };
        assert_eq!(
            Message::joined(items),
            [
                message(Author::User, "Start"),
                message(Author::Agent, "I look\n\nStarted"),
                message(Author::User, "Good"),
                message(Author::User, "Go on"),
            ]
        );
    }
}
