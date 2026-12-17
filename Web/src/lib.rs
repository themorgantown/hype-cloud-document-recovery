//! Hype File Recovery for the browser: the same recovery as Source/recover-hype.sh,
//! done in memory. The input is the archive a cloud service made of a Hype document;
//! the output is a zip holding the recovered `<name>.hype` folder.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};

#[cfg(test)]
mod tests;
#[cfg(target_arch = "wasm32")]
mod wasm;

pub struct Recovered {
    pub file_name: String,
    pub zip: Vec<u8>,
}

#[derive(PartialEq)]
enum Kind {
    File,
    Dir,
    Other, // symlink, hard link, device, fifo, anything else
}

struct Entry {
    kind: Kind,
    exec: bool,
    // tar: where the file's bytes are in the buffer. zip: `pos` is the entry index.
    pos: usize,
    len: usize,
}

/// Path components -> entry. Sorted, and a path listed twice keeps the last entry.
type Entries = BTreeMap<Vec<String>, Entry>;
type Zip<'a> = zip::ZipArchive<Cursor<&'a [u8]>>;

const APPLE_DOUBLE: &[u8] = &[0x00, 0x05, 0x16, 0x07];
const INPUT_LIMIT: usize = 64 * 1024 * 1024;
const UNPACKED_LIMIT: usize = 128 * 1024 * 1024;
const ENTRY_LIMIT: usize = 10_000;
const TOO_LARGE: &str = "The expanded archive exceeds the 128 MiB browser limit. Use the Mac app.";
const TOO_MANY_ENTRIES: &str = "This archive has too many files for the browser. Use the Mac app.";

fn extract_err(detail: impl std::fmt::Display) -> String {
    format!(
        "Could not extract the archive (incomplete, damaged or not a supported archive): {detail}"
    )
}

/// Splits a path the way bsdtar extracts it: a leading `/` and `.` are dropped.
/// bsdtar refuses `..`, which makes the shell tool fail, so this fails too.
fn components(path: &str) -> Result<Vec<String>, String> {
    if path.len() > 4096 || path.contains(['\\', '\0']) {
        return Err(extract_err("the archive contains an unsupported file name"));
    }
    let parts: Vec<String> = path
        .split('/')
        .filter(|c| !c.is_empty() && *c != ".")
        .map(String::from)
        .collect();
    if parts.len() > 64 {
        return Err(extract_err("the archive contains too many nested folders"));
    }
    if parts.iter().any(|c| c == "..") {
        return Err(extract_err(format_args!(
            "the path \"{path}\" contains \"..\""
        )));
    }
    Ok(parts)
}

/// The archive root itself, and the `__MACOSX` folders macOS zips add next to the real files.
fn ignored(path: &[String]) -> bool {
    path.is_empty() || path.iter().any(|c| c == "__MACOSX")
}

/// macOS tar turns `._name` AppleDouble files into extended attributes, so the shell
/// tool's output has no such files. The caller still has to check the content.
fn may_be_apple_double(path: &[String], kind: &Kind) -> bool {
    *kind == Kind::File && path.last().is_some_and(|name| name.starts_with("._"))
}

fn list_tar(buf: &[u8]) -> Result<Entries, String> {
    let mut entries = Entries::new();
    let mut archive = tar::Archive::new(buf);
    for (index, entry) in archive.entries().map_err(extract_err)?.enumerate() {
        if index == ENTRY_LIMIT {
            return Err(TOO_MANY_ENTRIES.into());
        }
        let entry = entry.map_err(extract_err)?;
        let ty = entry.header().entry_type();
        if ty.is_pax_global_extensions() {
            continue; // settings for the entries that follow, not a file
        }
        if ty.is_gnu_sparse() {
            return Err(extract_err("sparse files are not supported"));
        }
        let name = entry.path_bytes();
        let path = components(
            std::str::from_utf8(&name)
                .map_err(|_| extract_err("a file name is not valid UTF-8"))?,
        )?;
        let is_file = ty.is_file() || ty.is_contiguous();
        // Old tar formats mark a folder only by the trailing slash of its name.
        let kind = if ty.is_dir() || (is_file && name.ends_with(b"/")) {
            Kind::Dir
        } else if is_file {
            Kind::File
        } else {
            Kind::Other
        };
        let (mut pos, mut len) = (0, 0);
        if kind == Kind::File {
            // The bytes are sliced from the buffer later and never read through the
            // crate, so a truncated archive has to be caught here.
            let end = entry
                .raw_file_position()
                .checked_add(entry.size())
                .filter(|end| *end <= buf.len() as u64);
            let end = end.ok_or_else(|| extract_err("the archive is truncated"))? as usize;
            len = entry.size() as usize;
            pos = end - len;
        }
        if ignored(&path)
            || (may_be_apple_double(&path, &kind) && buf[pos..pos + len].starts_with(APPLE_DOUBLE))
        {
            continue;
        }
        let exec = entry.header().mode().unwrap_or(0) & 0o111 != 0;
        entries.insert(
            path,
            Entry {
                kind,
                exec,
                pos,
                len,
            },
        );
    }
    Ok(entries)
}

