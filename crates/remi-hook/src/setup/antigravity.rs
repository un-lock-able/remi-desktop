//! Antigravity stores hooks in named groups. Tool events wrap their commands in
//! matcher groups, while model and stop events list commands directly.
//! https://antigravity.google/docs/hooks#schema-and-file-format

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::{
    Edit, Error,
    json_hooks::{self, Hook, HookEntry, Inspection},
    read_settings, save_settings,
};
use crate::{Harness, SignalEvent};

const GROUP: &str = "remi";
const HOOKS: &[Hook] = &[
    Hook {
        event: "PreInvocation",
        matcher: None,
        signal: SignalEvent::TurnStart,
        timeout: 5,
    },
    Hook {
        event: "PreToolUse",
        matcher: Some(
            "^(view_file|view_file_outline|view_code_item|list_dir|find_by_name|grep_search)$",
        ),
        signal: SignalEvent::ReadStart,
        timeout: 5,
    },
    Hook {
        event: "PreToolUse",
        matcher: Some("^(write_to_file|replace_file_content|multi_replace_file_content)$"),
        signal: SignalEvent::EditStart,
        timeout: 5,
    },
    Hook {
        event: "PreToolUse",
        matcher: Some("^ask_question$"),
        signal: SignalEvent::ApprovalAsked,
        timeout: 5,
    },
    Hook {
        event: "PostToolUse",
        matcher: Some(".*"),
        signal: SignalEvent::ToolEnd,
        timeout: 5,
    },
    Hook {
        event: "Stop",
        matcher: None,
        signal: SignalEvent::TurnEnd,
        timeout: 5,
    },
];

pub fn settings_path() -> Result<PathBuf, Error> {
    let base = directories::BaseDirs::new().ok_or(Error::NoHome)?;
    Ok(base.home_dir().join(".gemini/config/hooks.json"))
}

pub fn install(path: &Path, hook_path: &Path) -> Result<Edit, Error> {
    let program = json_hooks::program(hook_path, Harness::Antigravity)?;
    let mut events = Map::new();
    for hook in HOOKS {
        let entry = hook.entry(&program, Harness::Antigravity);
        let command =
            json!({ "type": "command", "command": entry.command, "timeout": hook.timeout });
        let handler = match hook.matcher {
            Some(matcher) => json!({ "matcher": matcher, "hooks": [command] }),
            None => command,
        };
        events
            .entry(hook.event)
            .or_insert_with(|| Value::Array(Vec::new()))
            .as_array_mut()
            .expect("new hook events are arrays")
            .push(handler);
    }
    edit_group(path, Some(Value::Object(events)))
}

pub fn inspect(path: &Path, hook_path: &Path) -> Result<Inspection, Error> {
    let program = json_hooks::program(hook_path, Harness::Antigravity)?;
    let settings = read_settings(path)?;
    let group = root(path, &settings)?.get(GROUP);
    let found = group_entries(path, group)?;
    if group.and_then(|group| group.get("enabled")) == Some(&Value::Bool(false)) {
        return Err(Error::shape(
            path,
            format!("the `{GROUP}` hook group is disabled"),
        ));
    }
    let expected = HOOKS
        .iter()
        .map(|hook| hook.entry(&program, Harness::Antigravity))
        .collect();
    Ok(Inspection::compare(expected, found))
}

pub fn uninstall(path: &Path) -> Result<Edit, Error> {
    edit_group(path, None)
}

fn edit_group(path: &Path, replacement: Option<Value>) -> Result<Edit, Error> {
    let before = read_settings(path)?;
    let removed = group_entries(path, root(path, &before)?.get(GROUP))?.len();
    let mut settings = before.clone();
    let root = settings.as_object_mut().expect("settings root was checked");
    let added = match replacement {
        Some(group) => {
            root.insert(GROUP.to_owned(), group);
            HOOKS.len()
        }
        None => {
            root.shift_remove(GROUP);
            0
        }
    };
    let saved = save_settings(path, &before, &settings)?;
    Ok(Edit {
        path: path.to_owned(),
        removed,
        added,
        saved,
    })
}

fn root<'a>(path: &Path, settings: &'a Value) -> Result<&'a Map<String, Value>, Error> {
    settings
        .as_object()
        .ok_or_else(|| Error::shape(path, "the top level is not a JSON object".to_owned()))
}

/// Verify ownership before replacing or deleting a group with the same name.
fn group_entries(path: &Path, group: Option<&Value>) -> Result<Vec<HookEntry>, Error> {
    let Some(group) = group else {
        return Ok(Vec::new());
    };
    let conflict = || {
        Error::shape(
            path,
            format!("the `{GROUP}` hook group is already in use by a different configuration"),
        )
    };
    let events = group.as_object().ok_or_else(conflict)?;
    let mut entries = Vec::new();
    for (event, value) in events {
        if event == "enabled" && value.is_boolean() {
            continue;
        }
        let hooks = value.as_array().ok_or_else(conflict)?;
        for hook in hooks {
            if matches!(event.as_str(), "PreToolUse" | "PostToolUse") {
                let matcher = hook
                    .get("matcher")
                    .and_then(Value::as_str)
                    .ok_or_else(conflict)?;
                let commands = hook
                    .get("hooks")
                    .and_then(Value::as_array)
                    .ok_or_else(conflict)?;
                for command in commands {
                    entries.push(hook_entry(event, Some(matcher), command).ok_or_else(conflict)?);
                }
            } else {
                entries.push(hook_entry(event, None, hook).ok_or_else(conflict)?);
            }
        }
    }
    if entries.is_empty() {
        return Err(conflict());
    }
    Ok(entries)
}

fn hook_entry(event: &str, matcher: Option<&str>, handler: &Value) -> Option<HookEntry> {
    if handler
        .get("type")
        .is_some_and(|kind| kind.as_str() != Some("command"))
    {
        return None;
    }
    let command = handler.get("command")?.as_str()?;
    let (program, args) = command.rsplit_once(" signal ")?;
    let signal = args.strip_suffix(" --harness antigravity")?;
    let executable = program
        .trim_matches(['\'', '"'])
        .rsplit(['/', '\\'])
        .next()?;
    if !matches!(executable, "remi-hook" | "remi-hook.exe")
        || signal.is_empty()
        || signal.contains(char::is_whitespace)
    {
        return None;
    }
    Some(HookEntry {
        event: event.to_owned(),
        matcher: matcher.map(str::to_owned),
        command: command.to_owned(),
        command_windows: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_registers_approval_asked_for_ask_question() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("hooks.json");
        let executable = Path::new("remi-hook");
        install(&path, executable).unwrap();

        let settings = read_settings(&path).unwrap();
        let hook = settings[GROUP]["PreToolUse"]
            .as_array()
            .unwrap()
            .iter()
            .find(|hook| hook["matcher"] == "^ask_question$")
            .unwrap();
        let command = hook["hooks"][0]["command"].as_str().unwrap();
        assert!(command.ends_with(" signal approval-asked --harness antigravity"));
    }
}
