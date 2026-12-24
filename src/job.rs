//! Other programs that do some of the work. They run without a window and
//! never outlive the app.

use anyhow::{Context, Result, bail};
use std::ffi::OsStr;
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

/// A command that does not flash a black window on the screen.
pub fn hidden(program: impl AsRef<OsStr>) -> Command {
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// A running program. Dropping it stops the program, so a cancelled export
/// never leaves one behind.
pub struct Job {
    name: &'static str,
    pub(crate) child: Child,
    errors: Option<JoinHandle<String>>,
}

impl Job {
    pub fn start(name: &'static str, command: &mut Command) -> Result<Self> {
        let mut child = command
            .stderr(Stdio::piped())
            .spawn()
            .with_context(|| format!("Could not start {name}"))?;
        let mut stderr = child
            .stderr
            .take()
            .with_context(|| format!("{name} has no error output"))?;
        // Read on its own thread, or a chatty program would block for ever.
        let errors = std::thread::spawn(move || {
            let mut kept = Vec::new();
            let mut chunk = [0u8; 2048];
            while let Ok(n @ 1..) = stderr.read(&mut chunk) {
                kept.extend_from_slice(&chunk[..n]);
                let extra = kept.len().saturating_sub(8192);
                kept.drain(..extra);
            }
            String::from_utf8_lossy(&kept).into_owned()
        });
        Ok(Self {
            name,
            child,
            errors: Some(errors),
        })
    }

    /// Waits for the end, and turns a failure into the program's last words.
    pub fn finish(self, cancel: &AtomicBool) -> Result<()> {
        self.watch(cancel, || {})
    }

    /// Like `finish`, calling `look` again and again meanwhile.
    pub fn watch(mut self, cancel: &AtomicBool, mut look: impl FnMut()) -> Result<()> {
        let status = loop {
            if let Some(status) = self.child.try_wait()? {
                break status;
            }
            if cancel.load(Ordering::Relaxed) {
                bail!("Cancelled");
            }
            look();
            std::thread::sleep(Duration::from_millis(15));
        };
        let said = self
            .errors
            .take()
            .and_then(|e| e.join().ok())
            .unwrap_or_default();
        if status.success() {
            return Ok(());
        }
        let reason = said.lines().rev().find(|l| !l.trim().is_empty());
        bail!(
            "{} stopped: {}",
            self.name,
            reason.unwrap_or("no reason given").trim()
        )
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        // Already finished is fine; there is nothing more to stop.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
