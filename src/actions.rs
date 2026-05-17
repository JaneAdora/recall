//! Side-effecting actions: build resume commands, encode for OSC 52
//! clipboard, write to stdout.

use crate::model::{SessionRow, Source};
use anyhow::Result;
use base64::Engine;

/// Encode a string as an OSC 52 escape sequence: `\x1b]52;c;<base64>\x07`
pub fn osc52_encode(s: &str) -> String {
    let b64 = base64::engine::general_purpose::STANDARD.encode(s);
    format!("\x1b]52;c;{b64}\x07")
}

/// Single-quote a shell argument so spaces / metachars in paths don't
/// misfire the resume command. Embedded single quotes are escaped as `'\''`.
fn shell_quote(s: &str) -> String {
    if s.is_empty() {
        return "''".into();
    }
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// Build the resume command for a session row. See spec §"Resume Command Format".
/// Returns (command, warning) — warning is Some when cwd is unexpectedly empty
/// for a cc/opencode row.
pub fn resume_command(row: &SessionRow) -> (String, Option<String>) {
    match row.source {
        Source::Cc => {
            if row.cwd.is_empty() {
                (
                    format!("claude --resume {}", row.session_id),
                    Some("cwd is empty; omitted cd prefix".into()),
                )
            } else {
                (
                    format!(
                        "cd {} && claude --resume {}",
                        shell_quote(&row.cwd),
                        row.session_id
                    ),
                    None,
                )
            }
        }
        Source::OpenCode => {
            if row.cwd.is_empty() {
                (
                    format!("opencode -s {}", row.session_id),
                    Some("cwd is empty; omitted cd prefix".into()),
                )
            } else {
                (
                    format!(
                        "cd {} && opencode -s {}",
                        shell_quote(&row.cwd),
                        row.session_id
                    ),
                    None,
                )
            }
        }
        Source::Hermes => (format!("hermes --resume {}", row.session_id), None),
    }
}

/// Write the OSC 52 sequence to stdout. The terminal honors or drops it.
pub fn copy_to_clipboard(s: &str) -> Result<()> {
    use std::io::Write;
    let seq = osc52_encode(s);
    let mut stdout = std::io::stdout().lock();
    stdout.write_all(seq.as_bytes())?;
    stdout.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Source;

    fn row(source: Source, cwd: &str, session_id: &str) -> SessionRow {
        SessionRow {
            session_id: session_id.into(),
            source,
            project_path: "".into(),
            cwd: cwd.into(),
            git_branch: None,
            model: "".into(),
            started_at: None,
            ended_at: None,
            duration_seconds: 0,
            message_count: 0,
            tool_use_count: 0,
            title: "".into(),
            summary: "".into(),
            accomplishments: vec![],
            unresolved_threads: vec![],
            key_decisions: vec![],
            technologies: vec![],
            jsonl_path: "".into(),
        }
    }

    #[test]
    fn osc52_envelope_round_trips() {
        let out = osc52_encode("hello");
        assert!(out.starts_with("\x1b]52;c;"));
        assert!(out.ends_with('\x07'));
        let body = &out[7..out.len() - 1];
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(body)
            .unwrap();
        assert_eq!(decoded, b"hello");
    }

    #[test]
    fn resume_cc_with_cwd() {
        let r = row(Source::Cc, "/home/jane/projects/recall", "abc-123");
        let (cmd, warn) = resume_command(&r);
        assert_eq!(
            cmd,
            "cd '/home/jane/projects/recall' && claude --resume abc-123"
        );
        assert!(warn.is_none());
    }

    #[test]
    fn resume_cwd_with_spaces_is_quoted() {
        let r = row(Source::Cc, "/home/jane/My Projects/recall", "xyz");
        let (cmd, _) = resume_command(&r);
        assert_eq!(
            cmd,
            "cd '/home/jane/My Projects/recall' && claude --resume xyz"
        );
    }

    #[test]
    fn resume_cwd_with_single_quote_is_escaped() {
        let r = row(Source::Cc, "/home/jane/jane's-dir", "xyz");
        let (cmd, _) = resume_command(&r);
        assert_eq!(cmd, "cd '/home/jane/jane'\\''s-dir' && claude --resume xyz");
    }

    #[test]
    fn resume_cc_empty_cwd_warns() {
        let r = row(Source::Cc, "", "abc-123");
        let (cmd, warn) = resume_command(&r);
        assert_eq!(cmd, "claude --resume abc-123");
        assert!(warn.is_some());
    }

    #[test]
    fn resume_opencode_uses_dash_s() {
        let r = row(Source::OpenCode, "/home/jane", "ses_xyz");
        let (cmd, _) = resume_command(&r);
        assert_eq!(cmd, "cd '/home/jane' && opencode -s ses_xyz");
    }

    #[test]
    fn resume_hermes_no_cd_prefix() {
        let r = row(Source::Hermes, "", "cron_aaa_20260513");
        let (cmd, warn) = resume_command(&r);
        assert_eq!(cmd, "hermes --resume cron_aaa_20260513");
        assert!(warn.is_none());
    }
}
