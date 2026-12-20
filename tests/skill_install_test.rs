//! Exercise the real binary with isolated user and project roots.

#![cfg(any(target_os = "linux", target_os = "macos"))]

use std::fs;
use std::os::unix::fs::{symlink, MetadataExt};
use std::path::Path;
use std::process::{Command, Output};

use serde_json::{json, Value};
use tempfile::tempdir;

const CANON: &str = ".agents/skills/strix-review";
const LINK: &str = ".claude/skills/strix-review";
const SOURCE: &str = include_str!("../skills/strix-review/SKILL.md");

fn run(home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_strix"))
        .args(args)
        .env("HOME", home)
        .env("STRIX_DATA_DIR", home.join("data"))
        .current_dir(home)
        .output()
        .unwrap()
}

fn install(home: &Path, flags: &[&str], code: i32) -> Value {
    let args = [&["skill", "install", "--json"][..], flags].concat();
    let out = run(home, &args);
    assert_eq!(out.status.code(), Some(code), "{out:?}");
    assert!(out.stderr.is_empty(), "{out:?}");
    let result: Value = serde_json::from_slice(&out.stdout).unwrap();
    if code != 0 {
        assert!(result["error"]["message"].is_string());
    }
    result
}

fn no_temp(root: &Path) {
    for entry in fs::read_dir(root).unwrap() {
        let entry = entry.unwrap();
        assert!(!entry
            .file_name()
            .to_string_lossy()
            .starts_with(".strix-install-"));
        if entry.file_type().unwrap().is_dir() {
            no_temp(&entry.path());
        }
    }
}

#[test]
fn help_and_usage_errors_do_not_write_or_echo_tokens() {
    let home = tempdir().unwrap();
    let home = home.path();
    let help = run(home, &["skill"]);
    assert!(help.status.success());
    let text = String::from_utf8(help.stdout).unwrap();
    assert!(text.contains("install") && text.contains("path"));
    for args in [
        &["skill", "SENSITIVE"][..],
        &["--theme", "dark", "skill", "SENSITIVE"],
        &["skill", "install", "--SENSITIVE"],
        &["skill", "install", "--claude", "--no-claude"],
    ] {
        let out = run(home, args);
        assert_eq!(out.status.code(), Some(2));
        assert!(out.stdout.is_empty());
        assert!(!String::from_utf8_lossy(&out.stderr).contains("SENSITIVE"));
    }
    assert_eq!(
        install(home, &["--no-claude", "--claude"], 2)["error"]["kind"],
        "usage"
    );
    assert_eq!(fs::read_dir(home).unwrap().count(), 0);
}

#[test]
fn fresh_install_no_op_upgrade_and_link_repair() {
    let home = tempdir().unwrap();
    let home = home.path();
    let dir = home.join(CANON);
    let link = home.join(LINK);
    let target = "../../.agents/skills/strix-review";
    let skill = dir.join("SKILL.md");
    assert_eq!(
        install(home, &[], 0),
        json!({
            "skill":"strix-review", "version":env!("CARGO_PKG_VERSION"), "scope":"user",
            "status":"installed", "dir":dir, "files":["SKILL.md"], "link":link, "target":target
        })
    );
    assert_eq!(fs::read_link(&link).unwrap(), Path::new(target));
    assert_eq!(fs::read_to_string(link.join("SKILL.md")).unwrap(), SOURCE);
    let marker = dir.join(".strix-managed");
    let stamp = format!(
        "managed by strix skill install ({})\n",
        env!("CARGO_PKG_VERSION")
    );
    assert_eq!(fs::read_to_string(&marker).unwrap(), stamp);
    let inode = skill.metadata().unwrap().ino();
    assert_eq!(install(home, &[], 0)["status"], "unchanged");
    assert_eq!(skill.metadata().unwrap().ino(), inode);
    fs::write(&skill, "old version").unwrap();
    assert_eq!(install(home, &[], 0)["status"], "updated");
    assert_eq!(fs::read_to_string(&skill).unwrap(), SOURCE);
    fs::write(&marker, "managed by strix skill install (0.0.1)\n").unwrap();
    assert_eq!(install(home, &[], 0)["status"], "updated");
    assert_eq!(fs::read_to_string(&marker).unwrap(), stamp);
    fs::remove_dir_all(&dir).unwrap();
    assert_eq!(install(home, &[], 0)["status"], "updated");
    assert!(link.join("SKILL.md").exists());
    fs::remove_file(&link).unwrap();
    assert_eq!(install(home, &[], 0)["status"], "updated");
    assert!(link.is_symlink());
    no_temp(home);
}

#[test]
fn scope_selects_the_root_and_link_default() {
    let home = tempdir().unwrap();
    let project = tempdir().unwrap();
    let local = |flags: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_strix"))
            .args(["skill", "install", "--project", "--json"])
            .args(flags)
            .env("HOME", home.path())
            .current_dir(project.path())
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    let result = local(&[]);
    assert_eq!(result["scope"], "project");
    assert_eq!(
        result["dir"],
        json!(project.path().canonicalize().unwrap().join(CANON))
    );
    assert!(result.get("link").is_none() && result.get("target").is_none());
    assert!(!project.path().join(".claude").exists());
    assert_eq!(local(&["--claude"])["status"], "updated");
    assert!(project.path().join(LINK).is_symlink());
    assert!(!home.path().join(".agents").exists());
    let result = install(home.path(), &["--no-claude"], 0);
    assert!(result.get("link").is_none() && result.get("target").is_none());
    assert!(!home.path().join(".claude").exists());
    fs::write(home.path().join(".claude"), "leave me alone").unwrap();
    assert_eq!(
        install(home.path(), &["--no-claude", "--force"], 0)["status"],
        "unchanged"
    );
}

