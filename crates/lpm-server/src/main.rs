//! `lpm` — Local Project Manager.
//!
//! `lpm` opens the terminal ports widget (starting the background daemon if
//! needed); `lpm serve` runs the server in the foreground. See `lpm help`.

use std::process::ExitCode;

use lpm_server::cli::{self, Command, USAGE};
use lpm_server::config::Config;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = match cli::parse(&args) {
        Ok(c) => c,
        Err(e) => return fail(&format!("{e}\n\n{USAGE}")),
    };
    match cmd {
        Command::Help => return out(USAGE),
        Command::Version => return out(&format!("lpm {}", env!("CARGO_PKG_VERSION"))),
        _ => {}
    }
    let config = match Config::from_env() {
        Ok(c) => c,
        Err(e) => return fail(&e.to_string()),
    };
    if cmd != Command::Serve {
        return cli::run(cmd, &config);
    }
    lpm_server::serve_blocking(config)
}

#[allow(clippy::print_stdout)]
fn out(text: &str) -> ExitCode {
    println!("{}", text.trim_end());
    ExitCode::SUCCESS
}

#[allow(clippy::print_stderr)]
fn fail(text: &str) -> ExitCode {
    eprintln!("lpm: {}", text.trim_end());
    ExitCode::from(2)
}
