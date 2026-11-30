//! Turn a downloaded volume (cbz/cbr/zip/rar/7z/pdf, detected by magic bytes, not extension)
//! into an ordered list of page image files. Only images are kept: `__MACOSX/`, dotfiles,
//! `Thumbs.db` and any XML (existing ComicInfo.xml) are dropped.
use crate::model::Res;
use std::cmp::Ordering;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Zip,
    Rar,
    SevenZ,
    Pdf,
}

pub fn sniff(head: &[u8]) -> Option<Kind> {
    match head {
        [b'P', b'K', 3, 4, ..] => Some(Kind::Zip),
        [b'R', b'a', b'r', b'!', 0x1a, 7, ..] => Some(Kind::Rar), // v4 (07 00) and v5 (07 01 00)
        [b'7', b'z', 0xBC, 0xAF, 0x27, 0x1C, ..] => Some(Kind::SevenZ),
        [b'%', b'P', b'D', b'F', ..] => Some(Kind::Pdf),
        _ => None,
    }
}

const IMAGE_EXTS: [&str; 5] = ["jpg", "jpeg", "png", "webp", "gif"];

fn ext_of(name: &str) -> String {
    name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default()
}

/// Is this archive entry a page image worth keeping?
pub fn is_page(path: &str) -> bool {
    let p = path.replace('\\', "/");
    IMAGE_EXTS.contains(&ext_of(&p).as_str())
        && p.split('/').all(|c| !c.starts_with('.') && c != "__MACOSX" && !c.eq_ignore_ascii_case("thumbs.db"))
}

/// Compares strings with digit runs as numbers: "2" < "10", "p02" < "p10".
fn natural_str(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let run = |it: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut s = String::new();
                    while let Some(c) = it.next_if(char::is_ascii_digit) {
                        s.push(c);
                    }
                    s.trim_start_matches('0').to_string()
                };
                let (na, nb) = (run(&mut a), run(&mut b));
                match na.len().cmp(&nb.len()).then_with(|| na.cmp(&nb)) {
                    Ordering::Equal => {}
                    o => return o,
                }
            }
            (Some(x), Some(y)) => {
                a.next();
                b.next();
                match x.to_lowercase().cmp(y.to_lowercase()) {
                    Ordering::Equal => {}
                    o => return o,
                }
            }
        }
    }
}

/// Natural order by path components ("ch2/1.jpg" < "ch10/1.jpg").
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let norm = |s: &str| s.replace('\\', "/");
    let (a, b) = (norm(a), norm(b));
    let (mut ia, mut ib) = (a.split('/'), b.split('/'));
    loop {
        match (ia.next(), ib.next()) {
            (None, None) => return Ordering::Equal,
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(x), Some(y)) => match natural_str(x, y) {
                Ordering::Equal => {}
                o => return o,
            },
        }
    }
}

pub fn read_head(path: &Path) -> Res<Vec<u8>> {
    let mut f = std::fs::File::open(path).map_err(|e| format!("Cannot open the downloaded file: {e}"))?;
    let mut buf = vec![0u8; 16];
    let n = f.read(&mut buf).map_err(|e| e.to_string())?;
    buf.truncate(n);
    Ok(buf)
}

/// The 7-Zip installer does not add itself to PATH, so check its default folder on Windows.
const WIN_7Z: &str = r"C:\Program Files\7-Zip\7z.exe";

/// First existing program of `names` on PATH (7z also in the default Windows install folder).
fn find_program(names: &[&str]) -> Option<(String, PathBuf)> {
    let path = std::env::var_os("PATH")?;
    for n in names {
        for dir in std::env::split_paths(&path) {
            for cand in [dir.join(n), dir.join(format!("{n}.exe"))] {
                if cand.is_file() {
                    return Some((n.to_string(), cand));
                }
            }
        }
        if *n == "7z" && cfg!(windows) && Path::new(WIN_7Z).is_file() {
            return Some((n.to_string(), PathBuf::from(WIN_7Z)));
        }
    }
    None
}

const NO_7Z: &str = "Install 7zip (7zz) to read CBR files (Arch: sudo pacman -S 7zip; Debian/Ubuntu: sudo apt install 7zip; Windows: install 7-Zip from 7-zip.org).";

fn run_tool(cmd: &mut Command, what: &str) -> Res<()> {
    let out = cmd.output().map_err(|e| format!("Could not run {what}: {e}"))?;
    // exit code 1 = warnings (e.g. a damaged trailing entry); pages are still usable
    if out.status.success() || out.status.code() == Some(1) {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&out.stderr);
    let msg = err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("unknown error");
    Err(format!("{what} failed to extract the archive: {msg}"))
}

