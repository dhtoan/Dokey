// dokey-cli - command-line front end for Dokey Core.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.
//
// Reads text typed in Telex (or VNI) and prints it as Vietnamese:
//   echo "tieengs Vieetj" | dokey-cli      -> tiếng Việt
//   dokey-cli --vni "Vie65t Nam"           -> Việt Nam

use std::io::{self, BufRead, Write};
use std::process::ExitCode;

use dokey_core::{hangul, Encoding, Engine, InputMethod, Options, VERSION};

const USAGE: &str = "\
Usage: dokey-cli [options] [text...]
  Converts Telex/VNI key sequences to Vietnamese. Without text, reads stdin.

Options:
  --vni          use VNI instead of Telex
  --old-tone     old tone placement (hòa, khỏe, thúy)
  --no-spell     do not keep non-Vietnamese words as typed
  --combining    output combining tone marks
  --quick-telex  cc gg kk nn pp qq tt at a word start -> ch gi kh ng ph qu th
  --korean       Korean 2-beolsik instead of Vietnamese (gksrnr -> 한국)
  -v, --version  print version
  -h, --help     show this help";

fn convert(line: &str, options: &Options, korean: bool) -> String {
    if korean {
        return hangul::HangulEngine::simulate(line);
    }
    // Ending with a space finalizes the last word; it is removed afterwards.
    let mut out = Engine::simulate(&format!("{line} "), options);
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

fn run() -> io::Result<ExitCode> {
    let mut options = Options::default();
    let mut korean = false;
    let mut words: Vec<String> = Vec::new();
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--vni" => options.method = InputMethod::Vni,
            "--old-tone" => options.modern_tone_style = false,
            "--no-spell" => options.check_spelling = false,
            "--combining" => options.encoding = Encoding::UnicodeCombining,
            "--quick-telex" => options.quick_telex = true,
            "--korean" => korean = true,
            "-v" | "--version" => {
                println!("{VERSION}");
                return Ok(ExitCode::SUCCESS);
            }
            "-h" | "--help" => {
                println!("dokey-cli - Vietnamese input engine (Dokey Core {VERSION})\n\n{USAGE}");
                return Ok(ExitCode::SUCCESS);
            }
            unknown if unknown.starts_with("--") => {
                eprintln!("dokey-cli: unknown option {unknown}");
                return Ok(ExitCode::from(2));
            }
            _ => words.push(arg),
        }
    }
    let mut out = io::stdout().lock();
    if !words.is_empty() {
        writeln!(out, "{}", convert(&words.join(" "), &options, korean))?;
        return Ok(ExitCode::SUCCESS);
    }
    for line in io::stdin().lock().lines() {
        writeln!(out, "{}", convert(&line?, &options, korean))?;
    }
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        // A closed pipe (dokey-cli | head) is not an error worth reporting.
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("dokey-cli: {error}");
            ExitCode::FAILURE
        }
    }
}
