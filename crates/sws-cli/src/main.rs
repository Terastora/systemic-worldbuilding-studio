//! `sws`: headless commands over sws-core.

use std::path::PathBuf;
use std::process::ExitCode;

use sws_core::Universe;

const USAGE: &str = "usage:\n  sws init <DIR> --name <NAME>\n  sws info <DIR>";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["init", dir, "--name", name] => Universe::create(&PathBuf::from(dir), name),
        ["info", dir] => Universe::open(&PathBuf::from(dir)),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(u) => {
            println!(
                "{}",
                serde_json::to_string_pretty(&u.info()).expect("UniverseInfo serialises")
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(1)
        }
    }
}
