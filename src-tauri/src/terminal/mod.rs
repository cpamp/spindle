//! PTY sessions: spawning, output buffering and streaming, input, resize.

pub mod frame;
pub mod scrollback;
pub mod session;
pub mod startup;

pub use session::{
    AttachInfo, OutputObserver, OutputSink, PtyError, SpawnSpec, TermSize, TerminalSession,
};
