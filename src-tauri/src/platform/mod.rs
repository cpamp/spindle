//! OS-specific plumbing: executable resolution, console inheritance, process-tree ownership,
//! local IPC (one-way and request/response), startup error messages, per-OS UI defaults.

pub mod console;
pub mod dialog;
pub mod exe;
pub mod files;
pub mod info;
pub mod ipc;
pub mod process_tree;
pub mod rpc;
pub mod shell_window;
