//! Runs the computer controller of NOCA, NVIDIA's Open Computer Agent, for as
//! long as one task needs it. Only its text view of a window is used: it needs
//! no screenshots, moves no mouse, and hides password fields by itself.

use crate::windows_open::Window;
use anyhow::{anyhow, bail, Context, Result};
use rcgen::{BasicConstraints, CertificateParams, IsCa, KeyPair};
use serde_json::{json, Value};
use std::net::TcpListener;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};
use ureq::tls::{Certificate, RootCerts, TlsConfig, TlsProvider};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};

const PROGRAM: &str = "computer_controller.exe";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const START_TIME: Duration = Duration::from_secs(30);
const FIND_TIME: Duration = Duration::from_secs(4);

/// The newest unpacked controller in `data/noca`, if there is one.
pub fn installed(data: &Path) -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(data.join("noca"))
        .ok()?
        .flatten()
        .map(|entry| entry.path().join(PROGRAM))
        .filter(|path| path.is_file())
        .collect();
    found.sort();
    found.pop()
}

/// Ends a program and everything it started when it is closed.
pub struct Job(HANDLE);

// SAFETY: a job can be used and closed from any thread.
unsafe impl Send for Job {}

impl Job {
    pub fn around(child: &Child) -> Result<Self> {
        let limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION {
            BasicLimitInformation:
                windows::Win32::System::JobObjects::JOBOBJECT_BASIC_LIMIT_INFORMATION {
                    LimitFlags: JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
                    ..Default::default()
                },
            ..Default::default()
        };
        // SAFETY: `limits` outlives the call and its size is given correctly.
        unsafe {
            let job = Self(CreateJobObjectW(None, None)?);
            SetInformationJobObject(
                job.0,
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of_val(&limits) as u32,
            )?;
            AssignProcessToJobObject(job.0, HANDLE(child.as_raw_handle()))?;
            Ok(job)
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        // SAFETY: the handle belongs to this job alone.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

pub struct Noca {
    job: Option<Job>,
    child: Child,
    /// Holds what the program unpacks, and the files it starts with.
    folder: PathBuf,
    agent: ureq::Agent,
    address: String,
    token: String,
}

impl Drop for Noca {
    fn drop(&mut self) {
        self.job = None;
        let _ = self.child.kill();
        let _ = self.child.wait();
        // Windows needs a moment to let go of a program's files.
        for _ in 0..20 {
            if std::fs::remove_dir_all(&self.folder).is_ok() || !self.folder.exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

impl Noca {
    /// Reachable only from this computer, with a password and a certificate
    /// that are made for this one run.
    pub fn start(program: &Path, data: &Path) -> Result<Self> {
        let runs = data.join("cache").join("noca");
        // Left over if Eden was ended in the middle of a task.
        let _ = std::fs::remove_dir_all(&runs);
        let folder = runs.join(random()?);
        std::fs::create_dir_all(&folder)?;

        let key = KeyPair::generate()?;
        let mut params = CertificateParams::new(vec!["localhost".into(), "127.0.0.1".into()])?;
        params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        let certificate = params.self_signed(&key)?.pem();
        let token = random()?;
        let file = |name: &str, text: &str| -> Result<PathBuf> {
            let path = folder.join(name);
            std::fs::write(&path, text)?;
            Ok(path)
        };
        let port = TcpListener::bind("127.0.0.1:0")?.local_addr()?.port();

        let child = Command::new(program)
            .current_dir(&folder)
            .env("TEMP", &folder)
            .env("TMP", &folder)
            .env("COMPUTER_INTERACTION_HOST", "127.0.0.1")
            .env("COMPUTER_INTERACTION_PORT", port.to_string())
            .env(
                "NOCA_SERVICE_TLS_CERT_FILE",
                file("cert.pem", &certificate)?,
            )
            .env(
                "NOCA_SERVICE_TLS_KEY_FILE",
                file("key.pem", &key.serialize_pem())?,
            )
            .env("NOCA_SERVICE_AUTH_TOKEN_FILE", file("token.txt", &token)?)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .context("NOCA did not start")?;

        let tls = TlsConfig::builder()
            .provider(TlsProvider::NativeTls)
            .root_certs(RootCerts::Specific(Arc::new(vec![Certificate::from_pem(
                certificate.as_bytes(),
            )?])))
            .build();
        let mut noca = Self {
            job: None,
            child,
            folder,
            agent: ureq::Agent::config_builder()
                .tls_config(tls)
                .proxy(None)
                .http_status_as_error(false)
                .timeout_global(Some(Duration::from_secs(35)))
                .build()
                .into(),
            address: format!("https://localhost:{port}"),
            token,
        };
        noca.job = Some(Job::around(&noca.child)?);
        noca.wait_until_ready()?;
        // It is only read once, unlike the token.
        let _ = std::fs::remove_file(noca.folder.join("key.pem"));
        Ok(noca)
    }

    fn wait_until_ready(&mut self) -> Result<()> {
        let started = Instant::now();
        loop {
            let state = self.get("/health/ready");
            if state.as_ref().is_ok_and(|s| s["ready"] == true) {
                return Ok(());
            }
            if let Some(code) = self.child.try_wait()? {
                bail!("NOCA ended while starting ({code})");
            }
            if started.elapsed() > START_TIME {
                state.context("NOCA did not get ready")?;
                bail!("NOCA cannot reach the desktop");
            }
            std::thread::sleep(Duration::from_millis(150));
        }
    }

    fn get(&self, path: &str) -> Result<Value> {
        let request = self
            .agent
            .get(format!("{}{path}", self.address))
            .header("Authorization", format!("Bearer {}", self.token));
        unpack(request.call()?)
    }

    fn post(&self, path: &str, body: &Value) -> Result<Value> {
        let request = self
            .agent
            .post(format!("{}{path}", self.address))
            .header("Authorization", format!("Bearer {}", self.token))
            .header("Content-Type", "application/json");
        unpack(request.send(body.to_string())?)
    }

    /// Identifies the windows of one process. Without the filter NOCA stops at
    /// 100 windows, most of them invisible.
    pub fn roots(&self, pid: u32) -> Result<Vec<Root>> {
        let data = self.get(&format!("/accessibility/windows?pid={pid}&limit=500"))?;
        Ok(data["roots"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|r| r["provider"] == "windows_uia" && r["pid"] == pid)
            .map(|r| Root {
                id: text(&r["root_id"]),
                title: text(&r["title"]),
            })
            .collect())
    }

    /// Finds a window that was found by other means.
    pub fn root(&self, window: &Window) -> Result<Root> {
        let started = Instant::now();
        loop {
            let mut roots = self.roots(window.pid)?;
            let same = roots.iter().position(|r| r.title == window.title);
            // A title can change at any moment, but not if the process has others.
            if let Some(i) = same.or((roots.len() == 1 && !window.shared).then_some(0)) {
                return Ok(roots.swap_remove(i));
            }
            if started.elapsed() > FIND_TIME {
                bail!("NOCA cannot see the window");
            }
            std::thread::sleep(Duration::from_millis(300));
        }
    }

    pub fn look(&self, root: &Root) -> Result<View> {
        let data = self.post(
            "/accessibility/snapshot",
            &json!({
                "scope": { "type": "root", "root_id": root.id },
                "view": "actionable",
                "max_nodes": 1000,
                "name_limit": 120,
                "description_limit": 0,
                "value_limit": 1500,
            }),
        )?;
        let state = &data["state"];
        Ok(View {
            state: text(&state["header"]["state_id"]),
            taken: Instant::now(),
            items: state["outline"]
                .as_array()
                .into_iter()
                .flatten()
                .map(Item::read)
                .collect(),
        })
    }

    /// NOCA refuses this if the window has changed since `view` was taken.
    pub fn act(&self, view: &View, item: &Item, action: &Action) -> Result<()> {
        let target = json!({ "ref": item.id });
        let action = match action {
            Action::Press => {
                let kind = ["press", "select", "invoke", "expand"]
                    .into_iter()
                    .find(|k| item.can(k))
                    .ok_or_else(|| anyhow!("it cannot be pressed"))?;
                json!({ "action": kind, "target": target })
            }
            Action::Type(text) => json!({ "action": "set_text", "target": target, "text": text }),
            Action::Enter(_) => bail!("this is only possible on web pages"),
            Action::Scroll(direction) => {
                json!({ "action": "scroll", "target": target, "direction": direction, "amount": 3 })
            }
        };
        let done = self.post(
            "/accessibility/action",
            &json!({ "state_id": view.state, "deadline_ms": 15000, "action": action }),
        )?;
        let result = &done["results"][0];
        match result["execution"]["status"].as_str() {
            Some("dispatched") => Ok(()),
            other => bail!(
                "Windows did not carry it out ({})",
                other.unwrap_or("unknown")
            ),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Root {
    pub id: String,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Press,
    /// Replaces the text of a field.
    Type(String),
    /// The same, and then presses Enter. Only on web pages.
    Enter(String),
    /// "up" or "down".
    Scroll(&'static str),
}

/// What a window contained at one moment.
pub struct View {
    /// What NOCA calls it.
    pub state: String,
    pub taken: Instant,
    pub items: Vec<Item>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    /// Such as "@e12". Only valid within its view.
    pub id: String,
    pub depth: usize,
    pub role: String,
    pub name: String,
    pub value: String,
    pub states: Vec<String>,
    pub actions: Vec<String>,
    /// A password field. NOCA does not pass on its text.
    pub protected: bool,
}

impl Item {
    fn read(node: &Value) -> Self {
        let list = |v: &Value| v.as_array().into_iter().flatten().map(text).collect();
        let value = match text(&node["value"]["value"]) {
            value if value.is_empty() => text(&node["text"]["value"]),
            value => value,
        };
        Self {
            id: text(&node["ref"]),
            depth: node["depth"].as_u64().unwrap_or(0) as usize,
            role: text(&node["role"]),
            name: text(&node["name"]["value"]),
            value,
            states: list(&node["states"]),
            actions: list(&node["actions"]),
            protected: node["protected"] == true,
        }
    }

    pub fn can(&self, action: &str) -> bool {
        self.actions.iter().any(|a| a == action)
    }

    pub fn is(&self, state: &str) -> bool {
        self.states.iter().any(|s| s == state)
    }
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

fn unpack(mut response: ureq::http::Response<ureq::Body>) -> Result<Value> {
    let body = response
        .body_mut()
        .with_config()
        .limit(20_000_000)
        .read_to_string()?;
    let mut body: Value = serde_json::from_str(&body).context("NOCA gave an unreadable answer")?;
    if body["ok"] == true {
        return Ok(body["data"].take());
    }
    let error = &body["error"];
    if error["code"] == "state_stale" || error["code"] == "state_expired" {
        bail!("the window changed in the meantime");
    }
    bail!("{}", error["message"].as_str().unwrap_or("NOCA refused"))
}

fn random() -> Result<String> {
    let mut bytes = [0u8; 24];
    // SAFETY: fills exactly the given buffer.
    unsafe { BCryptGenRandom(None, &mut bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG).ok()? };
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}
