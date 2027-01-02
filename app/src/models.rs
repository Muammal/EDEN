//! Finds language models on Hugging Face that suit this computer, and has Ollama
//! install them.

use crate::updates::is_newer;
use crate::{toast, window, Eden};
use eden_brain::offline;
use eden_hands::machine::{self, Machine};
use eden_web::models::{is_name, Exact, Found};
use eden_web::Web;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Manager};

/// Whose files Eden suggests by itself. Anybody can put a model on Hugging Face
/// under any name.
const PUBLISHERS: [&str; 10] = [
    "unsloth",
    "ggml-org",
    "lmstudio-community",
    "bartowski",
    "Qwen",
    "google",
    "ibm-granite",
    "mistralai",
    "microsoft",
    "LiquidAI",
];
/// Models for a special purpose are of no use as an assistant.
const SPECIAL: [&str; 27] = [
    "abliterated",
    "audio",
    "base",
    "code",
    "coder",
    "distill",
    "draft",
    "embed",
    "embedding",
    "guard",
    "guardian",
    "heretic",
    "image",
    "math",
    "med",
    "medgemma",
    "mtp",
    "ocr",
    "prover",
    "rerank",
    "reranker",
    "roleplay",
    "speech",
    "switch",
    "translate",
    "translategemma",
    "uncensored",
];
const OF_EACH: usize = 40;
const SEARCHED: usize = 40;
/// Each of these costs another request.
const LOOKED_AT: usize = 8;
const SHOWN: usize = 5;

const GB: f64 = 1e9;
/// Other programs and the screen need some of the graphics memory too.
const GRAPHICS_KEPT: f64 = 2.5 * GB;
/// So much memory stays for Windows and the open programs.
const MEMORY_KEPT: f64 = 5.0 * GB;
/// So much stays free on the disk.
const DISK_KEPT: f64 = 3.0 * GB;
/// For every token, the whole model is read once. A graphics card and a usual
/// processor manage about this many bytes a second.
const GRAPHICS_SPEED: f64 = 200.0 * GB;
const PROCESSOR_SPEED: f64 = 42.0 * GB;
/// Tokens a second, which is somewhat faster than one reads.
const FAST: f64 = 10.0;

/// How well a model suits this computer, best first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Fit {
    /// Fast enough to talk to.
    Good,
    /// The processor does part of it or all of it, and takes its time.
    Slow,
    /// It would suit, but there is no room for the download.
    Disk,
    TooBig,
}

