use std::borrow::Cow;
use std::process::Command;
use std::time::Duration;

use crate::subprocess::command_with_input_timeout;
use crate::terminal_capabilities::environment::{ClientPlatform, Compositor, LinuxHost};

const CLIP_EXE: &str = "clip.exe";

pub(crate) fn copy_text(text: &str) -> bool {
    ClientPlatform::local().try_copy(|program, args| {
        let mut command = Command::new(program);
        command.args(args);
        let input = clipboard_input(program, text);
        command_with_input_timeout(command, &input, Duration::from_millis(500))
            .is_ok_and(|status| status.is_some_and(|status| status.success()))
    })
}

fn clipboard_input<'a>(program: &str, text: &'a str) -> Cow<'a, [u8]> {
    if program == CLIP_EXE {
        // clip.exe can interpret UTF-8 using the Windows console code page.
        // https://github.com/microsoft/WSL/issues/11047
        Cow::Owned(text.encode_utf16().flat_map(u16::to_le_bytes).collect())
    } else {
        Cow::Borrowed(text.as_bytes())
    }
}

impl ClientPlatform {
    fn try_copy(self, mut run: impl FnMut(&str, &[&str]) -> bool) -> bool {
        match self {
            Self::MacOs => run("/usr/bin/pbcopy", &[]),
            Self::Linux { compositor, host } => {
                let copied = match compositor {
                    Compositor::Wayland => run("wl-copy", &["--type", "text/plain;charset=utf-8"]),
                    Compositor::X11 => {
                        run("xclip", &["-selection", "clipboard", "-in"])
                            || run("xsel", &["--clipboard", "--input"])
                    }
                    Compositor::Headless => false,
                };
                copied || (host == LinuxHost::Wsl && run(CLIP_EXE, &[]))
            }
            Self::Unknown => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn linux(compositor: Compositor) -> ClientPlatform {
        ClientPlatform::Linux {
            compositor,
            host: LinuxHost::Native,
        }
    }

    #[test]
    fn x11_tries_xsel_only_if_xclip_fails() {
        for (succeeds, expected) in [
            (Some("xclip"), &["xclip"][..]),
            (Some("xsel"), &["xclip", "xsel"]),
            (None, &["xclip", "xsel"]),
        ] {
            let mut attempts = Vec::new();
            assert_eq!(
                linux(Compositor::X11).try_copy(|program, _| {
                    attempts.push(program.to_owned());
                    succeeds == Some(program)
                }),
                succeeds.is_some(),
            );
            assert_eq!(attempts, expected);
        }
    }

    #[test]
    fn only_tries_helpers_for_available_displays_and_platform() {
        for (platform, expected) in [
            (linux(Compositor::Wayland), &["wl-copy"][..]),
            (linux(Compositor::X11), &["xclip", "xsel"]),
            (linux(Compositor::Headless), &[]),
            (ClientPlatform::MacOs, &["/usr/bin/pbcopy"]),
            (ClientPlatform::Unknown, &[]),
        ] {
            let mut attempts = Vec::new();
            assert!(!platform.try_copy(|program, _| {
                attempts.push(program.to_owned());
                false
            }));
            assert_eq!(attempts, expected);
        }
    }

    #[test]
    fn wsl_stops_at_the_first_successful_helper() {
        for (compositor, succeeds, expected) in [
            (Compositor::Wayland, "wl-copy", &["wl-copy"][..]),
            (Compositor::Wayland, "clip.exe", &["wl-copy", "clip.exe"]),
            (Compositor::X11, "xclip", &["xclip"]),
            (Compositor::X11, "xsel", &["xclip", "xsel"]),
            (Compositor::X11, "clip.exe", &["xclip", "xsel", "clip.exe"]),
            (Compositor::Headless, "clip.exe", &["clip.exe"]),
        ] {
            let platform = ClientPlatform::Linux {
                compositor,
                host: LinuxHost::Wsl,
            };
            let mut attempts = Vec::new();
            assert!(platform.try_copy(|program, _| {
                attempts.push(program.to_owned());
                program == succeeds
            }));
            assert_eq!(attempts, expected);
        }
    }

    #[test]
    fn wsl_sends_utf16le_only_to_clip_exe() {
        let text = "A\n\u{4e2d}\u{1f600}";
        assert_eq!(clipboard_input("wl-copy", text), text.as_bytes());
        assert_eq!(
            clipboard_input("clip.exe", text).as_ref(),
            b"A\0\n\0\x2d\x4e\x3d\xd8\x00\xde"
        );
    }
}
