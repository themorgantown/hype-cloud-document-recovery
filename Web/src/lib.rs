//! Hype File Recovery for the browser: the same recovery as Source/recover-hype.sh,
//! with sequential, bounded copying so the browser never needs a whole archive in Wasm memory.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::io::{self, Cursor, Read, Seek, SeekFrom, Write};

#[cfg(any(test, target_arch = "wasm32"))]
mod batch;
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
    pos: u64,
    len: u64,
}

/// Path components -> entry. Sorted, and a path listed twice keeps the last entry.
type Entries = BTreeMap<Vec<String>, Entry>;
const APPLE_DOUBLE: &[u8] = &[0x00, 0x05, 0x16, 0x07];
const INPUT_LIMIT: u64 = 1024 * 1024 * 1024;
const UNPACKED_LIMIT: u64 = 2 * INPUT_LIMIT;
const PLIST_LIMIT: u64 = 64 * 1024 * 1024;
const ENTRY_LIMIT: usize = 50_000;
const TOO_LARGE: &str = "The expanded archive exceeds the 2 GiB browser limit.";
const TOO_MANY_ENTRIES: &str = "This archive has more than 50,000 entries.";

trait Scratch: Read + Seek + Sized {
    type Writer: Write;
    fn create() -> io::Result<Self::Writer>;
    fn seal(writer: Self::Writer) -> io::Result<Self>;
}

impl Scratch for Cursor<Cow<'_, [u8]>> {
    type Writer = Vec<u8>;

    fn create() -> io::Result<Self::Writer> {
        Ok(Vec::new())
    }

    fn seal(writer: Self::Writer) -> io::Result<Self> {
        Ok(Cursor::new(Cow::Owned(writer)))
    }
}

fn copy_bounded(reader: &mut dyn Read, writer: &mut dyn Write, limit: u64) -> io::Result<u64> {
    let count = io::copy(&mut reader.take(limit), writer)?;
    // Read once more to check the limit and to surface a final decompressor/CRC error.
    if reader.read(&mut [0])? != 0 {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    Ok(count)
}

#[cfg(any(test, target_arch = "wasm32"))]
fn spool<R: Scratch>(reader: &mut dyn Read, limit: u64, too_large: &str) -> Result<R, String> {
    let mut writer = R::create().map_err(extract_err)?;
    copy_bounded(reader, &mut writer, limit).map_err(|err| {
        if err.kind() == io::ErrorKind::FileTooLarge {
            too_large.to_owned()
        } else {
            extract_err(err)
        }
    })?;
    R::seal(writer).map_err(extract_err)
}

enum Archive<R> {
    Tar(R),
    Zip(zip::ZipArchive<R>),
}

impl<R: Scratch> Archive<R> {
    fn open(mut reader: R) -> Result<(Self, Entries), String> {
        let size = reader.seek(SeekFrom::End(0)).map_err(extract_err)?;
        if size == 0 {
            return Err("This file is empty. Download it again from your cloud service.".into());
        }
        if size > INPUT_LIMIT {
            return Err("This download exceeds the 1 GiB browser limit.".into());
        }
        reader.rewind().map_err(extract_err)?;
        let mut magic = [0; 4];
        let count = reader.read(&mut magic).map_err(extract_err)?;
        reader.rewind().map_err(extract_err)?;
        if count == magic.len() && matches!(&magic, b"PK\x03\x04" | b"PK\x05\x06") {
            let mut zip = zip::ZipArchive::new(reader).map_err(extract_err)?;
            let entries = list_zip(&mut zip)?;
            return Ok((Self::Zip(zip), entries));
        }
        if count >= 2 && magic[..2] == [0x1f, 0x8b] {
            let mut gzip = flate2::read::MultiGzDecoder::new(reader);
            let mut writer = R::create().map_err(extract_err)?;
            copy_bounded(&mut gzip, &mut writer, UNPACKED_LIMIT).map_err(|err| {
                if err.kind() == io::ErrorKind::FileTooLarge {
                    TOO_LARGE
                } else {
                    "This gzip archive is incomplete or damaged. Try downloading it again."
                }
            })?;
            reader = R::seal(writer).map_err(extract_err)?;
        }
        let entries = list_tar(&mut reader)?;
        Ok((Self::Tar(reader), entries))
    }

    fn reader(&mut self, entry: &Entry) -> Result<Box<dyn Read + '_>, String> {
        match self {
            Self::Tar(reader) => {
                reader
                    .seek(SeekFrom::Start(entry.pos))
                    .map_err(extract_err)?;
                Ok(Box::new(reader.take(entry.len)))
            }
            Self::Zip(zip) => Ok(Box::new(
                zip.by_index(entry.pos as usize).map_err(extract_err)?,
            )),
        }
    }
}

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

