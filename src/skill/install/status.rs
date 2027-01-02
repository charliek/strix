//! What is installed, whether it was edited or is outdated, and removing it.
//! The JSON and the fingerprint follow the convention that every CLI with a
//! skill shares (charliek/agent-skills, `skills/cli-skills`, section 3).

use std::collections::BTreeMap;
use std::fmt;
use std::fs::{self, Metadata};
use std::path::{Path, PathBuf};

use anyhow::{bail, ensure, Context, Result};
use serde::Serialize;
use sha2::{Digest, Sha256};

use super::{
    install_root, read_regular, targets_missing, transaction, Destination, MARKER, VERSION,
};
use crate::skill::{NAME, SKILL_MD};
use transaction::Entries;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    /// A directory with this CLI's marker.
    Managed,
    Missing,
    /// Something that this CLI didn't write.
    Unmanaged,
}

#[derive(Debug, Serialize)]
pub struct Status {
    cli: &'static str,
    version: &'static str,
    scope: &'static str,
    pub skills: [Entry; 1],
    pub update: Vec<&'static str>,
    pub remove: Vec<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct Entry {
    skill: &'static str,
    pub state: State,
    pub dir: PathBuf,
    /// The Claude link, when it leads to `dir`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<PathBuf>,
    /// Set when the copy is managed.
    #[serde(flatten)]
    pub copy: Option<Copy>,
}

/// A managed copy, next to its marker and to what this binary ships.
#[derive(Debug, Serialize)]
pub struct Copy {
    pub installed_version: String,
    /// `None`, and null in JSON, when nothing shows what was written.
    pub edited: Option<bool>,
    /// This binary ships other files than it last wrote.
    pub outdated: bool,
}

#[derive(Debug, Serialize)]
pub struct Removal {
    cli: &'static str,
    version: &'static str,
    scope: &'static str,
    pub skills: [Removed; 1],
}

#[derive(Debug, Serialize)]
pub struct Removed {
    skill: &'static str,
    pub status: &'static str,
    pub dir: PathBuf,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<PathBuf>,
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [entry] = &self.skills;
        let dir = entry.dir.display();
        let Some(copy) = &entry.copy else {
            return match entry.state {
                State::Missing => writeln!(f, "{NAME} is not installed at {dir}"),
                _ => writeln!(f, "{dir} was not written by {CLI}"),
            };
        };
        write!(f, "{NAME} {} at {dir}", copy.installed_version)?;
        if copy.outdated {
            write!(f, ", outdated")?;
        }
        match copy.edited {
            Some(false) => {}
            Some(true) => write!(f, ", edited")?,
            None => write!(f, ", possibly edited")?,
        }
        writeln!(f)?;
        match &entry.link {
            Some(link) => writeln!(f, "  linked at {}", link.display()),
            None => Ok(()),
        }
    }
}

impl fmt::Display for Removal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [gone] = &self.skills;
        if gone.status == ABSENT {
            return writeln!(f, "{NAME} is not installed at {}", gone.dir.display());
        }
        writeln!(f, "removed {}", gone.dir.display())?;
        match &gone.link {
            Some(link) => writeln!(f, "removed {}", link.display()),
            None => Ok(()),
        }
    }
}

const CLI: &str = "strix";
const ABSENT: &str = "absent";
const MANAGED: &str = "managed by strix skill install (";

struct Places {
    dir: Destination,
    /// None when strix can't use what is at `.claude`. An install without the
    /// link never looks there, so it must not stand in the way of the copy.
    link: Option<Destination>,
}

impl Places {
    fn new(base: &Path, project: bool) -> Result<Self> {
        Ok(Self {
            dir: Destination::new(base, ".agents", project)?,
            link: Destination::new(base, ".claude", project).ok(),
        })
    }

