use crate::project::{entry_exists, file_type, same_bytes};
use anyhow::{Context, Result, ensure};
use std::{
    fs::{self, File},
    hash::{DefaultHasher, Hash, Hasher},
    io,
    path::{Path, PathBuf},
};
use tempfile::{NamedTempFile, TempDir, TempPath};

// Keep the advisory lock outside the project. In particular, Windows does
// not allow even our own second handle to read a locked manifest file.
pub(crate) fn lock(directory: &Path) -> Result<File> {
    let mut hash = DefaultHasher::new();
    directory.hash(&mut hash);
    let path = std::env::temp_dir().join(format!("sportcam-builder-{:016x}.lock", hash.finish()));
    let file = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    file.try_lock()
        .context("project directory is being saved by another editor")?;
    Ok(file)
}

pub(crate) fn stage(destination: &Path) -> Result<TempDir> {
    ensure!(
        !destination.as_os_str().is_empty(),
        "choose an output directory"
    );
    let parent = if entry_exists(destination)? {
        ensure!(
            file_type(destination)?.is_dir(),
            "expected a directory at {}",
            destination.display()
        );
        destination
    } else {
        destination
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."))
    };
    tempfile::Builder::new()
        .prefix(".sportcam-output-")
        .tempdir_in(parent)
        .with_context(|| format!("stage output in {}", parent.display()))
}

pub(crate) fn directory(stage: &Path, destination: &Path) -> Result<()> {
    directory_pruning(stage, destination, &[])
}

pub(crate) fn directory_pruning(
    stage: &Path,
    destination: &Path,
    obsolete: &[(PathBuf, Vec<u8>)],
) -> Result<()> {
    let key = if entry_exists(destination)? {
        destination.canonicalize()?
    } else {
        let parent = destination
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        parent
            .canonicalize()?
            .join(destination.file_name().context("missing directory name")?)
    };
    let _lock = lock(&key)?;
    publish_overlay(stage, destination, obsolete)
}

pub(crate) fn directory_locked(stage: &Path, destination: &Path) -> Result<()> {
    publish_overlay(stage, destination, &[])
}

fn publish_overlay(
    stage: &Path,
    destination: &Path,
    obsolete: &[(PathBuf, Vec<u8>)],
) -> Result<()> {
    if entry_exists(destination)? {
        ensure!(
            file_type(destination)?.is_dir(),
            "expected an output directory: {}",
            destination.display()
        );
        let mut writes = Vec::new();
        let mut created = Vec::new();
        let result =
            prepare_overlay(stage, destination, &mut writes, &mut created).and_then(|()| {
                for (path, expected) in obsolete {
                    if entry_exists(path)?
                        && file_type(path)?.is_file()
                        && fs::read(path)? == *expected
                    {
                        writes.push(Pending::remove(path.clone())?);
                    }
                }
                commit(writes, || Ok(()))
            });
        if result.is_err() {
            for dir in created.into_iter().rev() {
                // Concurrent, unrelated files may now occupy this directory.
                let _ = fs::remove_dir(dir);
            }
        }
        return result;
    }
    #[cfg(target_os = "linux")]
    rustix::fs::renameat_with(
        rustix::fs::CWD,
        stage,
        rustix::fs::CWD,
        destination,
        rustix::fs::RenameFlags::NOREPLACE,
    )
    .with_context(|| format!("publish to {}", destination.display()))?;
    #[cfg(not(target_os = "linux"))]
    {
        anyhow::ensure!(
            !destination.try_exists()?,
            "Output already exists: {}",
            destination.display()
        );
        std::fs::rename(stage, destination)
            .with_context(|| format!("publish to {}", destination.display()))?;
    }
    Ok(())
}

fn prepare_overlay(
    source: &Path,
    dest: &Path,
    writes: &mut Vec<Pending>,
    created: &mut Vec<PathBuf>,
) -> Result<()> {
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let target = dest.join(entry.file_name());
        let exists = entry_exists(&target)?;
        if entry.file_type()?.is_dir() {
            if exists {
                ensure!(
                    file_type(&target)?.is_dir(),
                    "expected a directory: {}",
                    target.display()
                );
            } else {
                fs::create_dir(&target)?;
                created.push(target.clone());
            }
            prepare_overlay(&entry.path(), &target, writes, created)?;
        } else {
            ensure!(
                entry.file_type()?.is_file(),
                "unexpected staged entry: {}",
                entry.path().display()
            );
            let source = entry.path();
            if exists && file_type(&target)?.is_file() && same_bytes(&source, &target)? {
                continue;
            }
            writes.push(Pending::new(target, exists, |file| {
                io::copy(&mut File::open(&source)?, &mut *file)?;
                if !exists {
                    file.set_permissions(entry.metadata()?.permissions())?;
                }
                Ok(())
            })?);
        }
    }
    Ok(())
}

