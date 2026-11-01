//! OS-specific plumbing: executable resolution, console inheritance, process-tree ownership,
//! local IPC.

pub mod console;
pub mod exe;
pub mod ipc;
pub mod process_tree;
