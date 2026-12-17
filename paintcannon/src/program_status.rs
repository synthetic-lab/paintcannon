//! OSC 7501: https://www.superlogical.com/rex/docs/build/program-status
use napi::{Error, Result};
use napi_derive::napi;

use crate::terminal::base64_encode;

#[napi(object)]
#[derive(Default)]
pub struct ProgramStatusReport {
    pub state: String,
    pub id: Option<String>,
    pub title: Option<String>,
    pub message: Option<String>,
    pub kind: Option<String>,
    pub progress: Option<f64>,
}

pub(crate) struct ProgramStatus {
    app: Option<String>,
    prefix: Option<String>,
}

impl ProgramStatus {
    pub(crate) fn new(app: Option<String>) -> Result<Self> {
        if app.as_deref().is_some_and(|name| !valid_segment(name)) {
            return Err(Error::from_reason(
                "programName must match [A-Za-z0-9_.+-]{1,32}",
            ));
        }
        // Passthrough targets a shared terminal. Never clear another pane's records.
        let prefix = std::env::var_os("TMUX").map(|_| {
            std::env::var("TMUX_PANE")
                .ok()
                .and_then(|pane| pane.strip_prefix('%')?.parse::<u32>().ok())
                .map_or_else(
                    || format!("pid-{}", std::process::id()),
                    |pane| format!("tmux-{pane}"),
                )
        });
        Ok(Self { app, prefix })
    }

    pub(crate) fn set(&self, report: ProgramStatusReport) -> Result<String> {
        let state = report.state.as_str();
        if !matches!(state, "idle" | "working" | "blocked" | "done" | "error") {
            return Err(Error::from_reason("Invalid program status state"));
        }
        let mut sequence = self.start_report(state, report.id.as_deref())?;
        if let Some(app) = &self.app {
            sequence.push_str(":app=");
            sequence.push_str(app);
        }
        if let Some(kind) = report.kind {
            if state != "blocked" || !matches!(kind.as_str(), "permission" | "question" | "auth") {
                return Err(Error::from_reason(
                    "Only blocked status accepts kind: permission, question or auth",
                ));
            }
            sequence.push_str(":kind=");
            sequence.push_str(&kind);
        }
        if let Some(progress) = report.progress {
            if !matches!(state, "working" | "blocked")
                || !(0.0..=100.0).contains(&progress)
                || progress.fract() != 0.0
            {
                return Err(Error::from_reason(
                    "progress must be an integer from 0 to 100 on a working or blocked status",
                ));
            }
            sequence.push_str(":progress=");
            sequence.push_str(&(progress as u8).to_string());
        }
        for (key, text, limit) in [("title", report.title, 192), ("msg", report.message, 2048)] {
            if let Some(text) = text {
                if text.len() > limit || text.chars().any(char::is_control) {
                    return Err(Error::from_reason(format!(
                        "{key} must contain at most {limit} UTF-8 bytes and no control characters"
                    )));
                }
                sequence.push(':');
                sequence.push_str(key);
                sequence.push('=');
                sequence.push_str(&base64_encode(text.as_bytes()));
            }
        }
        sequence.push_str("\x1b\\");
        Ok(sequence)
    }

    pub(crate) fn clear(&self, id: Option<&str>) -> Result<String> {
        let mut sequence = self.start_report("clear", id)?;
        sequence.push_str("\x1b\\");
        Ok(sequence)
    }

    fn start_report(&self, state: &str, id: Option<&str>) -> Result<String> {
        let path = match (self.prefix.as_deref(), id) {
            (None, None) => return Ok(format!("\x1b]7501;state={state}")),
            (Some(prefix), Some(id)) => format!("{prefix}/{id}"),
            (Some(id), None) | (None, Some(id)) => id.to_owned(),
        };
        if path.len() > 128 || path.split('/').count() > 8 || !path.split('/').all(valid_segment) {
            return Err(Error::from_reason("Invalid program status id: expected up to 8 slash-separated [A-Za-z0-9_.+-]{1,32} segments, 128 bytes total"));
        }
        Ok(format!("\x1b]7501;state={state}:id={path}"))
    }
}

