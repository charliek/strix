//! All mutations use open directory handles. A project cannot redirect writes
//! through a parent symlink substituted between preflight and publication.

use std::ffi::OsStr;
use std::fs::File;
use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use anyhow::{ensure, Context, Result};
use rustix::fd::OwnedFd;
use rustix::fs::{
    mkdirat, open, openat, renameat_with, statat, symlinkat, unlinkat, AtFlags, Dir, FileType,
    Mode, OFlags, RenameFlags,
};
use rustix::io::Errno;

use super::{files, Destination, NAME};

const DIR: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);

fn directory(parent: &OwnedFd, name: &OsStr) -> Result<OwnedFd> {
    match openat(parent, name, DIR, Mode::empty()) {
        Err(Errno::NOENT) => {
            mkdirat(parent, name, Mode::from_raw_mode(0o755))?;
            Ok(openat(parent, name, DIR, Mode::empty())?)
        }
        result => Ok(result?),
    }
}

struct Swap<'a> {
    dest: &'a Destination,
    parent: OwnedFd,
    skills: OwnedFd,
    temp: String,
    published: Option<(u64, u64)>,
}

fn identity(parent: &OwnedFd, name: &str) -> Result<(u64, u64)> {
    let entry = statat(parent, name, AtFlags::SYMLINK_NOFOLLOW)?;
    Ok((entry.st_dev as u64, entry.st_ino as u64))
}

impl<'a> Swap<'a> {
    fn open(dest: &'a Destination) -> Result<Self> {
        let skills = dest.parent();
        let root = skills
            .parent()
            .context("cannot stage above filesystem root")?;
        let parent = match root.parent() {
            Some(base) => directory(&open(base, DIR, Mode::empty())?, root.file_name().unwrap())?,
            None => open(root, DIR, Mode::empty())?,
        };
        let skills = directory(&parent, skills.file_name().unwrap())?;
        let temp = format!(
            ".strix-install-{:016x}",
            getrandom::u64().map_err(std::io::Error::other)?
        );
        Ok(Self {
            dest,
            parent,
            skills,
            temp,
            published: None,
        })
    }

    fn stage(dest: &'a Destination, target: Option<&Path>) -> Result<Self> {
        let swap = Self::open(dest)?;
        if let Some(target) = target {
            symlinkat(target, &swap.parent, &swap.temp)?;
        } else {
            mkdirat(&swap.parent, &swap.temp, Mode::from_raw_mode(0o755))?;
            if let Err(err) = swap.write_files() {
                return Err(swap.cleanup_error(err));
            }
        }
        Ok(swap)
    }

    fn write_files(&self) -> Result<()> {
        let dir = openat(&self.parent, &self.temp, DIR, Mode::empty())?;
        for (name, data) in files() {
            let flags = OFlags::CREATE | OFlags::EXCL | OFlags::WRONLY | OFlags::CLOEXEC;
            let mut file = File::from(openat(&dir, name, flags, Mode::from_raw_mode(0o644))?);
            file.write_all(data.as_bytes())?;
        }
        Ok(())
    }

    fn temp_path(&self) -> PathBuf {
        self.dest.parent().parent().unwrap().join(&self.temp)
    }

    fn flags(&self) -> RenameFlags {
        if self.dest.previous.is_some() {
            RenameFlags::EXCHANGE
        } else {
            RenameFlags::NOREPLACE
        }
    }

    // Exchange makes the old entry the backup in the very same operation.
    // For a fresh install NOREPLACE protects anything created since preflight.
    fn publish(&mut self) -> Result<()> {
        let staged = identity(&self.parent, &self.temp)?;
        renameat_with(&self.parent, &self.temp, &self.skills, NAME, self.flags())?;
        self.published = Some(staged);
        if let Some(previous) = &self.dest.previous {
            ensure!(
                identity(&self.parent, &self.temp)? == (previous.dev(), previous.ino()),
                "destination changed during install"
            );
        }
        Ok(())
    }

    fn rollback(&mut self) -> Result<()> {
        if let Some(staged) = self.published {
            ensure!(
                identity(&self.skills, NAME)? == staged,
                "destination changed after install"
            );
            self.move_back(staged)?;
        }
        Ok(())
    }

    fn move_back(&mut self, staged: (u64, u64)) -> Result<()> {
        renameat_with(&self.skills, NAME, &self.parent, &self.temp, self.flags())?;
        // A concurrent writer can replace NAME between the check and rename.
        // Leave that entry at the reported recovery path instead of deleting it.
        ensure!(
            identity(&self.parent, &self.temp)? == staged,
            "destination changed during rollback"
        );
        self.published = None;
        Ok(())
    }