fn list_tar(reader: &mut (impl Read + Seek)) -> Result<Entries, String> {
    let size = reader.seek(SeekFrom::End(0)).map_err(extract_err)?;
    reader.rewind().map_err(extract_err)?;
    let mut entries = Entries::new();
    let mut archive = tar::Archive::new(reader);
    for (index, entry) in archive
        .entries_with_seek()
        .map_err(extract_err)?
        .enumerate()
    {
        if index == ENTRY_LIMIT {
            return Err(TOO_MANY_ENTRIES.into());
        }
        let mut entry = entry.map_err(extract_err)?;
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
        let pos = entry.raw_file_position();
        let len = entry.size();
        if kind == Kind::File && pos.checked_add(len).is_none_or(|end| end > size) {
            return Err(extract_err("the archive is truncated"));
        }
        if ignored(&path) {
            continue;
        }
        if may_be_apple_double(&path, &kind) && len >= 4 {
            let mut head = [0; 4];
            entry.read_exact(&mut head).map_err(extract_err)?;
            if head == APPLE_DOUBLE {
                continue;
            }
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

fn list_zip(zip: &mut zip::ZipArchive<impl Read + Seek>) -> Result<Entries, String> {
    let mut entries = Entries::new();
    if zip.len() > ENTRY_LIMIT {
        return Err(TOO_MANY_ENTRIES.into());
    }
    for pos in 0..zip.len() {
        let (path, mode, is_dir, len) = {
            let file = zip.by_index_data(pos).map_err(extract_err)?;
            // name() takes the bytes as UTF-8 when they are valid UTF-8, even without the
            // zip UTF-8 flag (zips made on macOS do not set it), and as CP437 otherwise.
            (
                components(&file.name().map_err(extract_err)?)?,
                file.unix_mode().unwrap_or(0),
                file.is_dir(),
                file.size(),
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
                pos: pos as u64,
                len,
            },
        );
    }
    Ok(entries)
}

/// A direct data.plist marks a package. A nested plist inside that package is a resource.
fn packages(entries: &Entries) -> BTreeMap<&[String], &Entry> {
    let hits: BTreeMap<&[String], &Entry> = entries
        .iter()
        .filter(|(path, entry)| {
            entry.kind == Kind::File && path[path.len() - 1].eq_ignore_ascii_case("data.plist")
        })
        .map(|(path, entry)| (&path[..path.len() - 1], entry))
        .collect();
    // The shell tool stops descending once it finds a package, so a data.plist deeper
    // inside a package is a resource, not another document.
    hits.iter()
        .filter(|(dir, _)| !(0..dir.len()).any(|n| hits.contains_key(&dir[..n])))
        .map(|(&dir, &plist)| (dir, plist))
        .collect()
}

const NO_DOCUMENT: &str = "No Hype package containing data.plist was found in the archive.";

fn single_package(entries: &Entries) -> Result<(&[String], &Entry), String> {
    let candidates = packages(entries);
    match candidates.len() {
        0 => Err(NO_DOCUMENT.into()),
        1 => Ok(candidates.into_iter().next().unwrap()),
        _ => Err("More than one possible Hype document was found. Extract this archive manually to choose the correct document.".into()),
    }
}

fn zip_stamp(dos_datetime: u32) -> zip::DateTime {
    zip::DateTime::try_from_msdos((dos_datetime >> 16) as u16, dos_datetime as u16)
        .unwrap_or_default()
}

fn build_err(err: zip::result::ZipError) -> String {
    format!("Could not build the recovered document: {err}")
}

/// dos_datetime: MS-DOS date in the high 16 bits, time in the low 16 bits.
pub fn recover(file_name: &str, data: &[u8], dos_datetime: u32) -> Result<Recovered, String> {
    let (mut archive, entries) = Archive::open(Cursor::new(Cow::Borrowed(data)))?;
    let (root, plist) = single_package(&entries)?;
    let top = format!("{}.hype", document_name(file_name));
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    write_package(
        &mut archive,
        &entries,
        root,
        plist,
        &top,
        zip_stamp(dos_datetime),
        &mut writer,
    )?;
    Ok(Recovered {
        file_name: format!("{top}.zip"),
        zip: writer.finish().map_err(build_err)?.into_inner(),
    })
}

fn write_package(
    archive: &mut Archive<impl Scratch>,
    entries: &Entries,
    root: &[String],
    plist: &Entry,
    top: &str,
    stamp: zip::DateTime,
    writer: &mut zip::ZipWriter<impl Write + Seek>,
) -> Result<(), String> {
    let inside = |path: &[String]| path.len() > root.len() && path.starts_with(root);
    // Links elsewhere in the archive (an alias next to the document) are ignored.
    if entries
        .range(root.to_vec()..)
        .take_while(|(path, _)| path.starts_with(root))
        .any(|(path, entry)| inside(path) && entry.kind == Kind::Other)
    {
        return Err("The Hype package contains a link or special file. Use manual recovery only if you trust the archive.".into());
    }
    // Validate structure before allocating or writing the package.
    if !root.is_empty()
        && (1..=root.len()).any(|n| {
            entries
                .get(&root[..n])
                .is_some_and(|entry| entry.kind != Kind::Dir)
        })
    {
        return Err(extract_err("a file and a folder share the same path"));
    }
    let mut plist_bytes = Vec::new();
    copy_bounded(&mut archive.reader(plist)?, &mut plist_bytes, PLIST_LIMIT)
        .map_err(|_| "Could not read data.plist. It may be damaged or larger than 64 MiB.")?;
    plist::Value::from_reader(Cursor::new(plist_bytes)).map_err(|_| {
        "The extracted data.plist is invalid. The original document may be damaged."
    })?;

    // Zip entry name -> the file, or None for a folder. Folders are listed on their
    // own so that empty ones survive; the map keeps the output order fixed.
    let mut output: BTreeMap<&[String], Option<&Entry>> = BTreeMap::new();
    output.insert(&[], None);
    for (path, entry) in entries
        .range(root.to_vec()..)
        .take_while(|(path, _)| path.starts_with(root))
        .filter(|(path, _)| inside(path))
    {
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

    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Stored)
        .last_modified_time(stamp);
    let mut remaining = UNPACKED_LIMIT;
    for (path, entry) in output {
        let name = format!("{top}/{}", path.join("/"));
        match entry {
            None => writer
                .add_directory(name.as_str(), options.unix_permissions(0o755))
                .map_err(build_err)?,
            Some(entry) => {
                if entry.len > remaining {
                    return Err(TOO_LARGE.into());
                }
                writer
                    .start_file(
                        name,
                        options.unix_permissions(if entry.exec { 0o755 } else { 0o644 }),
                    )
                    .map_err(build_err)?;
                let copied = copy_bounded(&mut archive.reader(entry)?, writer, entry.len)
                    .map_err(extract_err)?;
                if copied != entry.len {
                    return Err(extract_err("the archive is truncated"));
                }
                remaining -= copied;
            }
        }
    }
    Ok(())
}

/// The document name for a downloaded file: `My.hype (1).pkgf` -> `My`.
pub fn document_name(file_name: &str) -> String {
    let name = file_name.rsplit('/').next().unwrap_or_default();
    let base = match (name.to_ascii_lowercase().rfind(".hype"), name.rfind('.')) {
        (Some(hype), _) => &name[..hype],
        (None, Some(dot)) if dot > 0 => &name[..dot],
        _ => name,
    };
    let base = base.replace(
        |c: char| matches!(c, '/' | '\\' | ':') || c.is_control(),
        "_",
    );
    match base.trim() {
        "" => "Recovered".into(),
        base => base.into(),
    }
}
