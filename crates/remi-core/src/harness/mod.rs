//! The agent harnesses `remi-hook` can be called by, and how each one tells it which session an
//! event belongs to. The hook command supplies an initial signal that the payload can refine.

mod antigravity;
mod claude;
mod codex;
mod normalize;

use std::io::{self, Read};
use std::path::PathBuf;

use crate::record::{HarnessId, SessionId};
use crate::signal::Signal;

/// An agent harness that runs `remi-hook` on its events.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Harness {
    /// Claude Code, through hooks in its settings.json.
    ClaudeCode,
    /// Codex, through lifecycle hooks in hooks.json.
    Codex,
    /// Google Antigravity, through named lifecycle hooks in hooks.json.
    Antigravity,
    /// OpenCode, through a plugin.
    OpenCode,
    /// Oh My Pi, through its native extension events.
    OhMyPi,
}

impl Harness {
    /// The id written into records and used as the name of the harness's directory of session
    /// files. Pets already understand these, so they never change.
    pub fn id(self) -> HarnessId {
        let id = match self {
            Harness::ClaudeCode => "claude-code",
            Harness::Codex => "codex",
            Harness::Antigravity => "antigravity",
            Harness::OpenCode => "opencode",
            Harness::OhMyPi => "oh-my-pi",
        };
        HarnessId::new(id).expect("built-in harness ids are valid")
    }

    /// What this harness must find on stdout once one of its hooks has run and has nothing to
    /// say about what the agent should do next. `None` where stdout is not read at all.
    ///
    /// The caller prints it whatever the hook did, success or failure: the agent is waiting on
    /// this hook, and a pet that cannot write a record still must not change what the agent does.
    pub fn hook_reply(self, command_signal: Signal) -> Option<&'static str> {
        match self {
            Harness::ClaudeCode => claude::REPLY,
            Harness::Codex => codex::REPLY,
            Harness::Antigravity => Some(antigravity::reply(command_signal)),
            // Nothing reads a plugin call's stdout; it is not a process the agent waits on.
            Harness::OpenCode | Harness::OhMyPi => None,
        }
    }

    /// Resolves the command's signal with the harness payload and reads its session details.
    /// Empty input preserves the command's signal and gives an empty [`HookInput`].
    ///
    /// One arm per harness, each naming its own parser and its own error: what a harness sends
    /// and how it says it is that harness's business, and a new one is a new arm rather than a
    /// condition added to someone else's.
    pub fn read_event(
        self,
        command_signal: Signal,
        stdin: impl Read,
    ) -> Result<(Signal, HookInput), Error> {
        match self {
            Harness::ClaudeCode => {
                claude::parse(command_signal, &read_json(stdin)?).map_err(Error::ClaudeCode)
            }
            Harness::Codex => {
                codex::parse(command_signal, &read_json(stdin)?).map_err(Error::Codex)
            }
            Harness::Antigravity => {
                antigravity::parse(command_signal, &read_json(stdin)?).map_err(Error::Antigravity)
            }
            // The plugin passes everything as flags. Its stdin is never read, so a plugin that
            // leaves it open cannot keep the hook waiting.
            Harness::OpenCode | Harness::OhMyPi => Ok((command_signal, HookInput::default())),
        }
    }
}

fn read_json(mut stdin: impl Read) -> Result<Vec<u8>, Error> {
    let mut json = Vec::new();
    stdin.read_to_end(&mut json).map_err(Error::Read)?;
    Ok(json)
}

