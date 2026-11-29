//! Writes an ECharts option, as JSON, as the elements of a `Chart`.
//!
//! usage: from-option [option.json] [--root Name]
//!
//! It reads standard input without a file, and writes the QML to standard
//! output. A key with no typed property is refused, by where it is, and
//! nothing is written.

use std::io::Read as _;
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let (mut file, mut root) = (None, "Chart".to_owned());
    while let Some(a) = args.next() {
        match a.as_str() {
            "--root" => root = args.next().unwrap_or(root),
            "-h" | "--help" => {
                println!("usage: from-option [option.json] [--root Name]");
                return ExitCode::SUCCESS;
            }
            _ => file = Some(a),
        }
    }
    let text = match &file {
        Some(f) => std::fs::read_to_string(f),
        None => {
            let mut s = String::new();
            std::io::stdin().read_to_string(&mut s).map(|_| s)
        }
    };
    let option = match text
        .map_err(|e| e.to_string())
        .and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()))
    {
        Ok(v) => v,
        Err(e) => {
            eprintln!("from-option: {e}");
            return ExitCode::FAILURE;
        }
    };
    match ljos_charts::import::from_option(&option, &root) {
        Ok(qml) => {
            print!("{qml}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("from-option: {e}");
            ExitCode::FAILURE
        }
    }
}
