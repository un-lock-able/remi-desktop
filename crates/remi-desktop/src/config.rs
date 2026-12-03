//! Nothing here is allowed to stop the pet starting. A config file that is missing, unreadable or
//! malformed logs and falls back to defaults: the alternative is a desktop pet that refuses to
//! appear because of a typo, which is worse than one that appears in the wrong place.

use std::path::PathBuf;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::Duration;

use directories::ProjectDirs;
use remi_core::record::{HarnessId, SessionId};
use remi_core::registry::{Selection, SessionKey};
use remi_core::source::ConnectionId;
use serde::{Deserialize, Serialize};

/// How long a burst of changes is collected before the file is written. A window drag emits a
/// `Moved` event per frame; without this the config file would be rewritten sixty times a second.
const DEBOUNCE: Duration = Duration::from_secs(1);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    // Accept the obsolete key until the next breaking config change.
    #[serde(
        rename = "renderer",
        skip_serializing,
        deserialize_with = "ignore_legacy_renderer"
    )]
    _legacy_renderer: (),
    pub pet: String,
    pub size: Size,
    pub selection: SelectionConfig,
    pub window: WindowConfig,
    pub connections: Vec<Connection>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            _legacy_renderer: (),
            pet: Self::DEFAULT_PET.into(),
            size: Size::default(),
            selection: SelectionConfig::Auto,
            window: WindowConfig::default(),
            // Only this machine to begin with. Every host in `~/.ssh/config` is *offered* in the
            // menu, but none is connected to until the user asks: starting a connection per host
            // at launch would spend the pet's first seconds reporting failures for machines
            // nobody asked about. Connecting to one adds it here, so it comes back on the next
            // launch; disconnecting takes it out again.
            connections: vec![Connection::local()],
        }
    }
}

fn ignore_legacy_renderer<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<(), D::Error> {
    serde::de::IgnoredAny::deserialize(deserializer).map(drop)
}

/// The window's edge length: `"large"`, `"medium"`, `"small"`, or a number of logical pixels for
/// anything else. Remi is square, and the renderer refits itself to whatever it is given, so one
/// number is the whole of it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Size {
    Named(NamedSize),
    Pixels(f64),
}

impl Default for Size {
    fn default() -> Self {
        Size::Named(NamedSize::default())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NamedSize {
    Small,
    #[default]
    Medium,
    Large,
}

impl Size {
    /// Below this the character is a smudge; above it she is a poster. A hand-written pixel count
    /// outside the range is clamped rather than refused, since the window it would produce is one
    /// the user can neither see nor grab to fix.
    const RANGE: std::ops::RangeInclusive<f64> = 96.0..=720.0;

    /// How far one press of the size shortcut moves her edge, in logical pixels.
    const STEP: f64 = 10.0;

    pub fn edge(self) -> f64 {
        let edge = match self {
            Size::Named(NamedSize::Small) => 180.0,
            Size::Named(NamedSize::Medium) => 260.0,
            Size::Named(NamedSize::Large) => 360.0,
            Size::Pixels(px) => px,
        };
        edge.clamp(*Self::RANGE.start(), *Self::RANGE.end())
    }

    /// This size one [`Self::STEP`] bigger, or smaller. Always a pixel count, even from a named
    /// size, and clamped to the same range as one written by hand — so holding the shortcut down
    /// stops at the edge instead of drifting past it.
    pub fn changed(self, bigger: bool) -> Size {
        let delta = if bigger { Self::STEP } else { -Self::STEP };
        Size::Pixels((self.edge() + delta).clamp(*Self::RANGE.start(), *Self::RANGE.end()))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WindowConfig {
    /// Logical, not physical, pixels: a position saved on a Retina display has to mean the same
    /// place when the pet is later opened on an external monitor.
    pub x: Option<f64>,
    pub y: Option<f64>,
    /// Whether the user put the pet away. Remembered like every other preference here, which is
    /// only safe because the menu bar icon outlives it — a hidden pet is still one click from
    /// being shown again, where before the tray it would have taken its own menu into hiding with
    /// it, Quit included.
    pub hidden: bool,
}

/// `selection = "auto"`, or an inline table naming one session.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SelectionConfig {
    Auto,
    #[serde(untagged)]
    Pinned {
        connection: String,
        harness: String,
        session: String,
    },
}

impl SelectionConfig {
    /// A pin naming a session id the current build would reject is dropped rather than refused:
    /// the file may have been written by a different version, and Auto is always a safe answer.
    pub fn to_selection(&self) -> Selection {
        match self {
            SelectionConfig::Auto => Selection::Auto,
            SelectionConfig::Pinned {
                connection,
                harness,
                session,
            } => {
                let key = HarnessId::new(harness.clone())
                    .ok()
                    .zip(SessionId::new(session.clone()).ok());
                match key {
                    Some((harness, session)) => Selection::Pinned(SessionKey {
                        connection: ConnectionId::new(connection.clone()),
                        harness,
                        session,
                    }),
                    None => {
                        tracing::warn!("ignoring unusable pinned selection in config");
                        Selection::Auto
                    }
                }
            }
        }
    }

    pub fn from_selection(selection: &Selection) -> Self {
        match selection {
            Selection::Auto => SelectionConfig::Auto,
            Selection::Pinned(key) => SelectionConfig::Pinned {
                connection: key.connection.to_string(),
                harness: key.harness.to_string(),
                session: key.session.to_string(),
            },
        }
    }
}

/// A *source*, not a host: the same machine reached two ways is two connections, and nothing
/// deduplicates them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Connection {
    pub name: String,
    pub kind: ConnectionKind,
    /// For [`ConnectionKind::Ssh`]: the name to pass to `ssh`, when it differs from `name`.
    /// Normally it does not — a connection is named after the host you already type.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
}

impl Connection {
    /// This machine, which needs no configuring and is never disconnected.
    pub fn local() -> Self {
        Self {
            name: "local".into(),
            kind: ConnectionKind::Local,
            host: None,
        }
    }

    /// A host from `~/.ssh/config`, named after itself.
    pub fn ssh(host: &str) -> Self {
        Self {
            name: host.to_owned(),
            kind: ConnectionKind::Ssh,
            host: None,
        }
    }

    /// What to pass to `ssh`. The connection's own name unless the config overrides it.
    pub fn ssh_host(&self) -> &str {
        self.host.as_deref().unwrap_or(&self.name)
    }
}

/// ⚠️ A kind that carries its own settings, such as an ssh host, wants them as siblings of `kind`
/// in the file. That shape is a `#[serde(flatten)]`ed internally-tagged enum, and serde silently
/// rejects every flattened field when the outer struct also has `deny_unknown_fields`. [`Connection`]
/// keeps the typo-catching, so such settings belong there as named `Option` fields instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConnectionKind {
    /// This machine's own state dir.
    Local,
    /// `remi-hook watch` run over ssh on another machine.
    Ssh,
}

impl Config {
    pub const DEFAULT_PET: &str = "remi";

