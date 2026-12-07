use std::io;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crossbeam_channel::{unbounded, Receiver, Sender};
use termprofile::EnvVarSource;

use crate::subprocess::command_success_with_input;
use crate::terminal::has_terminal_name;
use crate::terminal_capabilities::SSH_MARKERS;

const COMMAND_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum CopyOutcome {
    Confirmed,
    Unconfirmed,
    Failed(&'static str),
}

impl CopyOutcome {
    pub(crate) fn message(&self) -> Option<&'static str> {
        match self {
            Self::Confirmed => None,
            Self::Unconfirmed => Some("Clipboard delivery to the terminal is unconfirmed"),
            Self::Failed(message) => Some(message),
        }
    }
}

enum ClipboardTool {
    Native,
    Command(Command),
}

struct ClipboardRoutes {
    tools: Vec<ClipboardTool>,
    remote: bool,
    multiplexer: bool,
}

impl ClipboardRoutes {
    // Pi tries the available desktop clipboard tools in order.
    // https://github.com/earendil-works/pi/blob/main/packages/coding-agent/src/utils/clipboard.ts
    fn detect(os: &str, env: &impl EnvVarSource) -> Self {
        let set = |key| env.var(key).is_some_and(|value| !value.is_empty());
        let mut tools = Vec::new();
        match os {
            "macos" => {
                tools.push(ClipboardTool::Native);
                // pbcopy uses the locale to decode text for the general pasteboard.
                // https://man.freebsd.org/cgi/man.cgi?query=pbcopy&manpath=macOS+26.7
                let mut command = Command::new("/usr/bin/pbcopy");
                command.env("LC_ALL", "en_US.UTF-8");
                tools.push(ClipboardTool::Command(command));
            }
            "windows" => {
                tools.push(ClipboardTool::Native);
                tools.push(ClipboardTool::Command(Command::new("clip.exe")));
            }
            _ => {}
        }
        Self {
            tools,
            remote: SSH_MARKERS.into_iter().any(set) || set("MOSH_CONNECTION"),
            multiplexer: ["TMUX", "TMUX_PANE", "STY", "ZELLIJ", "ZELLIJ_SESSION_NAME"]
                .into_iter()
                .any(set)
                || has_terminal_name(env, &["tmux", "screen", "zellij"]),
        }
    }

    fn copy(&mut self, text: &str, stopped: &AtomicBool) -> CopyOutcome {
        if self.remote {
            return CopyOutcome::Failed("Clipboard unavailable");
        }
        let mut copied = false;
        for tool in &mut self.tools {
            if stopped.load(Ordering::Relaxed) {
                break;
            }
            copied = match tool {
                // arboard writes plain text to the system clipboard on macOS and Windows.
                // https://docs.rs/arboard/3.7.0/arboard/struct.Clipboard.html#method.set_text
                #[cfg(any(target_os = "macos", target_os = "windows"))]
                ClipboardTool::Native => arboard::Clipboard::new()
                    .and_then(|mut clipboard| clipboard.set_text(text))
                    .is_ok(),
                #[cfg(not(any(target_os = "macos", target_os = "windows")))]
                ClipboardTool::Native => false,
                ClipboardTool::Command(command) => {
                    command_success_with_input(command, text.as_bytes(), COMMAND_TIMEOUT, stopped)
                        .unwrap_or(false)
                }
            };
            if copied {
                break;
            }
        }
        if stopped.load(Ordering::Relaxed) {
            return CopyOutcome::Failed("Clipboard write cancelled");
        }
        match (copied, self.multiplexer) {
            (true, false) => CopyOutcome::Confirmed,
            (true, true) => CopyOutcome::Unconfirmed,
            (false, _) => CopyOutcome::Failed("Clipboard unavailable"),
        }
    }
}

pub(crate) struct CopyRequest {
    pub(crate) selection: u64,
    pub(crate) text: String,
}

pub(crate) struct ClipboardWriter {
    requests: Sender<CopyRequest>,
    pub(crate) completed: Receiver<(CopyRequest, CopyOutcome)>,
    stopped: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

impl ClipboardWriter {
    pub(crate) fn start() -> io::Result<Self> {
        let (requests, incoming) = unbounded::<CopyRequest>();
        let (results, completed) = unbounded();
        let stopped = Arc::new(AtomicBool::new(false));
        let stop_worker = Arc::clone(&stopped);
        let thread = thread::Builder::new()
            .name("clipboard".into())
            .spawn(move || {
                for request in incoming {
                    if stop_worker.load(Ordering::Relaxed) {
                        break;
                    }
                    let outcome = ClipboardRoutes::detect(std::env::consts::OS, &termprofile::Env)
                        .copy(&request.text, &stop_worker);
                    if results.send((request, outcome)).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Self {
            requests,
            completed,
            stopped,
            thread,
        })
    }

    pub(crate) fn submit(&self, request: CopyRequest) -> Result<(), CopyRequest> {
        self.requests.send(request).map_err(|error| error.0)
    }

    pub(crate) fn shutdown(self) {
        drop(self.requests);
        let deadline = Instant::now() + COMMAND_TIMEOUT;
        while self.completed.recv_deadline(deadline).is_ok() {}
        self.stopped.store(true, Ordering::Relaxed);
        let _ = self.thread.join();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn system_clipboard_confirmation_does_not_require_a_terminal_identity() {
        for (env, expected) in [
            (HashMap::new(), CopyOutcome::Confirmed),
            (
                HashMap::from([("TERM_PROGRAM", "unknown")]),
                CopyOutcome::Confirmed,
            ),
            (
                HashMap::from([("TMUX", "socket")]),
                CopyOutcome::Unconfirmed,
            ),
            (
                HashMap::from([("SSH_TTY", "/dev/pts/0")]),
                CopyOutcome::Failed("Clipboard unavailable"),
            ),
        ] {
            let mut routes = ClipboardRoutes::detect("macos", &env);
            routes.tools.retain_mut(|tool| {
                let ClipboardTool::Command(command) = tool else {
                    return false;
                };
                *command = Command::new("grep");
                command.args(["-qx", "selected"]);
                true
            });
            let stopped = AtomicBool::new(false);
            assert_eq!(routes.copy("selected\n", &stopped), expected);
            assert!(matches!(
                routes.copy("other\n", &stopped),
                CopyOutcome::Failed(_)
            ));
        }
    }
}