/// rar/7z (or zip as a fallback): `7zz`, `7z`, then `unrar` (rar only).
fn extract_external(archive: &Path, kind: Kind, dir: &Path) -> Res<()> {
    let (name, bin) = find_program(&["7zz", "7z", "unrar"]).ok_or(NO_7Z)?;
    if name == "unrar" {
        if kind != Kind::Rar {
            return Err(NO_7Z.into());
        }
        let mut dest = dir.as_os_str().to_owned();
        dest.push("/");
        return run_tool(Command::new(bin).args(["x", "-y", "-idq"]).arg(archive).arg(dest), "unrar");
    }
    let mut out = std::ffi::OsString::from("-o");
    out.push(dir);
    run_tool(Command::new(bin).args(["x", "-y", "-bd"]).arg(out).arg(archive), &name)
}

fn extract_zip(archive: &Path, work: &Path) -> Res<Vec<PathBuf>> {
    let file = std::fs::File::open(archive).map_err(|e| e.to_string())?;
    let mut z = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let mut names: Vec<(usize, String)> = (0..z.len())
        .filter_map(|i| {
            let f = z.by_index_raw(i).ok()?;
            (!f.is_dir() && is_page(f.name())).then(|| (i, f.name().to_string()))
        })
        .collect();
    names.sort_by(|a, b| natural_cmp(&a.1, &b.1));
    let dir = work.join("pages");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut out = Vec::with_capacity(names.len());
    for (n, (i, name)) in names.iter().enumerate() {
        let mut f = z.by_index(*i).map_err(|e| e.to_string())?;
        let dest = dir.join(format!("{n:05}.{}", ext_of(name))); // generated names: no path traversal possible
        let mut w = std::fs::File::create(&dest).map_err(|e| e.to_string())?;
        std::io::copy(&mut f, &mut w).map_err(|e| e.to_string())?;
        out.push(dest);
    }
    Ok(out)
}

/// All page files below `dir`, natural-sorted by relative path.
fn collect_pages(dir: &Path) -> Vec<PathBuf> {
    fn walk(d: &Path, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(d) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else {
                out.push(p);
            }
        }
    }
    let mut all = Vec::new();
    walk(dir, &mut all);
    let rel = |p: &Path| p.strip_prefix(dir).unwrap_or(p).to_string_lossy().replace('\\', "/");
    let mut pages: Vec<PathBuf> = all.into_iter().filter(|p| is_page(&rel(p))).collect();
    pages.sort_by(|a, b| natural_cmp(&rel(a), &rel(b)));
    pages
}

fn extract_pdf(pdf: &Path, work: &Path) -> Res<Vec<PathBuf>> {
    const NEED: &str = "Install poppler (pdfimages / pdftoppm) to read PDF files (Arch: sudo pacman -S poppler; Debian/Ubuntu: sudo apt install poppler-utils).";
    let dir = work.join("pdf");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    if let Some((_, bin)) = find_program(&["pdfimages"]) {
        let ok = run_tool(Command::new(bin).arg("-all").arg(pdf).arg(dir.join("img")), "pdfimages").is_ok();
        let files: Vec<PathBuf> = std::fs::read_dir(&dir).map_err(|e| e.to_string())?.flatten().map(|e| e.path()).collect();
        // pdfimages -all keeps native formats such as jp2 that cannot be decoded: fall back to rendering
        if ok && !files.is_empty() && files.iter().all(|f| is_page(&f.to_string_lossy())) {
            return Ok(collect_pages(&dir));
        }
        for f in files {
            let _ = std::fs::remove_file(f);
        }
    }
    let (_, bin) = find_program(&["pdftoppm"]).ok_or(NEED)?;
    run_tool(Command::new(bin).args(["-jpeg", "-r", "150"]).arg(pdf).arg(dir.join("pg")), "pdftoppm")?;
    Ok(collect_pages(&dir))
}