/// What a harness said about the session an event belongs to. Every field is optional: flags
/// on the command line and the hook's own surroundings fill in what is missing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HookInput {
    pub session: Option<SessionId>,
    /// Last component of the session's working directory. Never the full path.
    pub cwd: Option<String>,
    /// The harness's transcript of the session, where its title can be looked up.
    pub transcript: Option<PathBuf>,
    /// The harness reported background work that is still running.
    pub launched_background: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("reading hook input: {0}")]
    Read(#[source] io::Error),
    #[error("invalid Codex hook input: {0}")]
    Codex(#[source] serde_json::Error),
    #[error("invalid Antigravity hook input: {0}")]
    Antigravity(#[source] serde_json::Error),
    #[error("invalid Claude Code hook input: {0}")]
    ClaudeCode(#[source] serde_json::Error),
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Stands in for a stdin that must not be touched.
    struct Untouchable;

    impl Read for Untouchable {
        fn read(&mut self, _buf: &mut [u8]) -> io::Result<usize> {
            panic!("stdin was read");
        }
    }

    #[test]
    fn extension_harnesses_never_read_stdin() {
        assert_eq!(
            Harness::OhMyPi
                .read_event(Signal::TurnStart, Untouchable)
                .unwrap(),
            (Signal::TurnStart, HookInput::default())
        );
        assert_eq!(
            Harness::OpenCode
                .read_event(Signal::TurnStart, Untouchable)
                .unwrap(),
            (Signal::TurnStart, HookInput::default())
        );
    }

    #[test]
    fn claude_code_reads_its_json_from_stdin() {
        let stdin = br#"{"session_id":"s1","cwd":"/home/u/repos/remi-desktop"}"#;
        let (signal, input) = Harness::ClaudeCode
            .read_event(Signal::TurnEnd, &stdin[..])
            .unwrap();
        assert_eq!(signal, Signal::TurnEnd);
        assert_eq!(input.session, Some(SessionId::new("s1").unwrap()));
        assert_eq!(input.cwd.as_deref(), Some("remi-desktop"));
    }

    #[test]
    fn codex_reads_its_json_from_stdin() {
        let stdin = br#"{"session_id":"thread-1","cwd":"/repos/remi","turn_id":"turn-1"}"#;
        let (signal, input) = Harness::Codex
            .read_event(Signal::TurnInterrupted, &stdin[..])
            .unwrap();
        assert_eq!(signal, Signal::TurnInterrupted);
        assert_eq!(input.session, Some(SessionId::new("thread-1").unwrap()));
        assert_eq!(input.cwd.as_deref(), Some("remi"));
    }

    /// Each harness reports its own parse failures, so a message never names the wrong one.
    #[test]
    fn a_bad_payload_is_blamed_on_the_harness_that_sent_it() {
        assert!(matches!(
            Harness::ClaudeCode.read_event(Signal::TurnStart, &b"bad json"[..]),
            Err(Error::ClaudeCode(_))
        ));
        assert!(matches!(
            Harness::Codex.read_event(Signal::TurnStart, &b"bad json"[..]),
            Err(Error::Codex(_))
        ));
    }

    #[test]
    fn harnesses_get_their_expected_stdout() {
        assert_eq!(Harness::Codex.hook_reply(Signal::ReadStart), Some("{}"));
        assert_eq!(Harness::ClaudeCode.hook_reply(Signal::ReadStart), None);
        assert_eq!(Harness::OpenCode.hook_reply(Signal::ReadStart), None);
        assert_eq!(Harness::OhMyPi.hook_reply(Signal::ReadStart), None);
        assert_eq!(
            Harness::Antigravity.hook_reply(Signal::ReadStart),
            Some(r#"{"decision":"allow"}"#)
        );
        assert_eq!(
            Harness::Antigravity.hook_reply(Signal::ApprovalAsked),
            Some(r#"{"decision":"allow"}"#)
        );
        assert_eq!(
            Harness::Antigravity.hook_reply(Signal::TurnEnd),
            Some(r#"{"decision":"stop"}"#)
        );
    }

    #[test]
    fn ids_are_the_documented_ones() {
        // Also proves `id` never panics.
        assert_eq!(Harness::ClaudeCode.id().as_str(), "claude-code");
        assert_eq!(Harness::Codex.id().as_str(), "codex");
        assert_eq!(Harness::Antigravity.id().as_str(), "antigravity");
        assert_eq!(Harness::OpenCode.id().as_str(), "opencode");
        assert_eq!(Harness::OhMyPi.id().as_str(), "oh-my-pi");
    }
}
