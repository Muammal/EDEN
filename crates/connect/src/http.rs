//! A service at an address on the web.

use super::{cut, failed, Error, Line, Result};
use serde_json::Value;
use std::io::{BufRead, BufReader, Read};
use std::time::Duration;
use ureq::http::{Response, Uri};
use ureq::Body;

const BYTES: u64 = 20 << 20;

pub struct Http {
    agent: ureq::Agent,
    address: String,
    access: Option<String>,
    session: Option<String>,
    version: Option<String>,
}

/// Secrets only go over a safe line, or stay on this computer.
pub fn check(address: &str) -> std::result::Result<Uri, String> {
    let uri: Uri = address.parse().map_err(|_| "that is not a web address")?;
    let host = uri.host().unwrap_or_default();
    let here = ["127.0.0.1", "localhost", "[::1]"].contains(&host);
    match uri.scheme_str() {
        Some("https") if !host.is_empty() => Ok(uri),
        Some("http") if here => Ok(uri),
        _ => Err("the address has to begin with https://".into()),
    }
}

pub fn agent(wait: Duration) -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .user_agent("Eden (desktop assistant)")
        .http_status_as_error(false)
        // A token must not follow the service to another address.
        .max_redirects(0)
        .max_redirects_will_error(false)
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_global(Some(wait))
        .build()
        .into()
}

impl Http {
    pub fn new(address: &str, access: Option<&str>) -> Result<Self> {
        check(address).map_err(failed)?;
        Ok(Self {
            agent: agent(Duration::from_secs(120)),
            address: address.to_owned(),
            access: access.map(str::to_owned),
            session: None,
            version: None,
        })
    }

    fn send(&self, message: &Value, wait: Duration) -> Result<Response<Body>> {
        let mut request = self
            .agent
            .post(&self.address)
            .header("Accept", "application/json, text/event-stream")
            .header("Content-Type", "application/json");
        if let Some(access) = &self.access {
            request = request.header("Authorization", format!("Bearer {access}"));
        }
        if let Some(session) = &self.session {
            request = request.header("Mcp-Session-Id", session);
        }
        if let Some(version) = &self.version {
            request = request.header("MCP-Protocol-Version", version);
        }
        if let Some(method) = message["method"].as_str() {
            request = request.header("Mcp-Method", method);
        }
        if let Some(name) = message["params"]["name"].as_str().filter(|n| n.is_ascii()) {
            request = request.header("Mcp-Name", name);
        }
        let request = request.config().timeout_global(Some(wait)).build();
        request.send(message.to_string()).map_err(|error| {
            Error::Closed(match error {
                ureq::Error::Timeout(_) => "it took too long to answer".into(),
                _ => "it could not be reached".into(),
            })
        })
    }

    fn problem(&self, mut response: Response<Body>) -> Error {
        let status = response.status().as_u16();
        let body = response.body_mut().with_config().limit(100_000);
        let body = body.read_to_string().unwrap_or_default();
        let told = serde_json::from_str::<Value>(&body).unwrap_or_default();
        let why = [
            &told["error"]["message"],
            &told["error_description"],
            &told["message"],
        ]
        .into_iter()
        .find_map(Value::as_str);
        match (status, why) {
            (401, _) => Error::SignIn,
            // The service has forgotten this connection.
            (404, _) if self.session.is_some() => Error::Closed("the connection has ended".into()),
            (_, Some(why)) => failed(cut(why.trim_end_matches('.'), 300)),
            (403, _) => failed("it does not allow this"),
            (429, _) => failed("it wants fewer requests, so try again later"),
            _ => failed(format!("it answered with error {status}")),
        }
    }
}

impl Line for Http {
    fn ask(&mut self, request: &Value, wait: Duration) -> Result<Value> {
        let mut response = self.send(request, wait)?;
        if !response.status().is_success() {
            return Err(self.problem(response));
        }
        let header = |name: &str| {
            let value = response.headers().get(name)?;
            value.to_str().ok().map(str::to_owned)
        };
        if let Some(session) = header("mcp-session-id") {
            self.session = Some(session);
        }
        let stream = header("content-type").is_some_and(|t| t.starts_with("text/event-stream"));
        let body = response.body_mut().with_config().limit(BYTES).reader();
        let answer = match stream {
            true => in_stream(body, &request["id"]),
            false => serde_json::from_reader(body).ok(),
        };
        answer.ok_or_else(|| failed("its answer could not be read"))
    }

    fn tell(&mut self, message: &Value) -> Result<()> {
        let response = self.send(message, Duration::from_secs(20))?;
        match response.status().is_success() {
            true => Ok(()),
            false => Err(self.problem(response)),
        }
    }

    fn agreed(&mut self, version: &str) {
        self.version = Some(version.to_owned());
    }
}

/// The answer with this id. There can be news about the progress before it.
fn in_stream(body: impl Read, id: &Value) -> Option<Value> {
    let mut data = String::new();
    for line in BufReader::new(body).lines() {
        let line = line.ok()?;
        if let Some(more) = line.strip_prefix("data:") {
            data += more.strip_prefix(' ').unwrap_or(more);
            data.push('\n');
        } else if line.is_empty() {
            let found = serde_json::from_str::<Value>(&data).ok();
            data.clear();
            if let Some(found) = found.filter(|f| f["id"] == *id && f.get("method").is_none()) {
                return Some(found);
            }
        }
    }
    let last = serde_json::from_str::<Value>(&data).ok()?;
    Some(last).filter(|f| f["id"] == *id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn finds_the_answer_in_a_stream() {
        let body = "event: message\ndata: {\"method\":\"notifications/progress\"}\n\n\
                    : ping\n\ndata: {\"id\":7,\ndata: \"result\":1}\n\n";
        let found = in_stream(body.as_bytes(), &json!(7)).unwrap();
        assert_eq!(found["result"], 1);
        assert!(in_stream(body.as_bytes(), &json!(8)).is_none());
        let cut_short = "data: {\"id\":1,\"result\":{}}";
        assert!(in_stream(cut_short.as_bytes(), &json!(1)).is_some());
    }

    #[test]
    fn secrets_only_go_over_a_safe_line() {
        assert!(check("https://mcp.example/mcp").is_ok());
        assert!(check("http://127.0.0.1:9/mcp").is_ok());
        for bad in [
            "http://mcp.example/mcp",
            "http://127.0.0.1.evil.example/",
            "file:///C:/x",
            "x",
        ] {
            assert!(check(bad).is_err(), "{bad}");
        }
    }
}
