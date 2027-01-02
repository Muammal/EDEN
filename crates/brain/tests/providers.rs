//! Runs the brain against small stand-in servers on this computer.

use eden_brain::*;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// Serves the same response to every request and counts them.
fn server(response: &'static str) -> (String, Arc<AtomicUsize>) {
    server_with(vec![response])
}

/// Serves one response after the other, and the last one from then on.
fn server_with(responses: Vec<&'static str>) -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    let count = Arc::new(AtomicUsize::new(0));
    let seen = count.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut request = Vec::new();
            let mut chunk = [0; 4096];
            loop {
                let n = stream.read(&mut chunk).unwrap();
                request.extend(&chunk[..n]);
                let text = String::from_utf8_lossy(&request).to_string();
                let Some((head, body)) = text.split_once("\r\n\r\n") else {
                    continue;
                };
                let length = head
                    .lines()
                    .find_map(|l| {
                        l.to_lowercase()
                            .strip_prefix("content-length:")?
                            .trim()
                            .parse()
                            .ok()
                    })
                    .unwrap_or(0);
                if body.len() >= length || n == 0 {
                    break;
                }
            }
            let nth = seen.fetch_add(1, Ordering::SeqCst);
            let response = responses[nth.min(responses.len() - 1)];
            stream.write_all(response.as_bytes()).unwrap();
        }
    });
    (url, count)
}

fn provider(name: &str, url: &str) -> Provider {
    Provider {
        name: name.into(),
        url: url.into(),
        model: "test".into(),
        key: Some("not-a-real-key".into()),
        extra: Default::default(),
        plain_tool_results: false,
        sees: false,
    }
}

fn ask(brain: &Brain) -> (Outcome, String) {
    let mut said = String::new();
    let question = [Message::new(Role::User, "hello")];
    let outcome = brain.answer(&question, None, &|| false, &mut |t| said.push_str(t));
    (outcome, said)
}

const GOOD: &str =
    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n\
