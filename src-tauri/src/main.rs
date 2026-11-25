// Prevents an additional console window on Windows in release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Provider hooks run this binary as their helper (`attention-hook …`); no window then.
    if let Some(code) = spindle_lib::notifications::hook::run_if_requested() {
        std::process::exit(code);
    }
    // A CLI runs this binary as its Organizer MCP server (`organizer-mcp`); stdio only.
    if std::env::args_os()
        .nth(1)
        .is_some_and(|a| a == spindle_lib::organizer::bridge::SUBCOMMAND)
    {
        std::process::exit(spindle_lib::organizer::bridge::run());
    }
    spindle_lib::run()
}
