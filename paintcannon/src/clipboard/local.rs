use std::process::Command;
use std::time::Duration;

use crate::subprocess::command_with_input_timeout;
use crate::terminal_capabilities::environment::ClientPlatform;

pub(crate) fn copy_text(text: &str) -> bool {
    try_copy(
        ClientPlatform::local(),
        text,
        |name| std::env::var_os(name).is_some_and(|value| !value.is_empty()),
        |program, args, input| {
            let mut command = Command::new(program);
            command.args(args);
            command_with_input_timeout(command, input, Duration::from_millis(500))
                .is_ok_and(|status| status.is_some_and(|status| status.success()))
        },
    )
}

fn try_copy(
    platform: ClientPlatform,
    text: &str,
    has_env: impl Fn(&str) -> bool,
    mut run: impl FnMut(&str, &[&str], &[u8]) -> bool,
) -> bool {
    let bytes = text.as_bytes();
    match platform {
        ClientPlatform::MacOs => run("/usr/bin/pbcopy", &[], bytes),
        ClientPlatform::Linux => {
            if has_env("WAYLAND_DISPLAY")
                && run("wl-copy", &["--type", "text/plain;charset=utf-8"], bytes)
            {
                return true;
            }
            if has_env("DISPLAY")
                && (run("xclip", &["-selection", "clipboard", "-in"], bytes)
                    || run("xsel", &["--clipboard", "--input"], bytes))
            {
                return true;
            }
            if !has_env("WSL_INTEROP") && !has_env("WSL_DISTRO_NAME") {
                return false;
            }
            // clip.exe can interpret UTF-8 using the Windows console code page.
            // https://github.com/microsoft/WSL/issues/11047
            let utf16: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
            run("clip.exe", &[], &utf16)
        }
        ClientPlatform::Unknown => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wsl_tries_wayland_then_x11_then_clip_exe() {
        for (succeeds, expected) in [
            (Some("wl-copy"), &["wl-copy"][..]),
            (Some("xclip"), &["wl-copy", "xclip"]),
            (Some("xsel"), &["wl-copy", "xclip", "xsel"]),
            (Some("clip.exe"), &["wl-copy", "xclip", "xsel", "clip.exe"]),
            (None, &["wl-copy", "xclip", "xsel", "clip.exe"]),
        ] {
            let mut attempts = Vec::new();
            assert_eq!(
                try_copy(
                    ClientPlatform::Linux,
                    "text",
                    |name| matches!(name, "WAYLAND_DISPLAY" | "DISPLAY" | "WSL_INTEROP"),
                    |program, _, _| {
                        attempts.push(program.to_owned());
                        succeeds == Some(program)
                    }
                ),
                succeeds.is_some(),
            );
            assert_eq!(attempts, expected);
        }
    }

    #[test]
    fn only_tries_helpers_for_available_displays_and_platform() {
        for (platform, env, expected) in [
            (
                ClientPlatform::Linux,
                &["WAYLAND_DISPLAY"][..],
                &["wl-copy"][..],
            ),
            (ClientPlatform::Linux, &["DISPLAY"], &["xclip", "xsel"]),
            (ClientPlatform::Linux, &[], &[]),
            (ClientPlatform::Linux, &["WSL_INTEROP"], &["clip.exe"]),
            (ClientPlatform::Linux, &["WSL_DISTRO_NAME"], &["clip.exe"]),
            (ClientPlatform::MacOs, &[], &["/usr/bin/pbcopy"]),
            (ClientPlatform::Unknown, &["DISPLAY"], &[]),
        ] {
            let mut attempts = Vec::new();
            assert!(!try_copy(
                platform,
                "text",
                |name| env.contains(&name),
                |program, _, _| {
                    attempts.push(program.to_owned());
                    false
                }
            ));
            assert_eq!(attempts, expected);
        }
    }

    #[test]
    fn wsl_sends_utf16le_only_to_clip_exe() {
        let text = "A\n\u{4e2d}\u{1f600}";
        assert!(try_copy(
            ClientPlatform::Linux,
            text,
            |name| matches!(name, "WAYLAND_DISPLAY" | "WSL_DISTRO_NAME"),
            |program, args, input| {
                if program == "wl-copy" {
                    assert_eq!(input, text.as_bytes());
                    return false;
                }
                assert_eq!(program, "clip.exe");
                assert!(args.is_empty());
                assert_eq!(input, b"A\0\n\0\x2d\x4e\x3d\xd8\x00\xde");
                true
            }
        ));
    }
}
