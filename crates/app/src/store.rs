//! Small JSON files that survive a crash at any moment and that only the person can read.

use serde::{Serialize, de::DeserializeOwned};
use std::{
    fs::{self, DirBuilder, File, OpenOptions, Permissions},
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

const PRIVATE_FILE: u32 = 0o600;
const PRIVATE_DIR: u32 = 0o700;

/// Writes next to the target and renames over it, so a reader sees the old file or the new one, never half.
pub fn write<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    static TURN: AtomicU64 = AtomicU64::new(0);
    let dir = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let name = path
        .file_name()
        .ok_or(io::ErrorKind::InvalidInput)?
        .to_string_lossy();
    DirBuilder::new()
        .recursive(true)
        .mode(PRIVATE_DIR)
        .create(dir)?;
    let draft = dir.join(format!(
        ".{name}.{}.{}",
        std::process::id(),
        TURN.fetch_add(1, Ordering::Relaxed)
    ));
    let bytes = serde_json::to_vec_pretty(value)?;
    let result = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(PRIVATE_FILE)
            .open(&draft)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        fs::rename(&draft, path)?;
        File::open(dir)?.sync_all()
    })();
    if result.is_err() {
        let _ = fs::remove_file(&draft);
    }
    result
}

#[derive(Debug, PartialEq)]
pub enum Loaded<T> {
    Missing,
    Read(T),
    /// The file could not be understood. It was kept under this name.
    Damaged(PathBuf),
}

/// Where a file goes that could not be understood.
pub fn aside(path: &Path) -> PathBuf {
    path.with_extension("damaged.json")
}

pub fn read<T: DeserializeOwned>(path: &Path) -> io::Result<Loaded<T>> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Loaded::Missing),
        Err(e) => return Err(e),
    };
    fs::set_permissions(path, Permissions::from_mode(PRIVATE_FILE))?;
    match serde_json::from_slice(&bytes) {
        Ok(value) => Ok(Loaded::Read(value)),
        Err(_) => {
            let aside = aside(path);
            fs::rename(path, &aside)?;
            Ok(Loaded::Damaged(aside))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mode(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn files_are_private_and_no_draft_is_left() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("deep/er/list.json");
        write(&path, &[1, 2]).unwrap();
        write(&path, &[1, 2, 3]).unwrap();
        assert_eq!(
            read::<Vec<i32>>(&path).unwrap(),
            Loaded::Read(vec![1, 2, 3])
        );
        assert_eq!(mode(&path), 0o600);
        assert_eq!(mode(path.parent().unwrap()), 0o700);
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn a_failed_write_keeps_the_old_file() {
        struct Broken;
        impl Serialize for Broken {
            fn serialize<S: serde::Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
                Err(serde::ser::Error::custom("no"))
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.json");
        write(&path, &1).unwrap();
        assert!(write(&path, &Broken).is_err());
        assert_eq!(read::<i32>(&path).unwrap(), Loaded::Read(1));
        // A folder in the way makes the rename fail after the draft was written.
        let blocked = dir.path().join("b.json");
        fs::create_dir(&blocked).unwrap();
        assert!(write(&blocked, &1).is_err());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[test]
    fn a_damaged_file_is_set_aside_and_a_loose_one_is_tightened() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.json");
        assert_eq!(read::<i32>(&path).unwrap(), Loaded::Missing);
        fs::write(&path, "{ half").unwrap();
        let aside = dir.path().join("a.damaged.json");
        assert_eq!(read::<i32>(&path).unwrap(), Loaded::Damaged(aside.clone()));
        assert_eq!(fs::read_to_string(aside).unwrap(), "{ half");
        fs::write(&path, "7").unwrap();
        fs::set_permissions(&path, Permissions::from_mode(0o644)).unwrap();
        assert_eq!(read::<i32>(&path).unwrap(), Loaded::Read(7));
        assert_eq!(mode(&path), 0o600);
    }
}
