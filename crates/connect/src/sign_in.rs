//! Signing in to a service in the user's own browser, with OAuth. Eden never
//! sees the password. What it gets instead can be taken back at the service.

use super::http::{agent, check};
use super::{cut, VERSION};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use ureq::http::Uri;
use windows::Win32::Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE};

type Result<T> = std::result::Result<T, String>;

const WAIT: Duration = Duration::from_secs(20);

/// Eden, as this service knows it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Known {
    pub id: String,
    #[serde(default)]
    pub secret: String,
    /// The service wants the secret in a header instead of the form.
    #[serde(default)]
    pub in_header: bool,
}

/// What signing in has brought. It is a secret.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Access {
    pub token: String,
    refresh: Option<String>,
    /// When it ends, in seconds since 1970.
    until: Option<i64>,
    /// Where to get the next one.
    renew_at: String,
    known: Known,
    resource: Option<String>,
}

/// What Eden asks for, and for whom.
#[derive(Default)]
pub struct Wish<'a> {
    pub address: &'a str,
    /// If the user had to make a client for Eden there.
    pub known: Option<Known>,
    /// Without any, those that the service names.
    pub scopes: &'a [&'a str],
    /// Added to the address that opens in the browser.
    pub more: &'a [(&'a str, &'a str)],
}

/// Waits for the user, who is signing in.
pub struct Waiting {
    /// To be opened in the browser.
    pub page: String,
    listener: TcpListener,
    redirect: String,
    state: String,
    verifier: String,
    issuer: String,
    token_at: String,
    known: Known,
    resource: Option<String>,
}

fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |d| d.as_secs() as i64)
}

/// Letters and digits that nobody can guess.
fn random() -> Result<String> {
    const FROM: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let one = |_| eden_hands::random_below(FROM.len() as u32).map(|n| FROM[n as usize] as char);
    let all: std::result::Result<String, _> = (0..64).map(one).collect();
    all.map_err(|e| e.to_string())
}

/// Shows later that the one who asked for the code is the one who brings it.
pub(crate) fn proof(text: &str) -> Result<String> {
    let mut hash = [0u8; 32];
    // SAFETY: both buffers outlive the call.
    let done = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, text.as_bytes(), &mut hash) };
    done.ok().map_err(|e| e.message())?;
    Ok(URL_SAFE_NO_PAD.encode(hash))
}

fn encode(text: &str) -> String {
    let safe = |b: u8| b.is_ascii_alphanumeric() || b"-._~".contains(&b);
    text.bytes()
        .map(|b| match safe(b) {
            true => (b as char).to_string(),
            false => format!("%{b:02X}"),
        })
        .collect()
}

pub(crate) fn decode(text: &str) -> String {
    let mut bytes = Vec::new();
    let mut rest = text.as_bytes();
    while let [first, more @ ..] = rest {
        let hex = more.get(..2).and_then(|h| std::str::from_utf8(h).ok());
        let byte = hex.and_then(|h| u8::from_str_radix(h, 16).ok());
        rest = match (first, byte) {
            (b'%', Some(byte)) => {
                bytes.push(byte);
                &more[2..]
            }
            (b'+', _) => {
                bytes.push(b' ');
                more
            }
            _ => {
                bytes.push(*first);
                more
            }
        };
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn origin(uri: &Uri) -> String {
    let authority = uri.authority().map_or("", |a| a.as_str());
    format!("{}://{authority}", uri.scheme_str().unwrap_or("https"))
}

/// The JSON at an address, if there is any.
fn json_at(address: &str) -> Option<Value> {
    check(address).ok()?;
    let request = agent(WAIT).get(address);
    let request = request.header("MCP-Protocol-Version", VERSION);
    let mut response = request.header("Accept", "application/json").call().ok()?;
    if !response.status().is_success() {
        return None;
    }
    let body = response.body_mut().with_config().limit(500_000);
    serde_json::from_str::<Value>(&body.read_to_string().ok()?)
        .ok()
        .filter(Value::is_object)
}

/// The value of `name="…"` in the header with which a service asks for a sign-in.
fn in_challenge(header: &str, name: &str) -> Option<String> {
    let start = header.find(&format!("{name}=\""))? + name.len() + 2;
    let rest = &header[start..];
    Some(rest[..rest.find('"')?].to_owned())
}

/// What the service says when somebody comes without having signed in.
fn challenge(address: &str) -> Result<String> {
    let hello = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": VERSION, "capabilities": {}, "clientInfo": super::info(),
    }});
    let response = agent(WAIT)
        .post(address)
        .header("Accept", "application/json, text/event-stream")
        .header("Content-Type", "application/json")
        .send(hello.to_string())
        .map_err(|_| "it could not be reached")?;
    let header = response.headers().get("www-authenticate");
    Ok(header
        .and_then(|h| h.to_str().ok())
        .unwrap_or_default()
        .to_owned())
}

