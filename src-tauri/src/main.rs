// Prevents an additional console window on Windows in release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Provider hooks run this binary as their helper (`attention-hook …`); no window then.
    if let Some(code) = agent_organizer_lib::notifications::hook::run_if_requested() {
        std::process::exit(code);
    }
    agent_organizer_lib::run()
}