    /// The Claude link, when it leads to the skill, or to where it would be.
    fn link(&self) -> Option<&Destination> {
        let link = self.link.as_ref()?;
        if !link.previous.as_ref()?.is_symlink() {
            return None;
        }
        let ours = match &self.dir.previous {
            Some(dir) => link.physical.metadata().is_ok_and(|m| super::same(&m, dir)),
            None => fs::read_link(&link.physical)
                .is_ok_and(|to| targets_missing(&link.parent().join(to), &self.dir.physical)),
        };
        ours.then_some(link)
    }
}

pub fn status(project: bool) -> Result<Status> {
    status_at(&install_root(project)?, project)
}

fn status_at(base: &Path, project: bool) -> Result<Status> {
    let places = Places::new(base, project)?;
    let dir = &places.dir;
    let (state, copy) = inspect_copy(&dir.physical, dir.previous.as_ref())?;
    let entry = Entry {
        skill: NAME,
        state,
        dir: dir.path.clone(),
        link: places
            .link()
            .filter(|_| state != State::Missing)
            .map(|link| link.path.clone()),
        copy,
    };
    let (update, remove) = commands(project, &entry);
    Ok(Status {
        cli: CLI,
        version: VERSION,
        scope: scope(project),
        skills: [entry],
        update,
        remove,
    })
}

pub fn uninstall(project: bool, force: bool) -> Result<Removal> {
    uninstall_at(&install_root(project)?, project, force)
}

/// Look at the copy and the link to it before changing either.
fn uninstall_at(base: &Path, project: bool, force: bool) -> Result<Removal> {
    let places = Places::new(base, project)?;
    let (dir, link) = (&places.dir, places.link());
    let mut going = Vec::new();
    if let Some(found) = &dir.previous {
        check_removable(&dir.physical, found, &dir.path, force)?;
        going.push(dir);
    }
    going.extend(link);
    let removed = Removed {
        skill: NAME,
        status: if going.is_empty() { ABSENT } else { "removed" },
        dir: dir.path.clone(),
        link: link.map(|link| link.path.clone()),
    };
    transaction::remove_all(&going, |dest, moved| match &dest.previous {
        Some(found) if found.is_dir() => check_removable(moved, found, &dest.path, force),
        _ => Ok(None),
    })?;
    Ok(Removal {
        cli: CLI,
        version: VERSION,
        scope: scope(project),
        skills: [removed],
    })
}

fn scope(project: bool) -> &'static str {
    if project {
        "project"
    } else {
        "user"
    }
}

/// The installer's marker. Its last line ends like the first one does, because
/// versions from before the fingerprint check how a marker ends.
pub(super) fn marker() -> String {
    format!("{MANAGED}{VERSION})\nfiles sha256 ({})\n", shipped())
}

pub(super) fn is_marker(bytes: &[u8]) -> bool {
    bytes.starts_with(MANAGED.as_bytes()) && bytes.ends_with(b")\n")
}

fn marked_fingerprint(marker: &str) -> Option<&str> {
    marker.lines().find_map(|line| {
        let sum = line.strip_prefix("files sha256 (")?.strip_suffix(')')?;
        let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
        (sum.len() == 64 && sum.bytes().all(hex)).then_some(sum)
    })
}