#[test]
fn refuses_unmanaged_entries_at_either_destination_until_forced() {
    for dest in [CANON, LINK] {
        for kind in ["file", "directory", "symlink", "dangling"] {
            let home = tempdir().unwrap();
            let home = home.path();
            let foreign = home.join("mine");
            fs::create_dir(&foreign).unwrap();
            fs::write(foreign.join("keep"), "safe").unwrap();
            let path = home.join(dest);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            match kind {
                "file" => fs::write(&path, "mine").unwrap(),
                "directory" => {
                    fs::create_dir(&path).unwrap();
                    fs::write(path.join("SKILL.md"), "my edits").unwrap();
                }
                "symlink" => symlink(&foreign, &path).unwrap(),
                _ => symlink("../../.agents/skills/missing/../strix-review", &path).unwrap(),
            }
            let inode = path.symlink_metadata().unwrap().ino();
            let err = install(home, &[], 1);
            assert!(err["error"]["message"]
                .as_str()
                .unwrap()
                .contains("--force"));
            assert_eq!(path.symlink_metadata().unwrap().ino(), inode);
            assert!(!home
                .join(if dest == CANON { ".claude" } else { ".agents" })
                .exists());
            assert_eq!(install(home, &["--force"], 0)["status"], "updated");
            assert_eq!(
                fs::read_to_string(home.join(LINK).join("SKILL.md")).unwrap(),
                SOURCE
            );
            assert_eq!(fs::read_to_string(foreign.join("keep")).unwrap(), "safe");
            no_temp(home);
        }
    }
}

#[test]
fn extra_entries_and_oversized_files_require_force() {
    let home = tempdir().unwrap();
    let home = home.path();
    install(home, &[], 0);
    let dir = home.join(CANON);
    fs::write(dir.join(".strix-managed"), "unrelated").unwrap();
    install(home, &[], 1);
    install(home, &["--force"], 0);
    let keep = home.join("keep");
    fs::write(&keep, "safe").unwrap();
    symlink(&keep, dir.join("extra")).unwrap();
    install(home, &[], 1);
    install(home, &["--force"], 0);
    fs::File::create(dir.join("SKILL.md"))
        .unwrap()
        .set_len(8 << 20)
        .unwrap();
    install(home, &[], 1);
    install(home, &["--force"], 0);
    assert_eq!(fs::read_to_string(keep).unwrap(), "safe");
    no_temp(home);
}

#[test]
fn dotfiles_use_physical_paths_and_warn_only_for_user_links() {
    let home = tempdir().unwrap();
    let home = home.path();
    let dotfiles = home.join("dotfiles/claude");
    fs::create_dir_all(&dotfiles).unwrap();
    symlink(&dotfiles, home.join(".claude")).unwrap();
    fs::write(
        home.join("settings"),
        r#"{"enabledPlugins":{"strix@strix":true}}"#,
    )
    .unwrap();
    symlink(home.join("settings"), dotfiles.join("settings.json")).unwrap();
    let result = install(home, &[], 0);
    assert_eq!(result["target"], "../../../.agents/skills/strix-review");
    assert!(result["note"].as_str().unwrap().contains("--no-claude"));
    assert!(home.join(LINK).join("SKILL.md").exists());
    assert!(install(home, &["--no-claude"], 0).get("note").is_none());
    assert_eq!(install(home, &[], 0)["status"], "unchanged");
    no_temp(home);
}

#[test]
fn aliased_or_nested_destinations_are_never_replaced() {
    for (a, b) in [(".agents", ".claude"), (".claude", ".agents")] {
        for suffix in ["", "/strix-review", "/strix-review/deeper"] {
            let home = tempdir().unwrap();
            let home = home.path();
            let root = home.join(a).join("skills");
            fs::create_dir_all(root.join("strix-review/deeper")).unwrap();
            fs::create_dir(home.join(b)).unwrap();
            symlink(
                home.join(format!("{a}/skills{suffix}")),
                home.join(b).join("skills"),
            )
            .unwrap();
            let err = install(home, &["--force"], 1);
            assert!(err["error"]["message"]
                .as_str()
                .unwrap()
                .contains("overlap"));
            assert!(root.join("strix-review/deeper").exists());
            no_temp(home);
        }
    }
}

#[test]
fn project_symlinks_and_non_directory_parents_fail_before_writing() {
    for part in [".agents", ".agents/skills", ".claude", ".claude/skills"] {
        let home = tempdir().unwrap();
        let home = home.path();
        let outside = tempdir().unwrap();
        let parent = home.join(part);
        fs::create_dir_all(parent.parent().unwrap()).unwrap();
        symlink(outside.path(), &parent).unwrap();
        install(home, &["--project", "--claude", "--force"], 1);
        assert!(fs::read_dir(outside.path()).unwrap().next().is_none());
        fs::remove_file(&parent).unwrap();
        fs::write(&parent, "file").unwrap();
        install(home, &["--force"], 1);
        assert!(!home.join(CANON).exists());
        assert!(!home.join(LINK).is_symlink());
        no_temp(home);
    }
}
