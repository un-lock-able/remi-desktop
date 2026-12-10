//! Google Antigravity lifecycle hook payloads and responses.
//! https://antigravity.google/docs/hooks#input-and-output-contract

use std::path::PathBuf;

use serde::Deserialize;

use super::{HookInput, normalize};
use crate::{record::SessionId, signal::Signal};

pub(super) fn reply(command_signal: Signal) -> &'static str {
    match command_signal {
        // PreToolUse defers to the next hook or Antigravity's normal approval rules.
        Signal::ReadStart | Signal::EditStart | Signal::ApprovalAsked => r#"{"decision":"allow"}"#,
        // The Stop hook uses TurnEnd on the command line, even when the payload reports failure.
        Signal::TurnEnd => r#"{"decision":"stop"}"#,
        _ => "{}",
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Payload {
    conversation_id: Option<SessionId>,
    #[serde(default)]
    workspace_paths: Vec<String>,
    transcript_path: Option<PathBuf>,
    // These fields are supplied by Stop.
    termination_reason: Option<String>,
    fully_idle: Option<bool>,
}

pub(super) fn parse(
    command_signal: Signal,
    json: &[u8],
) -> Result<(Signal, HookInput), serde_json::Error> {
    if normalize::is_blank(json) {
        return Ok((command_signal, HookInput::default()));
    }
    let payload: Payload = serde_json::from_slice(json)?;
    let resolved_signal = match (command_signal, payload.termination_reason.as_deref()) {
        // The CLI's embedded contract uses NO_TOOL_CALL; the web docs use model_stop.
        (Signal::TurnEnd, Some("NO_TOOL_CALL" | "model_stop")) => Signal::TurnEnd,
        (Signal::TurnEnd, Some(_)) => Signal::TurnInterrupted,
        _ => command_signal,
    };
    let input = HookInput {
        session: payload.conversation_id,
        cwd: payload
            .workspace_paths
            .iter()
            .find_map(|path| normalize::cwd_name(path)),
        transcript: payload.transcript_path,
        launched_background: payload.fully_idle == Some(false),
    };
    Ok((resolved_signal, input))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_stop_from_the_termination_reason() {
        for (reason, expected) in [
            ("NO_TOOL_CALL", Signal::TurnEnd),
            ("model_stop", Signal::TurnEnd),
            ("ERROR", Signal::TurnInterrupted),
            ("USER_CANCELED", Signal::TurnInterrupted),
            ("MAX_INVOCATIONS", Signal::TurnInterrupted),
        ] {
            let json = format!(r#"{{"terminationReason":"{reason}","fullyIdle":true}}"#);
            let (signal, _) = parse(Signal::TurnEnd, json.as_bytes()).unwrap();
            assert_eq!(signal, expected, "{reason}");
        }
    }
}
