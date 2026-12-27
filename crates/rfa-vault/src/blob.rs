//! Chunked AES-256-GCM blob container used for every encrypted file in the vault.
//!
//! # Format (version 1)
//!
//! Header (36 bytes, all integers little-endian):
//!
//! | Offset | Size | Field |
//! |---|---|---|
//! | 0 | 8 | magic `RFAVBLB1` |
//! | 8 | 2 | format version (`1`) |
//! | 10 | 2 | reserved (`0`) |
//! | 12 | 4 | chunk size in plaintext bytes |
//! | 16 | 4 | flags (`0`) |
//! | 20 | 8 | total plaintext length |
//! | 28 | 8 | per-file random nonce prefix |
//!
//! Each chunk is `u32 LE plaintext_len || ciphertext || 16-byte tag`. The chunk
//! count is `ceil(total_len / chunk_size)`, minimum one so zero-byte files still
//! have an authenticated end chunk.
//!
//! Nonce = `nonce_prefix (8 bytes) || chunk_index (u32 LE)`. The 32-bit counter
//! space per random prefix is far below the AES-GCM usage limits. A fresh random
//! 256-bit file key and random nonce prefix are generated for every encryption,
//! so nonces are never reused.
//!
//! AAD for chunk `i` is the entire 36-byte header followed by:
//! `chunk_index (u32 LE) || total_chunks (u32 LE) || plaintext_len (u32 LE) || is_last (u8)`.
//! This authenticates chunk order (index), position within the file (total
//! chunks and index), the final-chunk flag (file end), the plaintext chunk
//! length, the total plaintext length and the chunk size. Reordering, deleting,
//! duplicating, truncating or appending chunks is rejected with a typed error.

use crate::crypto::{NONCE_LEN, SecretKey32, aead_open, aead_seal, fill_random};
use crate::error::VaultError;
use std::io::{Read, Write};
use zeroize::{Zeroize, Zeroizing};

/// Magic bytes at the start of every encrypted blob.
pub const BLOB_MAGIC: &[u8; 8] = b"RFAVBLB1";
/// Encoded blob header length.
pub const BLOB_HEADER_LEN: usize = 36;
/// Current blob format version.
pub const BLOB_VERSION: u16 = 1;
/// Default chunk size: 1 MiB plaintext per chunk (1 MiB + 20 bytes ciphertext).
pub const DEFAULT_CHUNK_SIZE: usize = 1024 * 1024;
/// Minimum accepted chunk size (tests use smaller chunks).
pub const MIN_CHUNK_SIZE: usize = 64;
/// Maximum accepted chunk size (bounds memory per chunk to 4 MiB + tag).
pub const MAX_CHUNK_SIZE: usize = 4 * 1024 * 1024;

/// Parsed blob header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlobHeader {
    pub version: u16,
    pub chunk_size: u32,
    pub total_len: u64,
    pub nonce_prefix: [u8; 8],
}

impl BlobHeader {
    fn encode(&self) -> [u8; BLOB_HEADER_LEN] {
        let mut out = [0u8; BLOB_HEADER_LEN];
        out[0..8].copy_from_slice(BLOB_MAGIC);
        out[8..10].copy_from_slice(&self.version.to_le_bytes());
        // bytes 10..12 reserved = 0
        out[12..16].copy_from_slice(&self.chunk_size.to_le_bytes());
        // bytes 16..20 flags = 0
        out[20..28].copy_from_slice(&self.total_len.to_le_bytes());
        out[28..36].copy_from_slice(&self.nonce_prefix);
        out
    }

