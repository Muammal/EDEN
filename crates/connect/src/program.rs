//! A service that is a program on this computer. It reads requests from its
//! input and writes the answers to its output, one on each line.

use super::{cut, failed, Error, Line, Result};
use eden_hands::noca::Job;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub struct Program {
    /// Ends everything the program has started when it is dropped.
    _job: Job,
    child: Child,
    input: ChildStdin,
    output: Receiver<Value>,
    /// The last thing it complained about.
    complaint: Arc<Mutex<String>>,
}

/// Where a program is that is called by its name only, such as "npx".
fn find(command: &str) -> Option<PathBuf> {
    let path = Path::new(command);
    if path.is_absolute() {
        return path.is_file().then(|| path.to_owned());
    }
    if path.components().count() != 1 {
        return None;
    }
    let folders = std::env::var_os("PATH")?;
    std::env::split_paths(&folders)
        .filter(|folder| folder.is_absolute())
        .flat_map(|folder| ["exe", "cmd", "bat"].map(|end| folder.join(format!("{command}.{end}"))))
        .chain(
            std::env::split_paths(&folders)
                .map(|folder| folder.join(command))
                .filter(|p| p.extension().is_some()),
        )
        .find(|p| p.is_file())
}

/// Is there a program with this name?
pub fn is_there(command: &str) -> bool {
    find(command).is_some()
}

impl Program {
    pub fn start(command: &str, arguments: &[String]) -> Result<Self> {
        let program =
            find(command).ok_or_else(|| failed(format!("there is no program called {command}")))?;
        let mut child = Command::new(program)
            .args(arguments)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| failed(format!("the program did not start: {e}")))?;
        let job = match Job::around(&child) {
            Ok(job) => job,
            Err(error) => {
                let _ = child.kill();
                return Err(failed(format!("the program did not start: {error}")));
            }
        };
        let (Some(input), Some(out), Some(err)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            return Err(failed("the program did not start"));
        };
        let (tx, output) = channel();
        std::thread::spawn(move || {
            // Some programs also write other things there.
            for line in BufReader::new(out).lines().map_while(|l| l.ok()) {
                if let Ok(message) = serde_json::from_str::<Value>(&line) {
                    if tx.send(message).is_err() {
                        break;
                    }
                }
            }
        });
        let complaint = Arc::<Mutex<String>>::default();
        let last = complaint.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(err).split(b'\n').map_while(|l| l.ok()) {
                let line = String::from_utf8_lossy(&line).trim().to_owned();
                if !line.is_empty() {
                    *last.lock().unwrap() = cut(&line, 200);
                }
            }
        });
        Ok(Self {
            _job: job,
            child,
            input,
            output,
            complaint,
        })
    }

    fn ended(&mut self) -> Error {
        let _ = self.child.kill();
        // Its last words may still be on the way.
        std::thread::sleep(Duration::from_millis(100));
        let why = self.complaint.lock().unwrap().clone();
        Error::Closed(match why.is_empty() {
            true => "the program has ended".into(),
            false => format!("the program has ended: {why}"),
        })
    }
}

impl Line for Program {
    fn ask(&mut self, request: &Value, wait: Duration) -> Result<Value> {
        self.tell(request)?;
        let until = Instant::now() + wait;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            let message = match self.output.recv_timeout(left) {
                Ok(message) => message,
                Err(RecvTimeoutError::Timeout) => {
                    return Err(Error::Closed("it took too long to answer".into()))
                }
                Err(RecvTimeoutError::Disconnected) => return Err(self.ended()),
            };
            let id = message["id"].clone();
            match message["method"].as_str() {
                None if id == request["id"] => return Ok(message),
                Some("ping") if !id.is_null() => {
                    self.tell(&json!({ "jsonrpc": "2.0", "id": id, "result": {} }))?;
                }
                Some(_) if !id.is_null() => {
                    let error = json!({ "code": -32601, "message": "Not supported" });
                    self.tell(&json!({ "jsonrpc": "2.0", "id": id, "error": error }))?;
                }
                _ => {}
            }
        }
    }

    fn tell(&mut self, message: &Value) -> Result<()> {
        let sent = writeln!(self.input, "{message}").and_then(|()| self.input.flush());
        sent.map_err(|_| self.ended())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_programs_by_name() {
        assert!(is_there("cmd") && is_there("cmd.exe"));
        assert!(!is_there("no-such-program") && !is_there("..\\cmd"));
        assert!(matches!(
            Program::start("no-such-program", &[]),
            Err(Error::Failed(_))
        ));
    }

    #[test]
    fn a_program_that_ends_says_why() {
        let arguments = ["/c", "echo It is broken 1>&2"].map(str::to_owned);
        let mut program = Program::start("cmd", &arguments).unwrap();
        let asked = program.ask(&json!({ "id": 1 }), Duration::from_secs(10));
        let Err(Error::Closed(why)) = asked else {
            panic!("{asked:?}");
        };
        assert_eq!(why, "the program has ended: It is broken");
    }
}
