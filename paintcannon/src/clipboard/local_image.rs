//! Image-only fallback for a forwarded paste shortcut. All clipboard backend
//! detection, process I/O and validation run on the native task worker.
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use napi::{Env, Result, Task};
use napi_derive::napi;

use super::{preferred_mime, PasteMode, MAX_BYTES};
use crate::native_event::ClipboardImage;
use crate::subprocess::{command_output_with_limit, executable};
use crate::terminal_capabilities::environment::{
    ClientPlatform, Compositor, Environment, LinuxHost,
};

pub struct LocalPasteImage {
    pub(crate) mode: Option<Arc<Mutex<PasteMode>>>,
}

#[napi]
impl Task for LocalPasteImage {
    type Output = Option<(&'static str, Vec<u8>)>;
    type JsValue = Option<ClipboardImage>;

    fn compute(&mut self) -> Result<Self::Output> {
        let Some(mode) = &self.mode else {
            return Ok(None);
        };
        if !mode
            .lock()
            .is_ok_and(|mode| !mode.enabled && !mode.unfocused)
        {
            return Ok(None);
        }
        Ok(image_reader(&Environment::current(), executable).and_then(ImageReader::read))
    }

    fn resolve(&mut self, _env: Env, data: Self::Output) -> Result<Self::JsValue> {
        Ok(data.map(|(mime, bytes)| ClipboardImage {
            mime_type: mime.into(),
            data: bytes.into(),
        }))
    }
}

pub(super) fn available() -> bool {
    image_reader(&Environment::current(), executable).is_some()
}

#[derive(Debug, PartialEq)]
enum ImageReader {
    Wayland(PathBuf),
    X11(PathBuf),
    MacOs(PathBuf),
    Wsl(PathBuf),
}

fn image_reader(
    environment: &Environment,
    find: impl Fn(&str) -> Option<PathBuf>,
) -> Option<ImageReader> {
    // Check live tmux clients for every read: a remote client may have attached
    // since the last capability monitor tick.
    if !environment.capabilities().local {
        return None;
    }
    match environment.client_platform() {
        ClientPlatform::MacOs => find("osascript").map(ImageReader::MacOs),
        ClientPlatform::Linux { compositor, host } => {
            let native = match compositor {
                Compositor::Wayland => find("wl-paste").map(ImageReader::Wayland),
                Compositor::X11 => find("xclip").map(ImageReader::X11),
                Compositor::Headless => None,
            };
            if native.is_some() || host != LinuxHost::Wsl {
                return native;
            }
            find("powershell.exe").map(ImageReader::Wsl)
        }
        ClientPlatform::Unknown => None,
    }
}

impl ImageReader {
    fn read(self) -> Option<(&'static str, Vec<u8>)> {
        let deadline = Instant::now() + Duration::from_secs(2);
        let command = match self {
            Self::Wayland(path) => {
                let mut list = Command::new(&path);
                list.arg("--list-types");
                let mut command = Command::new(path);
                command.args(["--no-newline", "--type", &image_target(list, deadline)?]);
                command
            }
            Self::X11(path) => {
                let args = ["-selection", "clipboard", "-out", "-target"];
                let mut list = Command::new(&path);
                list.args(args).arg("TARGETS");
                let mut command = Command::new(path);
                command.args(args).arg(image_target(list, deadline)?);
                command
            }
            Self::MacOs(path) => {
                let mut command = Command::new(path);
                command.args(["-e", MAC_IMAGE]);
                command
            }
            Self::Wsl(path) => {
                let mut command = Command::new(path);
                command.args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-STA",
                    "-Command",
                    WSL_IMAGE,
                ]);
                command
            }
        };
        read_image(command, deadline)
    }
}

fn output(command: Command, deadline: Instant, limit: usize) -> Option<Vec<u8>> {
    let timeout = deadline.checked_duration_since(Instant::now())?;
    let output = command_output_with_limit(command, timeout, limit).ok()??;
    output.status.success().then_some(output.stdout)
}

fn image_target(command: Command, deadline: Instant) -> Option<String> {
    let types = output(command, deadline, 64 * 1024)?;
    preferred_mime(&types).filter(|mime| mime.starts_with("image/"))
}

fn read_image(command: Command, deadline: Instant) -> Option<(&'static str, Vec<u8>)> {
    let bytes = output(command, deadline, MAX_BYTES)?;
    // Check the returned data, not just the requested target. The clipboard
    // can change between listing and reading, or return text for an image.
    let mime = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "image/png"
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        "image/jpeg"
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        "image/webp"
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        "image/gif"
    } else {
        return None;
    };
    Some((mime, bytes))
}

// The macOS pasteboard often provides TIFF instead of PNG. Keep image bytes
// binary all the way through stdout; never turn pasteboard text into code.
const MAC_IMAGE: &str = r#"
use framework "AppKit"
use framework "Foundation"
set board to current application's NSPasteboard's generalPasteboard()
set stdout to current application's NSFileHandle's fileHandleWithStandardOutput()
repeat with uti in {"public.png", "public.jpeg", "org.webmproject.webp", "com.compuserve.gif"}
    set imageData to board's dataForType:(contents of uti)
    if imageData is not missing value then
        stdout's writeData:imageData
        return
    end if