pub(crate) struct Pending {
    pub(crate) target: PathBuf,
    pub(crate) temp: Option<TempPath>,
    backup: Option<TempPath>,
}

impl Pending {
    pub(crate) fn remove(target: PathBuf) -> Result<Self> {
        let mut backup = NamedTempFile::new_in(target.parent().context("missing file parent")?)?;
        let mut original = File::open(&target)?;
        io::copy(&mut original, backup.as_file_mut())?;
        backup
            .as_file()
            .set_permissions(original.metadata()?.permissions())?;
        Ok(Self {
            target,
            temp: None,
            backup: Some(backup.into_temp_path()),
        })
    }

    pub(crate) fn new(
        target: PathBuf,
        replace: bool,
        write: impl FnOnce(&mut File) -> Result<()>,
    ) -> Result<Self> {
        let parent = target.parent().context("missing file parent")?;
        fs::create_dir_all(parent)?;
        let mut temp = NamedTempFile::new_in(parent)?;
        write(temp.as_file_mut())?;
        temp.as_file().sync_all()?;
        let backup = if replace {
            ensure!(
                file_type(&target)?.is_file(),
                "expected a regular file: {}",
                target.display()
            );
            let mut file = NamedTempFile::new_in(parent)?;
            let permissions = fs::metadata(&target)?.permissions();
            io::copy(&mut File::open(&target)?, &mut file)?;
            file.as_file().set_permissions(permissions.clone())?;
            temp.as_file().set_permissions(permissions)?;
            Some(file.into_temp_path())
        } else {
            ensure!(
                !entry_exists(&target)?,
                "file already exists: {}",
                target.display()
            );
            None
        };
        Ok(Self {
            target,
            temp: Some(temp.into_temp_path()),
            backup,
        })
    }
}

pub(crate) fn commit(writes: Vec<Pending>, finalize: impl FnOnce() -> Result<()>) -> Result<()> {
    // All paths, encodings, copies, and backups are prepared before the first
    // replacement. A failure to publish any later file restores earlier files.
    let mut completed: Vec<(PathBuf, Option<TempPath>)> = Vec::new();
    let publish = || -> Result<()> {
        for Pending {
            target,
            temp,
            backup,
        } in writes
        {
            if let Some(temp) = temp {
                if backup.is_some() {
                    temp.persist(&target)
                } else {
                    temp.persist_noclobber(&target)
                }
                .with_context(|| format!("save {}", target.display()))?;
            } else {
                fs::remove_file(&target).with_context(|| format!("remove {}", target.display()))?;
            }
            completed.push((target, backup));
        }
        finalize()
    };
    if let Err(error) = publish() {
        let mut failures = Vec::new();
        for (path, backup) in completed.into_iter().rev() {
            let rollback = match backup {
                Some(file) => file.persist(&path).map_err(|e| e.error),
                None => fs::remove_file(&path),
            };
            if let Err(e) = rollback {
                failures.push(format!("{}: {e}", path.display()));
            }
        }
        ensure!(
            failures.is_empty(),
            "{error:#}; rollback errors: {}",
            failures.join(", ")
        );
        return Err(error);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_directory_overlay_keeps_previous_output() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let output = temp.path().join("output");
        fs::create_dir(&output)?;
        fs::write(output.join("blocked"), "local file")?;
        fs::write(output.join("previous"), "old value")?;
        let staged = stage(&output)?;
        fs::write(staged.path().join("previous"), "new value")?;
        fs::create_dir_all(staged.path().join("new/deeper"))?;
        fs::write(staged.path().join("new/deeper/data"), "value")?;
        fs::create_dir(staged.path().join("blocked"))?;
        assert!(directory(staged.path(), &output).is_err());
        drop(staged);
        assert_eq!(fs::read_to_string(output.join("previous"))?, "old value");
        assert_eq!(fs::read_to_string(output.join("blocked"))?, "local file");
        assert_eq!(fs::read_dir(output)?.count(), 2);
        Ok(())
    }
}