/// The fingerprint of the files in this binary.
fn shipped() -> String {
    let sums = [("SKILL.md".to_owned(), sha256(SKILL_MD.as_bytes()))].into_iter();
    fingerprint(&sums.collect())
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The SHA-256 of what sha256sum prints for the files, in the order of their
/// paths. Keys are paths with `/`.
fn fingerprint(sums: &BTreeMap<String, String>) -> String {
    let lines: String = sums
        .iter()
        .map(|(path, sum)| format!("{sum}  {path}\n"))
        .collect();
    sha256(lines.as_bytes())
}

/// What is in a skill directory.
struct Tree {
    fingerprint: String,
    /// Every path in it, the marker too.
    entries: Entries,
}

/// The files in `root`, or `None` when something there is not a plain file
/// that this CLI could have written.
fn read_tree(root: &Path) -> Result<Option<Tree>> {
    fn walk(
        dir: &Path,
        prefix: &str,
        sums: &mut BTreeMap<String, String>,
        entries: &mut Entries,
    ) -> Result<bool> {
        let found = fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))?;
        for entry in found {
            let entry = entry?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                return Ok(false);
            };
            let path = format!("{prefix}{name}");
            let kind = entry.file_type()?;
            entries.push((PathBuf::from(&path), kind.is_dir()));
            if kind.is_dir() {
                if !walk(&entry.path(), &format!("{path}/"), sums, entries)? {
                    return Ok(false);
                }
            } else if !kind.is_file() {
                return Ok(false);
            } else if path != MARKER && name != ".DS_Store" {
                // No file that an install writes is near this large.
                if entry.metadata()?.len() > 4 << 20 {
                    return Ok(false);
                }
                let bytes = read_regular(&entry.path(), 4 << 20, false)
                    .with_context(|| format!("reading {}", entry.path().display()))?;
                sums.insert(path, sha256(&bytes));
            }
        }
        Ok(true)
    }
    let (mut sums, mut entries) = (BTreeMap::new(), Entries::new());
    let plain = walk(root, "", &mut sums, &mut entries)?;
    Ok(plain.then(|| Tree {
        fingerprint: fingerprint(&sums),
        entries,
    }))
}

/// What is at `dir`, where `found` is its own metadata.
fn inspect_copy(dir: &Path, found: Option<&Metadata>) -> Result<(State, Option<Copy>)> {
    let Some(found) = found else {
        return Ok((State::Missing, None));
    };
    let Some(marker) = read_marker(dir, found)? else {
        return Ok((State::Unmanaged, None));
    };
    let copy = compare(&marker, read_tree(dir)?.as_ref());
    Ok((State::Managed, Some(copy)))
}

/// The marker of the copy at `dir`, or `None` when this CLI didn't write it.
fn read_marker(dir: &Path, found: &Metadata) -> Result<Option<String>> {
    let marker = dir.join(MARKER);
    if !found.is_dir() || !marker.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return Ok(None);
    }
    let marker = read_regular(&marker, 4 << 20, false).context("reading the marker")?;
    Ok(String::from_utf8(marker)
        .ok()
        .filter(|text| is_marker(text.as_bytes())))
}

fn compare(marker: &str, now: Option<&Tree>) -> Copy {
    let now = now.map(|tree| tree.fingerprint.as_str());
    let ours = shipped();
    let (edited, outdated) = match marked_fingerprint(marker) {
        Some(wrote) => (Some(now != Some(wrote)), wrote != ours),
        None if now == Some(ours.as_str()) => (Some(false), false),
        None => (None, true),
    };
    let head = marker.lines().next().unwrap_or_default();
    Copy {
        installed_version: head[MANAGED.len()..].trim_end_matches(')').to_owned(),
        edited,
        outdated,
    }
}

/// An error unless the copy at `at` may be removed. `shown` is where it was
/// installed. Without `force`, returns what is in it, so that no more than
/// that goes. With `force` the marker alone decides, and everything goes,
/// files that can't be read too.
fn check_removable(
    at: &Path,
    found: &Metadata,
    shown: &Path,
    force: bool,
) -> Result<Option<Entries>> {
    let shown = shown.display();
    let Some(marker) = read_marker(at, found)? else {
        bail!("{shown} was not written by {CLI}, so it stays");
    };
    if force {
        return Ok(None);
    }
    let tree = read_tree(at)?;
    let copy = compare(&marker, tree.as_ref());
    ensure!(
        copy.edited.is_some(),
        "{shown} may have been edited since {CLI} wrote it, use --force to remove it"
    );
    ensure!(
        copy.edited == Some(false),
        "{shown} was edited since {CLI} wrote it, use --force to remove it"
    );
    Ok(tree.map(|tree| tree.entries))
}