    fn decode(bytes: &[u8], file: &str) -> Result<Self, VaultError> {
        if bytes.len() < BLOB_HEADER_LEN {
            return Err(VaultError::CorruptBlobHeader {
                file: file.to_string(),
                reason: format!(
                    "header too short: {} bytes, need {BLOB_HEADER_LEN}",
                    bytes.len()
                ),
            });
        }
        if &bytes[0..8] != BLOB_MAGIC {
            return Err(VaultError::CorruptBlobHeader {
                file: file.to_string(),
                reason: "bad magic bytes".into(),
            });
        }
        let version = u16::from_le_bytes([bytes[8], bytes[9]]);
        if version != BLOB_VERSION {
            return Err(VaultError::UnsupportedFormat(u32::from(version)));
        }
        let reserved = u16::from_le_bytes([bytes[10], bytes[11]]);
        let chunk_size = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
        let flags = u32::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let total_len = u64::from_le_bytes([
            bytes[20], bytes[21], bytes[22], bytes[23], bytes[24], bytes[25], bytes[26], bytes[27],
        ]);
        if reserved != 0 || flags != 0 {
            return Err(VaultError::CorruptBlobHeader {
                file: file.to_string(),
                reason: "non-zero reserved or flags field".into(),
            });
        }
        let chunk_size_usize = chunk_size as usize;
        if !(MIN_CHUNK_SIZE..=MAX_CHUNK_SIZE).contains(&chunk_size_usize) {
            return Err(VaultError::CorruptBlobHeader {
                file: file.to_string(),
                reason: format!(
                    "chunk size {chunk_size} outside supported range {MIN_CHUNK_SIZE}..={MAX_CHUNK_SIZE}"
                ),
            });
        }
        let mut nonce_prefix = [0u8; 8];
        nonce_prefix.copy_from_slice(&bytes[28..36]);
        Ok(Self {
            version,
            chunk_size,
            total_len,
            nonce_prefix,
        })
    }
}

/// Computes the number of chunks for a plaintext of `total_len` bytes.
pub fn chunk_count(total_len: u64, chunk_size: u32) -> Result<u32, VaultError> {
    if chunk_size == 0 {
        return Err(VaultError::InvalidConfig(
            "chunk size must be non-zero".into(),
        ));
    }
    let chunks = if total_len == 0 {
        1
    } else {
        total_len.div_ceil(u64::from(chunk_size))
    };
    u32::try_from(chunks).map_err(|_| VaultError::FileTooLarge)
}

fn chunk_nonce(prefix: &[u8; 8], index: u32) -> [u8; NONCE_LEN] {
    let mut nonce = [0u8; NONCE_LEN];
    nonce[0..8].copy_from_slice(prefix);
    nonce[8..12].copy_from_slice(&index.to_le_bytes());
    nonce
}

fn chunk_aad(
    header_bytes: &[u8; BLOB_HEADER_LEN],
    index: u32,
    total_chunks: u32,
    len: u32,
    last: bool,
) -> Vec<u8> {
    let mut aad = Vec::with_capacity(BLOB_HEADER_LEN + 13);
    aad.extend_from_slice(header_bytes);
    aad.extend_from_slice(&index.to_le_bytes());
    aad.extend_from_slice(&total_chunks.to_le_bytes());
    aad.extend_from_slice(&len.to_le_bytes());
    aad.push(if last { 1 } else { 0 });
    aad
}

fn plaintext_len_for(index: u32, total_chunks: u32, total_len: u64, chunk_size: u32) -> u32 {
    if index + 1 == total_chunks {
        // Remainder for the last chunk (0 when total_len is an exact multiple).
        let before = u64::from(index) * u64::from(chunk_size);
        (total_len - before) as u32
    } else {
        chunk_size
    }
}

fn read_exact_or_truncated<R: Read>(
    reader: &mut R,
    buf: &mut [u8],
    file: &str,
    expected: u64,
    consumed: u64,
) -> Result<(), VaultError> {
    let mut filled = 0usize;
    while filled < buf.len() {
        match reader.read(&mut buf[filled..]) {
            Ok(0) => {
                return Err(VaultError::Truncated {
                    file: file.to_string(),
                    expected,
                    actual: consumed + filled as u64,
                });
            }
            Ok(n) => filled += n,
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(VaultError::Io(err)),
        }
    }
    Ok(())
}

/// Streaming chunked encryptor.
///
/// Call [`append`](Self::append) with arbitrary slices and [`finish`](Self::finish)
/// once at the end. Only one chunk (at most `chunk_size` bytes) is buffered.
pub struct BlobWriter<W: Write> {
    writer: W,
    key: SecretKey32,
    header: BlobHeader,
    header_bytes: [u8; BLOB_HEADER_LEN],
    total_chunks: u32,
    next_index: u32,
    buffered: Zeroizing<Vec<u8>>,
    written: u64,
    finished: bool,
    label: String,
}

