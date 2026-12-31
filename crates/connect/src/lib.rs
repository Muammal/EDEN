//! Eden's connections to other services, through the Model Context Protocol.
//!
//! A service is either at an address on the web, where the user signs in, or a
//! program on this computer. `serve` is the other direction: it lets another
//! assistant use what Eden offers.

mod http;
mod program;
pub mod serve;
pub mod sign_in;
#[cfg(test)]
mod whole;

pub use program::is_there;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;

/// Services of every age understand this one.
const VERSION: &str = "2025-11-25";
/// For services that no longer know how to begin the old way.
const NEW_VERSION: &str = "2026-07-28";
const BEGIN_TIME: Duration = Duration::from_secs(20);
const CALL_TIME: Duration = Duration::from_secs(90);
/// No service needs more, and each of them has to be kept.
const MOST_TOOLS: usize = 400;

/// Something a service can do.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tool {
    pub name: String,
    pub title: String,
    pub about: String,
    /// The arguments, as a JSON schema.
    pub schema: Value,
    /// The service says that it changes nothing.
    pub reads: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    /// The user has to sign in, perhaps again.
    SignIn,
    /// The connection was closed. A new one may work.
    Closed(String),
    Failed(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Self::SignIn => f.write_str("you need to sign in again"),
            Self::Closed(why) | Self::Failed(why) => f.write_str(why),
        }
    }
}

type Result<T> = std::result::Result<T, Error>;

fn failed(why: impl Into<String>) -> Error {
    Error::Failed(why.into())
}

/// What carries the messages.
trait Line: Send {
    /// Sends a request, and waits for the whole answer to it.
    fn ask(&mut self, request: &Value, wait: Duration) -> Result<Value>;
    fn tell(&mut self, message: &Value) -> Result<()>;
    /// The version that was agreed on.
    fn agreed(&mut self, _version: &str) {}
}

/// An open connection to one service.
pub struct Client {
    line: Box<dyn Line>,
    next: i64,
    /// The service takes requests without any beginning.
    new: bool,
}

impl Client {
    /// `access` is what the user got by signing in, or a token of theirs.
    pub fn web(address: &str, access: Option<&str>) -> Result<Self> {
        Self::begin(Box::new(http::Http::new(address, access)?))
    }

    pub fn program(command: &str, arguments: &[String]) -> Result<Self> {
        Self::begin(Box::new(program::Program::start(command, arguments)?))
    }

    fn begin(line: Box<dyn Line>) -> Result<Self> {
        let mut client = Self {
            line,
            next: 0,
            new: false,
        };
        let hello = json!({
            "protocolVersion": VERSION,
            "capabilities": {},
            "clientInfo": info(),
        });
        // A program may have to be downloaded before it can start.
        match client.ask("initialize", hello, CALL_TIME * 2) {
            Ok(answer) => {
                let version = answer["protocolVersion"].as_str().unwrap_or(VERSION);
                client.line.agreed(version);
                let ready = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
                client.line.tell(&ready)?;
            }
            Err(Error::Failed(why)) => {
                client.new = true;
                client.line.agreed(NEW_VERSION);
                // If this fails too, the first reason says more.
                client
                    .ask("tools/list", json!({}), BEGIN_TIME)
                    .map_err(|_| failed(why))?;
            }
            Err(other) => return Err(other),
        }
        Ok(client)
    }

    fn ask(&mut self, method: &str, mut params: Value, wait: Duration) -> Result<Value> {
        self.next += 1;
        if self.new {
            params["_meta"] = json!({
                "io.modelcontextprotocol/protocolVersion": NEW_VERSION,
                "io.modelcontextprotocol/clientInfo": info(),
                "io.modelcontextprotocol/clientCapabilities": {},
            });
        }
        let request =
            json!({ "jsonrpc": "2.0", "id": self.next, "method": method, "params": params });
        let mut answer = self.line.ask(&request, wait)?;
        if let Some(error) = answer.get("error") {
            let why = error["message"].as_str().unwrap_or("it gave no reason");
            return Err(failed(cut(why.trim_end_matches('.'), 300)));
        }
        let result = answer["result"].take();
        if result["resultType"] == "input_required" {
            return Err(failed("it asks for something that Eden cannot give it"));
        }
        Ok(result)
    }

    pub fn tools(&mut self) -> Result<Vec<Tool>> {
        let mut all = Vec::new();
        let mut params = json!({});
        for _ in 0..20 {
            let answer = self.ask("tools/list", params, BEGIN_TIME)?;
            let page = answer["tools"].as_array().into_iter().flatten();
            all.extend(page.filter_map(tool));
            match answer["nextCursor"].as_str() {
                Some(next) if all.len() < MOST_TOOLS => params = json!({ "cursor": next }),
                _ => break,
            }
        }
        all.truncate(MOST_TOOLS);
        Ok(all)
    }

    /// What the tool said, as plain text.
    pub fn call(&mut self, tool: &str, arguments: &Value) -> Result<String> {
        let params = json!({ "name": tool, "arguments": arguments });
        let answer = self.ask("tools/call", params, CALL_TIME)?;
        let said = text_of(&answer);
        if answer["isError"] == true {
            return Err(failed(cut(said.trim().trim_end_matches('.'), 600)));
        }
        Ok(said)
    }
}

