//! OMP discovers a standalone .ts file in its agent's extensions directory.
use super::{Edit, Error, Saved};
use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const SOURCE: &str = include_str!("omp.ts");
const MARKER: &str = "// Installed by remi-hook for Oh My Pi.";

pub fn extension_path() -> Result<PathBuf, Error> {
    let home = directories::BaseDirs::new().ok_or(Error::NoHome)?;
    let var = |key| std::env::var_os(key).filter(|v| !v.is_empty());
    let root = home
        .home_dir()
        .join(var("PI_CONFIG_DIR").unwrap_or_else(|| ".omp".into()));
    let profile = std::env::var_os("OMP_PROFILE").or_else(|| var("PI_PROFILE"));
    let dir = agent_dir(&root, profile, var("PI_CODING_AGENT_DIR"))?;
    Ok(dir.join("extensions").join("remi-desktop.ts"))
}

fn agent_dir(
    root: &Path,
    profile: Option<OsString>,
    override_dir: Option<OsString>,
) -> Result<PathBuf, Error> {
    let profile = profile.as_deref().unwrap_or_default().to_string_lossy();
    let profile = profile.trim();
    if profile.is_empty() || profile == "default" {
        return Ok(override_dir
            .map(PathBuf::from)
            .unwrap_or_else(|| root.join("agent")));
    }
    // OMP restricts a profile to one ASCII directory component on all platforms.
    let valid = |c: u8| c.is_ascii_lowercase() || c.is_ascii_digit();
    let base = profile.split('.').next().unwrap_or_default();
    let reserved = matches!(base, "con" | "prn" | "aux" | "nul")
        || base
            .strip_prefix("com")
            .or_else(|| base.strip_prefix("lpt"))
            .is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit());
    if !valid(profile.as_bytes()[0])
        || profile.len() > 64
        || profile.ends_with('.')
        || reserved
        || !profile.bytes().all(|c| valid(c) || b"._-".contains(&c))
    {
        return Err(Error::shape(root, "invalid Oh My Pi profile name"));
    }
    Ok(root.join("profiles").join(profile).join("agent"))
}

fn render(exe: &Path) -> Result<String, Error> {
    let exe = exe.to_str().ok_or_else(|| Error::PathNotUtf8(exe.into()))?;
    let literal = serde_json::to_string(exe).expect("a string always serializes");
    Ok(SOURCE.replace("\"__REMI_HOOK__\"", &literal))
}

fn read_owned(path: &Path) -> Result<Option<Vec<u8>>, Error> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Error::io("checking", path, e)),
        Ok(m) if !m.is_file() => {
            return Err(Error::shape(path, "expected a regular Remi extension file"));
        }
        Ok(_) => {}
    }
    let contents = fs::read(path).map_err(|e| Error::io("reading", path, e))?;
    if !contents.starts_with(MARKER.as_bytes()) {
        return Err(Error::shape(
            path,
            "existing extension belongs to another author",
        ));
    }
    Ok(Some(contents))
}

pub fn installed(path: &Path, exe: &Path) -> Result<bool, Error> {
    let expected = render(exe)?;
    Ok(read_owned(path)?.as_deref() == Some(expected.as_bytes()))
}

pub fn install(path: &Path, exe: &Path) -> Result<Edit, Error> {
    let source = render(exe)?;
    let before = read_owned(path)?;
    let saved = if before.as_deref() == Some(source.as_bytes()) {
        Saved::Unchanged
    } else {
        let dir = path.parent().expect("an extension lives in a directory");
        fs::create_dir_all(dir).map_err(|e| Error::io("creating", dir, e))?;
        let mut temp =
            tempfile::NamedTempFile::new_in(dir).map_err(|e| Error::io("creating", path, e))?;
        temp.write_all(source.as_bytes())
            .map_err(|e| Error::io("writing", path, e))?;
        let backup = if before.is_some() {
            let backup = path.with_extension("ts.bak");
            fs::copy(path, &backup).map_err(|e| Error::io("backing up", &backup, e))?;
            temp.persist(path)
                .map_err(|e| Error::io("replacing", path, e.error))?;
            Some(backup)
        } else {
            temp.persist_noclobber(path)
                .map_err(|e| Error::io("installing", path, e.error))?;
            None
        };
        Saved::Written { backup }
    };
    Ok(Edit {
        path: path.into(),
        added: usize::from(saved != Saved::Unchanged),
        removed: usize::from(before.is_some() && saved != Saved::Unchanged),
        saved,
    })
}

pub fn uninstall(path: &Path) -> Result<Edit, Error> {
    let saved = if read_owned(path)?.is_some() {
        let backup = path.with_extension("ts.bak");
        fs::rename(path, &backup).map_err(|e| Error::io("backing up", path, e))?;
        Saved::Written {
            backup: Some(backup),
        }
    } else {
        Saved::Unchanged
    };
    Ok(Edit {
        path: path.into(),
        removed: usize::from(saved != Saved::Unchanged),
        added: 0,
        saved,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installs_checks_updates_and_removes_only_its_own_extension() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("extensions/remi-desktop.ts");
        let exe = Path::new(r#"C:\工具\Remi Pet\remi-hook.exe"#);
        install(&path, exe).unwrap();
        assert!(installed(&path, exe).unwrap());
        assert!(
            fs::read_to_string(&path)
                .unwrap()
                .contains(r#""C:\\工具\\Remi Pet\\remi-hook.exe""#)
        );
        assert_eq!(install(&path, exe).unwrap().saved, Saved::Unchanged);
        let moved = Path::new("/a\"b/remi-hook");
        assert!(!installed(&path, moved).unwrap());
        install(&path, moved).unwrap();
        assert!(installed(&path, moved).unwrap());
        uninstall(&path).unwrap();
        assert!(!path.exists());
        assert_eq!(uninstall(&path).unwrap().saved, Saved::Unchanged);
        fs::write(&path, "// user extension").unwrap();
        assert!(install(&path, exe).is_err());
        assert!(uninstall(&path).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "// user extension");
    }

    #[test]
    fn profile_directories_match_omp_precedence_and_cannot_escape_the_root() {
        let root = Path::new(".omp");
        assert_eq!(agent_dir(root, None, None).unwrap(), root.join("agent"));
        assert_eq!(
            agent_dir(root, Some("default".into()), Some("custom".into())).unwrap(),
            Path::new("custom")
        );
        assert_eq!(
            agent_dir(root, Some("work".into()), Some("custom".into())).unwrap(),
            root.join("profiles/work/agent")
        );
        assert!(agent_dir(root, Some("../outside".into()), None).is_err());
    }
}
