//! Zip and unzip. Runs on a blocking thread; checks a cancellation token between
//! files so Stop and Emergency stop work during long archives.

use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Context, Result};
use chrono::{Datelike, Local, Timelike};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Default)]
pub struct ZipSummary {
    pub files: usize,
    pub bytes_in: u64,
    pub bytes_out: u64,
}

#[derive(Debug, Default)]
pub struct UnzipSummary {
    pub files: usize,
    pub skipped: usize,
    pub bytes: u64,
}

fn zip_time(path: &Path) -> Option<zip::DateTime> {
    let modified = std::fs::metadata(path).and_then(|m| m.modified()).ok()?;
    let t: chrono::DateTime<Local> = modified.into();
    zip::DateTime::from_date_and_time(
        t.year() as u16,
        t.month() as u8,
        t.day() as u8,
        t.hour() as u8,
        t.minute() as u8,
        t.second() as u8,
    )
    .ok()
}

/// Archive name for a path below `base`, always with forward slashes.
fn entry_name(base: &Path, path: &Path) -> String {
    path.strip_prefix(base)
        .unwrap_or(path)
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// Write `sources` (files or folders) into a new archive at `dest`. Folders are
/// stored with their own name as the top-level entry. The archive is written to
/// a temporary file first, so a cancelled or failed run never leaves half a zip.
pub fn zip(sources: &[PathBuf], dest: &Path, cancel: &CancellationToken) -> Result<ZipSummary> {
    let partial = dest.with_extension("zip.partial");
    let result = (|| -> Result<ZipSummary> {
        let file = File::create(&partial).with_context(|| format!("creating {}", partial.display()))?;
        let mut zw = zip::ZipWriter::new(BufWriter::new(file));
        let mut summary = ZipSummary::default();
        let mut buf = vec![0u8; 256 * 1024];
        for src in sources {
            let base = src.parent().map(Path::to_path_buf).unwrap_or_default();
            let mut stack = vec![src.clone()];
            while let Some(path) = stack.pop() {
                if cancel.is_cancelled() {
                    bail!("Cancelled");
                }
                // Never put the archive inside itself.
                if path == dest || path == partial {
                    continue;
                }
                let name = entry_name(&base, &path);
                let meta = std::fs::symlink_metadata(&path).with_context(|| format!("reading {}", path.display()))?;
                let mut opts = zip::write::SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Deflated)
                    .large_file(meta.len() >= 0xFFFF_FFFF);
                if let Some(t) = zip_time(&path) {
                    opts = opts.last_modified_time(t);
                }
                if meta.is_dir() {
                    zw.add_directory(format!("{name}/"), opts)?;
                    let mut children: Vec<PathBuf> = std::fs::read_dir(&path)
                        .with_context(|| format!("reading {}", path.display()))?
                        .filter_map(|e| e.ok().map(|e| e.path()))
                        .collect();
                    children.sort();
                    stack.extend(children.into_iter().rev());
                } else if meta.is_file() {
                    zw.start_file(name, opts)?;
                    let mut f =
                        BufReader::new(File::open(&path).with_context(|| format!("opening {}", path.display()))?);
                    loop {
                        if cancel.is_cancelled() {
                            bail!("Cancelled");
                        }
                        let n = f.read(&mut buf)?;
                        if n == 0 {
                            break;
                        }
                        zw.write_all(&buf[..n])?;
                        summary.bytes_in += n as u64;
                    }
                    summary.files += 1;
                }
                // Symlinks and other special files are skipped.
            }
        }
        let mut inner = zw.finish()?;
        inner.flush()?;
        drop(inner);
        summary.bytes_out = std::fs::metadata(&partial).map(|m| m.len()).unwrap_or(0);
        Ok(summary)
    })();
    match result {
        Ok(summary) => {
            if dest.exists() {
                std::fs::remove_file(dest).with_context(|| format!("replacing {}", dest.display()))?;
            }
            std::fs::rename(&partial, dest).with_context(|| format!("saving {}", dest.display()))?;
            Ok(summary)
        }
        Err(e) => {
            let _ = std::fs::remove_file(&partial);
            Err(e)
        }
    }
}

