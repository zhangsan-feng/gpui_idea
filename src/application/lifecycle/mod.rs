mod core;
mod external;
mod language_server;
pub(crate) use external::start_language_server;

pub use external::{initialize, prepare_startup, run_application, shutdown, wait_timer};
