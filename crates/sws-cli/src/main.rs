//! `sws`: headless commands over sws-core. A result is JSON on standard output, an error goes to standard
//! error. Exit code 1: it failed or found damage; 2: the command was not understood.

use std::path::PathBuf;
use std::process::ExitCode;

use serde::Serialize;
use sws_core::{CoreError, Universe, Validation};

const USAGE: &str = "usage:
  sws init <DIR> --name <NAME>                create a universe in DIR
  sws info <DIR>                              say what the universe is
  sws validate <DIR>                          look for damage and unfinished entries
  sws backup <DIR> [--to <FOLDER>]            write a .swsarchive (default: DIR/backups)
  sws restore <FILE> [--to <FOLDER>]          restore a .swsarchive into a new folder
  sws export <DIR> [--to <FOLDER>] [--history]
                                              write open JSON and pictures (default: DIR/exports)
  sws migrate <DIR> [--dry-run]               upgrade an older universe, after a backup;
                                              --dry-run tries it on a copy";

/// The options in any order, each at most once.
#[derive(Default)]
struct Options {
    name: Option<String>,
    to: Option<String>,
    history: bool,
    dry_run: bool,
}

/// The command, its folder or file, and its options; `None` if anything isn't understood.
fn parse(args: &[String]) -> Option<(&str, PathBuf, Options)> {
    let (command, rest) = args.split_first()?;
    let (mut target, mut options) = (None, Options::default());
    let mut rest = rest.iter();
    while let Some(arg) = rest.next() {
        let known = match (command.as_str(), arg.as_str()) {
            ("init", "--name") => options.name.replace(rest.next()?.clone()).is_none(),
            ("backup" | "restore" | "export", "--to") => {
                options.to.replace(rest.next()?.clone()).is_none()
            }
            ("export", "--history") => !std::mem::replace(&mut options.history, true),
            ("migrate", "--dry-run") => !std::mem::replace(&mut options.dry_run, true),
            (_, a) if a.starts_with("--") => false,
            _ => target.replace(PathBuf::from(arg)).is_none(),
        };
        if !known {
            return None;
        }
    }
    Some((command, target?, options))
}

fn show(result: &impl Serialize) {
    println!(
        "{}",
        serde_json::to_string_pretty(result).expect("results serialise")
    );
}

/// Whether all is well: the exit code of a check says so.
fn checked(result: &impl Serialize, found: &Validation) -> bool {
    show(result);
    found.damage.is_empty()
}

/// `None` if there is no such command.
fn run(command: &str, target: PathBuf, options: Options) -> Result<Option<bool>, CoreError> {
    // The core looks at a file's folder and its parent, which a relative path may not have.
    let target = std::path::absolute(target)?;
    let to = options.to.map(std::path::absolute).transpose()?;
    match (command, options.name) {
        ("init", Some(name)) => show(&Universe::create(&target, &name)?.info()),
        ("info", _) => show(&Universe::peek(&target)?),
        ("validate", _) => {
            let found = sws_core::validate(&target)?;
            return Ok(Some(checked(&found, &found)));
        }
        ("backup", _) => show(&sws_core::backup(&target, to.as_deref())?),
        ("restore", _) => show(&sws_core::restore(&target, to.as_deref())?),
        ("export", _) => show(&sws_core::export(&target, to.as_deref(), options.history)?),
        ("migrate", _) if options.dry_run => {
            let trial = sws_core::try_migration(&target)?;
            return Ok(Some(checked(&trial, &trial.after)));
        }
        ("migrate", _) => show(&Universe::open(&target)?.info()),
        _ => return Ok(None),
    }
    Ok(Some(true))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if matches!(
        args.first().map(String::as_str),
        Some("--help" | "-h" | "help")
    ) {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let done = match parse(&args) {
        Some((command, target, options)) => run(command, target, options),
        None => Ok(None),
    };
    match done {
        Ok(Some(true)) => ExitCode::SUCCESS,
        Ok(Some(false)) => ExitCode::from(1),
        Ok(None) => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
        Err(e) => {
            eprintln!("error: {e}");
            if matches!(e, CoreError::NeedsUpgrade { .. }) {
                eprintln!(
                    "`sws migrate <DIR>` upgrades it; with --dry-run it only tries, on a copy"
                );
            }
            ExitCode::from(1)
        }
    }
}
