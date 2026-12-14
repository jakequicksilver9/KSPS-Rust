//! Developer output: telemetry, wave-fit reports, camera traces, frame logs.
//!
//! Not game data. The game's files come in through [`crate::data`]; these
//! write out, for tools, and only the native viewer ever has anywhere to put
//! them. A build with no file system gets errors from every call here, which
//! each caller already treats as "no output".
use std::io;
use std::path::Path;

pub use std::fs::File;

pub fn write(path: impl AsRef<Path>, contents: impl AsRef<[u8]>) -> io::Result<()> {
    std::fs::write(path, contents)
}
pub fn create_dir_all(path: impl AsRef<Path>) -> io::Result<()> {
    std::fs::create_dir_all(path)
}
pub fn remove_file(path: impl AsRef<Path>) -> io::Result<()> {
    std::fs::remove_file(path)
}
