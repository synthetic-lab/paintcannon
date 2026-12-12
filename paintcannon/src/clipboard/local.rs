use std::process::Command;
use std::time::Duration;

use crate::subprocess::command_with_input_timeout;
use crate::terminal_capabilities::environment::ClientPlatform;

pub(crate) fn copy_text(text: &str) -> bool {
    let has_display = |name| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    try_copy(
        ClientPlatform::local(),
        has_display("WAYLAND_DISPLAY"),
        has_display("DISPLAY"),
        |program, args| {
            let mut command = Command::new(program);
            command.args(args);
            command_with_input_timeout(command, text.as_bytes(), Duration::from_millis(500))
                .is_ok_and(|status| status.is_some_and(|status| status.success()))
        },
    )
}

fn try_copy(
    platform: ClientPlatform,
    wayland: bool,
    x11: bool,
    mut run: impl FnMut(&str, &[&str]) -> bool,
) -> bool {
    match platform {
        ClientPlatform::MacOs => run("/usr/bin/pbcopy", &[]),
        ClientPlatform::Linux => {
            (wayland && run("wl-copy", &["--type", "text/plain;charset=utf-8"]))
                || (x11
                    && (run("xclip", &["-selection", "clipboard", "-in"])
                        || run("xsel", &["--clipboard", "--input"])))
        }
        ClientPlatform::Unknown => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linux_prefers_wayland_and_tries_x11_tools_on_failure() {
        for (succeeds, expected) in [
            (Some("wl-copy"), &["wl-copy"][..]),
            (Some("xclip"), &["wl-copy", "xclip"]),
            (Some("xsel"), &["wl-copy", "xclip", "xsel"]),
            (None, &["wl-copy", "xclip", "xsel"]),
        ] {
            let mut attempts = Vec::new();
            assert_eq!(
                try_copy(ClientPlatform::Linux, true, true, |program, _| {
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
        for (platform, wayland, x11, expected) in [
            (ClientPlatform::Linux, true, false, &["wl-copy"][..]),
            (ClientPlatform::Linux, false, true, &["xclip", "xsel"]),
            (ClientPlatform::Linux, false, false, &[]),
            (ClientPlatform::MacOs, false, false, &["/usr/bin/pbcopy"]),
            (ClientPlatform::Unknown, true, true, &[]),
        ] {
            let mut attempts = Vec::new();
            assert!(!try_copy(platform, wayland, x11, |program, _| {
                attempts.push(program.to_owned());
                false
            }));
            assert_eq!(attempts, expected);
        }
    }
}