fn text(value: &Value) -> Option<String> {
    value.as_str().filter(|t| !t.is_empty()).map(str::to_owned)
}

fn list(value: &Value) -> Vec<String> {
    let all = value.as_array().into_iter().flatten();
    all.filter_map(text).collect()
}

/// Where the user signs in, by the rules of the protocol.
struct Found {
    issuer: String,
    server: Value,
    resource: Option<String>,
    scopes: Vec<String>,
}

fn find(address: &str) -> Result<Found> {
    let uri = check(address)?;
    let home = origin(&uri);
    let path = uri.path().trim_end_matches('/');
    let asked = challenge(address)?;
    let told = in_challenge(&asked, "resource_metadata");
    let about = told
        .into_iter()
        .chain([
            format!("{home}/.well-known/oauth-protected-resource{path}"),
            format!("{home}/.well-known/oauth-protected-resource"),
        ])
        .find_map(|at| json_at(&at))
        .unwrap_or_default();
    let issuer = list(&about["authorization_servers"]).into_iter().next();
    let issuer = issuer.unwrap_or_else(|| home.clone());
    let at = check(&issuer)?;
    let (server_home, server_path) = (origin(&at), at.path().trim_end_matches('/'));
    let mut places = vec![
        format!("{server_home}/.well-known/oauth-authorization-server{server_path}"),
        format!("{server_home}/.well-known/openid-configuration{server_path}"),
        format!("{server_home}{server_path}/.well-known/openid-configuration"),
    ];
    if !server_path.is_empty() {
        places.push(format!(
            "{server_home}/.well-known/oauth-authorization-server"
        ));
    }
    let server = places.iter().find_map(|at| json_at(at)).unwrap_or_else(|| {
        // Services from before these rules have fixed places.
        json!({
            "issuer": server_home,
            "authorization_endpoint": format!("{server_home}/authorize"),
            "token_endpoint": format!("{server_home}/token"),
            "registration_endpoint": format!("{server_home}/register"),
        })
    });
    let mut scopes: Vec<String> = match in_challenge(&asked, "scope") {
        Some(scopes) => scopes.split_whitespace().map(str::to_owned).collect(),
        None => list(&about["scopes_supported"]),
    };
    let offline = "offline_access".to_owned();
    // Without it, some services want the user to sign in every hour.
    if list(&server["scopes_supported"]).contains(&offline) && !scopes.contains(&offline) {
        scopes.push(offline);
    }
    Ok(Found {
        issuer: text(&server["issuer"]).unwrap_or(issuer),
        server,
        resource: text(&about["resource"]).or_else(|| Some(address.to_owned())),
        scopes,
    })
}

/// Where the user would sign in, for a look at real services.
#[cfg(test)]
pub(crate) fn door(address: &str) -> String {
    match find(address) {
        Ok(found) => format!(
            "{} register: {} scopes: {:?} methods: {}",
            found.server["authorization_endpoint"],
            found.server["registration_endpoint"],
            found.scopes,
            found.server["code_challenge_methods_supported"]
        ),
        Err(why) => why,
    }
}

/// Introduces Eden to a service that has never seen it.
fn register(at: &str, redirect: &str, scopes: &str) -> Result<Known> {
    check(at)?;
    let mut about = json!({
        "client_name": "Eden",
        "client_uri": "https://github.com/Muammal/EDEN",
        "redirect_uris": [redirect],
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none",
        "application_type": "native",
    });
    if !scopes.is_empty() {
        about["scope"] = scopes.into();
    }
    let (status, answer) = post(at, |request| {
        let request = request.header("Content-Type", "application/json");
        request.send(about.to_string())
    })?;
    let Some(id) = text(&answer["client_id"]).filter(|_| (200..300).contains(&status)) else {
        return Err(format!(
            "it does not let Eden sign in{}",
            reason(&answer).map_or(String::new(), |why| format!(": {why}"))
        ));
    };
    Ok(Known {
        id,
        secret: text(&answer["client_secret"]).unwrap_or_default(),
        in_header: answer["token_endpoint_auth_method"] == "client_secret_basic",
    })
}

type Request = ureq::RequestBuilder<ureq::typestate::WithBody>;
type Response = ureq::http::Response<ureq::Body>;