impl<W: Write> BlobWriter<W> {
    /// Creates a writer that emits the blob header for `total_plain_len` bytes.
    ///
    /// `total_plain_len` must match the number of bytes passed to
    /// [`append`](Self::append); otherwise [`finish`](Self::finish) fails with
    /// [`VaultError::SourceChanged`].
    pub fn new(
        mut writer: W,
        key: SecretKey32,
        chunk_size: usize,
        total_plain_len: u64,
        label: impl Into<String>,
    ) -> Result<Self, VaultError> {
        if !(MIN_CHUNK_SIZE..=MAX_CHUNK_SIZE).contains(&chunk_size) {
            return Err(VaultError::InvalidConfig(format!(
                "chunk size {chunk_size} outside supported range {MIN_CHUNK_SIZE}..={MAX_CHUNK_SIZE}"
            )));
        }
        let chunk_size_u32 = u32::try_from(chunk_size)
            .map_err(|_| VaultError::InvalidConfig("chunk size exceeds u32".into()))?;
        let total_chunks = chunk_count(total_plain_len, chunk_size_u32)?;
        let mut nonce_prefix = [0u8; 8];
        fill_random(&mut nonce_prefix)?;
        let header = BlobHeader {
            version: BLOB_VERSION,
            chunk_size: chunk_size_u32,
            total_len: total_plain_len,
            nonce_prefix,
        };
        let header_bytes = header.encode();
        writer.write_all(&header_bytes)?;
        Ok(Self {
            writer,
            key,
            header,
            header_bytes,
            total_chunks,
            next_index: 0,
            buffered: Zeroizing::new(Vec::with_capacity(chunk_size)),
            written: 0,
            finished: false,
            label: label.into(),
        })
    }

    /// Buffers plaintext and emits encrypted chunks as they fill up.
    pub fn append(&mut self, mut data: &[u8]) -> Result<(), VaultError> {
        if self.finished {
            return Err(VaultError::CorruptData("write after blob finish".into()));
        }
        let chunk_size = self.header.chunk_size as usize;
        let new_written = self
            .written
            .checked_add(data.len() as u64)
            .ok_or(VaultError::FileTooLarge)?;
        if new_written > self.header.total_len {
            return Err(VaultError::SourceChanged {
                expected: self.header.total_len,
            });
        }
        self.written = new_written;
        while !data.is_empty() {
            let space = chunk_size - self.buffered.len();
            let take = space.min(data.len());
            self.buffered.extend_from_slice(&data[..take]);
            data = &data[take..];
            // Only emit a full chunk before finish when more chunks must follow.
            if self.buffered.len() == chunk_size && self.next_index + 1 < self.total_chunks {
                self.emit_chunk(false)?;
            }
        }
        Ok(())
    }

    fn emit_chunk(&mut self, last: bool) -> Result<(), VaultError> {
        let index = self.next_index;
        let len = u32::try_from(self.buffered.len()).map_err(|_| VaultError::FileTooLarge)?;
        let nonce = chunk_nonce(&self.header.nonce_prefix, index);
        let aad = chunk_aad(&self.header_bytes, index, self.total_chunks, len, last);
        let mut sealed = aead_seal(self.key.expose(), &nonce, &aad, &self.buffered)?;
        let mut framed = Vec::with_capacity(4 + sealed.len());
        framed.extend_from_slice(&len.to_le_bytes());
        framed.append(&mut sealed);
        self.writer.write_all(&framed)?;
        self.buffered.zeroize();
        self.buffered.clear();
        self.next_index += 1;
        Ok(())
    }

    /// Writes the final (possibly empty) chunk and flushes the underlying writer.
    pub fn finish(mut self) -> Result<W, VaultError> {
        if self.next_index + 1 != self.total_chunks {
            return Err(VaultError::CorruptData(
                "internal chunk accounting error".into(),
            ));
        }
        if self.written != self.header.total_len {
            return Err(VaultError::SourceChanged {
                expected: self.header.total_len,
            });
        }
        // Use the buffered write helper to avoid duplicate code paths for the
        // final chunk, then flush. Both non-final and final chunks are handled
        // by `emit_chunk`, which is the single sealing path.
        self.emit_chunk(true)?;
        self.finished = true;
        self.writer.flush()?;
        let BlobWriter { writer, key, .. } = self;
        // Zeroizes the per-file key.
        drop(key);
        Ok(writer)
    }