/// Extracts the page images of `archive` below `work` (blocking). Returns them in reading order.
pub fn extract_pages(archive: &Path, work: &Path) -> Res<Vec<PathBuf>> {
    let kind = sniff(&read_head(archive)?).ok_or("The downloaded file is not a CBZ/ZIP, RAR, 7z or PDF archive.")?;
    let pages = match kind {
        Kind::Zip => match extract_zip(archive, work) {
            Ok(p) => p,
            // unsupported compression method (e.g. LZMA/bzip2 inside a zip): let 7zip try
            Err(e) => {
                let _ = std::fs::remove_dir_all(work.join("pages"));
                let dir = work.join("raw");
                extract_external(archive, kind, &dir).map_err(|x| format!("{e}; {x}"))?;
                collect_pages(&dir)
            }
        },
        Kind::Rar | Kind::SevenZ => {
            let dir = work.join("raw");
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            extract_external(archive, kind, &dir)?;
            collect_pages(&dir)
        }
        Kind::Pdf => extract_pdf(archive, work)?,
    };
    if pages.is_empty() {
        return Err("No page images were found inside the archive.".into());
    }
    Ok(pages)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("zorramanga-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn sniffs_magic_bytes() {
        assert_eq!(sniff(b"PK\x03\x04rest"), Some(Kind::Zip));
        assert_eq!(sniff(b"Rar!\x1a\x07\x00xx"), Some(Kind::Rar)); // v4
        assert_eq!(sniff(b"Rar!\x1a\x07\x01\x00"), Some(Kind::Rar)); // v5
        assert_eq!(sniff(&[b'7', b'z', 0xBC, 0xAF, 0x27, 0x1C, 0]), Some(Kind::SevenZ));
        assert_eq!(sniff(b"%PDF-1.7"), Some(Kind::Pdf));
        assert_eq!(sniff(b"<html>"), None);
        assert_eq!(sniff(b""), None);
    }

    #[test]
    fn page_filter() {
        for ok in ["1.jpg", "Folder/02.PNG", "a/b/c.webp", "x.jpeg", "y.gif"] {
            assert!(is_page(ok), "{ok}");
        }
        for bad in ["__MACOSX/1.jpg", "a/__MACOSX/._1.jpg", ".hidden.jpg", "a/.DS_Store", "Thumbs.db", "a/thumbs.db", "ComicInfo.xml", "x.txt", "dir/"] {
            assert!(!is_page(bad), "{bad}");
        }
    }

    #[test]
    fn natural_order() {
        let mut v = vec!["10.jpg", "2.jpg", "1.jpg", "ch10/1.jpg", "ch2/9.jpg", "P02.jpg", "p10.jpg"];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(v, ["1.jpg", "2.jpg", "10.jpg", "ch2/9.jpg", "ch10/1.jpg", "P02.jpg", "p10.jpg"]);
    }

    fn make_zip(path: &Path, entries: &[(&str, &[u8])]) {
        let mut z = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (n, b) in entries {
            z.start_file(*n, o).unwrap();
            z.write_all(b).unwrap();
        }
        z.finish().unwrap();
    }

    #[test]
    fn normalises_synthetic_cbz() {
        let d = tmp("zip");
        let f = d.join("vol.cbr"); // wrong extension on purpose: only magic bytes count
        make_zip(&f, &[
            ("Series Vol 1/ComicInfo.xml", b"<ComicInfo/>"),
            ("__MACOSX/Series Vol 1/._1.jpg", b"junk"),
            ("Series Vol 1/10.jpg", b"ten"),
            ("Series Vol 1/2.jpg", b"two"),
            ("Series Vol 1/1.jpg", b"one"),
            ("Series Vol 1/Thumbs.db", b"x"),
            ("Series Vol 1/.hidden.jpg", b"x"),
            ("ComicInfo.xml", b"<ComicInfo/>"),
        ]);
        let pages = extract_pages(&f, &d).unwrap();
        let got: Vec<Vec<u8>> = pages.iter().map(|p| std::fs::read(p).unwrap()).collect();
        assert_eq!(got, [b"one".to_vec(), b"two".to_vec(), b"ten".to_vec()]);
        assert!(extract_pages(&d.join("missing"), &d).is_err());
        std::fs::write(d.join("junk.bin"), b"hello").unwrap();
        assert!(extract_pages(&d.join("junk.bin"), &d).unwrap_err().contains("not a CBZ"));
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn zip_without_images_is_an_error() {
        let d = tmp("zip-empty");
        make_zip(&d.join("a.cbz"), &[("ComicInfo.xml", b"<x/>")]);
        assert!(extract_pages(&d.join("a.cbz"), &d).unwrap_err().contains("No page images"));
        std::fs::remove_dir_all(d).ok();
    }

    /// Needs a 7z binary to build the fixture and extract it; skipped silently when absent.
    #[test]
    fn extracts_7z_with_external_tool() {
        let Some((_, bin)) = find_program(&["7zz", "7z"]) else { return };
        let d = tmp("7z");
        let src = d.join("src/Vol");
        std::fs::create_dir_all(&src).unwrap();
        for (n, b) in [("2.jpg", "two"), ("10.jpg", "ten"), ("1.jpg", "one")] {
            std::fs::write(src.join(n), b).unwrap();
        }
        std::fs::write(src.join("ComicInfo.xml"), "<x/>").unwrap();
        let arc = d.join("vol.cbr");
        let st = Command::new(bin).arg("a").arg("-t7z").arg(&arc).arg(d.join("src/Vol")).current_dir(&d).output().unwrap();
        assert!(st.status.success());
        let pages = extract_pages(&arc, &d.join("work")).unwrap();
        let got: Vec<String> = pages.iter().map(|p| std::fs::read_to_string(p).unwrap()).collect();
        assert_eq!(got, ["one", "two", "ten"]);
        std::fs::remove_dir_all(d).ok();
    }
}
