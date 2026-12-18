use crate::FsError;

/// Positional read handle. `offset` is absolute from the start of the file; the
/// handle owns its own cursor/descriptor, so parallel copy chunks can share the
/// source via separate handles or read fixed ranges without sharing a cursor.
pub trait ReadAt: Send {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<usize, FsError>;
}

/// Positional write handle. `flush` makes written bytes durable/visible to the
/// backend; `finish` consumes the handle and reports any finalisation error.
pub trait WriteAt: Send {
    fn write_at(&mut self, offset: u64, buf: &[u8]) -> Result<usize, FsError>;
    fn flush(&mut self) -> Result<(), FsError>;
    fn finish(self: Box<Self>) -> Result<(), FsError>;
}