#[derive(Clone, Debug, Serialize)]
pub struct Candidate {
    /// What Ollama calls it.
    pub name: String,
    pub title: String,
    pub publisher: String,
    /// The publisher is one of those that Eden suggests models from.
    pub known: bool,
    /// Its page on Hugging Face.
    pub page: String,
    pub billions: f64,
    pub bytes: u64,
    /// The memory it takes while it answers.
    pub needs: u64,
    pub fit: Fit,
    /// It runs on the graphics card alone.
    pub on_graphics: bool,
    pub sees: bool,
    pub tools: bool,
    pub thinks: bool,
    pub licence: Option<String>,
    pub downloads: u64,
    /// It came out after the installed Ollama, which may not know it.
    pub newer: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Ollama {
    pub version: String,
    /// The day it came out.
    day: String,
    /// The newest one, if this is not it.
    pub newest: Option<String>,
}

#[derive(Serialize)]
pub struct Search {
    machine: Machine,
    /// `None` if it is not on this computer.
    ollama: Option<Ollama>,
    models: Vec<Candidate>,
}

fn needs(bytes: u64) -> f64 {
    bytes as f64 * 1.1 + 0.7 * GB
}

/// What Ollama can use: the graphics card, and the memory.
fn room(machine: &Machine) -> (f64, f64) {
    let graphics = machine.graphics.as_ref();
    let graphics = graphics.map_or(0.0, |g| (g.memory as f64 - GRAPHICS_KEPT).max(0.0));
    (graphics, (machine.memory as f64 - MEMORY_KEPT).max(0.0))
}

fn fit(machine: &Machine, bytes: u64) -> Fit {
    let (graphics, memory) = room(machine);
    let needs = needs(bytes);
    if needs > graphics + memory {
        return Fit::TooBig;
    }
    let there = needs.min(graphics);
    let seconds = there / GRAPHICS_SPEED + (needs - there) / PROCESSOR_SPEED;
    let fit = if 1.0 / seconds >= FAST {
        Fit::Good
    } else {
        Fit::Slow
    };
    if bytes as f64 + DISK_KEPT > machine.disk_free as f64 {
        return Fit::Disk;
    }
    fit
}

/// How large this kind of the model is, about.
fn estimate(billions: f64, kind: &str) -> u64 {
    let bits = match kind.trim_start_matches("UD-") {
        "Q8_0" => 8.5,
        "Q6_K" => 6.6,
        "Q5_K_M" | "Q5_K_S" => 5.7,
        "Q4_K_M" | "Q4_K_XL" => 5.0,
        "Q4_K_S" | "Q4_0" => 4.7,
        "IQ4_XS" => 4.4,
        _ => 4.0,
    };
    (billions * 1e9 * bits / 8.0) as u64
}

/// The kinds of a model, the one that suits this computer best first.
fn by_preference(machine: &Machine, model: &Found) -> Vec<String> {
    // Four bits for each number are the usual middle between size and quality.
    // Small models suffer more from rounding.
    const USUAL: [&str; 11] = [
        "Q4_K_M", "Q4_K_XL", "Q4_K_S", "Q4_0", "IQ4_XS", "Q5_K_M", "Q5_K_S", "Q3_K_M", "Q6_K",
        "Q8_0", "Q3_K_S",
    ];
    const SMALL: [&str; 11] = [
        "Q8_0", "Q6_K", "Q5_K_M", "Q5_K_S", "Q4_K_M", "Q4_K_XL", "Q4_K_S", "Q4_0", "IQ4_XS",
        "Q3_K_M", "Q3_K_S",
    ];
    let order = if model.billions < 2.0 { SMALL } else { USUAL };
    let mut kinds = model.kinds.clone();
    kinds.sort_by_key(|kind| {
        let plain = kind.trim_start_matches("UD-");
        let place = order.iter().position(|k| *k == plain);
        (
            fit(machine, estimate(model.billions, kind)),
            place,
            kind.len(),
        )
    });
    kinds
}

fn title(model: &Found) -> String {
    let name = model.id.split('/').next_back().unwrap_or(&model.id);
    let end = name.len().saturating_sub(5);
    let name = match name.get(end..) {
        Some(tail) if tail.eq_ignore_ascii_case("-gguf") => &name[..end],
        _ => name,
    };
    // Some write "Qwen_Qwen3-4B" for "Qwen/Qwen3-4B".
    let maker = model.origin.as_deref().and_then(|o| o.split('/').next());
    let short = maker.and_then(|m| name.strip_prefix(m)?.strip_prefix('_'));
    short.unwrap_or(name).replace('-', " ")
}

fn publisher(model: &Found) -> &str {
    model.id.split('/').next().unwrap_or_default()
}

/// How useful a model probably is. There is no measure for that on Hugging Face,
/// but larger, newer and much used ones are better on the whole.
fn worth(model: &Found, today: i64) -> f64 {
    let years = days(&model.since).map_or(3.0, |then| (today - then).max(0) as f64 / 365.0);
    let mut worth = model.billions.max(0.1).ln() - 0.7 * years;
    worth += 0.15 * (model.downloads as f64 + 1.0).ln();
    if model.thinks {
        // The user waits for the thoughts before the answer begins.
        worth -= 0.5;
    }
    worth
}

/// The number of a day such as "2026-12-31". Only differences mean something.
fn days(date: &str) -> Option<i64> {
    let mut parts = date.split('-').map(|n| n.parse::<i64>().ok());
    let (year, month, day) = (parts.next()??, parts.next()??, parts.next()??);
    // The year begins in March here, so that a leap day is its last.
    let (year, month) = if month > 2 {
        (year, month - 3)
    } else {
        (year - 1, month + 9)
    };
    let leaps = year / 4 - year / 100 + year / 400;
    Some(year * 365 + leaps + (month * 153 + 2) / 5 + day)
}

fn is_special(id: &str) -> bool {
    let id = id.to_lowercase();
    let mut words = id.split(|c: char| !c.is_ascii_alphanumeric());
    words.any(|word| SPECIAL.contains(&word))
}

/// What is worth a closer look, best first, and every model only once.
fn suggested(machine: &Machine, all: Vec<Found>, ollama: &Ollama, today: i64) -> Vec<Found> {
    let mut all: Vec<(bool, f64, Found)> = all
        .into_iter()
        .filter(|m| m.tools && !is_special(&m.id))
        .filter(|m| {
            let best = &by_preference(machine, m)[0];
            fit(machine, estimate(m.billions, best)) == Fit::Good
        })
        .map(|m| {
            let best = estimate(m.billions, &by_preference(machine, &m)[0]);
            // What the graphics card can do alone leaves the computer alone.
            let light = needs(best) <= room(machine).0;
            let worth = worth(&m, today) + if light { 0.5 } else { 0.0 };
            (is_after(&m, ollama), worth, m)
        })
        .collect();
    all.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)));
    let mut seen = Vec::new();
    all.retain(|(_, _, m)| {
        let what = m.origin.clone().unwrap_or_else(|| title(m)).to_lowercase();
        let new = !seen.contains(&what);
        seen.push(what);
        new
    });
    all.into_iter().map(|(_, _, m)| m).take(LOOKED_AT).collect()
}

