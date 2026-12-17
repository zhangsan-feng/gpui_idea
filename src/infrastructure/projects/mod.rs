mod core;
mod external;
mod libraries;
mod scaffold;
mod toolchain;
pub(in crate::infrastructure) use core::try_workspace_lock;
pub(crate) struct ProjectStore;