    fn cleanup(&self) -> Result<()> {
        if self.published.is_none() || self.dest.previous.is_some() {
            remove(&self.parent, self.temp.as_ref(), 0)
                .with_context(|| format!("cleaning up {}", self.temp_path().display()))?;
        }
        Ok(())
    }

    fn cleanup_error(&self, err: anyhow::Error) -> anyhow::Error {
        match self.cleanup() {
            Ok(()) => err,
            Err(cleanup) => err.context(format!("{cleanup:#}")),
        }
    }
}

/// Paths in a directory, each after the directory that holds it, and whether
/// it is a directory itself.
pub(super) type Entries = Vec<(PathBuf, bool)>;

/// Move every destination out of its skills directory, look at each again with
/// `check`, and only then delete them. Put them all back if anything fails.
/// When `check` returns what is in a directory, nothing else in it goes.
pub(super) fn remove_all(
    dests: &[&Destination],
    check: impl Fn(&Destination, &Path) -> Result<Option<Entries>>,
) -> Result<()> {
    let mut moved: Vec<Swap> = Vec::new();
    let mut checked = Vec::new();
    let result = dests.iter().try_for_each(|dest| {
        let swap = Swap::open(dest)?;
        renameat_with(
            &swap.skills,
            NAME,
            &swap.parent,
            &swap.temp,
            RenameFlags::NOREPLACE,
        )
        .with_context(|| format!("removing {}", dest.path.display()))?;
        moved.push(swap);
        let swap = &moved[moved.len() - 1];
        let previous = dest.previous.as_ref().context("nothing to remove")?;
        ensure!(
            identity(&swap.parent, &swap.temp)? == (previous.dev(), previous.ino()),
            "{} changed while it was being removed",
            dest.path.display()
        );
        checked.push(check(dest, &swap.temp_path())?);
        Ok(())
    });
    if let Err(mut err) = result {
        for swap in moved.iter().rev() {
            if let Err(restore) = renameat_with(
                &swap.parent,
                &swap.temp,
                &swap.skills,
                NAME,
                RenameFlags::NOREPLACE,
            ) {
                err = err.context(format!(
                    "could not put back {}: {restore}, it is at {}",
                    swap.dest.path.display(),
                    swap.temp_path().display()
                ));
            }
        }
        return Err(err);
    }
    // Delete what can be deleted before reporting what can't.
    let mut errors = Vec::new();
    for (swap, entries) in moved.iter().zip(&checked) {
        let removed = match entries {
            Some(entries) => remove_listed(&swap.parent, &swap.temp, entries),
            None => remove(&swap.parent, swap.temp.as_ref(), 0),
        };
        if let Err(err) = removed {
            errors.push(format!("{}: {err:#}", swap.temp_path().display()));
        }
    }
    ensure!(
        errors.is_empty(),
        "skill removed, cleanup failed: {}",
        errors.join(", ")
    );
    Ok(())
}

// A program that still has the directory open can add a file to it after the
// last look. Unlinking only what that look found leaves the file, because its
// directory isn't empty.
fn remove_listed(parent: &OwnedFd, name: &str, entries: &Entries) -> Result<()> {
    let root = openat(parent, name, DIR, Mode::empty())?;
    for (path, is_dir) in entries.iter().rev() {
        let flags = if *is_dir {
            AtFlags::REMOVEDIR
        } else {
            AtFlags::empty()
        };
        let removed = path
            .parent()
            .unwrap()
            .iter()
            .try_fold(root.try_clone()?, |dir, part| {
                openat(&dir, part, DIR, Mode::empty())
            })
            .and_then(|dir| unlinkat(&dir, path.file_name().unwrap(), flags));
        match removed {
            Ok(()) | Err(Errno::NOENT) => {}
            Err(err) => return Err(err.into()),
        }
    }
    unlinkat(parent, name, AtFlags::REMOVEDIR)?;
    Ok(())
}

// A forced replacement may contain a tree of unrelated files or symlinks.
// Descend only through real directories, bounding recursion on untrusted trees.
fn remove(parent: &OwnedFd, name: &OsStr, depth: usize) -> Result<()> {
    let entry = statat(parent, name, AtFlags::SYMLINK_NOFOLLOW)?;
    if FileType::from_raw_mode(entry.st_mode) == FileType::Directory {
        ensure!(depth < 256, "backup tree too deep");
        let dir = openat(parent, name, DIR, Mode::empty())?;
        for entry in Dir::read_from(&dir)? {
            let entry = entry?;
            let child = entry.file_name().to_bytes();
            if child != b"." && child != b".." {
                remove(&dir, OsStr::from_bytes(child), depth + 1)?;
            }
        }
        unlinkat(parent, name, AtFlags::REMOVEDIR)?;
    } else {
        unlinkat(parent, name, AtFlags::empty())?;
    }
    Ok(())
}