data: {\"choices\":[{\"delta\":{\"role\":\"assistant\",\"reasoning\":\"hmm\"}}]}\n\n\
data: {\"choices\":[{\"delta\":{\"content\":\"Hello \"}}]}\n\n\
: keep-alive\n\n\
data: {\"choices\":[{\"delta\":{\"content\":\"there.\"}}]}\n\n\
data: {\"choices\":[],\"usage\":{}}\n\ndata: [DONE]\n\n";
const SHORT_LIMIT: &str =
    "HTTP/1.1 429 Too Many Requests\r\nretry-after: 1\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}";
const LIMIT: &str =
    "HTTP/1.1 429 Too Many Requests\r\nretry-after: 60\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}";
const BAD_KEY: &str =
    "HTTP/1.1 401 Unauthorized\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}";
const BAD_KEY_GOOGLE: &str = "HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n\
[{\"error\":{\"code\":400,\"message\":\"Please pass a valid API key\"}}]";
const BROKEN: &str = "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n\
data: {\"choices\":[{\"delta\":{\"content\":\"Half an\"}}]}\n\ndata: {\"error\":{\"message\":\"overloaded\"}}\n\n";

#[test]
fn streams_only_the_answer() {
    let (url, _) = server(GOOD);
    let (outcome, said) = ask(&Brain::new(vec![provider("A", &url)]));
    assert!(matches!(outcome, Outcome::Answered(name) if name == "A"));
    assert_eq!(said, "Hello there.");
}

#[test]
fn moves_on_when_a_limit_is_reached_and_leaves_that_provider_alone() {
    let (limited, tries) = server(LIMIT);
    let (good, _) = server(GOOD);
    let brain = Brain::new(vec![provider("A", &limited), provider("B", &good)]);
    for _ in 0..2 {
        assert!(matches!(ask(&brain).0, Outcome::Answered(name) if name == "B"));
    }
    assert_eq!(tries.load(Ordering::SeqCst), 1);
}

#[test]
fn waits_for_a_limit_that_is_over_soon() {
    let (url, tries) = server_with(vec![SHORT_LIMIT, GOOD]);
    let (outcome, said) = ask(&Brain::new(vec![provider("A", &url)]));
    assert!(matches!(outcome, Outcome::Answered(_)));
    assert_eq!(
        (said.as_str(), tries.load(Ordering::SeqCst)),
        ("Hello there.", 2)
    );

    // Not for a minute, and not after the user has said stop.
    let started = std::time::Instant::now();
    let (url, _) = server(LIMIT);
    let (outcome, _) = ask(&Brain::new(vec![provider("A", &url)]));
    assert!(matches!(outcome, Outcome::Failed(_)));
    assert!(started.elapsed().as_secs() < 5);
}

#[test]
fn asks_again_when_there_was_no_answer() {
    const EMPTY: &str = "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\ndata: [DONE]\n\n";
    // Nothing at all, as when a connection breaks.
    for nothing in [EMPTY, ""] {
        let (url, count) = server_with(vec![nothing, GOOD]);
        let (outcome, said) = ask(&Brain::new(vec![provider("A", &url)]));
        assert!(matches!(outcome, Outcome::Answered(_)), "{outcome:?}");
        assert_eq!(
            (said.as_str(), count.load(Ordering::SeqCst)),
            ("Hello there.", 2)
        );
    }
    // One that stays silent is asked once more, and then again with the next request.
    let (url, count) = server_with(vec!["", "", "", GOOD]);
    let brain = Brain::new(vec![provider("A", &url), provider("B", &url)]);
    assert!(matches!(ask(&brain).0, Outcome::Failed(_)));
    assert_eq!(count.load(Ordering::SeqCst), 3);
    assert_eq!(ask(&brain).1, "Hello there.");
}

#[test]
fn explains_when_nobody_can_answer() {
    let (bad, _) = server(BAD_KEY);
    let brain = Brain::new(vec![
        provider("A", &bad),
        provider("B", "http://127.0.0.1:9/v1"),
    ]);
    // The second try must still know the reasons, although both are resting.
    for _ in 0..2 {
        let Outcome::Failed(why) = ask(&brain).0 else {
            panic!("should have failed")
        };
        assert_eq!(
            why,
            [
                ("A".into(), Failure::KeyRejected),
                ("B".into(), Failure::Unreachable)
            ]
        );
    }
}

#[test]
fn recognises_how_google_refuses_a_key() {
    let (bad, _) = server(BAD_KEY_GOOGLE);
    let Outcome::Failed(why) = ask(&Brain::new(vec![provider("A", &bad)])).0 else {
        panic!("should have failed")
    };
    assert_eq!(why, [("A".into(), Failure::KeyRejected)]);
}

#[test]
fn never_starts_over_after_speaking() {
    let (broken, _) = server(BROKEN);
    let (good, used) = server(GOOD);
    let (outcome, said) = ask(&Brain::new(vec![
        provider("A", &broken),
        provider("B", &good),
    ]));
    assert!(matches!(outcome, Outcome::CutShort(..)));
    assert_eq!((said.as_str(), used.load(Ordering::SeqCst)), ("Half an", 0));
}

#[test]
fn stops_when_cancelled() {
    let (url, _) = server(GOOD);
    let stop = AtomicBool::new(false);
    let mut said = String::new();
    let question = [Message::new(Role::User, "hello")];
    let outcome = Brain::new(vec![provider("A", &url)]).answer(
        &question,
        None,
        &|| stop.load(Ordering::SeqCst),
        &mut |t| {
            said.push_str(t);
            stop.store(true, Ordering::SeqCst);
        },
    );
    assert!(matches!(outcome, Outcome::Cancelled));
    assert_eq!(said, "Hello ");
}

#[test]
fn checks_keys() {
    let (good, _) = server("HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}");
    let (bad, _) = server(BAD_KEY);
    assert_eq!(check_key(&good, "k"), Ok(()));
    assert_eq!(check_key(&bad, "k"), Err(Failure::KeyRejected));
}

#[test]
fn lists_models_in_either_form() {
    for body in [
        r#"{"data":[{"id":"models/a","created":5},{"id":"b"},{"no":1}]}"#,
        r#"[{"id":"a","created":5},{"id":"b"}]"#,
    ] {
        let answer = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let (url, _) = server(Box::leak(answer.into_boxed_str()));
        let all = eden_brain::models(&url, "k").unwrap();
        let all: Vec<_> = all.iter().map(|m| (m.id.as_str(), m.created)).collect();
        assert_eq!(all, [("a", 5), ("b", 0)]);
    }
}

#[test]
fn says_when_another_model_answered() {
    let (url, _) = server(BAD_KEY);
    let (good, _) = server(GOOD);
    let brain = Brain::new(vec![provider("Chosen", &url), provider("Other", &good)]).chosen(true);
    let (outcome, _) = ask(&brain);
    assert!(matches!(outcome, Outcome::Answered(name) if name == "Other"));
    let why = Some(Failure::KeyRejected);
    assert_eq!(brain.replaced_by("Other"), Some(("Chosen", why)));
    assert_eq!(brain.replaced_by("Chosen"), None);
}

/// Reaches the real services with a placeholder for a key, to check addresses and encryption.
#[test]
#[ignore]
fn real_services_answer() {
    for url in [
        "https://api.groq.com/openai/v1",
        "https://generativelanguage.googleapis.com/v1beta/openai",
    ] {
        assert_eq!(check_key(url, "x"), Err(Failure::KeyRejected), "{url}");
    }
}

/// Plays back the given responses, one per request, and keeps the requests.
fn script(responses: Vec<String>) -> (String, Arc<Mutex<Vec<serde_json::Value>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    let seen: Arc<Mutex<Vec<serde_json::Value>>> = Arc::default();
    let requests = seen.clone();
    std::thread::spawn(move || {
        for response in responses {
            let (mut stream, _) = listener.accept().unwrap();
            let (mut data, mut chunk) = (Vec::new(), [0; 4096]);
            let body = loop {
                let n = stream.read(&mut chunk).unwrap();
                data.extend(&chunk[..n]);
                let text = String::from_utf8_lossy(&data).to_string();
                if let Some((_, body)) = text.split_once("\r\n\r\n") {
                    if let Ok(json) = serde_json::from_str(body) {
                        break json;
                    }
                }
            };
            requests.lock().unwrap().push(body);
            stream.write_all(response.as_bytes()).unwrap();
        }
    });
    (url, seen)
}

fn events(events: &[&str]) -> String {
    let lines: String = events.iter().map(|e| format!("data: {e}\n\n")).collect();
    format!("HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{lines}data: [DONE]\n\n")
}

fn text(text: &str) -> String {
    events(&[&serde_json::json!({"choices":[{"delta":{"content":text}}]}).to_string()])
}

struct Echo;
impl Toolbox for Echo {
    fn definitions(&self) -> serde_json::Value {
        serde_json::json!([{"type": "function", "function": {"name": "web_search"}}])
    }
    fn run(&self, name: &str, arguments: &serde_json::Value) -> String {
        format!("{name} found {}", arguments["query"])
    }
}

fn ask_with_tools(brain: &Brain) -> (Outcome, String) {
    let mut said = String::new();
    let question = [Message::new(Role::User, "hello")];
    let outcome = brain.answer(&question, Some(&Echo), &|| false, &mut |t| said.push_str(t));
    (outcome, said)
}

/// A call split over fragments, the way it is streamed.
fn split_call() -> String {
    events(&[
        r#"{"choices":[{"delta":{"content":"Let me check."}}]}"#,
        r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"c1","type":"function","function":{"name":"web_search","arguments":""}}]}}]}"#,
        r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{\"query\":"}}]}}]}"#,
        r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"rain\"}"}}]}}]}"#,
        r#"{"choices":[{"delta":{},"finish_reason":"tool_calls"}]}"#,
    ])
}

