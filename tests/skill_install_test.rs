//! Exercise the real binary with isolated user and project roots.

#![cfg(any(target_os = "linux", target_os = "macos"))]

use std::fs;
use std::os::unix::fs::{symlink, MetadataExt, PermissionsExt};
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

/// `strix skill <verb> --json`, and its one entry in `skills`.
fn skill(home: &Path, verb: &str, flags: &[&str]) -> (Value, Value) {
    let args = [&["skill", verb, "--json"][..], flags].concat();
    let out = run(home, &args);
    assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
    let result: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(result["cli"], "strix");
    assert_eq!(result["skills"].as_array().unwrap().len(), 1);
    let entry = result["skills"][0].clone();
    assert_eq!(entry["skill"], "strix-review");
    (result, entry)
}

fn refuses_uninstall(home: &Path, flags: &[&str], why: &str) {
    let args = [&["skill", "uninstall", "--json"][..], flags].concat();
    let out = run(home, &args);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let result: Value = serde_json::from_slice(&out.stdout).unwrap();
    let message = result["error"]["message"].as_str().unwrap();
    assert!(message.contains(why), "{message}");
    no_temp(home);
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
        &["skill", "status", "SENSITIVE"],
        &["skill", "uninstall", "--SENSITIVE"],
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
    let written = fs::read_to_string(&marker).unwrap();
    assert!(written.starts_with(&stamp), "{written}");
    let inode = skill.metadata().unwrap().ino();
    assert_eq!(install(home, &[], 0)["status"], "unchanged");
    assert_eq!(skill.metadata().unwrap().ino(), inode);
    fs::write(&skill, "old version").unwrap();
    assert_eq!(install(home, &[], 0)["status"], "updated");
    assert_eq!(fs::read_to_string(&skill).unwrap(), SOURCE);
    fs::write(&marker, "managed by strix skill install (0.0.1)\n").unwrap();
    assert_eq!(install(home, &[], 0)["status"], "updated");
    let written = fs::read_to_string(&marker).unwrap();
    assert!(written.starts_with(&stamp), "{written}");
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

#[test]
fn status_tells_edited_from_outdated() {
    let home = tempdir().unwrap();
    let home = home.path();
    let states = |edited: Value, outdated: bool| {
        let (_, entry) = skill(home, "status", &[]);
        assert_eq!(entry["state"], "managed");
        assert_eq!(
            (&entry["edited"], &entry["outdated"]),
            (&edited, &json!(outdated))
        );
        entry
    };
    let (report, entry) = skill(home, "status", &[]);
    assert_eq!(entry["state"], "missing");
    assert!(entry.get("edited").is_none() && entry.get("link").is_none());
    assert_eq!(report["update"], json!(["strix", "skill", "install"]));
    assert_eq!(report["remove"], json!(["strix", "skill", "uninstall"]));
    assert!(!home.join(".agents").exists());

    let installed = install(home, &[], 0);
    let entry = states(json!(false), false);
    assert_eq!(entry["dir"], installed["dir"]);
    assert_eq!(entry["link"], installed["link"]);
    assert_eq!(entry["installed_version"], installed["version"]);

    let (file, marker) = (
        home.join(CANON).join("SKILL.md"),
        home.join(CANON).join(".strix-managed"),
    );
    let current = fs::read_to_string(&marker).unwrap();
    assert!(current.ends_with(")\n"), "older versions check for this");
    fs::write(&file, "mine").unwrap();
    states(json!(true), false);
    fs::remove_file(&file).unwrap();
    states(json!(true), false);
    fs::write(&file, SOURCE).unwrap();
    fs::write(home.join(CANON).join("mine"), "").unwrap();
    states(json!(true), false);
    let large = fs::File::create(home.join(CANON).join("mine")).unwrap();
    large.set_len(5 << 20).unwrap();
    states(json!(true), false);
    fs::remove_file(home.join(CANON).join("mine")).unwrap();

    // Another version's files, as it wrote them.
    fs::write(&file, "hello\n").unwrap();
    let older = "managed by strix skill install (0.0.1)\nfiles sha256 (OLD)\n";
    let sum = "472e8eba69af61eb574f580e643efccd44beb1f90896158228ee95e91e5b2497";
    fs::write(&marker, older.replace("OLD", sum)).unwrap();
    states(json!(false), true);

    // Markers from before the fingerprint.
    fs::write(&marker, "managed by strix skill install (0.0.1)\n").unwrap();
    assert_eq!(states(Value::Null, true)["installed_version"], "0.0.1");
    fs::write(&file, SOURCE).unwrap();
    states(json!(false), false);

    fs::remove_file(home.join(LINK)).unwrap();
    let (report, entry) = skill(home, "status", &[]);
    assert!(entry.get("link").is_none());
    assert_eq!(report["update"][3], "--no-claude");
    fs::remove_file(&marker).unwrap();
    let (_, entry) = skill(home, "status", &[]);
    assert_eq!(entry["state"], "unmanaged");
    assert!(entry.get("edited").is_none());
}

#[test]
fn project_status_and_uninstall_stay_in_the_project() {
    let home = tempdir().unwrap();
    let home = home.path();
    install(home, &["--project", "--claude"], 0);
    let (report, _) = skill(home, "status", &["--project"]);
    assert_eq!(report["scope"], "project");
    assert_eq!(
        report["update"],
        json!(["strix", "skill", "install", "--project", "--claude"])
    );
    assert_eq!(
        report["remove"],
        json!(["strix", "skill", "uninstall", "--project"])
    );
    let (_, gone) = skill(home, "uninstall", &["--project"]);
    assert_eq!(gone["status"], "removed");
    assert!(!home.join(CANON).exists());
    assert!(home.join(LINK).symlink_metadata().is_err());

    // Without the link, install never looks at .claude. Neither may these fail
    // on it, nor follow it out of the project.
    fs::remove_dir_all(home.join(".claude")).unwrap();
    let outside = tempdir().unwrap();
    fs::create_dir(outside.path().join("skills")).unwrap();
    let theirs = outside.path().join("skills/strix-review");
    symlink(home.join(CANON), &theirs).unwrap();
    symlink(outside.path(), home.join(".claude")).unwrap();
    install(home, &["--project"], 0);
    let (_, entry) = skill(home, "status", &["--project"]);
    assert_eq!(entry["state"], "managed");
    assert!(entry.get("link").is_none());
    skill(home, "uninstall", &["--project"]);
    assert!(!home.join(CANON).exists() && theirs.is_symlink());
}

#[test]
fn uninstall_removes_only_what_strix_wrote() {
    let home = tempdir().unwrap();
    let home = home.path();
    let gone = |flags: &[&str], status: &str| {
        let (_, entry) = skill(home, "uninstall", flags);
        assert_eq!(entry["status"], status);
        assert!(home.join(CANON).symlink_metadata().is_err());
        no_temp(home);
        entry
    };
    gone(&[], "absent");
    assert!(!home.join(".agents").exists());

    let installed = install(home, &[], 0);
    assert_eq!(gone(&[], "removed")["link"], installed["link"]);
    assert!(home.join(LINK).symlink_metadata().is_err());

    // A link to where the copy was is still ours. One that leads elsewhere isn't.
    install(home, &[], 0);
    fs::remove_dir_all(home.join(CANON)).unwrap();
    assert_eq!(gone(&[], "removed")["link"], installed["link"]);
    install(home, &["--no-claude"], 0);
    symlink(home, home.join(LINK)).unwrap();
    assert!(gone(&[], "removed").get("link").is_none());
    assert_eq!(fs::read_link(home.join(LINK)).unwrap(), home);
    fs::remove_file(home.join(LINK)).unwrap();

    install(home, &[], 0);
    let file = home.join(CANON).join("SKILL.md");
    fs::write(&file, "mine").unwrap();
    refuses_uninstall(home, &[], "--force");
    assert_eq!(
        fs::read_to_string(home.join(LINK).join("SKILL.md")).unwrap(),
        "mine"
    );
    fs::write(
        home.join(CANON).join(".strix-managed"),
        "managed by strix skill install (0.0.1)\n",
    )
    .unwrap();
    refuses_uninstall(home, &[], "may have been edited");
    gone(&["--force"], "removed");

    // With --force, a file that can't be read is no reason to keep the copy.
    install(home, &[], 0);
    let locked = home.join(CANON).join("locked");
    fs::write(&locked, "").unwrap();
    fs::set_permissions(&locked, PermissionsExt::from_mode(0o000)).unwrap();
    refuses_uninstall(home, &[], "");
    gone(&["--force"], "removed");

    fs::create_dir_all(home.join(CANON)).unwrap();
    fs::write(&file, "theirs").unwrap();
    refuses_uninstall(home, &[], "not written by strix");
    refuses_uninstall(home, &["--force"], "not written by strix");
    assert_eq!(fs::read_to_string(&file).unwrap(), "theirs");
}
