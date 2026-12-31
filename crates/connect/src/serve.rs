//! Lets another assistant use Eden's tools. It writes requests to our input
//! and reads the answers from our output, one on each line.

use serde_json::{json, Value};
use std::io::{BufRead, Write};

const VERSIONS: [&str; 5] = [
    super::NEW_VERSION,
    super::VERSION,
    "2025-06-18",
    "2025-03-26",
    "2024-11-05",
];

pub struct Offer<'a> {
    /// For the assistant, about all of the tools.
    pub about: &'a str,
    pub tools: &'a dyn Fn() -> Vec<Value>,
    pub call: &'a dyn Fn(&str, &Value) -> Result<String, String>,
}

/// Answers until the input ends.
pub fn serve(input: impl BufRead, mut output: impl Write, offer: &Offer) {
    for line in input.lines().map_while(|l| l.ok()) {
        if line.trim().is_empty() {
            continue;
        }
        let answer = match serde_json::from_str::<Value>(&line) {
            Ok(message) => answer(&message, offer),
            Err(_) => Some(problem(&Value::Null, -32700, "This is not JSON")),
        };
        if let Some(answer) = answer {
            if writeln!(output, "{answer}")
                .and_then(|()| output.flush())
                .is_err()
            {
                return;
            }
        }
    }
}

fn problem(id: &Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn answer(message: &Value, offer: &Offer) -> Option<Value> {
    // Whatever has no id wants no answer.
    let id = message.get("id").filter(|id| !id.is_null())?;
    let method = message["method"].as_str()?;
    let params = &message["params"];
    let asked = params["_meta"]["io.modelcontextprotocol/protocolVersion"].as_str();
    if asked.is_some_and(|v| !VERSIONS.contains(&v)) {
        let mut answer = problem(id, -32022, "Unsupported protocol version");
        answer["error"]["data"] = json!({ "supported": VERSIONS, "requested": asked });
        return Some(answer);
    }
    let mut result = match method {
        "initialize" => {
            let wanted = params["protocolVersion"].as_str().unwrap_or_default();
            // The newest one no longer begins like this.
            let old = VERSIONS[1..].iter().find(|v| **v == wanted);
            json!({
                "protocolVersion": old.unwrap_or(&super::VERSION),
                "capabilities": { "tools": {} },
                "serverInfo": super::info(),
                "instructions": offer.about,
            })
        }
        "server/discover" => json!({
            "supportedVersions": VERSIONS,
            "capabilities": { "tools": {} },
            "serverInfo": super::info(),
            "instructions": offer.about,
            "ttlMs": 0,
            "cacheScope": "private",
        }),
        "ping" => json!({}),
        "tools/list" => {
            json!({ "tools": (offer.tools)(), "ttlMs": 0, "cacheScope": "private" })
        }
        "tools/call" => {
            let name = params["name"].as_str().unwrap_or_default();
            let (text, wrong) = match (offer.call)(name, &params["arguments"]) {
                Ok(text) => (text, false),
                Err(why) => (why, true),
            };
            json!({ "content": [{ "type": "text", "text": text }], "isError": wrong })
        }
        _ => return Some(problem(id, -32601, "Method not found")),
    };
    if asked == Some(super::NEW_VERSION) || method == "server/discover" {
        result["resultType"] = "complete".into();
    }
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_in_the_old_and_in_the_new_way() {
        let offer = Offer {
            about: "About",
            tools: &|| vec![json!({ "name": "look" })],
            call: &|name, arguments| match name {
                "look" => Ok(format!("Saw {}", arguments["what"])),
                _ => Err("There is no such tool".into()),
            },
        };
        let new = json!({ "io.modelcontextprotocol/protocolVersion": "2026-07-28" });
        let odd = json!({ "io.modelcontextprotocol/protocolVersion": "1999-01-01" });
        let input = [
            json!({ "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18" } }),
            json!({ "method": "notifications/initialized" }),
            json!({ "id": 2, "method": "tools/list" }),
            json!({ "id": 3, "method": "tools/call", "params": { "name": "look", "arguments": { "what": 5 }, "_meta": new } }),
            json!({ "id": "four", "method": "tools/call", "params": { "name": "x" } }),
            json!({ "id": 5, "method": "prompts/list" }),
            json!({ "id": 6, "method": "tools/list", "params": { "_meta": odd } }),
        ];
        let input: String = input.iter().map(|m| format!("{m}\n")).collect();
        let mut output = Vec::new();
        serve(
            format!("{input}\nnonsense\n").as_bytes(),
            &mut output,
            &offer,
        );
        let output = String::from_utf8(output).unwrap();
        let all: Vec<Value> = output
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(all.len(), 7);
        assert_eq!(all[0]["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(all[1]["result"]["tools"][0]["name"], "look");
        assert_eq!(all[2]["result"]["content"][0]["text"], "Saw 5");
        assert_eq!(all[2]["result"]["resultType"], "complete");
        assert_eq!(all[3]["result"]["isError"], true);
        assert_eq!(all[4]["error"]["code"], -32601);
        assert_eq!(all[5]["error"]["code"], -32022);
        assert_eq!(all[6]["error"]["code"], -32700);
    }
}
