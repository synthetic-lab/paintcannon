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
    unavailable: &'static str,
}

impl ClipboardRoutes {
    // Pi tries the available desktop clipboard tools in order.
    // https://github.com/earendil-works/pi/blob/main/packages/coding-agent/src/utils/clipboard.ts
    fn detect(os: &str, env: &impl EnvVarSource) -> Self {
        let set = |key| env.var(key).is_some_and(|value| !value.is_empty());
        let termux = set("TERMUX_VERSION");
        let wayland = set("WAYLAND_DISPLAY");
        let x11 = set("DISPLAY");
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
            _ => {
                if termux {
                    tools.push(ClipboardTool::Command(Command::new("termux-clipboard-set")));
                }
                if wayland {
                    let mut command = Command::new("wl-copy");
                    command.args(["-t", "text/plain"]);
                    // Each seat has its own clipboard. A missing --seat lets wl-copy choose one.
                    // https://github.com/bugaevc/wl-clipboard/blob/v2.2.1/data/wl-clipboard.1#L71-L83
                    if let Some(seat) = env.var("XDG_SEAT").filter(|seat| !seat.is_empty()) {
                        command.args(["--seat", &seat]);
                    }
                    tools.push(ClipboardTool::Command(command));
                }
                if x11 {
                    let mut xclip = Command::new("xclip");
                    xclip.args(["-selection", "clipboard"]);
                    tools.push(ClipboardTool::Command(xclip));
                    let mut xsel = Command::new("xsel");
                    xsel.args(["--clipboard", "--input"]);
                    tools.push(ClipboardTool::Command(xsel));
                }
            }
        }
        Self {
            tools,
            remote: SSH_MARKERS.into_iter().any(set) || set("MOSH_CONNECTION"),
            multiplexer: ["TMUX", "TMUX_PANE", "STY", "ZELLIJ", "ZELLIJ_SESSION_NAME"]
                .into_iter()
                .any(set)
                || has_terminal_name(env, &["tmux", "screen", "zellij"]),
            unavailable: if termux {
                "Clipboard unavailable. Install the Termux:API app and termux-api package"
            } else if wayland {
                "Clipboard unavailable. Install wl-clipboard or check Wayland access"
            } else if x11 {
                "Clipboard unavailable. Install xclip or xsel, or check X11 access"
            } else {
                "Clipboard unavailable"
            },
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
            (false, _) => CopyOutcome::Failed(self.unavailable),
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
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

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

    #[test]
    fn desktop_falls_through_available_displays_and_preserves_utf8() {
        let bin = tempfile::tempdir().unwrap();
        let log = bin.path().join("calls");
        let value = bin.path().join("value");
        for (program, script) in [
            ("wl-copy", "exit 1"),
            ("xclip", "exit 1"),
            ("xsel", "exec /bin/cat > \"$VALUE\""),
        ] {
            let path = bin.path().join(program);
            fs::write(
                &path,
                format!("#!/bin/sh\necho \"{program} $*\" >> \"$LOG\"\n{script}\n"),
            )
            .unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
        }
        let mut routes = ClipboardRoutes::detect(
            "linux",
            &HashMap::from([("WAYLAND_DISPLAY", "wayland-0"), ("DISPLAY", ":0")]),
        );
        for tool in &mut routes.tools {
            let ClipboardTool::Command(command) = tool else {
                panic!("expected a Linux helper")
            };
            command
                .env("PATH", bin.path())
                .env("LOG", &log)
                .env("VALUE", &value);
        }
        let text = "café\n雪\n";
        let stopped = AtomicBool::new(false);
        assert_eq!(routes.copy(text, &stopped), CopyOutcome::Confirmed);
        assert_eq!(fs::read_to_string(&value).unwrap(), text);
        assert_eq!(
            fs::read_to_string(log).unwrap(),
            "wl-copy -t text/plain\nxclip -selection clipboard\nxsel --clipboard --input\n"
        );
        fs::remove_file(bin.path().join("xsel")).unwrap();
        assert!(matches!(
            routes.copy("new", &stopped),
            CopyOutcome::Failed(_)
        ));
        assert_eq!(fs::read_to_string(value).unwrap(), text);
    }
}