fn is_after(model: &Found, ollama: &Ollama) -> bool {
    ollama.newest.is_some() && !ollama.day.is_empty() && model.since > ollama.day
}

/// Asks what exactly would be downloaded, for all of them at the same time.
fn look_at(machine: &Machine, ollama: &Ollama, web: &Web, models: &[Found]) -> Vec<Candidate> {
    std::thread::scope(|scope| {
        let all: Vec<_> = models
            .iter()
            .map(|model| scope.spawn(move || candidate(machine, ollama, web, model)))
            .collect();
        all.into_iter().filter_map(|t| t.join().ok()?).collect()
    })
}

fn candidate(machine: &Machine, ollama: &Ollama, web: &Web, model: &Found) -> Option<Candidate> {
    let mut best: Option<(String, Exact)> = None;
    // The second one is for when the first turns out larger than expected.
    for kind in by_preference(machine, model).into_iter().take(2) {
        let Ok(exact) = web.exact(&model.id, &kind) else {
            continue;
        };
        let now = fit(machine, exact.bytes);
        if best
            .as_ref()
            .is_none_or(|(_, b)| now < fit(machine, b.bytes))
        {
            best = Some((kind, exact));
        }
        if now == Fit::Good {
            break;
        }
    }
    let (kind, exact) = best?;
    let known = PUBLISHERS.contains(&publisher(model));
    Some(Candidate {
        name: format!("hf.co/{}:{kind}", model.id),
        title: title(model),
        publisher: publisher(model).to_owned(),
        known,
        page: format!("https://huggingface.co/{}", model.id),
        billions: model.billions,
        bytes: exact.bytes,
        needs: needs(exact.bytes) as u64,
        fit: fit(machine, exact.bytes),
        on_graphics: needs(exact.bytes) <= room(machine).0,
        sees: exact.sees,
        tools: exact.tools,
        thinks: model.thinks,
        licence: model.licence.clone(),
        downloads: model.downloads,
        newer: is_after(model, ollama),
    })
}

