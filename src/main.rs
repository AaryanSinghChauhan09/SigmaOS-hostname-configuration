#![forbid(unsafe_code)]
//! SigmaOS-hostname-configuration — hostname CLI.
//!
//! Commands:
//!   hostname get                  Show static/transient/pretty
//!   hostname set NAME             Set static + transient (hostnamectl)
//!   hostname static NAME          Write /etc/hostname only
//!   hostname pretty NAME          Set pretty hostname
//!   hostname transient NAME       Set kernel hostname (until reboot)
//!
//! Static file: /etc/hostname (SIGMAOS_HOSTNAME_FILE override).
//! Backend: hostnamectl / hostname binaries.

use std::process::ExitCode;

use hostname_configuration::Hostname;

fn fail(msg: impl std::fmt::Display) -> ExitCode {
    eprintln!("sigmaos-hostname-configuration: {msg}");
    ExitCode::FAILURE
}

const USAGE: &str = "usage: sigmaos-hostname-configuration <command>\n\
         \n\
         commands:\n\
         \x20 get\n\
         \x20 set NAME            static + transient\n\
         \x20 static NAME         /etc/hostname only\n\
         \x20 pretty NAME         pretty hostname\n\
         \x20 transient NAME      kernel hostname (until reboot)";

fn usage() -> ! {
    eprintln!("{USAGE}");
    std::process::exit(2);
}

fn help() -> ! {
    println!("{USAGE}");
    std::process::exit(0);
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args[0] == "-h" || args[0] == "--help" {
        help();
    }
    let h = Hostname::new();
    match args[0].as_str() {
        "get" => {
            let static_h = h
                .static_hostname()
                .unwrap_or_else(|e| format!("error: {e}"));
            let transient = h.transient().unwrap_or_else(|e| format!("error: {e}"));
            let pretty = h.pretty().unwrap_or_default();
            println!("static:   {static_h}");
            println!("transient: {transient}");
            if !pretty.is_empty() {
                println!("pretty:   {pretty}");
            }
            ExitCode::SUCCESS
        }
        "set" => {
            let Some(name) = args.get(1) else { usage() };
            match h.set(name) {
                Ok(()) => {
                    println!("hostname set to {name}");
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        "static" => {
            let Some(name) = args.get(1) else { usage() };
            match h.set_static(name) {
                Ok(()) => {
                    println!("static hostname set to {name}");
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        "pretty" => {
            let Some(name) = args.get(1) else { usage() };
            match h.set_pretty(name) {
                Ok(()) => {
                    println!("pretty hostname set to {name}");
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        "transient" => {
            let Some(name) = args.get(1) else { usage() };
            match h.set_transient(name) {
                Ok(()) => {
                    println!("transient hostname set to {name}");
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        _ => usage(),
    }
}