    /// Label used in error messages.
    pub fn label(&self) -> &str {
        &self.label
    }
}

/// Result of a full stream verification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlobInfo {
    pub total_len: u64,
    pub chunk_size: u32,
    pub chunks: u32,
}

/// Streaming chunked decryptor/authenticator.
pub struct BlobReader<R: Read> {
    reader: R,
    key: SecretKey32,
    header: BlobHeader,
    header_bytes: [u8; BLOB_HEADER_LEN],
    total_chunks: u32,
    next_index: u32,
    plain_buf: Zeroizing<Vec<u8>>,
    plain_pos: usize,
    consumed: u64,
    verified_end: bool,
    label: String,
}

impl<R: Read> BlobReader<R> {
    /// Reads and validates the blob header. No plaintext is returned until each
    /// chunk is authenticated.
    pub fn new(
        mut reader: R,
        key: SecretKey32,
        label: impl Into<String>,
    ) -> Result<Self, VaultError> {
        let label = label.into();
        let mut header_bytes = [0u8; BLOB_HEADER_LEN];
        let mut filled = 0usize;
        while filled < BLOB_HEADER_LEN {
            match reader.read(&mut header_bytes[filled..]) {
                Ok(0) => {
                    if filled == 0 {
                        return Err(VaultError::CorruptBlobHeader {
                            file: label,
                            reason: "empty file".into(),
                        });
                    }
                    return Err(VaultError::Truncated {
                        file: label,
                        expected: BLOB_HEADER_LEN as u64,
                        actual: filled as u64,
                    });
                }
                Ok(n) => filled += n,
                Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(err) => return Err(VaultError::Io(err)),
            }
        }
        let header = BlobHeader::decode(&header_bytes, &label)?;
        let total_chunks = chunk_count(header.total_len, header.chunk_size)?;
        Ok(Self {
            reader,
            key,
            header,
            header_bytes,
            total_chunks,
            next_index: 0,
            plain_buf: Zeroizing::new(Vec::new()),
            plain_pos: 0,
            consumed: 0,
            verified_end: false,
            label,
        })
    }

    /// Parsed header of the blob being read.
    pub fn header(&self) -> &BlobHeader {
        &self.header
    }

    /// Total plaintext length declared in the authenticated header.
    pub fn total_len(&self) -> u64 {
        self.header.total_len
    }

    fn load_next_chunk(&mut self) -> Result<(), VaultError> {
        if self.next_index >= self.total_chunks {
            return Ok(());
        }
        let index = self.next_index;
        let last = index + 1 == self.total_chunks;
        let expected_plain = plaintext_len_for(
            index,
            self.total_chunks,
            self.header.total_len,
            self.header.chunk_size,
        );
        let expected_total = blob_total_len(
            self.header.total_len,
            self.header.chunk_size,
            self.total_chunks,
        );

        let mut len_bytes = [0u8; 4];
        read_exact_or_truncated(
            &mut self.reader,
            &mut len_bytes,
            &self.label,
            expected_total,
            self.consumed,
        )?;
        self.consumed += 4;
        let declared_len = u32::from_le_bytes(len_bytes);
        if declared_len != expected_plain {
            // The length field is part of the AAD; a mismatch means tampering or
            // corruption even before the tag check.
            return Err(VaultError::ChunkAuthenticationFailed {
                file: self.label.clone(),
                chunk: index,
            });
        }
        let mut ciphertext = vec![0u8; declared_len as usize + crate::crypto::TAG_LEN];
        read_exact_or_truncated(
            &mut self.reader,
            &mut ciphertext,
            &self.label,
            expected_total,
            self.consumed,
        )?;
        self.consumed += ciphertext.len() as u64;

        let nonce = chunk_nonce(&self.header.nonce_prefix, index);
        let aad = chunk_aad(
            &self.header_bytes,
            index,
            self.total_chunks,
            declared_len,
            last,
        );
        let plain = aead_open(self.key.expose(), &nonce, &aad, &ciphertext).ok_or_else(|| {
            VaultError::ChunkAuthenticationFailed {
                file: self.label.clone(),
                chunk: index,
            }
        })?;
        if plain.len() != declared_len as usize {
            return Err(VaultError::ChunkAuthenticationFailed {
                file: self.label.clone(),
                chunk: index,
            });
        }
        self.plain_buf = Zeroizing::new(plain);
        self.plain_pos = 0;
        self.next_index += 1;
        Ok(())
    }