end repeat
set tiffData to board's dataForType:"public.tiff"
if tiffData is missing value then return
set bitmap to current application's NSBitmapImageRep's imageRepWithData:tiffData
set pngData to bitmap's representationUsingType:(current application's NSBitmapImageFileTypePNG) |properties|:(current application's NSDictionary's dictionary())
stdout's writeData:pngData
"#;

const WSL_IMAGE: &str = include_str!("local_image.ps1");

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminal_capabilities::Capabilities;

    const WAYLAND: ClientPlatform = ClientPlatform::Linux {
        compositor: Compositor::Wayland,
        host: LinuxHost::Native,
    };

    #[test]
    fn kitty_mode_never_uses_the_local_reader() {
        let mode = PasteMode {
            enabled: true,
            ..Default::default()
        };
        let mut task = LocalPasteImage {
            mode: Some(Arc::new(Mutex::new(mode))),
        };
        assert!(task.compute().unwrap().is_none());
    }

    #[test]
    fn never_looks_up_a_clipboard_helper_for_remote_or_ambiguous_clients() {
        let local = Capabilities {
            local: true,
            ..Default::default()
        };
        let remote = Capabilities::default();
        for env in [
            Environment::from_pairs(&[("SSH_CONNECTION", "remote")]),
            Environment::from_pairs(&[("SSH_CLIENT", "remote")]),
            Environment::from_pairs(&[("SSH_TTY", "/dev/pts/1")]),
            Environment::from_pairs(&[]).with_clients(vec![local, remote]),
            Environment::from_pairs(&[]).with_clients(vec![]),
        ] {
            assert!(
                image_reader(&env.with_platform(WAYLAND), |_| panic!("remote lookup")).is_none()
            );
        }
    }

    #[test]
    fn selects_only_an_available_image_helper_without_reading_the_clipboard() {
        for (platform, expected) in [
            (WAYLAND, ImageReader::Wayland("wl-paste".into())),
            (
                ClientPlatform::Linux {
                    compositor: Compositor::X11,
                    host: LinuxHost::Native,
                },
                ImageReader::X11("xclip".into()),
            ),
            (
                ClientPlatform::Linux {
                    compositor: Compositor::Headless,
                    host: LinuxHost::Wsl,
                },
                ImageReader::Wsl("powershell.exe".into()),
            ),
            (
                ClientPlatform::MacOs,
                ImageReader::MacOs("osascript".into()),
            ),
        ] {
            let env = Environment::from_pairs(&[]).with_platform(platform);
            assert_eq!(image_reader(&env, |name| Some(name.into())), Some(expected));
            assert!(image_reader(&env, |_| None).is_none());
        }
    }

    fn helper(script: &str) -> Command {
        let mut command = Command::new("sh");
        command.args(["-c", script]);
        command
    }

    #[test]
    fn requests_one_supported_image_and_never_reads_text() {
        for (types, expected) in [
            ("image/webp image/png image/gif", Some("image/png")),
            ("text/plain\nimage/gif\nimage/jpeg", Some("image/jpeg")),
            ("image/gif image/webp", Some("image/webp")),
            ("image/gif", Some("image/gif")),
            ("text/plain image/svg+xml", None),
        ] {
            let list = helper(&format!("printf '{types}'"));
            assert_eq!(
                image_target(list, Instant::now() + Duration::from_secs(2)).as_deref(),
                expected
            );
        }
    }

    #[test]
    fn preserves_encoded_images_instead_of_requiring_png() {
        for (script, mime, expected) in [
            (
                r"printf '\211PNG\r\n\032\n\000\377\n'",
                "image/png",
                b"\x89PNG\r\n\x1a\n\0\xff\n".as_slice(),
            ),
            (
                r"printf '\377\330\377\340\000\020JFIF\000'",
                "image/jpeg",
                b"\xff\xd8\xff\xe0\0\x10JFIF\0",
            ),
            (
                r"printf 'RIFF\010\000\000\000WEBPVP8 '",
                "image/webp",
                b"RIFF\x08\0\0\0WEBPVP8 ",
            ),
            (
                r"printf 'GIF89a\001\000\001\000'",
                "image/gif",
                b"GIF89a\x01\0\x01\0",
            ),
            (
                r"printf 'GIF87a\001\000\001\000'",
                "image/gif",
                b"GIF87a\x01\0\x01\0",
            ),
        ] {
            let (actual, bytes) =
                read_image(helper(script), Instant::now() + Duration::from_secs(2)).unwrap();
            assert_eq!(actual, mime);
            assert_eq!(bytes, expected);
        }
    }

    #[test]
    fn rejects_text_and_failed_helpers() {
        for script in [
            "printf text",
            "printf RIFF0000WAVE",
            "printf GIF89a; exit 1",
        ] {
            assert!(read_image(helper(script), Instant::now() + Duration::from_secs(2)).is_none());
        }
    }
}
