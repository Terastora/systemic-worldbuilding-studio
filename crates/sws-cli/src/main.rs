//! `sws`: headless commands over sws-core. A result is JSON on standard output, an error goes to standard
//! error. Exit code 1: it failed or found damage; 2: the command was not understood.

use std::io::{ErrorKind, Write};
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
    // `--to --history` is a forgotten folder, not one with that name (`./--history` is).
    let value = |next: Option<&String>| next.filter(|v| !v.starts_with("--")).cloned();
    while let Some(arg) = rest.next() {
        let known = match (command.as_str(), arg.as_str()) {
            ("init", "--name") => options.name.replace(value(rest.next())?).is_none(),
            ("backup" | "restore" | "export", "--to") => {
                options.to.replace(value(rest.next())?).is_none()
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

fn print(text: &str) -> Result<(), CoreError> {
    match writeln!(std::io::stdout(), "{text}") {
        // Whoever read it has seen enough. The work itself is done.
        Err(e) if e.kind() == ErrorKind::BrokenPipe => Ok(()),
        printed => Ok(printed?),
    }
}

fn show(result: &impl Serialize) -> Result<Option<bool>, CoreError> {
    print(&serde_json::to_string_pretty(result).expect("results serialise"))?;
    Ok(Some(true))
}

fn checked(result: &impl Serialize, found: &Validation) -> Result<Option<bool>, CoreError> {
    show(result)?;
    Ok(Some(found.damage.is_empty()))
}

/// Whether all is well, or `None` if there is no such command.
fn run(command: &str, target: PathBuf, options: Options) -> Result<Option<bool>, CoreError> {
    // The core looks at a file's folder and its parent, which a relative path may not have.
    let target = std::path::absolute(target)?;
    let to = options.to.map(std::path::absolute).transpose()?;
    match (command, options.name) {
        ("init", Some(name)) => show(&Universe::create(&target, &name)?.info()),
        ("info", _) => show(&Universe::peek(&target)?),
        ("validate", _) => {
            let found = sws_core::validate(&target)?;
            checked(&found, &found)
        }
        ("backup", _) => show(&sws_core::backup(&target, to.as_deref())?),
        ("restore", _) => show(&sws_core::restore(&target, to.as_deref())?),
        ("export", _) => show(&sws_core::export(&target, to.as_deref(), options.history)?),
        ("migrate", _) if options.dry_run => {
            let trial = sws_core::try_migration(&target)?;
            checked(&trial, &trial.after)
        }
        ("migrate", _) => show(&Universe::open(&target)?.info()),
        _ => Ok(None),
    }
}

fn main() -> ExitCode {
    let args = std::env::args_os().skip(1).map(|a| a.into_string());
    let Ok(args) = args.collect::<Result<Vec<_>, _>>() else {
        eprintln!("error: an argument is not valid text");
        return ExitCode::from(2);
    };
    let done = match parse(&args) {
        _ if args.iter().any(|a| a == "--help") => print(USAGE).map(|()| Some(true)),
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