/// Models with these words in their name, or the best ones for this computer.
pub fn search(web: &Web, url: &str, words: &str) -> Result<Search, String> {
    let words = words.trim();
    let machine = machine::look(&folder());
    let today = crate::clock::now() / crate::clock::DAY;
    // The same count of days as in `days`.
    let today = today + days("1970-01-01").unwrap_or_default();
    std::thread::scope(|scope| {
        let ollama = scope.spawn(|| ollama(web, url));
        let publishers: &[&str] = if words.is_empty() { &PUBLISHERS } else { &[] };
        let lists: Vec<_> = publishers
            .iter()
            .map(|by| scope.spawn(move || web.models("", Some(by), OF_EACH)))
            .collect();
        let mut found = Vec::new();
        let mut problem = None;
        for list in lists {
            match list.join().map_err(|_| "unexpected answer")? {
                Ok(list) => found.extend(list),
                Err(why) => problem = Some(why),
            }
        }
        if !words.is_empty() {
            found = web.models(words, None, SEARCHED)?;
            found.sort_by_key(|m| !PUBLISHERS.contains(&publisher(m)));
            found.truncate(LOOKED_AT + 2);
        } else if let Some(why) = problem.filter(|_| found.is_empty()) {
            return Err(why);
        }
        let ollama = ollama.join().map_err(|_| "unexpected answer")?;
        let have = ollama.clone().unwrap_or_default();
        if words.is_empty() {
            found = suggested(&machine, found, &have, today);
        }
        let mut models = look_at(&machine, &have, web, &found);
        if words.is_empty() {
            models.retain(|m| m.fit <= Fit::Disk);
            // Sorting keeps the order of those that are alike.
            models.sort_by_key(|m| (m.newer, !m.tools, m.fit));
            models.truncate(SHOWN);
        } else {
            models.sort_by_key(|m| m.fit);
        }
        Ok(Search {
            machine,
            ollama,
            models,
        })
    })
}

/// Where Ollama keeps its models.
fn folder() -> PathBuf {
    let own = std::env::var_os("OLLAMA_MODELS").filter(|f| !f.is_empty());
    own.map(PathBuf::from).unwrap_or_else(|| {
        let home = std::env::var_os("USERPROFILE").unwrap_or_default();
        PathBuf::from(home).join(".ollama").join("models")
    })
}

fn ollama(web: &Web, url: &str) -> Option<Ollama> {
    let version = offline::version(url).or_else(installed_version)?;
    const PROJECT: &str = "ollama/ollama";
    let newest = web.newest_release(PROJECT).ok().flatten();
    let newest = newest.filter(|newest| is_newer(newest, &version));
    let day = newest.as_ref().and_then(|_| {
        let release = web.release(PROJECT, &format!("tags/v{version}"));
        Some(release.ok()??.1)
    });
    Some(Ollama {
        version,
        day: day.unwrap_or_default(),
        newest: newest.map(|v| v.trim_start_matches('v').to_owned()),
    })
}

/// Asks the program itself, which works while Ollama is not running.
fn installed_version() -> Option<String> {
    use std::os::windows::process::CommandExt;
    const NO_WINDOW: u32 = 0x0800_0000;
    let program = window::ollama()?.with_file_name("ollama.exe");
    let output = std::process::Command::new(program)
        .arg("--version")
        .creation_flags(NO_WINDOW)
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout).into_owned()
        + &String::from_utf8_lossy(&output.stderr);
    version_in(&text)
}

fn version_in(text: &str) -> Option<String> {
    let mut words = text.split_whitespace().rev();
    let version =
        words.find(|w| w.contains('.') && w.chars().all(|c| c == '.' || c.is_ascii_digit()));
    Some(version?.trim_matches('.').to_owned())
}

#[derive(Clone, Copy, Debug, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    /// Ollama is not running yet.
    Starting,
    Downloading,
    /// It writes its first sentence.
    Testing,
    Ready,
    Cancelled,
    Failed,
}

/// An installation, which goes on while the window shows something else.
#[derive(Clone, Debug, Serialize)]
pub struct Job {
    name: String,
    title: String,
    stage: Stage,
    done: u64,
    total: u64,
    /// Words in a second, once it has been tried.
    speed: Option<f64>,
    /// Why it failed.
    problem: String,
}

#[derive(Default)]
pub struct Installer {
    job: Mutex<Option<Job>>,
    cancel: AtomicBool,
}