    pub fn path() -> Option<PathBuf> {
        let dirs = ProjectDirs::from("moe", "anything", "remi")?;
        Some(dirs.config_dir().join("config.toml"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::path() else {
            tracing::warn!("no config directory on this platform; using defaults");
            return Self::default();
        };
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                tracing::info!("no config at {}; using defaults", path.display());
                return Self::default();
            }
            Err(err) => {
                tracing::warn!("reading {}: {err}; using defaults", path.display());
                return Self::default();
            }
        };
        match toml::from_str(&text) {
            Ok(config) => config,
            Err(err) => {
                // Deliberately not rewritten with the defaults: the user's file is left exactly as
                // it is so they can find the typo, rather than having it silently replaced.
                tracing::error!("parsing {}: {err}; using defaults", path.display());
                Self::default()
            }
        }
    }

    fn write(&self) -> Result<(), String> {
        let path = Self::path().ok_or("no config directory on this platform")?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("creating {}: {e}", parent.display()))?;
        }
        let text = toml::to_string_pretty(self).map_err(|e| format!("serialising config: {e}"))?;
        std::fs::write(&path, text).map_err(|e| format!("writing {}: {e}", path.display()))
    }
}

/// Writes the config, coalescing bursts. Cheap to clone and to call from any thread.
#[derive(Clone)]
pub struct Saver(Sender<Config>);

impl Saver {
    pub fn start() -> Self {
        let (tx, rx) = mpsc::channel::<Config>();
        std::thread::Builder::new()
            .name("remi-config".into())
            .spawn(move || {
                while let Ok(mut config) = rx.recv() {
                    // Keep taking whatever else arrives within the window; only the last one is
                    // worth writing, since each config is the whole file.
                    loop {
                        match rx.recv_timeout(DEBOUNCE) {
                            Ok(newer) => config = newer,
                            Err(RecvTimeoutError::Timeout) => break,
                            // The app is shutting down; write what we have rather than lose it.
                            Err(RecvTimeoutError::Disconnected) => break,
                        }
                    }
                    if let Err(err) = config.write() {
                        tracing::error!("{err}");
                    }
                }
            })
            .expect("spawning the config writer");
        Self(tx)
    }

