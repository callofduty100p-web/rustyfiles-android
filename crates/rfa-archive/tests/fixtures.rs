// Fixture generation for rfa-archive tests.
// Run with: cargo test -p rfa-archive -- --ignored generate_fixtures

use std::fs;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use rfa_archive::{CompressOptions, Format, compress, compress_with};
use zip::ZipWriter;
use zip::write::{ExtendedFileOptions, FileOptions};

/// Generate all test fixtures in `tests/data/`.
pub fn generate_fixtures() -> anyhow::Result<()> {
    let data_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let generated_dir = data_dir.join("generated");
    fs::create_dir_all(&generated_dir)?;

    // Create a test source directory with various files
    let src_dir = generated_dir.join("src");
    let _ = fs::remove_dir_all(&src_dir);
    fs::create_dir_all(&src_dir)?;

    // Regular files
    fs::write(src_dir.join("plain.txt"), b"Hello, world!\n")?;
    fs::write(src_dir.join("empty.txt"), b"")?;
    fs::write(
        src_dir.join("utf8.txt"),
        "Türkçe: ŞİĞÜÖÇ şiğüöç\n中文: 你好\n日本語: こんにちは\n".as_bytes(),
    )?;

    // Subdirectories
    fs::create_dir_all(src_dir.join("subdir"))?;
    fs::write(src_dir.join("subdir/file.txt"), b"In subdir\n")?;
    fs::create_dir_all(src_dir.join("subdir/deep"))?;
    fs::write(src_dir.join("subdir/deep/nested.txt"), b"Deeply nested\n")?;

    // Files with special characters in names
    fs::write(src_dir.join("special (1).txt"), b"Special chars\n")?;
    fs::write(src_dir.join("special [brackets].txt"), b"Brackets\n")?;

    // Large file (for streaming tests)
    let large_data: Vec<u8> = (0..1_000_000u32)
        .map(|i| (i.wrapping_mul(2654435761) >> 13) as u8)
        .collect();
    fs::write(src_dir.join("large.bin"), &large_data)?;

    // Binary file with null bytes
    let mut binary = vec![0u8; 1000];
    for (i, b) in binary.iter_mut().enumerate() {
        *b = (i % 256) as u8;
    }
    fs::write(src_dir.join("binary.dat"), &binary)?;

    // Set modification times
    let base_time = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    for (i, entry) in fs::read_dir(&src_dir)?.flatten().enumerate() {
        let path = entry.path();
        if path.is_file() {
            let t = base_time + Duration::from_secs(i as u64 * 86400);
            File::options().write(true).open(&path)?.set_modified(t)?;
        }
    }

    // Generate ZIP (uncompressed)
    let zip_path = generated_dir.join("test.zip");
    compress(
        std::slice::from_ref(&src_dir),
        zip_path,
        Format::Zip,
        0,
        &mut |_| {},
        &|| false,
    )?;

    // Generate ZIP (deflate)
    let zip_deflate_path = generated_dir.join("test_deflate.zip");
    compress(
        std::slice::from_ref(&src_dir),
        zip_deflate_path,
        Format::Zip,
        6,
        &mut |_| {},
        &|| false,
    )?;

    // Generate ZIP with AES-256 encryption
    let zip_aes_path = generated_dir.join("test_aes.zip");
    let opts = CompressOptions {
        password: Some("testpassword".into()),
        ..Default::default()
    };
    compress_with(
        std::slice::from_ref(&src_dir),
        zip_aes_path,
        Format::Zip,
        6,
        &opts,
        &mut |_| {},
        &|| false,
    )?;

    // Generate 7z
    let sz_path = generated_dir.join("test.7z");
    compress(
        std::slice::from_ref(&src_dir),
        sz_path,
        Format::SevenZ,
        5,
        &mut |_| {},
        &|| false,
    )?;

    // Generate 7z with AES-256 encryption
    let sz_aes_path = generated_dir.join("test_aes.7z");
    let opts = CompressOptions {
        password: Some("testpassword".into()),
        ..Default::default()
    };
    compress_with(
        std::slice::from_ref(&src_dir),
        sz_aes_path,
        Format::SevenZ,
        5,
        &opts,
        &mut |_| {},
        &|| false,
    )?;

    // Generate tar.zst
    let tzst_path = generated_dir.join("test.tar.zst");
    compress(
        std::slice::from_ref(&src_dir),
        tzst_path,
        Format::TarZst,
        3,
        &mut |_| {},
        &|| false,
    )?;

    // Generate tar.gz
    let tgz_path = generated_dir.join("test.tar.gz");
    compress(
        std::slice::from_ref(&src_dir),
        tgz_path,
        Format::TarGz,
        6,
        &mut |_| {},
        &|| false,
    )?;

    // Generate tar.xz
    let txz_path = generated_dir.join("test.tar.xz");
    compress(
        std::slice::from_ref(&src_dir),
        txz_path,
        Format::TarXz,
        6,
        &mut |_| {},
        &|| false,
    )?;

    // Generate tar.bz2
    let tbz2_path = generated_dir.join("test.tar.bz2");
    compress(
        std::slice::from_ref(&src_dir),
        tbz2_path,
        Format::TarBz2,
        6,
        &mut |_| {},
        &|| false,
    )?;

    // Generate plain tar
    let tar_path = generated_dir.join("test.tar");
    compress(
        std::slice::from_ref(&src_dir),
        tar_path,
        Format::Tar,
        0,
        &mut |_| {},
        &|| false,
    )?;

    // Generate single-file gz
    let gz_path = generated_dir.join("single.txt.gz");
    compress(
        &[src_dir.join("plain.txt")],
        gz_path,
        Format::Gz,
        6,
        &mut |_| {},
        &|| false,
    )?;

    // Generate single-file zst
    let zst_path = generated_dir.join("single.txt.zst");
    compress(
        &[src_dir.join("plain.txt")],
        zst_path,
        Format::Zst,
        3,
        &mut |_| {},
        &|| false,
    )?;

    // Generate single-file xz
    let xz_path = generated_dir.join("single.txt.xz");
    compress(
        &[src_dir.join("plain.txt")],
        xz_path,
        Format::Xz,
        6,
        &mut |_| {},
        &|| false,
    )?;

    // Generate single-file bz2
    let bz2_path = generated_dir.join("single.txt.bz2");
    compress(
        &[src_dir.join("plain.txt")],
        bz2_path,
        Format::Bz2,
        6,
        &mut |_| {},
        &|| false,
    )?;

    // Generate ZIP with non-UTF-8 names (CP857 Turkish)
    generate_zip_cp857(&generated_dir)?;

    // Generate malformed archives for robustness testing
    generate_malformed_archives(&generated_dir)?;

    // Generate ISO (simple)
    generate_iso(&generated_dir, &src_dir)?;

    println!("All fixtures generated in {}", generated_dir.display());
    Ok(())
}

