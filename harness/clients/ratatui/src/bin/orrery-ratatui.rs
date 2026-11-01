//! `orrery-ratatui`: the default TUI as its own process (plan 39 P6, decision
//! 0066). The library's builder with no components of its own (decision
//! 0093); see [`orrery_client_ratatui::Client`] for what `run` does.

fn main() -> std::process::ExitCode {
    orrery_client_ratatui::Client::builder().run()
}