pub(super) fn apply(
    changes: &[(&Destination, Option<&Path>)],
    verify: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let mut swaps = Vec::new();
    let result = (|| {
        for &(dest, target) in changes {
            swaps.push(
                Swap::stage(dest, target)
                    .with_context(|| format!("staging {}", dest.path.display()))?,
            );
        }
        for swap in &mut swaps {
            swap.publish()
                .with_context(|| format!("installing {}", swap.dest.path.display()))?;
        }
        verify().context("verifying skill install")
    })();

    if let Err(mut err) = result {
        for swap in swaps.iter_mut().rev() {
            if let Err(rollback) = swap.rollback() {
                err = err.context(format!(
                    "rollback failed for {}: {rollback:#}, backup path {}",
                    swap.dest.path.display(),
                    swap.temp_path().display()
                ));
            } else {
                err = swap.cleanup_error(err);
            }
        }
        return Err(err);
    }

    let mut errors = Vec::new();
    for swap in swaps {
        if let Err(err) = swap.cleanup() {
            errors.push(format!("{err:#}"));
        }
    }
    ensure!(
        errors.is_empty(),
        "skill installed, cleanup failed: {}",
        errors.join(", ")
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn verification_failure_rolls_back_both_destinations() -> Result<()> {
        for existing in [false, true] {
            let home = tempdir()?;
            let entries = [".agents", ".claude"];
            if existing {
                for root in entries {
                    let parent = home.path().join(root).join("skills");
                    fs::create_dir_all(&parent)?;
                    fs::write(parent.join(NAME), root)?;
                }
            }
            let canon = Destination::new(home.path(), ".agents", false)?;
            let link = Destination::new(home.path(), ".claude", false)?;
            let result = apply(&[(&canon, None), (&link, Some(&canon.path))], || {
                assert!(canon.path.join("SKILL.md").is_file());
                assert!(link.path.is_symlink());
                anyhow::bail!("injected verification failure")
            });
            assert!(format!("{:#}", result.unwrap_err()).contains("injected"));
            for root in entries {
                let parent = home.path().join(root);
                assert_eq!(fs::read_dir(&parent)?.count(), 1);
                let path = parent.join("skills").join(NAME);
                if existing {
                    assert_eq!(fs::read_to_string(path)?, root);
                } else {
                    assert!(path.symlink_metadata().is_err());
                }
            }
        }
        Ok(())
    }

    #[test]
    fn replacement_between_rollback_check_and_rename_survives() -> Result<()> {
        for existing in [false, true] {
            let home = tempdir()?;
            let path = home.path().join(".agents/skills").join(NAME);
            if existing {
                fs::create_dir_all(path.parent().unwrap())?;
                fs::write(&path, "original")?;
            }
            let canon = Destination::new(home.path(), ".agents", false)?;
            let mut swap = Swap::stage(&canon, None)?;
            swap.publish()?;
            let checked = identity(&swap.skills, NAME)?;
            fs::rename(&path, home.path().join("moved"))?;
            fs::write(&path, "concurrent edit")?;

            let error = swap.move_back(checked).unwrap_err();
            assert!(error.to_string().contains("changed during rollback"));
            assert_eq!(fs::read_to_string(swap.temp_path())?, "concurrent edit");
            if existing {
                assert_eq!(fs::read_to_string(&path)?, "original");
            }
        }
        Ok(())
    }

    #[test]
    fn failed_restore_reports_and_preserves_backup() -> Result<()> {
        let home = tempdir()?;
        let parent = home.path().join(".agents");
        fs::create_dir_all(parent.join("skills"))?;
        let path = parent.join("skills").join(NAME);
        fs::write(&path, "original")?;
        let canon = Destination::new(home.path(), ".agents", false)?;
        let result = apply(&[(&canon, None)], || {
            fs::rename(&path, home.path().join("moved"))?;
            fs::write(&path, "concurrent edit")?;
            anyhow::bail!("destination changed")
        });
        let message = format!("{:#}", result.unwrap_err());
        assert!(message.contains("rollback failed"));
        assert_eq!(fs::read_to_string(&path)?, "concurrent edit");
        let backup = fs::read_dir(parent)?
            .map(|e| e.unwrap().path())
            .find(|p| p.is_file())
            .unwrap();
        assert!(message.contains(backup.canonicalize()?.to_str().unwrap()));
        assert_eq!(fs::read_to_string(backup)?, "original");
        Ok(())
    }
}