fn list_zip(zip: &mut Zip) -> Result<Entries, String> {
    let mut entries = Entries::new();
    if zip.len() > ENTRY_LIMIT {
        return Err(TOO_MANY_ENTRIES.into());
    }
    for pos in 0..zip.len() {
        let (path, mode, is_dir) = {
            let file = zip.by_index_data(pos).map_err(extract_err)?;
            // name() takes the bytes as UTF-8 when they are valid UTF-8, even without the
            // zip UTF-8 flag (zips made on macOS do not set it), and as CP437 otherwise.
            (
                components(&file.name().map_err(extract_err)?)?,
                file.unix_mode().unwrap_or(0),
                file.is_dir(),
            )
        };
        let kind = match mode & 0o170000 {
            0 | 0o100000 | 0o040000 if is_dir => Kind::Dir,
            0 | 0o100000 | 0o040000 => Kind::File,
            _ => Kind::Other,
        };
        if ignored(&path) {
            continue;
        }
        if may_be_apple_double(&path, &kind) {
            let mut head = Vec::new();
            zip.by_index(pos)
                .and_then(|file| Ok(file.take(4).read_to_end(&mut head)?))
                .map_err(extract_err)?;
            if head == APPLE_DOUBLE {
                continue;
            }
        }
        entries.insert(
            path,
            Entry {
                kind,
                exec: mode & 0o111 != 0,
                pos,
                len: 0,
            },
        );
    }
    Ok(entries)
}

fn read<'a>(
    buf: &'a [u8],
    zip: &mut Option<Zip>,
    entry: &Entry,
    remaining: usize,
) -> Result<Cow<'a, [u8]>, String> {
    let Some(zip) = zip else {
        return Ok(Cow::Borrowed(&buf[entry.pos..entry.pos + entry.len]));
    };
    let file = zip.by_index(entry.pos).map_err(extract_err)?;
    if file.size() > remaining as u64 {
        return Err(TOO_LARGE.into());
    }
    let mut bytes = Vec::new();
    file.take(remaining as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(extract_err)?;
    if bytes.len() > remaining {
        return Err(TOO_LARGE.into());
    }
    Ok(Cow::Owned(bytes))
}

/// The package folder and its data.plist. A package is found by its direct data.plist,
/// not by its folder name; the archive root itself can be the package.
fn find_package(entries: &Entries) -> Result<(&[String], &Entry), String> {
    let hits: BTreeMap<&[String], &Entry> = entries
        .iter()
        .filter(|(path, entry)| {
            entry.kind == Kind::File && path[path.len() - 1].eq_ignore_ascii_case("data.plist")
        })
        .map(|(path, entry)| (&path[..path.len() - 1], entry))
        .collect();
    // The shell tool stops descending once it finds a package, so a data.plist deeper
    // inside a package is a resource, not another document.
    let mut candidates = hits
        .iter()
        .filter(|(dir, _)| !(0..dir.len()).any(|n| hits.contains_key(&dir[..n])));
    match (candidates.next(), candidates.next()) {
        (None, _) => Err("No Hype package containing data.plist was found in the archive.".into()),
        (Some((dir, plist)), None) => Ok((*dir, *plist)),
        _ => Err("More than one possible Hype document was found. Extract this archive manually to choose the correct document.".into()),
    }
}