    fn ensure_end_verified(&mut self) -> Result<(), VaultError> {
        if self.verified_end {
            return Ok(());
        }
        // Drain/verify every remaining chunk so truncation or tampering near the
        // end is detected even if the caller reads to EOF lazily.
        while self.next_index < self.total_chunks {
            self.load_next_chunk()?;
            if !self.plain_buf.is_empty() {
                // Caller asked to verify end before consuming all plaintext, so
                // discard the remainder of this authenticated chunk.
                self.plain_buf.zeroize();
                self.plain_pos = 0;
            }
        }
        let mut probe = [0u8; 1];
        let n = loop {
            match self.reader.read(&mut probe) {
                Ok(n) => break n,
                Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(err) => return Err(VaultError::Io(err)),
            }
        };
        if n != 0 {
            return Err(VaultError::TrailingData {
                file: self.label.clone(),
            });
        }
        self.verified_end = true;
        Ok(())
    }

    /// Reads authenticated plaintext bytes, returning the vault's typed errors
    /// directly. Returns `Ok(0)` only after the final chunk is authenticated and
    /// the blob end (no trailing data) has been verified.
    pub fn read_plain(&mut self, out: &mut [u8]) -> Result<usize, VaultError> {
        if out.is_empty() {
            return Ok(0);
        }
        loop {
            if self.plain_pos < self.plain_buf.len() {
                let available = &self.plain_buf[self.plain_pos..];
                let take = available.len().min(out.len());
                out[..take].copy_from_slice(&available[..take]);
                self.plain_pos += take;
                return Ok(take);
            }
            if self.next_index >= self.total_chunks {
                self.ensure_end_verified()?;
                return Ok(0);
            }
            self.load_next_chunk()?;
        }
    }

    /// Reads all remaining plaintext into a `Vec`, verifying the end of file.
    pub fn read_to_end_plain(&mut self, out: &mut Vec<u8>) -> Result<(), VaultError> {
        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = self.read_plain(&mut buf)?;
            if n == 0 {
                return Ok(());
            }
            out.extend_from_slice(&buf[..n]);
        }
    }
}

fn blob_total_len(total_len: u64, chunk_size: u32, total_chunks: u32) -> u64 {
    let _ = chunk_size;
    // Header + per chunk 4-byte length + ciphertext bytes + 16-byte tag per chunk.
    (BLOB_HEADER_LEN as u64)
        + total_len
        + (total_chunks as u64) * (4 + crate::crypto::TAG_LEN as u64)
}

impl<R: Read> Read for BlobReader<R> {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        self.read_plain(out).map_err(std::io::Error::other)
    }
}

/// Reads and authenticates an entire blob, returning plaintext bytes.
///
/// Intended for tests and small metadata, not for large files; use
/// [`BlobReader`] for streaming.
pub fn decrypt_bytes(key: SecretKey32, blob: &[u8], label: &str) -> Result<Vec<u8>, VaultError> {
    let mut reader = BlobReader::new(blob, key, label)?;
    let mut out = Vec::new();
    reader.read_to_end_plain(&mut out)?;
    Ok(out)
}

/// Encrypts an in-memory plaintext into a complete blob (convenience for tests
/// and small metadata).
pub fn encrypt_bytes(
    key: SecretKey32,
    plaintext: &[u8],
    chunk_size: usize,
    label: &str,
) -> Result<Vec<u8>, VaultError> {
    let mut out = Vec::new();
    {
        let mut writer = BlobWriter::new(&mut out, key, chunk_size, plaintext.len() as u64, label)?;
        writer.append(plaintext)?;
        writer.finish()?;
    }
    Ok(out)
}