/// Generate a ZIP with CP857-encoded Turkish names (non-UTF-8).
/// Since zip crate doesn't support raw non-UTF-8 filenames directly, we create a simple ZIP
/// and manually patch the filename bytes afterward.
fn generate_zip_cp857(dir: &Path) -> anyhow::Result<()> {
    let path = dir.join("test_cp857.zip");

    // Create a simple ZIP with a placeholder name
    let file = File::create(&path)?;
    let mut zw = ZipWriter::new(BufWriter::new(file));
    let options: FileOptions<'_, '_, ExtendedFileOptions> = FileOptions::default()
        .compression_method(zip::CompressionMethod::Stored)
        .unix_permissions(0o644);
    zw.start_file("sirket.txt", options.clone())?;
    zw.write_all(b"Turkish CP857 name\n")?;
    zw.start_file("dunya.txt", options)?;
    zw.write_all(b"Another Turkish name\n")?;
    zw.finish()?.flush()?;

    // Now manually patch the filename bytes in the ZIP to use CP857 encoding
    // "sirket.txt" -> CP857 "Şirket.txt" (0x9E 0x69 0x72 0x6B 0x65 0x74 0x2E 0x74 0x78 0x74) - 10 bytes
    // "dunya.txt" -> CP857 "Dünya.txt" (0xE4 0x75 0x6E 0x79 0x61 0x2E 0x74 0x78 0x74) - 9 bytes
    let mut data = fs::read(&path)?;
    // Find and replace "sirket.txt" (10 bytes) with CP857 encoded version (10 bytes)
    let sirket = b"sirket.txt";
    let cp857_sirket = vec![0x9E, b'i', b'r', b'k', b'e', b't', b'.', b't', b'x', b't'];
    if let Some(pos) = data.windows(sirket.len()).position(|w| w == sirket) {
        data[pos..pos + sirket.len()].copy_from_slice(&cp857_sirket);
    }
    // Find and replace "dunya.txt" (9 bytes) with CP857 encoded version (9 bytes)
    let dunya = b"dunya.txt";
    let cp857_dunya = vec![0xE4, b'u', b'n', b'y', b'a', b'.', b't', b'x', b't'];
    if let Some(pos) = data.windows(dunya.len()).position(|w| w == dunya) {
        data[pos..pos + dunya.len()].copy_from_slice(&cp857_dunya);
    }
    fs::write(&path, &data)?;

    Ok(())
}

