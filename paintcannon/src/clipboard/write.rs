use std::io::{self, Write};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crossbeam_channel::{unbounded, Receiver, Sender};
use tempfile::NamedTempFile;
use termprofile::EnvVarSource;

use crate::subprocess::{command_output_with_timeout, command_success_with_input};
use crate::terminal::{base64_encode, has_terminal_name};
use crate::terminal_capabilities::SSH_MARKERS;

const COMMAND_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_OSC52_ENCODED_LENGTH: usize = 100_000;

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
    headless: bool,
    wsl: bool,
    windows_terminal: bool,
    unavailable: &'static str,
}

impl ClipboardRoutes {
    // Pi tries desktop tools in order, then WSL interop, and forwards remote or headless copies via OSC 52.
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
        // WSL can omit shell markers. Pi also checks the kernel version in that case.
        // https://github.com/earendil-works/pi/pull/12634
        let wsl = os == "linux"
            && (["WSL_DISTRO_NAME", "WSL_INTEROP", "WSLENV"]
                .into_iter()
                .any(set)
                || std::fs::read_to_string("/proc/version")
                    .is_ok_and(|release| release.to_ascii_lowercase().contains("microsoft")));
        Self {
            tools,
            remote: SSH_MARKERS.into_iter().any(set)
                || set("MOSH_CONNECTION")
                || env.var("PAINTCANNON_CLIPBOARD_OSC52").as_deref() == Some("1"),
            multiplexer: ["TMUX", "TMUX_PANE", "STY", "ZELLIJ", "ZELLIJ_SESSION_NAME"]
                .into_iter()
                .any(set)
                || has_terminal_name(env, &["tmux", "screen", "zellij"]),
            headless: os == "linux" && !wayland && !x11 && !termux,
            wsl,
            windows_terminal: set("WT_SESSION"),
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

    fn copy(&mut self, text: &str, terminal: &mut impl Write, stopped: &AtomicBool) -> CopyOutcome {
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
        if !copied && self.wsl {
            if self.windows_terminal && emit_osc52(text, terminal).is_ok() {
                return CopyOutcome::Unconfirmed;
            }
            copied = copy_via_windows_clipboard(text, stopped).unwrap_or(false);
        }
        if stopped.load(Ordering::Relaxed) {
            return CopyOutcome::Failed("Clipboard write cancelled");
        }
        if self.remote || (!copied && self.headless) {
            return match emit_osc52(text, terminal) {
                Ok(()) => CopyOutcome::Unconfirmed,
                Err(reason) => CopyOutcome::Failed(reason),
            };
        }
        match (copied, self.multiplexer) {
            (true, false) => CopyOutcome::Confirmed,
            (true, true) => CopyOutcome::Unconfirmed,
            (false, _) => CopyOutcome::Failed(self.unavailable),
        }
    }
}

fn emit_osc52(text: &str, terminal: &mut impl Write) -> Result<(), &'static str> {
    if text.len().div_ceil(3) > MAX_OSC52_ENCODED_LENGTH / 4 {
        return Err("Clipboard unavailable. Text exceeds the OSC 52 size limit");
    }
    let sequence = format!("\x1b]52;c;{}\x07", base64_encode(text.as_bytes()));
    terminal
        .write_all(sequence.as_bytes())
        .and_then(|()| terminal.flush())
        .map_err(|_| "Clipboard unavailable. Writing OSC 52 to the terminal failed")
}

// Pi passes UTF-8 through a private file because Windows clipboard helpers decode stdin using the console code page.
// https://github.com/earendil-works/pi/blob/main/packages/coding-agent/src/utils/clipboard.ts#L29-L51
fn copy_via_windows_clipboard(text: &str, stopped: &AtomicBool) -> io::Result<bool> {
    let mut file = NamedTempFile::new()?;
    file.write_all(text.as_bytes())?;
    let mut convert = Command::new("wslpath");
    convert.arg("-w").arg(file.path());
    let Some(output) = command_output_with_timeout(convert, Duration::from_secs(1))?
        .filter(|output| output.status.success())
    else {
        return Ok(false);
    };
    let path = std::str::from_utf8(&output.stdout).map_err(io::Error::other)?;
    let path = path.trim_end_matches(['\r', '\n']);
    if path.is_empty() || stopped.load(Ordering::Relaxed) {
        return Ok(false);
    }
    let script = format!(
        "$ErrorActionPreference = 'Stop'; Set-Clipboard -Value ([System.IO.File]::ReadAllText('{}', [System.Text.Encoding]::UTF8))",
        path.replace('\'', "''")
    );
    let mut command = Command::new("powershell.exe");
    command.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
    command_success_with_input(&mut command, &[], COMMAND_TIMEOUT, stopped)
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
                        .copy(&request.text, &mut io::stdout(), &stop_worker);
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
            assert_eq!(
                routes.copy("selected\n", &mut io::sink(), &stopped),
                expected
            );
            assert!(matches!(
                routes.copy("other\n", &mut io::sink(), &stopped),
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
        let mut terminal = Vec::new();
        let stopped = AtomicBool::new(false);
        assert_eq!(
            routes.copy(text, &mut terminal, &stopped),
            CopyOutcome::Confirmed
        );
        assert_eq!(fs::read_to_string(&value).unwrap(), text);
        assert_eq!(
            fs::read_to_string(log).unwrap(),
            "wl-copy -t text/plain\nxclip -selection clipboard\nxsel --clipboard --input\n"
        );
        fs::remove_file(bin.path().join("xsel")).unwrap();
        assert!(matches!(
            routes.copy("new", &mut terminal, &stopped),
            CopyOutcome::Failed(_)
        ));
        assert!(terminal.is_empty());
        assert_eq!(fs::read_to_string(value).unwrap(), text);
    }

    #[test]
    fn remote_copy_also_sends_to_the_terminal_after_a_successful_host_write() {
        for marker in ["SSH_TTY", "MOSH_CONNECTION", "PAINTCANNON_CLIPBOARD_OSC52"] {
            let stored = NamedTempFile::new().unwrap();
            let mut routes = ClipboardRoutes::detect("macos", &HashMap::from([(marker, "1")]));
            let mut host = Command::new("sh");
            host.args(["-c", "cat > \"$VALUE\""])
                .env("VALUE", stored.path());
            routes.tools = vec![ClipboardTool::Command(host)];
            let mut terminal = Vec::new();
            assert_eq!(
                routes.copy("café", &mut terminal, &AtomicBool::new(false)),
                CopyOutcome::Unconfirmed
            );
            assert_eq!(fs::read_to_string(stored.path()).unwrap(), "café");
            assert_eq!(terminal, b"\x1b]52;c;Y2Fmw6k=\x07");
        }
    }

    #[test]
    fn headless_terminal_copy_enforces_the_encoded_limit_without_truncating_text() {
        let mut routes = ClipboardRoutes::detect("linux", &HashMap::<&str, &str>::new());
        routes.wsl = false;
        let stopped = AtomicBool::new(false);
        let mut terminal = Vec::new();
        let mut text = "雪".repeat(25_000);
        assert_eq!(
            routes.copy(&text, &mut terminal, &stopped),
            CopyOutcome::Unconfirmed
        );
        assert_eq!(
            terminal.len(),
            b"\x1b]52;c;\x07".len() + MAX_OSC52_ENCODED_LENGTH
        );
        terminal.clear();
        text.push('x');
        assert!(matches!(
            routes.copy(&text, &mut terminal, &stopped),
            CopyOutcome::Failed(_)
        ));
        assert!(terminal.is_empty());
    }
}