/// Streams a whole blob and checks every chunk without keeping plaintext.
pub fn verify_blob<R: Read>(
    reader: R,
    key: SecretKey32,
    label: &str,
) -> Result<BlobInfo, VaultError> {
    let mut blob_reader = BlobReader::new(reader, key, label)?;
    let header = *blob_reader.header();
    let total_chunks = chunk_count(header.total_len, header.chunk_size)?;
    let mut scratch = [0u8; 64 * 1024];
    loop {
        let n = blob_reader.read_plain(&mut scratch)?;
        if n == 0 {
            break;
        }
    }
    Ok(BlobInfo {
        total_len: header.total_len,
        chunk_size: header.chunk_size,
        chunks: total_chunks,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::KEY_LEN;

    const CHUNK: usize = 256;

    fn key() -> SecretKey32 {
        SecretKey32::from_bytes([7u8; KEY_LEN])
    }

    fn sample(len: usize) -> Vec<u8> {
        (0..len).map(|i| (i * 37 + 11) as u8).collect()
    }

    #[test]
    fn round_trip_sizes_around_chunk_boundaries() {
        for len in [
            0usize,
            1,
            CHUNK - 1,
            CHUNK,
            CHUNK + 1,
            3 * CHUNK,
            3 * CHUNK + 17,
        ] {
            let plain = sample(len);
            let blob = encrypt_bytes(key(), &plain, CHUNK, "roundtrip").expect("encrypt");
            let decoded = decrypt_bytes(key(), &blob, "roundtrip").expect("decrypt");
            assert_eq!(decoded, plain, "len {len}");
        }
    }

    #[test]
    fn output_hides_plaintext_and_is_non_deterministic() {
        let plain = b"secret plaintext repeated secret plaintext".repeat(20);
        let a = encrypt_bytes(key(), &plain, CHUNK, "a").expect("encrypt");
        let b = encrypt_bytes(key(), &plain, CHUNK, "b").expect("encrypt");
        assert_ne!(a, b, "random nonce prefix must change ciphertext");
        assert!(!a.windows(16).any(|w| w == &plain[..16]));
    }

    #[test]
    fn tampering_each_chunk_is_detected() {
        let plain = sample(CHUNK * 3 + 10); // 4 chunks
        let blob = encrypt_bytes(key(), &plain, CHUNK, "tamper").expect("encrypt");
        let header = BlobHeader::decode(&blob[..BLOB_HEADER_LEN], "tamper").expect("header");
        let chunks = chunk_count(header.total_len, header.chunk_size).expect("count");
        assert_eq!(chunks, 4);

        // Walk chunk boundaries and flip one ciphertext byte in every chunk.
        let mut offset = BLOB_HEADER_LEN;
        for chunk in 0..chunks {
            let len = u32::from_le_bytes([
                blob[offset],
                blob[offset + 1],
                blob[offset + 2],
                blob[offset + 3],
            ]) as usize;
            let flip_at = offset + 4 + (len / 2).max(0);
            let mut tampered = blob.clone();
            tampered[flip_at] ^= 0x80;
            let err = decrypt_bytes(key(), &tampered, "tamper").expect_err("must reject");
            match err {
                VaultError::ChunkAuthenticationFailed { chunk: c, .. } => assert_eq!(c, chunk),
                other => panic!("unexpected error for chunk {chunk}: {other:?}"),
            }
            offset += 4 + len + crate::crypto::TAG_LEN;
        }
        assert_eq!(offset, blob.len(), "framing walk must cover the whole blob");
    }

    #[test]
    fn reordering_and_duplicating_chunks_is_detected() {
        let plain = sample(CHUNK * 2 + 5); // 3 chunks
        let blob = encrypt_bytes(key(), &plain, CHUNK, "reorder").expect("encrypt");
        // Split into header + framed chunks.
        let mut offset = BLOB_HEADER_LEN;
        let mut chunks: Vec<&[u8]> = Vec::new();
        for _ in 0..3 {
            let len = u32::from_le_bytes([
                blob[offset],
                blob[offset + 1],
                blob[offset + 2],
                blob[offset + 3],
            ]) as usize;
            let end = offset + 4 + len + crate::crypto::TAG_LEN;
            chunks.push(&blob[offset..end]);
            offset = end;
        }
        // Swap chunk 0 and chunk 1: fails at the first chunk because both the
        // length framing and the authenticated index no longer match.
        let mut swapped = Vec::new();
        swapped.extend_from_slice(&blob[..BLOB_HEADER_LEN]);
        swapped.extend_from_slice(chunks[1]);
        swapped.extend_from_slice(chunks[0]);
        swapped.extend_from_slice(chunks[2]);
        assert!(matches!(
            decrypt_bytes(key(), &swapped, "reorder"),
            Err(VaultError::ChunkAuthenticationFailed { chunk: 0, .. })
        ));

        // Duplicate the first chunk: fails at chunk 1 (index authenticated).
        let mut duplicated = Vec::new();
        duplicated.extend_from_slice(&blob[..BLOB_HEADER_LEN]);
        duplicated.extend_from_slice(chunks[0]);
        duplicated.extend_from_slice(chunks[0]);
        duplicated.extend_from_slice(chunks[2]);
        assert!(matches!(
            decrypt_bytes(key(), &duplicated, "reorder"),
            Err(VaultError::ChunkAuthenticationFailed { chunk: 1, .. })
        ));

        // Swap the last two equal-size chunks of a 4-chunk file: same framing
        // lengths, so only the AAD chunk index and last-flag catch it.
        let plain4 = sample(CHUNK * 4);
        let blob4 = encrypt_bytes(key(), &plain4, CHUNK, "reorder4").expect("encrypt");
        let mut c: Vec<Vec<u8>> = Vec::new();
        let mut off = BLOB_HEADER_LEN;
        for _ in 0..4 {
            let end = off + 4 + CHUNK + crate::crypto::TAG_LEN;
            c.push(blob4[off..end].to_vec());
            off = end;
        }
        let mut last_swapped = Vec::new();
        last_swapped.extend_from_slice(&blob4[..BLOB_HEADER_LEN]);
        last_swapped.extend_from_slice(&c[0]);
        last_swapped.extend_from_slice(&c[1]);
        last_swapped.extend_from_slice(&c[3]);
        last_swapped.extend_from_slice(&c[2]);
        assert!(matches!(
            decrypt_bytes(key(), &last_swapped, "reorder4"),
            Err(VaultError::ChunkAuthenticationFailed { chunk: 2, .. })
        ));
    }

    #[test]
    fn truncation_and_trailing_data_are_detected() {
        let plain = sample(CHUNK * 2 + 10);
        let blob = encrypt_bytes(key(), &plain, CHUNK, "trunc").expect("encrypt");

        // Drop the final chunk: reading hits EOF where the last chunk is expected.
        let header = BlobHeader::decode(&blob[..BLOB_HEADER_LEN], "trunc").expect("header");
        let last_chunk_len = 10 + 4 + crate::crypto::TAG_LEN;
        let cut = blob.len() - last_chunk_len;
        assert!(matches!(
            decrypt_bytes(key(), &blob[..cut], "trunc"),
            Err(VaultError::Truncated { .. })
        ));

        // Truncate in the middle of the ciphertext.
        assert!(matches!(
            decrypt_bytes(key(), &blob[..blob.len() - 5], "trunc"),
            Err(VaultError::Truncated { .. })
        ));

        // Cut the header itself.
        assert!(matches!(
            decrypt_bytes(key(), &blob[..BLOB_HEADER_LEN - 1], "trunc"),
            Err(VaultError::Truncated { .. })
        ));
        assert!(matches!(
            decrypt_bytes(key(), &[], "trunc"),
            Err(VaultError::CorruptBlobHeader { .. })
        ));

        // Append trailing bytes.
        let mut extended = blob.clone();
        extended.push(0);
        assert!(matches!(
            decrypt_bytes(key(), &extended, "trunc"),
            Err(VaultError::TrailingData { .. })
        ));

        // Header-only with declared non-zero length.
        assert!(matches!(
            decrypt_bytes(key(), &blob[..BLOB_HEADER_LEN], "trunc"),
            Err(VaultError::Truncated { .. })
        ));
        let _ = header;
    }

    #[test]
    fn modified_header_fields_are_rejected() {
        let plain = sample(CHUNK + 3);
        let blob = encrypt_bytes(key(), &plain, CHUNK, "hdr").expect("encrypt");
        // Flip a bit in the total length: chunk sizes no longer match the header
        // and/or the AAD differs, so decryption fails.
        let mut bad_len = blob.clone();
        bad_len[20] ^= 0x01;
        assert!(decrypt_bytes(key(), &bad_len, "hdr").is_err());
        // Flip a bit in the nonce prefix: tag check fails.
        let mut bad_prefix = blob.clone();
        bad_prefix[28] ^= 0x01;
        assert!(matches!(
            decrypt_bytes(key(), &bad_prefix, "hdr"),
            Err(VaultError::ChunkAuthenticationFailed { chunk: 0, .. })
        ));
        // Bad magic.
        let mut bad_magic = blob.clone();
        bad_magic[0] = b'X';
        assert!(matches!(
            decrypt_bytes(key(), &bad_magic, "hdr"),
            Err(VaultError::CorruptBlobHeader { .. })
        ));
        // Unsupported version.
        let mut bad_version = blob.clone();
        bad_version[8] = 2;
        assert!(matches!(
            decrypt_bytes(key(), &bad_version, "hdr"),
            Err(VaultError::UnsupportedFormat(2))
        ));
    }

    #[test]
    fn wrong_key_fails() {
        let blob = encrypt_bytes(key(), b"hello", CHUNK, "key").expect("encrypt");
        let wrong = SecretKey32::from_bytes([8u8; KEY_LEN]);
        assert!(matches!(
            decrypt_bytes(wrong, &blob, "key"),
            Err(VaultError::ChunkAuthenticationFailed { chunk: 0, .. })
        ));
    }

    #[test]
    fn empty_file_has_one_authenticated_end_chunk() {
        let blob = encrypt_bytes(key(), b"", CHUNK, "empty").expect("encrypt");
        let header = BlobHeader::decode(&blob[..BLOB_HEADER_LEN], "empty").expect("header");
        assert_eq!(
            chunk_count(header.total_len, header.chunk_size).expect("count"),
            1
        );
        assert_eq!(blob.len(), BLOB_HEADER_LEN + 4 + crate::crypto::TAG_LEN);
        assert_eq!(decrypt_bytes(key(), &blob, "empty").expect("decrypt"), b"");
        // Appending a byte to an empty blob is trailing data.
        let mut extended = blob.clone();
        extended.push(0);
        assert!(matches!(
            decrypt_bytes(key(), &extended, "empty"),
            Err(VaultError::TrailingData { .. })
        ));
    }

    #[test]
    fn writer_rejects_source_length_mismatch_and_streams() {
        // Too few bytes written.
        let mut out = Vec::new();
        {
            let mut w = BlobWriter::new(&mut out, key(), CHUNK, 100, "short").expect("writer");
            w.append(&[1u8; 50]).expect("append");
            // finish() consumes the writer; emulate the mismatch by checking
            // that finish returns SourceChanged.
            assert!(matches!(
                w.finish(),
                Err(VaultError::SourceChanged { expected: 100 })
            ));
        }
        // Too many bytes written.
        let mut out2 = Vec::new();
        {
            let mut w = BlobWriter::new(&mut out2, key(), CHUNK, 10, "long").expect("writer");
            assert!(matches!(
                w.append(&[0u8; 11]),
                Err(VaultError::SourceChanged { expected: 10 })
            ));
        }
    }

    #[test]
    fn verify_blob_reports_counts_and_rejects_tamper() {
        let plain = sample(CHUNK + 1);
        let blob = encrypt_bytes(key(), &plain, CHUNK, "verify").expect("encrypt");
        let info = verify_blob(&blob[..], key(), "verify").expect("verify");
        assert_eq!(info.total_len, plain.len() as u64);
        assert_eq!(info.chunk_size, CHUNK as u32);
        assert_eq!(info.chunks, 2);

        // Reading only the first byte still triggers end verification at EOF,
        // so tampering with the final chunk is caught by a full read.
        let mut tampered = blob.clone();
        let last = tampered.len() - 1;
        tampered[last] ^= 0x01;
        let mut reader = BlobReader::new(&tampered[..], key(), "verify").expect("header ok");
        let mut one = [0u8; 1];
        assert_eq!(
            reader.read_plain(&mut one).expect("first chunk authentic"),
            1
        );
        let mut rest = Vec::new();
        let err = reader
            .read_to_end_plain(&mut rest)
            .expect_err("last chunk tampered");
        assert!(matches!(
            err,
            VaultError::ChunkAuthenticationFailed { chunk: 1, .. }
        ));
    }
}