impl Installer {
    pub fn job(&self) -> Option<Job> {
        self.job.lock().unwrap().clone()
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    fn change(&self, change: impl FnOnce(&mut Job)) {
        if let Some(job) = self.job.lock().unwrap().as_mut() {
            change(job);
        }
    }

    fn begin(&self, name: String, title: String, total: u64) -> Result<(), String> {
        let mut job = self.job.lock().unwrap();
        let busy = job.as_ref().is_some_and(|j| j.stage < Stage::Ready);
        if busy {
            return Err("another model is being installed".into());
        }
        self.cancel.store(false, Ordering::SeqCst);
        *job = Some(Job {
            name,
            title,
            stage: Stage::Starting,
            done: 0,
            total,
            speed: None,
            problem: String::new(),
        });
        Ok(())
    }

    /// Returns the speed, or `None` if the user has cancelled it.
    fn run(&self, url: &str, name: &str, start: impl Fn()) -> Result<Option<f64>, String> {
        let cancelled = || self.cancel.load(Ordering::SeqCst);
        if offline::version(url).is_none() {
            start();
            let mut tries = 0;
            while offline::version(url).is_none() {
                tries += 1;
                if cancelled() {
                    return Ok(None);
                }
                if tries == 30 {
                    return Err("Ollama does not start".into());
                }
                std::thread::sleep(Duration::from_secs(1));
            }
        }
        self.change(|job| job.stage = Stage::Downloading);
        let complete = offline::pull(url, name, &mut |done, total| {
            self.change(|job| {
                job.done = done;
                job.total = job.total.max(total);
            });
            !cancelled()
        })?;
        if !complete {
            return Ok(None);
        }
        self.change(|job| {
            job.stage = Stage::Testing;
            job.done = job.total;
        });
        // It answers without this too, only worse after long pages.
        if offline::widen(url, name).is_err() {
            crate::log("problem: the model keeps only little in mind");
        }
        let speed = offline::try_out(url, name);
        speed.map(Some).map_err(|why| {
            format!(
                "it is installed, but {why}. You can delete it in the list, or try it again later"
            )
        })
    }
}

/// Only what this file has put together itself.
fn is_ours(name: &str) -> bool {
    let id = name.strip_prefix("hf.co/").and_then(|n| n.split_once(':'));
    id.is_some_and(|(id, kind)| {
        let plain = |c: char| c.is_ascii_alphanumeric() || "_-".contains(c);
        is_name(id) && !kind.is_empty() && kind.len() < 24 && kind.chars().all(plain)
    })
}

/// Downloads a model, tries it out, and lets it step in from then on.
pub fn install(app: &AppHandle, name: String, title: String, bytes: u64) -> Result<(), String> {
    if !is_ours(&name) {
        return Err("that is not a model from Hugging Face".into());
    }
    if fit(&machine::look(&folder()), bytes) >= Fit::Disk {
        return Err("there is no longer enough room for it".into());
    }
    let url = app
        .state::<Eden>()
        .settings
        .lock()
        .unwrap()
        .local_url
        .clone();
    app.state::<Installer>()
        .begin(name.clone(), title.clone(), bytes)?;
    let app = app.clone();
    std::thread::spawn(move || {
        let installer = app.state::<Installer>();
        crate::log("installing a model");
        let result = installer.run(&url, &name, || {
            let _ = window::start_ollama();
        });
        let result = result.and_then(|speed| {
            if speed.is_some() {
                window::choose_offline(&app, &name)?;
            }
            Ok(speed)
        });
        crate::log(match &result {
            Ok(Some(_)) => "the model is ready",
            Ok(None) => "installing the model was cancelled",
            Err(_) => "problem: the model was not installed",
        });
        let (stage, told) = match &result {
            Ok(Some(_)) => (
                Stage::Ready,
                Some((
                    format!("{title} is ready"),
                    "It answers when no other model does.".into(),
                )),
            ),
            Ok(None) => (Stage::Cancelled, None),
            Err(why) => (
                Stage::Failed,
                Some((format!("{title} is not ready"), sentence(why))),
            ),
        };
        installer.change(|job| {
            job.stage = stage;
            match result {
                Ok(speed) => job.speed = speed,
                Err(why) => job.problem = why,
            }
        });
        if let Some((what, detail)) = told {
            let to = app.clone();
            let _ = toast::tell(&what, &detail, move || window::open(&to, "local"));
        }
    });
    Ok(())
}

fn sentence(text: &str) -> String {
    let mut chars = text.chars();
    let first = chars.next().map(|c| c.to_uppercase().to_string());
    format!("{}{}.", first.unwrap_or_default(), chars.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    use eden_hands::machine::Graphics;
    use std::io::{Read, Write};

    fn laptop() -> Machine {
        Machine {
            memory: 16 << 30,
            graphics: Some(Graphics {
                name: "Card".into(),
                memory: 8 << 30,
            }),
            disk_free: 60 << 30,
            ..Default::default()
        }
    }

    fn model(id: &str, billions: f64) -> Found {
        Found {
            id: id.into(),
            origin: None,
            billions,
            downloads: 1000,
            since: "2026-06-01".into(),
            licence: None,
            tools: true,
            thinks: false,
            kinds: ["Q8_0", "Q4_K_M", "Q3_K_M"].map(String::from).into(),
        }
    }

    #[test]
    fn says_what_suits_the_computer() {
        let laptop = laptop();
        let size = |gb: f64| (gb * GB) as u64;
        assert_eq!(fit(&laptop, size(2.5)), Fit::Good);
        assert_eq!(fit(&laptop, size(5.0)), Fit::Good);
        assert_eq!(fit(&laptop, size(9.0)), Fit::Slow);
        assert_eq!(fit(&laptop, size(20.0)), Fit::TooBig);
        let full = Machine {
            disk_free: 5 << 30,
            ..laptop.clone()
        };
        assert_eq!(fit(&full, size(5.0)), Fit::Disk);
        // Room on the disk does not help if it is too large anyway.
        assert_eq!(fit(&full, size(20.0)), Fit::TooBig);
        // Without a graphics card, only small ones are fast enough.
        let plain = Machine {
            graphics: None,
            ..laptop
        };
        assert_eq!(fit(&plain, size(2.5)), Fit::Good);
        assert_eq!(fit(&plain, size(5.0)), Fit::Slow);
        let old = Machine {
            memory: 4 << 30,
            ..plain
        };
        assert_eq!(fit(&old, size(1.0)), Fit::TooBig);
    }

    #[test]
    fn picks_the_kind_that_suits() {
        let first = |billions| by_preference(&laptop(), &model("a/b", billions))[0].clone();
        assert_eq!(first(1.2), "Q8_0");
        assert_eq!(first(4.0), "Q4_K_M");
        // Only the smallest one is still fast enough.
        assert_eq!(first(12.5), "Q3_K_M");
        assert_eq!(first(18.0), "Q4_K_M");
    }

    #[test]
    fn suggests_useful_models_once() {
        let today = days("2026-12-31").unwrap();
        let copy = Found {
            origin: Some("maker/New-8B".into()),
            ..model("unsloth/New-8B-GGUF", 8.0)
        };
        let again = Found {
            downloads: 10,
            id: "bartowski/maker_New-8B-GGUF".into(),
            ..copy.clone()
        };
        let old = Found {
            since: "2025-01-01".into(),
            ..model("Qwen/Old-8B-GGUF", 8.0)
        };
        let mute = Found {
            tools: false,
            ..model("Qwen/Mute-8B-GGUF", 8.0)
        };
        let all = vec![
            again.clone(),
            old,
            mute,
            model("Qwen/Tiny-1B-GGUF", 1.0),
            model("Qwen/Huge-70B-GGUF", 70.0),
            model("unsloth/Some-Coder-8B-GGUF", 8.0),
            copy.clone(),
        ];
        let ids = |ollama: &Ollama| -> Vec<String> {
            let all = suggested(&laptop(), all.clone(), ollama, today);
            all.into_iter().map(|m| m.id).collect()
        };
        let new = Ollama::default();
        assert_eq!(
            ids(&new),
            [
                "unsloth/New-8B-GGUF",
                "Qwen/Old-8B-GGUF",
                "Qwen/Tiny-1B-GGUF"
            ]
        );
        // What an old Ollama may not know comes last.
        let old = Ollama {
            version: "0.17.1".into(),
            day: "2026-02-24".into(),
            newest: Some("0.40.26".into()),
        };
        assert_eq!(ids(&old)[0], "Qwen/Old-8B-GGUF");
        assert_eq!(title(&again), "New 8B");
        let between = |a, b| days(b).unwrap() - days(a).unwrap();
        assert_eq!(between("2026-02-28", "2026-03-01"), 1);
        assert_eq!(between("2028-02-28", "2028-03-01"), 2);
        assert_eq!(between("1970-01-01", "2026-12-31"), 20818);
    }

    #[test]
    fn only_installs_from_hugging_face() {
        assert!(is_ours("hf.co/unsloth/Qwen3-4B-GGUF:UD-Q4_K_XL"));
        for bad in [
            "llama3",
            "hf.co/a:b",
            "hf.co/a/b",
            "hf.co/../b:Q4",
            "evil.example/a/b:Q4",
            "hf.co/a/b/c:Q4",
            "hf.co/a/b:Q4 x",
        ] {
            assert!(!is_ours(bad), "{bad}");
        }
    }

    #[test]
    fn finds_the_version() {
        let text = "Warning: could not connect to a running Ollama instance\nWarning: client version is 0.17.1\n";
        assert_eq!(version_in(text).as_deref(), Some("0.17.1"));
        assert_eq!(
            version_in("ollama version is 0.40.26").as_deref(),
            Some("0.40.26")
        );
        assert_eq!(version_in("nothing here."), None);
    }

    /// Stands in for Ollama. Answers each request with what belongs to its path.
    fn stand_in(pull: &'static str, generate: &'static str) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut request = String::new();
                // The body may come later than the head.
                while !(request.contains("}")
                    || request.starts_with("GET") && request.contains("\r\n\r\n"))
                {
                    let mut part = [0; 4096];
                    let n = stream.read(&mut part).unwrap();
                    request += &String::from_utf8_lossy(&part[..n]);
                }
                let body = match request.split(' ').nth(1).unwrap() {
                    "/api/version" => r#"{"version":"0.17.1"}"#,
                    "/api/pull" => pull,
                    _ => generate,
                };
                let head = "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n";
                let _ = stream.write_all(format!("{head}{body}").as_bytes());
            }
        });
        url
    }

    #[test]
    fn installs_and_tries_a_model() {
        const PULL: &str = "{\"status\":\"pulling manifest\"}\n\
            {\"digest\":\"a\",\"total\":100,\"completed\":40}\n\
            {\"digest\":\"a\",\"total\":100,\"completed\":100}\n\
            {\"digest\":\"b\",\"total\":10,\"completed\":10}\n\
            {\"status\":\"success\"}\n";
        const WRITES: &str = r#"{"response":"Blue.","eval_count":40,"eval_duration":1000000000}"#;
        let install = |pull, generate, cancel| {
            let installer = Installer::default();
            installer.begin("x".into(), "X".into(), 105).unwrap();
            assert!(installer.begin("y".into(), "Y".into(), 1).is_err());
            if cancel {
                installer.cancel();
            }
            let result = installer.run(&stand_in(pull, generate), "x", || panic!("it runs"));
            (result, installer.job().unwrap())
        };
        let (result, job) = install(PULL, WRITES, false);
        assert_eq!(result, Ok(Some(30.0)));
        assert_eq!((job.stage, job.done, job.total), (Stage::Testing, 110, 110));
        assert_eq!(install(PULL, WRITES, true).0, Ok(None));

        let (result, _) = install(
            r#"{"error":"write: no space left on device"}"#,
            WRITES,
            false,
        );
        assert_eq!(result, Err("the disk is full".into()));
        let (result, _) = install(PULL, r#"{"response":""}"#, false);
        assert!(result
            .unwrap_err()
            .starts_with("it is installed, but it did not answer"));
        let (result, _) = install("{\"status\":\"pulling manifest\"}\n", WRITES, false);
        assert!(result
            .unwrap_err()
            .contains("before the model was complete"));
    }

    /// Prints what Eden would suggest for this computer.
    #[test]
    #[ignore = "asks Hugging Face and GitHub"]
    fn looks_for_models() {
        let words = std::env::var("WORDS").unwrap_or_default();
        let found = search(&Web::new(Vec::new()), "http://127.0.0.1:11434/v1", &words).unwrap();
        println!("{:?}\n{:?}", found.machine, found.ollama);
        for m in found.models {
            println!("{m:?}");
        }
    }
}