#[test]
fn uses_a_tool_and_answers_from_its_result() {
    let (url, seen) = script(vec![split_call(), text("It rains.")]);
    let (outcome, said) = ask_with_tools(&Brain::new(vec![provider("A", &url)]));
    assert!(matches!(outcome, Outcome::Answered(_)));
    assert_eq!(said, "Let me check.\n\nIt rains.");
    let seen = seen.lock().unwrap();
    assert_eq!(seen[0]["tools"][0]["function"]["name"], "web_search");
    assert_eq!(seen[1]["messages"][1]["tool_calls"][0]["id"], "c1");
    assert_eq!(seen[1]["messages"][2]["tool_call_id"], "c1");
    assert_eq!(
        seen[1]["messages"][2]["content"],
        "web_search found \"rain\""
    );
}

#[test]
fn another_provider_can_finish_after_a_tool() {
    let (first, _) = script(vec![split_call(), LIMIT.into()]);
    let (second, seen) = script(vec![text("It rains.")]);
    let mut google = provider("B", &second);
    google.plain_tool_results = true;
    let (outcome, _) = ask_with_tools(&Brain::new(vec![provider("A", &first), google]));
    assert!(matches!(outcome, Outcome::Answered(name) if name == "B"));
    let messages = seen.lock().unwrap()[0]["messages"].clone();
    assert_eq!(messages[1]["role"], "user");
    assert!(messages[1]["content"]
        .as_str()
        .unwrap()
        .contains("found \"rain\""));
}

