//! Safe access to model files inside one folder.

use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{Context, Result, bail};
use balance_mcp_core::{Change, Model, Patched, patch};

const MAX_BYTES: u64 = 4 * 1024 * 1024;

/// A folder whose model files may be read, and changed on request.
#[derive(Debug)]
pub struct Folder {
    root: PathBuf,
    /// Held while a file is being replaced.
    writing: Mutex<()>,
}

/// A patch that was written.
#[derive(Debug)]
pub struct Written {
    /// The versions before and after.
    pub patched: Patched,
    /// Name of the backup, next to the model.
    pub backup: String,
}

impl Folder {
    /// Opens an existing folder.
    pub fn new(root: &Path) -> Result<Self> {
        let root = root
            .canonicalize()
            .with_context(|| format!("cannot open folder {}", root.display()))?;
        if !root.is_dir() {
            bail!("{} is not a folder", root.display());
        }
        Ok(Self {
            root,
            writing: Mutex::new(()),
        })
    }

    /// Reads a model file as text.
    pub fn read(&self, path: &str) -> Result<String> {
        read(&self.resolve(path)?, path)
    }

    /// Finds the real location of a model file and checks that it is allowed.
    fn resolve(&self, path: &str) -> Result<PathBuf> {
        // One message for "missing" and "outside", so that agents cannot probe
        // for files elsewhere on the computer.
        let denied = || format!("'{path}' is not a .json file inside the served folder");
        // Resolving first follows links, so a link cannot lead out unnoticed.
        let real = self
            .root
            .join(path)
            .canonicalize()
            .ok()
            .with_context(denied)?;
        let json = real
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("json"));
        if real.starts_with(&self.root) && json && real.is_file() {
            Ok(real)
        } else {
            bail!(denied())
        }
    }

    /// Patches a model file, keeping a backup of the old version.
    pub fn write(&self, path: &str, model_hash: &str, changes: &[Change]) -> Result<Written> {
        self.update(path, model_hash, |text| {
            let patched = patch(text, changes)?;
            Ok((patched.text.clone(), patched))
        })
        .map(|(patched, backup)| Written { patched, backup })
    }

    /// Replaces the whole content of a model file with another valid model and
    /// returns the name of the backup.
    pub fn rewrite(&self, path: &str, model_hash: &str, text: &str) -> Result<String> {
        Model::from_json(text)?;
        let done = self.update(path, model_hash, |_| Ok((text.to_string(), ())))?;
        Ok(done.1)
    }

    /// Replaces a file by what `change` makes of it, unless somebody else has
    /// changed it since `model_hash`. Returns the name of the backup as well.
    fn update<T>(
        &self,
        path: &str,
        model_hash: &str,
        change: impl FnOnce(&str) -> Result<(String, T)>,
    ) -> Result<(T, String)> {
        let _guard = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        let file = self.resolve(path)?;
        let text = read(&file, path)?;
        let current = Model::from_json(&text)?;
        if current.hash() != model_hash {
            bail!(
                "'{path}' has changed: its hash is now {}, not {model_hash}. \
                 Nothing was written; test the patch again on the new version",
                current.hash()
            );
        }
        let (new, value) = change(&text)?;
        let backup = back_up(&file, model_hash, text.as_bytes())
            .with_context(|| format!("cannot back up '{path}'; nothing was written"))?;
        replace(&file, new.as_bytes()).with_context(|| format!("cannot write '{path}'"))?;
        Ok((value, backup))
    }
}

fn read(file: &Path, shown: &str) -> Result<String> {
    let size = fs::metadata(file)
        .with_context(|| format!("cannot read '{shown}'"))?
        .len();
    if size > MAX_BYTES {
        bail!("'{shown}' is larger than {} MB", MAX_BYTES / 1024 / 1024);
    }
    fs::read_to_string(file).with_context(|| format!("cannot read '{shown}'"))
}

/// Writes `<name>.<hash>.bak`, or a numbered variant if that name is taken by
/// different content. Existing backups are never overwritten.
fn back_up(file: &Path, hash: &str, bytes: &[u8]) -> Result<String> {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    for attempt in 1..=1000 {
        let backup = match attempt {
            1 => format!("{name}.{hash}.bak"),
            n => format!("{name}.{hash}-{n}.bak"),
        };
        let target = file.with_file_name(&backup);
        match create(&target, bytes) {
            Ok(()) => return Ok(backup),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                if fs::read(&target).is_ok_and(|old| old == bytes) {
                    return Ok(backup);
                }
            }
            Err(e) => return Err(e.into()),
        }
    }
    bail!("too many backups of the same version")
}

/// Replaces a file in one step, so that readers never see half of it.
fn replace(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let temporary = file.with_file_name(format!("{name}.{}.tmp", std::process::id()));
    let result = create(&temporary, bytes)
        .and_then(|()| fs::set_permissions(&temporary, fs::metadata(file)?.permissions()))
        .and_then(|()| fs::rename(&temporary, file));
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

fn create(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = fs::File::create_new(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

#[cfg(test)]
mod tests;