fn info() -> Value {
    json!({ "name": "Eden", "version": env!("CARGO_PKG_VERSION") })
}

fn cut(text: &str, chars: usize) -> String {
    match text.char_indices().nth(chars) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

fn tool(from: &Value) -> Option<Tool> {
    let text = |value: &Value| value.as_str().unwrap_or_default().trim().to_owned();
    let hints = &from["annotations"];
    let name = text(&from["name"]);
    let title = [&from["title"], &hints["title"]]
        .into_iter()
        .map(text)
        .find(|t| !t.is_empty());
    Some(Tool {
        title: cut(&title.unwrap_or_else(|| name.replace(['_', '-'], " ")), 80),
        about: cut(&text(&from["description"]), 1500),
        schema: from["inputSchema"].clone(),
        reads: hints["readOnlyHint"] == true && hints["destructiveHint"] != true,
        name,
    })
    .filter(|t| !t.name.is_empty() && t.name.len() <= 200)
}

fn text_of(answer: &Value) -> String {
    let parts = answer["content"].as_array().into_iter().flatten();
    let mut text: Vec<String> = parts
        .map(|part| match part["type"].as_str() {
            Some("text") => part["text"].as_str().unwrap_or_default().to_owned(),
            Some("resource") => match part["resource"]["text"].as_str() {
                Some(text) => text.to_owned(),
                None => "[a file that cannot be shown as text]".into(),
            },
            Some("resource_link") => format!(
                "{} {}",
                part["name"].as_str().unwrap_or_default(),
                part["uri"].as_str().unwrap_or_default()
            ),
            Some(kind) => format!("[{kind}, which cannot be shown as text]"),
            None => String::new(),
        })
        .collect();
    text.retain(|t| !t.trim().is_empty());
    let more = &answer["structuredContent"];
    if text.is_empty() && !more.is_null() {
        text.push(more.to_string());
    }
    text.join("\n")
}

/// What the model has to know to use a tool: its arguments in few words.
pub fn arguments_of(schema: &Value) -> String {
    let needed: Vec<&str> = schema["required"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let Some(all) = schema["properties"].as_object() else {
        return String::new();
    };
    let mut list: Vec<_> = all.iter().collect();
    list.sort_by_key(|(name, _)| !needed.contains(&name.as_str()));
    let shown = list.iter().take(14).map(|(name, about)| {
        let kind = match &about["type"] {
            Value::String(kind) => kind.clone(),
            Value::Array(kinds) => kinds
                .iter()
                .filter_map(Value::as_str)
                .find(|k| *k != "null")
                .unwrap_or("any")
                .to_owned(),
            _ => "any".into(),
        };
        let choices: Vec<&str> = about["enum"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .take(8)
            .collect();
        let choices = match choices.is_empty() {
            true => String::new(),
            false => format!(" ({})", choices.join("|")),
        };
        let must = if needed.contains(&name.as_str()) {
            "!"
        } else {
            ""
        };
        let about = about["description"].as_str().unwrap_or_default();
        let about = cut(about.lines().next().unwrap_or_default(), 90);
        let about = match about.is_empty() {
            true => about,
            false => format!(": {about}"),
        };
        format!("{name}{must} {kind}{choices}{about}")
    });
    shown.collect::<Vec<_>>().join("; ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tool_only_reads_if_it_says_so() {
        let made = |hints: Value| {
            tool(&json!({ "name": "get_mail", "annotations": hints, "inputSchema": {} })).unwrap()
        };
        assert!(made(json!({ "readOnlyHint": true })).reads);
        assert!(!made(json!({ "readOnlyHint": true, "destructiveHint": true })).reads);
        assert!(!made(json!({ "readOnlyHint": "true" })).reads);
        assert!(!made(json!({})).reads);
        assert_eq!(made(json!({})).title, "get mail");
        assert!(tool(&json!({ "description": "nameless" })).is_none());
    }

    #[test]
    fn answers_become_text() {
        let said = text_of(&json!({ "content": [
            { "type": "text", "text": "Two mails" },
            { "type": "image", "data": "x" },
            { "type": "resource", "resource": { "text": "Inside" } },
        ]}));
        assert_eq!(
            said,
            "Two mails\n[image, which cannot be shown as text]\nInside"
        );
        let said = text_of(&json!({ "content": [], "structuredContent": { "count": 2 } }));
        assert_eq!(said, "{\"count\":2}");
    }

    #[test]
    fn arguments_are_told_in_few_words() {
        let schema = json!({ "required": ["to"], "properties": {
            "cc": { "type": ["null", "string"] },
            "to": { "type": "string", "description": "Who gets it\nMore" },
            "how": { "type": "string", "enum": ["fast", "slow"] },
        }});
        assert_eq!(
            arguments_of(&schema),
            "to! string: Who gets it; cc string; how string (fast|slow)"
        );
        assert_eq!(arguments_of(&json!({})), "");
    }
}
