//! Tests the whole way: finding out where to sign in, signing in, using a tool,
//! and getting a new token, with a small service on this computer.

use super::sign_in::{begin, proof, Known, Wish};
use super::{Client, Error};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct State {
    /// What Eden has to prove when it brings the code.
    proof: String,
    redirect: String,
    renewed: u32,
    forms: Vec<HashMap<String, String>>,
    /// The service no longer takes the old way to begin.
    new: bool,
}

struct Service {
    home: String,
    state: Arc<Mutex<State>>,
}

fn pairs(text: &str) -> HashMap<String, String> {
    let pairs = text.split('&').filter_map(|p| p.split_once('='));
    pairs
        .map(|(k, v)| (k.to_owned(), super::sign_in::decode(v)))
        .collect()
}

fn answer(home: &str, state: &Mutex<State>, stream: &mut TcpStream) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let (mut first, mut size, mut access) = (String::new(), 0, String::new());
    reader.read_line(&mut first).unwrap();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let line = line.trim();
        match line.split_once(": ") {
            Some((name, value)) if name.eq_ignore_ascii_case("content-length") => {
                size = value.parse().unwrap()
            }
            Some((name, value)) if name.eq_ignore_ascii_case("authorization") => {
                value.clone_into(&mut access)
            }
            _ if line.is_empty() => break,
            _ => {}
        }
    }
    let mut body = vec![0; size];
    reader.read_exact(&mut body).unwrap();
    let body = String::from_utf8(body).unwrap();
    let address = first.split(' ').nth(1).unwrap_or_default();
    let mut state = state.lock().unwrap();
    let (status, more, said) = match address {
        "/.well-known/about" => (
            200,
            "",
            json!({
                "resource": format!("{home}/mcp"), "authorization_servers": [format!("{home}/door")],
                "scopes_supported": ["everything"],
            }),
        ),
        "/.well-known/oauth-authorization-server/door" => (
            200,
            "",
            json!({
                "issuer": format!("{home}/door"), "authorization_endpoint": format!("{home}/ask?a=1"),
                "token_endpoint": format!("{home}/token"), "registration_endpoint": format!("{home}/register"),
                "code_challenge_methods_supported": ["S256"], "scopes_supported": ["offline_access"],
            }),
        ),
        "/register" => {
            let about: Value = serde_json::from_str(&body).unwrap();
            state.redirect = about["redirect_uris"][0].as_str().unwrap().into();
            (201, "", json!({ "client_id": "eden-1" }))
        }
        "/token" => {
            let form = pairs(&body);
            let good = match form["grant_type"].as_str() {
                "authorization_code" => {
                    form["code"] == "the code"
                        && proof(&form["code_verifier"]).unwrap() == state.proof
                        && form["redirect_uri"] == state.redirect
                }
                _ => {
                    state.renewed += 1;
                    form["refresh_token"] == format!("again{}", state.renewed)
                }
            };
            let count = state.renewed;
            state.forms.push(form);
            match good {
                true => (
                    200,
                    "",
                    json!({
                        "access_token": format!("open{count}"), "token_type": "Bearer", "expires_in": 30,
                        "refresh_token": format!("again{}", count + 1),
                    }),
                ),
                false => (
                    400,
                    "",
                    json!({ "error": "invalid_grant", "error_description": "No." }),
                ),
            }
        }
        "/mcp" if access != format!("Bearer open{}", state.renewed) => (
            401,
            "WWW-Authenticate: Bearer resource_metadata=\"HOME/.well-known/about\", scope=\"read write\"\r\n",
            json!({}),
        ),
        "/mcp" => {
            let message: Value = serde_json::from_str(&body).unwrap();
            let result = match message["method"].as_str().unwrap() {
                "initialize" if state.new => None,
                "initialize" => Some(json!({ "protocolVersion": "2025-06-18", "capabilities": {} })),
                "tools/list" if message["params"]["cursor"] == "2" => {
                    Some(json!({ "tools": [{ "name": "second" }] }))
                }
                "tools/list" => Some(json!({ "tools": [{ "name": "first" }], "nextCursor": "2" })),
                "tools/call" if message["params"]["name"] == "bad" => Some(
                    json!({ "content": [{ "type": "text", "text": "Not found." }], "isError": true }),
                ),
                "tools/call" => Some(json!({ "content": [{ "type": "text", "text": "Hello" }] })),
                _ => Some(Value::Null),
            };
            let said = match result {
                Some(result) => json!({ "jsonrpc": "2.0", "id": message["id"], "result": result }),
                None => json!({ "jsonrpc": "2.0", "id": message["id"], "error": { "code": -32022, "message": "Too old." } }),
            };
            (200, "", said)
        }
        _ => (404, "", json!({})),
    };
    let said = said.to_string();
    let more = more.replace("HOME", home);
    let _ = write!(
        stream,
        "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\n{more}Content-Length: {}\r\nConnection: close\r\n\r\n{said}",
        said.len()
    );
}

fn service() -> Service {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let home = format!("http://{}", listener.local_addr().unwrap());
    let state = Arc::<Mutex<State>>::default();
    let (at, shared) = (home.clone(), state.clone());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            answer(&at, &shared, &mut stream.unwrap());
        }
    });
    Service { home, state }
}