fn post(
    at: &str,
    send: impl FnOnce(Request) -> std::result::Result<Response, ureq::Error>,
) -> Result<(u16, Value)> {
    let request = agent(WAIT).post(at).header("Accept", "application/json");
    let mut response = send(request).map_err(|_| "it could not be reached")?;
    let body = response.body_mut().with_config().limit(500_000);
    let body = body.read_to_string().unwrap_or_default();
    Ok((
        response.status().as_u16(),
        serde_json::from_str(&body).unwrap_or_default(),
    ))
}

fn reason(answer: &Value) -> Option<String> {
    let why = text(&answer["error_description"]).or_else(|| text(&answer["error"]))?;
    Some(cut(why.trim_end_matches('.'), 200))
}

/// Finds out how to sign in, and gets everything ready for it.
pub fn begin(wish: &Wish) -> Result<Waiting> {
    let found = find(wish.address)?;
    let end = |name: &str| {
        let at = text(&found.server[name]).ok_or("it does not say where to sign in")?;
        check(&at)?;
        Ok::<_, String>(at)
    };
    let (page, token_at) = (end("authorization_endpoint")?, end("token_endpoint")?);
    let ways = list(&found.server["code_challenge_methods_supported"]);
    if !ways.is_empty() && !ways.iter().any(|w| w == "S256") {
        return Err("its way to sign in is not safe enough".into());
    }
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let redirect = format!("http://127.0.0.1:{port}/signed-in");
    let scopes = match wish.scopes {
        [] => found.scopes.join(" "),
        scopes => scopes.join(" "),
    };
    let known = match &wish.known {
        Some(known) => known.clone(),
        None => {
            let at = text(&found.server["registration_endpoint"])
                .ok_or("it only lets apps sign in that it knows")?;
            register(&at, &redirect, &scopes)?
        }
    };
    let (state, verifier) = (random()?, random()?);
    let code = proof(&verifier)?;
    let mut query = vec![
        ("response_type", "code"),
        ("client_id", &known.id),
        ("redirect_uri", &redirect),
        ("state", &state),
        ("code_challenge", &code),
        ("code_challenge_method", "S256"),
    ];
    if !scopes.is_empty() {
        query.push(("scope", &scopes));
    }
    // Google does not know this one.
    let resource = found.resource.filter(|_| wish.known.is_none());
    if let Some(resource) = &resource {
        query.push(("resource", resource));
    }
    query.extend(wish.more);
    let query: Vec<_> = query
        .iter()
        .map(|(name, value)| format!("{name}={}", encode(value)))
        .collect();
    let mark = if page.contains('?') { '&' } else { '?' };
    Ok(Waiting {
        page: format!("{page}{mark}{}", query.join("&")),
        listener,
        redirect,
        state,
        verifier,
        issuer: found.issuer,
        token_at,
        known,
        resource,
    })
}

const DONE: &str = "Eden is connected";
const NOT_DONE: &str = "Eden is not connected";

fn page(stream: &mut TcpStream, title: &str, more: &str) {
    let html = format!(
        "<!doctype html><html lang=en><meta charset=utf-8><meta name=color-scheme content=\"light dark\">\
         <title>{title}</title><body style=\"font:18px/1.6 system-ui;max-width:32em;margin:18vh auto;padding:0 24px\">\
         <h1 style=\"font-size:32px\">{title}</h1><p>{more}</p>"
    );
    let _ = write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{html}",
        html.len()
    );
}

/// The questions in the address that the browser asks for, if it is ours.
fn asked(stream: &TcpStream) -> Option<Vec<(String, String)>> {
    stream.set_read_timeout(Some(Duration::from_secs(3))).ok()?;
    let mut line = String::new();
    let mut reader = BufReader::new(std::io::Read::take(stream, 32_000));
    reader.read_line(&mut line).ok()?;
    let address = line.strip_prefix("GET ")?.split(' ').next()?;
    let query = address.strip_prefix("/signed-in?")?;
    // The rest is read so that the browser gets its answer.
    let mut rest = String::new();
    while reader.read_line(&mut rest).is_ok_and(|n| n > 2) {
        rest.clear();
    }
    let pairs = query.split('&').filter_map(|pair| pair.split_once('='));
    Some(pairs.map(|(k, v)| (decode(k), decode(v))).collect())
}