    /// Queues a write. Losing one because the writer has gone is not worth reporting: it only
    /// happens on shutdown, where the next start reads the last file that did land.
    pub fn save(&self, config: Config) {
        let _ = self.0.send(config);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_round_trip_through_toml() {
        let config = Config::default();
        let text = toml::to_string_pretty(&config).unwrap();
        assert_eq!(toml::from_str::<Config>(&text).unwrap(), config);
    }

    #[test]
    fn reads_the_documented_file_shape() {
        // The documented file shape, using only the connection kinds implemented so far.
        let text = r#"
            size = "medium"
            selection = "auto"

            [window]
            x = 1620
            y = 820

            [[connections]]
            name = "local"
            kind = "local"

            [[connections]]
            name = "theresa"
            kind = "ssh"

            [[connections]]
            name = "work"
            kind = "ssh"
            host = "work.example"
        "#;
        let config: Config = toml::from_str(text).unwrap();
        assert_eq!(config.size, Size::Named(NamedSize::Medium));
        assert_eq!(config.window.x, Some(1620.0));
        // Absent from the file, as it is from every config written before the menu bar icon
        // existed: a pet nobody has hidden is shown.
        assert!(!config.window.hidden);
        assert_eq!(config.selection.to_selection(), Selection::Auto);
        assert_eq!(config.connections.len(), 3);
        // A connection is named after the host unless the file says otherwise.
        assert_eq!(config.connections[1].ssh_host(), "theresa");
        assert_eq!(config.connections[2].ssh_host(), "work.example");
    }

    #[test]
    fn ignores_the_legacy_renderer_without_saving_it() {
        let settings = r#"
            size = 300

            [window]
            x = 1620
            y = 820

            [[connections]]
            name = "work"
            kind = "ssh"
            host = "work.example"
        "#;
        let expected: Config = toml::from_str(settings).unwrap();
        assert_eq!(expected.pet, "remi");
        let selected: Config = toml::from_str(&format!("pet = \"other\"\n{settings}")).unwrap();
        assert_eq!(selected.pet, "other");
        for renderer in ["spine", "gif", "unrecognized"] {
            let old = format!("renderer = {renderer:?}\n{settings}");
            let config: Config = toml::from_str(&old).unwrap();
            assert_eq!(config, expected);
            let saved = toml::to_string_pretty(&config).unwrap();
            assert!(!saved.contains("renderer"));
            assert_eq!(toml::from_str::<Config>(&saved).unwrap(), expected);
        }
        assert!(toml::from_str::<Config>(&format!("render = \"gif\"\n{settings}")).is_err());
    }

    #[test]
    fn size_takes_a_name_or_a_pixel_count() {
        let named: Config = toml::from_str(r#"size = "small""#).unwrap();
        assert_eq!(named.size.edge(), 180.0);
        let pixels: Config = toml::from_str("size = 300").unwrap();
        assert_eq!(pixels.size, Size::Pixels(300.0));
        assert_eq!(pixels.size.edge(), 300.0);
    }

    #[test]
    fn an_unusable_pixel_size_is_clamped_rather_than_refused() {
        // A window of 0 is one the user can neither see nor drag to somewhere they can fix it.
        assert_eq!(
            toml::from_str::<Config>("size = 0").unwrap().size.edge(),
            96.0
        );
        assert_eq!(
            toml::from_str::<Config>("size = 10000")
                .unwrap()
                .size
                .edge(),
            720.0
        );
    }

    #[test]
    fn a_size_change_steps_from_any_size_and_stops_at_the_range() {
        assert_eq!(
            Size::Named(NamedSize::Medium).changed(true),
            Size::Pixels(270.0)
        );
        assert_eq!(Size::Pixels(300.0).changed(false), Size::Pixels(290.0));
        assert_eq!(Size::Pixels(100.0).changed(false), Size::Pixels(96.0));
        assert_eq!(Size::Pixels(720.0).changed(true), Size::Pixels(720.0));
    }

    #[test]
    fn a_pinned_selection_round_trips() {
        let text =
            r#"selection = { connection = "plume", harness = "claude-code", session = "a1b2" }"#;
        let config: Config = toml::from_str(text).unwrap();
        let selection = config.selection.to_selection();
        assert!(matches!(&selection, Selection::Pinned(key) if key.session.as_str() == "a1b2"));
        assert_eq!(
            SelectionConfig::from_selection(&selection),
            config.selection
        );
    }

    #[test]
    fn a_pin_the_current_build_cannot_parse_falls_back_to_auto() {
        let text =
            r#"selection = { connection = "plume", harness = "Claude Code", session = "../x" }"#;
        let config: Config = toml::from_str(text).unwrap();
        assert_eq!(config.selection.to_selection(), Selection::Auto);
    }
}