/// What a browser does with an address. Returns the page.
fn browse(address: &str) -> String {
    let rest = address.strip_prefix("http://").unwrap();
    let (host, path) = rest.split_once('/').unwrap();
    let mut stream = TcpStream::connect(host).unwrap();
    write!(stream, "GET /{path} HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
    let mut page = String::new();
    let _ = stream.read_to_string(&mut page);
    page
}

#[test]
fn signs_in_uses_a_tool_and_renews() {
    let service = service();
    let address = format!("{}/mcp", service.home);
    assert!(matches!(Client::web(&address, None), Err(Error::SignIn)));

    let waiting = begin(&Wish {
        address: &address,
        ..Default::default()
    })
    .unwrap();
    let start = format!("{}/ask?a=1&", service.home);
    let asked = pairs(waiting.page.strip_prefix(&start).unwrap());
    assert_eq!(asked["scope"], "read write offline_access");
    assert_eq!(asked["client_id"], "eden-1");
    assert_eq!(asked["resource"], address);
    service.state.lock().unwrap().proof = asked["code_challenge"].clone();

    let (back, state) = (asked["redirect_uri"].clone(), asked["state"].clone());
    let door = format!("{}/door", service.home)
        .replace(':', "%3A")
        .replace('/', "%2F");
    let browser = std::thread::spawn(move || {
        let host = back.rsplit_once('/').unwrap().0;
        assert!(browse(&format!("{host}/favicon.ico")).contains("nothing here"));
        assert!(browse(&format!("{back}?code=x&state=guessed")).contains("nothing here"));
        browse(&format!("{back}?code=the+code&state={state}&iss={door}"))
    });
    let mut access = waiting.finish(&|| false).unwrap();
    assert!(browser.join().unwrap().contains("Eden is connected"));

    let mut client = Client::web(&address, Some(&access.token)).unwrap();
    let names: Vec<_> = client
        .tools()
        .unwrap()
        .into_iter()
        .map(|t| t.name)
        .collect();
    assert_eq!(names, ["first", "second"]);
    assert_eq!(client.call("first", &json!({})).unwrap(), "Hello");
    let bad = client.call("bad", &json!({}));
    assert_eq!(bad, Err(Error::Failed("Not found".into())));

    // The token is good for 30 seconds, which is too short to begin with.
    assert!(access.renew(false).unwrap());
    assert_eq!(access.token, "open1");
    let old = client.call("first", &json!({}));
    assert_eq!(old, Err(Error::SignIn));
    assert!(Client::web(&address, Some(&access.token)).is_ok());

    service.state.lock().unwrap().new = true;
    let mut client = Client::web(&address, Some(&access.token)).unwrap();
    assert_eq!(client.call("first", &json!({})).unwrap(), "Hello");
}

#[test]
fn a_sign_in_can_be_refused_faked_or_given_up() {
    let service = service();
    let address = format!("{}/mcp", service.home);
    let try_with = |query: &str| {
        let waiting = begin(&Wish {
            address: &address,
            known: Some(Known {
                id: "mine".into(),
                secret: "hidden".into(),
                in_header: false,
            }),
            scopes: &["one", "two"],
            more: &[("prompt", "consent")],
        })
        .unwrap();
        let asked = pairs(waiting.page.split_once('?').unwrap().1);
        assert_eq!(
            (asked["scope"].as_str(), asked["prompt"].as_str()),
            ("one two", "consent")
        );
        assert!(!asked.contains_key("resource") && !waiting.page.contains("hidden"));
        let back = format!("{}?state={}&{query}", asked["redirect_uri"], asked["state"]);
        let browser = std::thread::spawn(move || browse(&back));
        let ended = waiting.finish(&|| false);
        assert!(browser.join().unwrap().contains("not connected"));
        ended.unwrap_err()
    };
    assert_eq!(try_with("error=access_denied"), "you did not allow it");
    assert!(try_with("code=the+code&iss=https%3A%2F%2Fevil.example").contains("another service"));
    // The stand-in expects another proof.
    assert_eq!(try_with("code=the+code"), "No");
    let form = service.state.lock().unwrap().forms[0].clone();
    assert_eq!(form["client_secret"], "hidden");

    let waiting = begin(&Wish {
        address: &address,
        ..Default::default()
    });
    let ended = waiting.unwrap().finish(&|| true);
    assert_eq!(ended.unwrap_err(), "nobody signed in");
}

#[test]
#[ignore = "asks real services"]
fn talks_to_real_services() {
    for (address, tool) in [
        (
            "https://learn.microsoft.com/api/mcp",
            "microsoft_docs_search",
        ),
        ("https://huggingface.co/mcp", ""),
    ] {
        let mut client = Client::web(address, None).unwrap();
        let tools = client.tools().unwrap();
        println!("{address}: {} tools", tools.len());
        for t in &tools {
            println!(
                "  {} (reads: {}) {}",
                t.name,
                t.reads,
                super::arguments_of(&t.schema)
            );
        }
        if !tool.is_empty() {
            let said = client.call(tool, &json!({ "query": "Windows Credential Manager" }));
            println!("{}", said.unwrap().chars().take(300).collect::<String>());
        }
    }
}

/// Only looks where the user would sign in, and introduces Eden nowhere.
#[test]
#[ignore = "asks real services"]
fn finds_the_real_doors() {
    for address in std::env::var("DOORS").unwrap().split(',') {
        println!("{address}: {}", super::sign_in::door(address));
    }
}
