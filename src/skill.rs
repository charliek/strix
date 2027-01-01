//! The binary, skills.sh and Claude plugin all ship the same review skill.

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod install;

use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::{error::ErrorKind, CommandFactory, Parser};
use directories::BaseDirs;
use serde_json::json;

use crate::cli::SkillAction;
use crate::config;

const NAME: &str = "strix-review";
const SKILL_MD: &str = include_str!("../skills/strix-review/SKILL.md");

// Let clap distinguish the subcommand from a path or option value, including
// after global flags. Its default usage errors echo arbitrary command tokens.
pub(crate) fn handle_usage_error(err: &clap::Error) {
    let args: Vec<_> = std::env::args_os().collect();
    let is_skill = args.iter().enumerate().skip(1).any(|(i, arg)| {
        arg == "skill"
            && matches!(
                crate::cli::Cli::try_parse_from(&args[..=i]).map(|cli| cli.command),
                Ok(Some(crate::cli::Command::Skill { .. }))
            )
    });
    if !is_skill {
        return;
    }
    let message = match err.kind() {
        ErrorKind::InvalidSubcommand => {
            "unknown skill command, expected install, status, uninstall or path"
        }
        ErrorKind::ArgumentConflict
            if args.iter().any(|a| a == "--claude") && args.iter().any(|a| a == "--no-claude") =>
        {
            "conflicting arguments, use only one of --claude or --no-claude"
        }
        _ => "invalid skill arguments, see 'strix skill --help'",
    };
    if args.iter().any(|arg| arg == "--json") {
        println!(
            "{}",
            json!({"error": {"kind": "usage", "message": message}})
        );
    } else {
        eprintln!("error: {message}");
    }
    std::process::exit(2)
}

pub fn run(action: Option<&SkillAction>) -> Result<()> {
    match action {
        None => {
            let mut cli = crate::cli::Cli::command();
            cli.build();
            cli.find_subcommand_mut("skill").unwrap().print_help()?;
            Ok(())
        }
        Some(SkillAction::Path { json }) => path(*json),
        Some(SkillAction::Install(args)) => {
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            let result = install::run(args);
            #[cfg(not(any(target_os = "linux", target_os = "macos")))]
            let result = Err(anyhow::anyhow!("skill install requires Linux or macOS"));
            or_json_error(result, "install", args.json)
        }
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        Some(SkillAction::Status { project, json }) => {
            report(install::status::status(*project), *json)
        }
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        Some(SkillAction::Uninstall {
            project,
            force,
            json,
        }) => report(install::status::uninstall(*project, *force), *json),
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        Some(SkillAction::Status { json, .. } | SkillAction::Uninstall { json, .. }) => {
            or_json_error(
                Err(anyhow::anyhow!("this command requires Linux or macOS")),
                "internal",
                *json,
            )
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn report<T: serde::Serialize + std::fmt::Display>(result: Result<T>, json: bool) -> Result<()> {
    let printed = result.and_then(|value| {
        if json {
            println!("{}", serde_json::to_string(&value)?);
        } else {
            print!("{value}");
        }
        Ok(())
    });
    or_json_error(printed, "internal", json)
}

/// With `--json`, print the error as JSON and exit here.
fn or_json_error(result: Result<()>, kind: &str, json: bool) -> Result<()> {
    if let (true, Err(err)) = (json, &result) {
        println!(
            "{}",
            json!({"error": {"kind": kind, "message": format!("{err:#}")}})
        );
        std::process::exit(1);
    }
    result
}

/// The base data directory: `$STRIX_DATA_DIR` when set to a non-empty value
/// (keeps tests hermetic and lets callers relocate it), else the platform data
/// dir from the `directories` crate — mirroring how `config::config_dir`
/// resolves the config directory. An empty `$STRIX_DATA_DIR` counts as unset,
/// the conventional treatment; a set-but-non-UTF-8 value is an error, not a
/// silent fallback. A relative value is resolved against the current directory
/// so the printed path always honours the absolute-path contract — and if the
/// current directory is unavailable, that is an error too.
fn data_dir() -> Result<PathBuf> {
    match std::env::var("STRIX_DATA_DIR") {
        Ok(dir) if !dir.is_empty() => {
            let dir = PathBuf::from(dir);
            if dir.is_absolute() {
                Ok(dir)
            } else {
                let cwd = std::env::current_dir()
                    .context("resolving relative STRIX_DATA_DIR against the current directory")?;
                Ok(cwd.join(dir))
            }
        }
        Err(std::env::VarError::NotUnicode(_)) => {
            anyhow::bail!("STRIX_DATA_DIR is not valid UTF-8")
        }
        _ => BaseDirs::new()
            .map(|base| base.data_dir().to_path_buf())
            .context(
                "could not determine a data directory; set STRIX_DATA_DIR to choose one explicitly",
            ),
    }
}

/// Materialize the skill under `<data_dir>/strix/skills/strix-review/` and print
/// its absolute path. Written atomically on every invocation so a stale on-disk
/// copy is always refreshed to match this binary.
fn path(json_out: bool) -> Result<()> {
    let base = data_dir()?;
    let skill_dir = base.join("strix").join("skills").join(NAME);
    let skill_path = skill_dir.join("SKILL.md");

    std::fs::create_dir_all(&skill_dir)
        .with_context(|| format!("creating skill dir {}", skill_dir.display()))?;
    config::write_atomic(&skill_dir, &skill_path, SKILL_MD)?;

    if json_out {
        let value = json!({ "path": skill_path.to_string_lossy() });
        println!("{}", serde_json::to_string_pretty(&value)?);
    } else {
        println!("{}", skill_path.display());
    }
    Ok(())
}

#[test]
fn embedded_skill_has_valid_frontmatter() {
    let (metadata, body) = SKILL_MD
        .strip_prefix("---\n")
        .unwrap()
        .split_once("\n---\n")
        .unwrap();
    let fields: serde_json::Value = yaml_serde::from_str(metadata).unwrap();
    assert_eq!(fields["name"], NAME);
    let description = fields["description"].as_str().unwrap().trim();
    assert!((1..=1024).contains(&description.chars().count()));
    assert!(!body.trim().is_empty());
}
