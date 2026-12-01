// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|arg| arg == "--mcp") {
        questnote_lib::mcp::run_mcp_server();
        return;
    }
    if args.iter().any(|arg| arg == "--agent-hook") {
        questnote_lib::agents::run_agent_hook(&args);
        std::process::exit(0);
    }
    questnote_lib::run()
}
