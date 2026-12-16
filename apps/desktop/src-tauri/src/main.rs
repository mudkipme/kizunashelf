// A release build is a GUI program on Windows, so it opens no console window.
// `mcp` mode is unaffected: the client that launches it supplies the pipes.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::process::ExitCode;

fn main() -> ExitCode {
    kizunashelf_desktop::run()
}
