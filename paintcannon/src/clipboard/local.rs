use std::process::Command;
use std::time::Duration;

use crate::subprocess::command_with_input_timeout;
use crate::terminal_capabilities::environment::{ClientPlatform, Compositor, LinuxHost};

pub(crate) fn copy_text(text: &str) -> bool {
    ClientPlatform::local().try_copy(text, |program, args, input| {
        let mut command = Command::new(program);
        command.args(args);
        command_with_input_timeout(command, input, Duration::from_millis(500))
            .is_ok_and(|status| status.is_some_and(|status| status.success()))
    })
}

impl ClientPlatform {
    fn try_copy(self, text: &str, mut run: impl FnMut(&str, &[&str], &[u8]) -> bool) -> bool {
        let bytes = text.as_bytes();
        match self {
            Self::MacOs => run("/usr/bin/pbcopy", &[], bytes),
            Self::Linux { compositor, host } => {
                let copied = match compositor {
                    Compositor::Wayland => {
                        run("wl-copy", &["--type", "text/plain;charset=utf-8"], bytes)
                    }
                    Compositor::X11 => {
                        run("xclip", &["-selection", "clipboard", "-in"], bytes)
                            || run("xsel", &["--clipboard", "--input"], bytes)
                    }
                    Compositor::Headless => false,
                };
                if copied || host != LinuxHost::Wsl {
                    return copied;
                }
                // clip.exe can interpret UTF-8 using the Windows console code page.
                // https://github.com/microsoft/WSL/issues/11047
                let utf16: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
                run("clip.exe", &[], &utf16)
            }
            Self::Unknown => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            assert!(platform.try_copy("text", |program, _, _| {
                attempts.push(program.to_owned());
                program == succeeds
            }));
            assert_eq!(attempts, expected);
        }
    }

    #[test]
    fn only_tries_helpers_for_available_displays_and_platform() {
        let linux = |compositor| ClientPlatform::Linux {
            compositor,
            host: LinuxHost::Native,
        };
        for (platform, expected) in [
            (linux(Compositor::Wayland), &["wl-copy"][..]),
            (linux(Compositor::X11), &["xclip", "xsel"]),
            (linux(Compositor::Headless), &[]),
            (ClientPlatform::MacOs, &["/usr/bin/pbcopy"]),
            (ClientPlatform::Unknown, &[]),
        ] {
            let mut attempts = Vec::new();
            assert!(!platform.try_copy("text", |program, _, _| {
                attempts.push(program.to_owned());
                false
            }));
            assert_eq!(attempts, expected);
        }
    }

    #[test]
    fn wsl_sends_utf16le_only_to_clip_exe() {
        let text = "A\n\u{4e2d}\u{1f600}";
        let platform = ClientPlatform::Linux {
            compositor: Compositor::Wayland,
            host: LinuxHost::Wsl,
        };
        assert!(!platform.try_copy(text, |program, args, input| {
            if program == "wl-copy" {
                assert_eq!(input, text.as_bytes());
            } else {
                assert_eq!(program, "clip.exe");
                assert!(args.is_empty());
                assert_eq!(input, b"A\0\n\0\x2d\x4e\x3d\xd8\x00\xde");
            }
            false
        }));
    }
}