/// Extract `archive` into `dest`. Entries that would land outside `dest`
/// ("zip slip") are rejected. Existing files are skipped unless `overwrite`.
pub fn unzip(archive: &Path, dest: &Path, overwrite: bool, cancel: &CancellationToken) -> Result<UnzipSummary> {
    let file = File::open(archive).with_context(|| format!("opening {}", archive.display()))?;
    let mut za = zip::ZipArchive::new(BufReader::new(file))
        .map_err(|e| anyhow!("{} is not a valid zip file: {e}", archive.display()))?;
    std::fs::create_dir_all(dest).with_context(|| format!("creating {}", dest.display()))?;
    let mut summary = UnzipSummary::default();
    for i in 0..za.len() {
        if cancel.is_cancelled() {
            bail!("Cancelled");
        }
        let mut entry = za.by_index(i)?;
        let Some(rel) = entry.enclosed_name() else {
            bail!(
                "The archive contains an unsafe path ({}); nothing more was extracted",
                entry.name().unwrap_or_default()
            );
        };
        let target = dest.join(rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&target)?;
            continue;
        }
        if target.exists() && !overwrite {
            summary.skipped += 1;
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut out = BufWriter::new(File::create(&target).with_context(|| format!("writing {}", target.display()))?);
        summary.bytes +=
            std::io::copy(&mut entry, &mut out).with_context(|| format!("extracting {}", target.display()))?;
        out.flush()?;
        summary.files += 1;
    }
    Ok(summary)
}

pub fn human_bytes(n: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = n as f64;
    let mut u = 0;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 {
        format!("{n} B")
    } else {
        format!("{v:.1} {}", UNITS[u])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_skip_existing() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("Project");
        std::fs::create_dir_all(src.join("sub")).unwrap();
        std::fs::write(src.join("a.txt"), "hello hello hello hello").unwrap();
        std::fs::write(src.join("sub").join("b.txt"), "world").unwrap();
        let zip_path = dir.path().join("out.zip");
        let token = CancellationToken::new();
        let s = zip(std::slice::from_ref(&src), &zip_path, &token).unwrap();
        assert_eq!(s.files, 2);
        assert!(zip_path.exists() && !dir.path().join("out.zip.partial").exists());

        let out = dir.path().join("extracted");
        let u = unzip(&zip_path, &out, false, &token).unwrap();
        assert_eq!(u.files, 2);
        assert_eq!(std::fs::read_to_string(out.join("Project").join("sub").join("b.txt")).unwrap(), "world");
        let again = unzip(&zip_path, &out, false, &token).unwrap();
        assert_eq!((again.files, again.skipped), (0, 2));
    }

    #[test]
    fn rejects_zip_slip() {
        let dir = tempfile::tempdir().unwrap();
        let evil = dir.path().join("evil.zip");
        {
            let mut zw = zip::ZipWriter::new(File::create(&evil).unwrap());
            zw.start_file("../outside.txt", zip::write::SimpleFileOptions::default()).unwrap();
            zw.write_all(b"x").unwrap();
            zw.finish().unwrap();
        }
        let out = dir.path().join("dest");
        assert!(unzip(&evil, &out, true, &CancellationToken::new()).is_err());
        assert!(!dir.path().join("outside.txt").exists());
    }

    #[test]
    fn cancelled_zip_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("f.txt"), "x").unwrap();
        let token = CancellationToken::new();
        token.cancel();
        let dest = dir.path().join("o.zip");
        assert!(zip(&[dir.path().join("f.txt")], &dest, &token).is_err());
        assert!(!dest.exists() && !dir.path().join("o.zip.partial").exists());
    }
}