fn valid_segment(segment: &str) -> bool {
    (1..=32).contains(&segment.len())
        && segment
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.+-".contains(&b))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(state: &str) -> ProgramStatusReport {
        ProgramStatusReport {
            state: state.into(),
            ..Default::default()
        }
    }

    #[test]
    fn each_report_replaces_the_record_and_repeats_the_app() {
        let status = ProgramStatus {
            app: Some("octofriend".into()),
            prefix: None,
        };
        let blocked = ProgramStatusReport {
            kind: Some("permission".into()),
            progress: Some(0.0),
            title: Some("Build".into()),
            message: Some("Run: \u{fc}?".into()),
            ..report("blocked")
        };
        assert_eq!(status.set(blocked).unwrap(),
            "\x1b]7501;state=blocked:app=octofriend:kind=permission:progress=0:title=QnVpbGQ=:msg=UnVuOiDDvD8=\x1b\\");
        for state in ["idle", "working", "done", "error"] {
            assert_eq!(
                status.set(report(state)).unwrap(),
                format!("\x1b]7501;state={state}:app=octofriend\x1b\\")
            );
        }
        assert_eq!(
            status.clear(Some("agents")).unwrap(),
            "\x1b]7501;state=clear:id=agents\x1b\\"
        );
        assert_eq!(status.clear(None).unwrap(), "\x1b]7501;state=clear\x1b\\");
    }

    #[test]
    fn tmux_scopes_root_and_descendants_to_the_same_pane() {
        let status = ProgramStatus {
            app: None,
            prefix: Some("tmux-7".into()),
        };
        assert_eq!(
            status.set(report("idle")).unwrap(),
            "\x1b]7501;state=idle:id=tmux-7\x1b\\"
        );
        assert_eq!(
            status
                .set(ProgramStatusReport {
                    id: Some("agents/reviewer".into()),
                    progress: Some(100.0),
                    ..report("working")
                })
                .unwrap(),
            "\x1b]7501;state=working:id=tmux-7/agents/reviewer:progress=100\x1b\\"
        );
        assert_eq!(
            status.clear(Some("agents")).unwrap(),
            "\x1b]7501;state=clear:id=tmux-7/agents\x1b\\"
        );
        assert_eq!(
            status.clear(None).unwrap(),
            "\x1b]7501;state=clear:id=tmux-7\x1b\\"
        );
        assert!(status.clear(Some("a/b/c/d/e/f/g/h")).is_err());
    }

    #[test]
    fn rejects_invalid_identifiers_and_control_characters() {
        assert!(ProgramStatus::new(Some("bad/name".into())).is_err());
        let status = ProgramStatus {
            app: None,
            prefix: None,
        };
        for id in [
            "",
            "a//b",
            "a/",
            "/b",
            "a:b",
            "a/b/c/d/e/f/g/h/i",
            &"a".repeat(33),
            &vec!["a".repeat(25); 5].join("/"),
        ] {
            assert!(status.clear(Some(id)).is_err());
            assert!(status
                .set(ProgramStatusReport {
                    id: Some(id.into()),
                    ..report("working")
                })
                .is_err());
        }
        for text in ["\n", "\x1b\\", "\x7f", "\u{9c}"] {
            assert!(status
                .set(ProgramStatusReport {
                    message: Some(text.into()),
                    ..report("error")
                })
                .is_err());
        }
    }

    #[test]
    fn enforces_utf8_byte_limits_before_encoding() {
        let status = ProgramStatus {
            app: None,
            prefix: None,
        };
        let sized = |title, message| ProgramStatusReport {
            title: Some("\u{fc}".repeat(title)),
            message: Some("\u{fc}".repeat(message)),
            ..report("working")
        };
        assert!(status.set(sized(96, 1024)).is_ok());
        assert!(status.set(sized(97, 1024)).is_err());
        assert!(status.set(sized(96, 1025)).is_err());
    }

    #[test]
    fn rejects_invalid_states_kinds_and_progress() {
        let status = ProgramStatus {
            app: None,
            prefix: None,
        };
        for state in ["clear", "working:id=other", "unknown"] {
            assert!(status.set(report(state)).is_err());
        }
        for (state, kind) in [("working", "auth"), ("blocked", "foo")] {
            assert!(status
                .set(ProgramStatusReport {
                    kind: Some(kind.into()),
                    ..report(state)
                })
                .is_err());
        }
        for (state, progress) in [
            ("done", 100.0),
            ("working", -1.0),
            ("working", 101.0),
            ("blocked", 1.1),
            ("working", f64::NAN),
        ] {
            assert!(status
                .set(ProgramStatusReport {
                    progress: Some(progress),
                    ..report(state)
                })
                .is_err());
        }
    }
}