#[test]
fn a_model_without_tools_still_answers() {
    let refusal = "HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n{\"error\":{\"message\":\"llama2 does not support tools\"}}";
    let (url, seen) = script(vec![refusal.into(), text("Hello.")]);
    let (outcome, said) = ask_with_tools(&Brain::new(vec![provider("A", &url)]));
    assert!(matches!(outcome, Outcome::Answered(_)) && said == "Hello.");
    assert!(seen.lock().unwrap()[1].get("tools").is_none());
}

#[test]
fn stops_using_tools_after_a_few_rounds() {
    let mut answers = vec![split_call(); 4];
    answers.push(text("Enough."));
    let (url, seen) = script(answers);
    let (_, said) = ask_with_tools(&Brain::new(vec![provider("A", &url)]));
    assert!(said.ends_with("Enough."));
    assert!(seen.lock().unwrap()[4].get("tools").is_none());
}

#[test]
fn pictures_only_go_to_a_model_that_sees() {
    let (blind, blind_count) = server(GOOD);
    let (seeing, seeing_count) = server(GOOD);
    let mut b = provider("B", &seeing);
    b.sees = true;
    let brain = Brain::new(vec![provider("A", &blind), b]);
    assert!(brain.can_see());
    let mut question = Message::new(Role::User, "what is this?");
    question.pictures = vec!["data:image/jpeg;base64,AAAA".into()];
    let outcome = brain.answer(&[question], None, &|| false, &mut |_| {});
    assert!(matches!(outcome, Outcome::Answered(name) if name == "B"));
    assert_eq!(blind_count.load(Ordering::SeqCst), 0);
    assert_eq!(seeing_count.load(Ordering::SeqCst), 1);
}

#[test]
fn counts_requests_and_reads_what_is_left() {
    let (url, _) = server(
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\
x-ratelimit-limit-requests: 100\r\nx-ratelimit-remaining-requests: 97\r\n\
x-ratelimit-reset-requests: 43m12.5s\r\n\r\n\
data: {\"choices\":[{\"delta\":{\"content\":\"Hi.\"}}]}\n\ndata: [DONE]\n\n",
    );
    let (plain, _) = server(GOOD);
    for (url, key, expected) in [
        (&url, true, Some((Some(100), Some(97), Some(2592.5)))),
        (&plain, true, Some((None, None, None))),
        // A model on this computer has no limit.
        (&plain, false, None),
    ] {
        let mut one = provider("one", url);
        one.key = one.key.filter(|_| key);
        let seen = Arc::new(Mutex::new(None));
        let to = seen.clone();
        let brain = Brain::new(vec![one]).counted(move |u| {
            let full = u.full_in.map(|d| d.as_secs_f64());
            *to.lock().unwrap() = Some((u.limit, u.left, full));
        });
        assert!(matches!(ask(&brain).0, Outcome::Answered(_)));
        assert_eq!(*seen.lock().unwrap(), expected);
    }
}

#[test]
fn finds_models_on_this_computer() {
    const LIST: &str = "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n\
{\"models\":[{\"name\":\"a:3b\",\"size\":2000},{\"name\":\"embed\",\"size\":5}]}";
    const TALKS: &str = "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n\
{\"capabilities\":[\"completion\",\"tools\"]}";
    const EMBEDS: &str = "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n\
{\"capabilities\":[\"embedding\"]}";
    let (url, _) = server_with(vec![LIST, TALKS, EMBEDS]);
    let found = offline::models(&url).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].name.as_str(), found[0].size), ("a:3b", 2000));
    assert!(found[0].tools && !found[0].sees);
    assert_eq!(offline::models("http://127.0.0.1:9/v1"), None);
}
