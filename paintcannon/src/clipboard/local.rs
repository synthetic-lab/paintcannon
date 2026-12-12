use std::process::Command;
use std::time::Duration;

use crate::subprocess::command_with_input_timeout;
use crate::terminal_capabilities::environment::{ClientPlatform, Compositor};

pub(crate) fn copy_text(text: &str) -> bool {
    ClientPlatform::local().try_copy(|program, args| {
        let mut command = Command::new(program);
        command.args(args);
        command_with_input_timeout(command, text.as_bytes(), Duration::from_millis(500))
            .is_ok_and(|status| status.is_some_and(|status| status.success()))
    })
}

impl ClientPlatform {
    fn try_copy(self, mut run: impl FnMut(&str, &[&str]) -> bool) -> bool {
        match self {
            Self::MacOs => run("/usr/bin/pbcopy", &[]),
            Self::Linux(Compositor::Wayland) => {
                run("wl-copy", &["--type", "text/plain;charset=utf-8"])
            }
            Self::Linux(Compositor::X11) => {
                run("xclip", &["-selection", "clipboard", "-in"])
                    || run("xsel", &["--clipboard", "--input"])
            }
            Self::Linux(Compositor::Headless) | Self::Unknown => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn x11_tries_xsel_only_if_xclip_fails() {
        for (succeeds, expected) in [
            (Some("xclip"), &["xclip"][..]),
            (Some("xsel"), &["xclip", "xsel"]),
            (None, &["xclip", "xsel"]),
        ] {
            let mut attempts = Vec::new();
            assert_eq!(
                ClientPlatform::Linux(Compositor::X11).try_copy(|program, _| {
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
            (ClientPlatform::Linux(Compositor::Wayland), &["wl-copy"][..]),
            (ClientPlatform::Linux(Compositor::X11), &["xclip", "xsel"]),
            (ClientPlatform::Linux(Compositor::Headless), &[]),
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
}