/// The commands that bring the copy up to date and take it away. Installing
/// again leaves the link as it is, made or not.
fn commands(project: bool, entry: &Entry) -> (Vec<&'static str>, Vec<&'static str>) {
    let mut update = vec![CLI, "skill", "install"];
    let mut remove = vec![CLI, "skill", "uninstall"];
    if project {
        update.push("--project");
        remove.push("--project");
    }
    match (project, entry.link.is_some()) {
        (true, true) => update.push("--claude"),
        (false, false) if entry.state != State::Missing => update.push("--no-claude"),
        _ => {}
    }
    (update, remove)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use tempfile::tempdir;

    /// The vector in the shared convention, so every CLI computes the same one.
    #[test]
    fn fingerprint_matches_the_shared_vector() -> Result<()> {
        let dir = tempdir()?;
        let root = dir.path();
        fs::create_dir(root.join("references"))?;
        fs::write(root.join("SKILL.md"), "hello\n")?;
        fs::write(root.join("references/a.md"), "world\n")?;
        fs::write(root.join("references/.DS_Store"), "")?;
        fs::write(root.join(MARKER), "ignored")?;
        assert_eq!(
            read_tree(root)?.unwrap().fingerprint,
            "fbd45a481ea0fd73ae4a10f6ad7ecec299c21f96c1cd2a0f27bdb5cf9bfaa297"
        );
        symlink("SKILL.md", root.join("link"))?;
        assert!(read_tree(root)?.is_none());
        Ok(())
    }

    fn installed(home: &Path) -> Result<(PathBuf, PathBuf)> {
        let dir = home.join(".agents/skills").join(NAME);
        let link = home.join(".claude/skills").join(NAME);
        fs::create_dir_all(&dir)?;
        fs::create_dir_all(link.parent().unwrap())?;
        fs::write(dir.join("SKILL.md"), SKILL_MD)?;
        fs::write(dir.join(MARKER), marker())?;
        symlink(&dir, &link)?;
        Ok((dir, link))
    }

    #[test]
    fn a_change_during_removal_puts_both_back() -> Result<()> {
        let home = tempdir()?;
        let (dir, link) = installed(home.path())?;
        let places = Places::new(home.path(), false)?;
        let failed =
            transaction::remove_all(&[&places.dir, places.link().unwrap()], |dest, moved| {
                assert!(!dir.exists() || dest.path == link);
                if dest.path == link {
                    bail!("changed")
                }
                check_removable(moved, dest.previous.as_ref().unwrap(), &dest.path, false)
            });
        assert!(format!("{:#}", failed.unwrap_err()).contains("changed"));
        assert_eq!(fs::read_to_string(link.join("SKILL.md"))?, SKILL_MD);
        for root in [".agents", ".claude"] {
            assert_eq!(fs::read_dir(home.path().join(root))?.count(), 1);
        }
        Ok(())
    }

    /// A program with the folder open can add a file after the last look at it.
    #[test]
    fn a_file_that_came_late_survives_the_removal() -> Result<()> {
        for late in [false, true] {
            let home = tempdir()?;
            let (dir, link) = installed(home.path())?;
            // Neither counts as an edit, so both go with the copy.
            fs::create_dir(dir.join("empty"))?;
            fs::write(dir.join("empty/.DS_Store"), "")?;
            let places = Places::new(home.path(), false)?;
            let aside = std::cell::RefCell::new(PathBuf::new());
            let dests = [&places.dir, places.link().unwrap()];
            let removed = transaction::remove_all(&dests, |dest, moved| {
                if dest.path == link {
                    if late {
                        fs::write(aside.borrow().join("empty/notes"), "keep")?;
                    }
                    return Ok(None);
                }
                aside.replace(moved.to_owned());
                check_removable(moved, dest.previous.as_ref().unwrap(), &dest.path, false)
            });
            let aside = aside.into_inner();
            assert!(link.symlink_metadata().is_err());
            if late {
                let error = format!("{:#}", removed.unwrap_err());
                assert!(error.contains(aside.to_str().unwrap()), "{error}");
                assert_eq!(fs::read_to_string(aside.join("empty/notes"))?, "keep");
            } else {
                removed?;
                assert!(aside.symlink_metadata().is_err());
            }
        }
        Ok(())
    }
}
