//! The background watcher and the launch agent that keeps it running.

mod macos;
pub mod permissions;
pub mod watch;

pub use macos::{
    install_agent, print_logs, service_status, start_agent, stop_agent, uninstall_agent,
};

#[derive(Debug, Clone)]
pub struct ServiceStatus {
    pub installed: bool,
    pub running: bool,
    pub details: Vec<(String, String)>,
}
