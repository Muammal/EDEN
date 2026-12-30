//! Eden's side of the speech worker.

use crate::protocol::{FromWorker, ToWorker, Turn};
use anyhow::{Context, Result};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};

/// The worker process. Dropping this closes its stdin, which makes it exit.
pub struct Worker {
    stdin: ChildStdin,
    child: Child,
}

impl Worker {
    /// `program` must call [`crate::worker::run`] when its first argument is `flag`.
    /// `on_message` gets `None` once the worker has exited.
    pub fn start(
        program: &Path,
        flag: &str,
        data: &Path,
        voice: &str,
        speed: f32,
        on_message: impl Fn(Option<(Turn, FromWorker)>) + Send + 'static,
    ) -> Result<Self> {
        // The pronunciation data unpacks itself into the temp folder, where Windows
        // cleans up. Give it a folder that lasts.
        let temp = data.join("cache");
        std::fs::create_dir_all(&temp)?;
        let mut command = Command::new(program);
        command
            .arg(flag)
            .arg(data.join("models"))
            .arg(voice)
            .arg(speed.to_string())
            .env("TEMP", &temp)
            .env("TMP", &temp)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command.spawn().context("the speech worker did not start")?;
        let stdin = child.stdin.take().context("no pipe to the speech worker")?;
        let mut stdout = child
            .stdout
            .take()
            .context("no pipe from the speech worker")?;
        std::thread::spawn(move || {
            while let Ok(message) = FromWorker::read(&mut stdout) {
                on_message(Some(message));
            }
            on_message(None);
        });
        Ok(Self { stdin, child })
    }

    pub fn id(&self) -> u32 {
        self.child.id()
    }

    pub fn send(&mut self, turn: Turn, message: ToWorker) -> Result<()> {
        message.write(&mut self.stdin, turn)
    }
}