impl Waiting {
    /// Waits until the user has signed in, or `stopped` says so.
    pub fn finish(self, stopped: &dyn Fn() -> bool) -> Result<Access> {
        self.listener
            .set_nonblocking(true)
            .map_err(|e| e.to_string())?;
        loop {
            if stopped() {
                return Err("nobody signed in".into());
            }
            let Ok((mut stream, _)) = self.listener.accept() else {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            };
            let _ = stream.set_nonblocking(false);
            let Some(all) = asked(&stream) else {
                page(&mut stream, "Eden", "There is nothing here.");
                continue;
            };
            let value = |name: &str| {
                let found = all.iter().find(|(key, _)| key == name);
                found.map(|(_, value)| value.as_str())
            };
            // Anybody could open this address. Only the service knows the state.
            if value("state") != Some(&self.state) {
                page(&mut stream, "Eden", "There is nothing here.");
                continue;
            }
            let result = match (value("code"), value("iss")) {
                (_, Some(from)) if from != self.issuer => {
                    Err("the answer came from another service".into())
                }
                (Some(code), _) => self.exchange(code),
                (None, _) => Err(match value("error") {
                    Some("access_denied") => "you did not allow it".into(),
                    _ => value("error_description")
                        .or(value("error"))
                        .map_or("it gave no reason".into(), |why| cut(why, 200)),
                }),
            };
            match &result {
                Ok(_) => page(
                    &mut stream,
                    DONE,
                    "You can close this page and go back to Eden.",
                ),
                Err(_) => page(
                    &mut stream,
                    NOT_DONE,
                    "Eden’s window says why. You can close this page.",
                ),
            }
            return result;
        }
    }

    fn exchange(&self, code: &str) -> Result<Access> {
        let form = [
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", &self.redirect),
            ("code_verifier", &self.verifier),
        ];
        let resource = self.resource.as_deref();
        let answer = tokens(&self.token_at, &self.known, resource, &form)?;
        Ok(Access {
            token: text(&answer["access_token"]).ok_or("it gave Eden no access")?,
            refresh: text(&answer["refresh_token"]),
            until: ends(&answer),
            renew_at: self.token_at.clone(),
            known: self.known.clone(),
            resource: self.resource.clone(),
        })
    }
}

fn ends(answer: &Value) -> Option<i64> {
    let seconds = &answer["expires_in"];
    let seconds = seconds
        .as_i64()
        .or_else(|| seconds.as_str()?.parse().ok())?;
    Some(now() + seconds)
}

fn tokens(at: &str, known: &Known, resource: Option<&str>, form: &[(&str, &str)]) -> Result<Value> {
    let mut form = form.to_vec();
    if !known.in_header {
        form.push(("client_id", &known.id));
        if !known.secret.is_empty() {
            form.push(("client_secret", &known.secret));
        }
    }
    if let Some(resource) = resource {
        form.push(("resource", resource));
    }
    let (status, answer) = post(at, |mut request| {
        if known.in_header {
            let both = format!("{}:{}", encode(&known.id), encode(&known.secret));
            let both = base64::engine::general_purpose::STANDARD.encode(both);
            request = request.header("Authorization", format!("Basic {both}"));
        }
        request.send_form(form.iter().copied())
    })?;
    match status {
        200..300 if answer.get("error").is_none() => Ok(answer),
        _ => Err(reason(&answer).unwrap_or_else(|| format!("it answered with error {status}"))),
    }
}

impl Access {
    /// Gets a new token if this one is about to end, or `now` it is known to be
    /// no good any more. Returns whether anything has changed.
    pub fn renew(&mut self, at_once: bool) -> Result<bool> {
        let ending = self.until.is_some_and(|until| until - 60 < now());
        if !at_once && !ending {
            return Ok(false);
        }
        let refresh = self.refresh.clone().ok_or("you need to sign in again")?;
        let form = [("grant_type", "refresh_token"), ("refresh_token", &refresh)];
        let answer = tokens(&self.renew_at, &self.known, self.resource.as_deref(), &form)?;
        self.token = text(&answer["access_token"]).ok_or("you need to sign in again")?;
        self.until = ends(&answer);
        if let Some(refresh) = text(&answer["refresh_token"]) {
            self.refresh = Some(refresh);
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_the_proof_that_the_rules_describe() {
        // The example in RFC 7636.
        let made = proof("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk").unwrap();
        assert_eq!(made, "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        let (one, other) = (random().unwrap(), random().unwrap());
        assert!(one.len() == 64 && one != other);
    }

    #[test]
    fn reads_what_a_service_asks_for() {
        let header = "Bearer error=\"invalid_token\", resource_metadata=\"https://a.example/x\", scope=\"read write\"";
        assert_eq!(in_challenge(header, "scope").unwrap(), "read write");
        assert_eq!(
            in_challenge(header, "resource_metadata").unwrap(),
            "https://a.example/x"
        );
        assert_eq!(in_challenge("Bearer", "scope"), None);
        let odd = "a b&c=ü/%";
        assert_eq!(decode(&encode(odd)), odd);
        assert_eq!(decode("100%+x%4"), "100% x%4");
    }
}