/// Generate malformed archives for robustness testing.
fn generate_malformed_archives(dir: &Path) -> anyhow::Result<()> {
    // Truncated ZIP
    let truncated_zip = dir.join("truncated.zip");
    let mut zip_data = fs::read(dir.join("test.zip"))?;
    zip_data.truncate(zip_data.len() / 2);
    fs::write(&truncated_zip, &zip_data)?;

    // Truncated 7z
    let truncated_7z = dir.join("truncated.7z");
    let mut sz_data = fs::read(dir.join("test.7z"))?;
    sz_data.truncate(sz_data.len() / 2);
    fs::write(&truncated_7z, &sz_data)?;

    // Truncated tar.gz
    let truncated_tgz = dir.join("truncated.tar.gz");
    let mut tgz_data = fs::read(dir.join("test.tar.gz"))?;
    tgz_data.truncate(tgz_data.len() / 2);
    fs::write(&truncated_tgz, &tgz_data)?;

    // Corrupted ZIP (flip some bytes)
    let corrupted_zip = dir.join("corrupted.zip");
    let mut zip_data = fs::read(dir.join("test.zip"))?;
    if zip_data.len() > 100 {
        zip_data[50] ^= 0xFF;
        zip_data[51] ^= 0xAA;
    }
    fs::write(&corrupted_zip, &zip_data)?;

    // ZIP with zip-slip attempt (absolute path)
    let zipslip_zip = dir.join("zipslip.zip");
    let file = File::create(&zipslip_zip)?;
    let mut zw = ZipWriter::new(BufWriter::new(file));
    let options: FileOptions<'_, '_, ExtendedFileOptions> =
        FileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zw.start_file("/etc/passwd", options.clone())?;
    zw.write_all(b"malicious")?;
    zw.finish()?.flush()?;

    // ZIP with zip-slip attempt (directory traversal)
    let zipslip2_zip = dir.join("zipslip2.zip");
    let file = File::create(&zipslip2_zip)?;
    let mut zw = ZipWriter::new(BufWriter::new(file));
    zw.start_file("../escape.txt", options)?;
    zw.write_all(b"escape")?;
    zw.finish()?.flush()?;

    // Empty archive
    let empty_zip = dir.join("empty.zip");
    let file = File::create(&empty_zip)?;
    let zw = ZipWriter::new(BufWriter::new(file));
    zw.finish()?.flush()?;

    // Fake archive (not an archive at all)
    let fake_archive = dir.join("fake.zip");
    fs::write(&fake_archive, b"This is not an archive")?;

    Ok(())
}

/// Generate a simple ISO image for testing.
/// Since hadris-iso API has changed, we just create a minimal valid ISO9660 header.
fn generate_iso(dir: &Path, _src_dir: &Path) -> anyhow::Result<()> {
    let iso_path = dir.join("test.iso");
    // Minimal ISO9660 with primary volume descriptor (sector 16)
    // This is a valid but empty ISO - enough for listing tests
    let mut iso = vec![0; 32 * 2048]; // 32 sectors = 64KB
    // Sector 16: Primary Volume Descriptor
    iso[16 * 2048] = 1; // Type: Primary Volume Descriptor
    iso[16 * 2048 + 1..16 * 2048 + 7].copy_from_slice(b"CD001\x01"); // Standard identifier + version (6 bytes)
    // Volume space size (sector 16, offset 80) - set to 32 sectors
    let vol_space = 32u32.to_le_bytes();
    iso[16 * 2048 + 80..16 * 2048 + 84].copy_from_slice(&vol_space);
    let vol_space_be = 32u32.to_be_bytes();
    iso[16 * 2048 + 84..16 * 2048 + 88].copy_from_slice(&vol_space_be);
    // Root directory record (offset 156)
    iso[16 * 2048 + 156] = 34; // Length of directory record
    iso[16 * 2048 + 157] = 0; // Extended attr record length
    // Location of root directory (sector 17)
    iso[16 * 2048 + 158..16 * 2048 + 162].copy_from_slice(&17u32.to_le_bytes());
    iso[16 * 2048 + 162..16 * 2048 + 166].copy_from_slice(&17u32.to_be_bytes());
    // Data length of root directory (1 sector = 2048)
    iso[16 * 2048 + 166..16 * 2048 + 170].copy_from_slice(&2048u32.to_le_bytes());
    iso[16 * 2048 + 170..16 * 2048 + 174].copy_from_slice(&2048u32.to_be_bytes());
    // File flags: directory = 2
    iso[16 * 2048 + 181] = 2;
    // File identifier: empty (root)
    iso[16 * 2048 + 191] = 0;
    // Sector 17: Path table (minimal)
    // Sector 17: Root directory (empty)
    iso[17 * 2048] = 0; // End of directory records
    fs::write(&iso_path, &iso)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "generates test fixtures; run manually"]
    fn generate_fixtures_test() {
        generate_fixtures().unwrap();
    }
}