/// dos_datetime: MS-DOS date in the high 16 bits, time in the low 16 bits; stamped on every zip entry.
pub fn recover(file_name: &str, data: &[u8], dos_datetime: u32) -> Result<Recovered, String> {
    if data.is_empty() {
        return Err("This file is empty. Download it again from your cloud service.".into());
    }
    if data.len() > INPUT_LIMIT {
        return Err("This download exceeds the 64 MiB browser limit. Use the Mac app.".into());
    }
    // The content decides the format, never the name.
    let mut unpacked = Vec::new();
    let mut zip = None;
    let buf = if data.starts_with(&[0x1f, 0x8b]) {
        flate2::read::MultiGzDecoder::new(data)
            .take(UNPACKED_LIMIT as u64 + 1)
            .read_to_end(&mut unpacked)
            .map_err(|_| "This gzip archive is incomplete or damaged. Try downloading it again.")?;
        if unpacked.len() > UNPACKED_LIMIT {
            return Err(TOO_LARGE.into());
        }
        &unpacked[..]
    } else {
        if data.starts_with(b"PK\x03\x04") || data.starts_with(b"PK\x05\x06") {
            zip = Some(Zip::new(Cursor::new(data)).map_err(extract_err)?);
        }
        data
    };
    let entries = match &mut zip {
        Some(zip) => list_zip(zip)?,
        None => list_tar(buf)?,
    };

    let (root, plist) = find_package(&entries)?;
    let inside = |path: &[String]| path.len() > root.len() && path.starts_with(root);
    // Links elsewhere in the archive (an alias next to the document) are ignored.
    if entries
        .iter()
        .any(|(path, entry)| inside(path) && entry.kind == Kind::Other)
    {
        return Err("The Hype package contains a link or special file. Use manual recovery only if you trust the archive.".into());
    }
    // Checks the plist syntax, not Hype's own document format.
    plist::Value::from_reader(Cursor::new(read(buf, &mut zip, plist, UNPACKED_LIMIT)?)).map_err(
        |_| "The extracted data.plist is invalid. The original document may be damaged.",
    )?;

    let top = format!("{}.hype", document_name(file_name));
    // Zip entry name -> the file, or None for a folder. Folders are listed on their
    // own so that empty ones survive; the map keeps the output order fixed.
    let mut output: BTreeMap<&[String], Option<&Entry>> = BTreeMap::new();
    output.insert(&[], None);
    for (path, entry) in entries.iter().filter(|(path, _)| inside(path)) {
        let rel = &path[root.len()..];
        for n in (1..rel.len()).rev() {
            match output.get(&rel[..n]) {
                Some(Some(_)) => {
                    return Err(extract_err("a file and a folder share the same path"))
                }
                Some(None) => break,
                None => {
                    output.insert(&rel[..n], None);
                }
            }
        }
        output.insert(rel, (entry.kind == Kind::File).then_some(entry));
        if output.len() > ENTRY_LIMIT {
            return Err(TOO_MANY_ENTRIES.into());
        }
    }

    // Output timestamps record the time of recovery.
    let stamp = zip::DateTime::try_from_msdos((dos_datetime >> 16) as u16, dos_datetime as u16)
        .unwrap_or_default();
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Stored)
        .last_modified_time(stamp);
    let build_err =
        |e: zip::result::ZipError| format!("Could not build the recovered document: {e}");
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let mut remaining = UNPACKED_LIMIT;
    for (path, entry) in output {
        let name = format!("{top}/{}", path.join("/"));
        match entry {
            None => writer
                .add_directory(name.as_str(), options.unix_permissions(0o755))
                .map_err(build_err)?,
            Some(entry) => {
                let bytes = read(buf, &mut zip, entry, remaining)?;
                remaining -= bytes.len();
                writer
                    .start_file(
                        name,
                        options.unix_permissions(if entry.exec { 0o755 } else { 0o644 }),
                    )
                    .and_then(|()| Ok(writer.write_all(&bytes)?))
                    .map_err(build_err)?;
            }
        }
    }
    let zip = writer.finish().map_err(build_err)?.into_inner();
    Ok(Recovered {
        file_name: format!("{top}.zip"),
        zip,
    })
}

/// The document name for a downloaded file: `My.hype (1).pkgf` -> `My`.
pub fn document_name(file_name: &str) -> String {
    let name = file_name.rsplit('/').next().unwrap_or_default();
    let base = match (name.to_ascii_lowercase().rfind(".hype"), name.rfind('.')) {
        (Some(hype), _) => &name[..hype],
        (None, Some(dot)) if dot > 0 => &name[..dot],
        _ => name,
    };
    let base = base.replace(|c: char| c == '/' || c == '\\' || c.is_control(), "_");
    match base.trim() {
        "" => "Recovered".into(),
        base => base.into(),
    }
}
