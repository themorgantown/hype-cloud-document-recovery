use super::*;
use std::collections::BTreeSet;
use unicode_normalization::UnicodeNormalization;
use zip::write::StreamWriter;

const BATCH_LIMIT: u64 = 4 * INPUT_LIMIT - 1024 * 1024;
const BATCH_ENTRY_LIMIT: usize = 100_000;
const DOCUMENT_LIMIT: usize = 10_000;

/// Folder discovery recognizes the archive extensions Hype users typically download.
/// Explicitly selected files are always tried by content.
fn archive_name(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let name = name.trim_end_matches(|c: char| c.is_ascii_digit() || matches!(c, ' ' | '(' | ')'));
    [".hype", ".pkgf", ".zip", ".tar", ".tar.gz", ".tgz"]
        .iter()
        .any(|suffix| name.ends_with(suffix))
}

pub(crate) enum Notice<'a> {
    Recovered,
    Failed { path: &'a str, reason: &'a str },
}

pub(crate) struct Batch<R: Scratch> {
    writer: zip::ZipWriter<StreamWriter<R::Writer>>,
    stamp: zip::DateTime,
    names: BTreeSet<String>,
    next_suffix: BTreeMap<String, usize>,
    first_name: String,
    bytes: u64,
    entries: usize,
    attempted: usize,
}

impl<R: Scratch> Batch<R> {
    pub(crate) fn new(dos_datetime: u32) -> Result<Self, String> {
        let writer = R::create().map_err(build_err_from_io)?;
        Ok(Self {
            writer: zip::ZipWriter::new_stream(writer),
            stamp: zip_stamp(dos_datetime),
            names: BTreeSet::new(),
            next_suffix: BTreeMap::new(),
            first_name: String::new(),
            bytes: 0,
            entries: 0,
            attempted: 0,
        })
    }

    pub(crate) fn add(
        &mut self,
        path: &str,
        input: R,
        mut notice: impl FnMut(Notice<'_>),
    ) -> Result<(), String> {
        if self.attempted >= DOCUMENT_LIMIT {
            notice(Notice::Failed {
                path,
                reason: "This batch has reached the 10,000 document limit.",
            });
            return Ok(());
        }
        let (mut archive, entries) = match Archive::open(input) {
            Ok(archive) => archive,
            Err(reason) => {
                self.attempted += 1;
                notice(Notice::Failed {
                    path,
                    reason: &reason,
                });
                return Ok(());
            }
        };
        if matches!(archive, Archive::Tar(_)) {
            match single_package(&entries) {
                Ok((root, plist)) => {
                    return self.add_package(
                        path,
                        path,
                        &mut archive,
                        &entries,
                        root,
                        plist,
                        &mut notice,
                    );
                }
                Err(reason) => {
                    self.attempted += 1;
                    notice(Notice::Failed {
                        path,
                        reason: &reason,
                    });
                    return Ok(());
                }
            }
        }

        let roots = packages(&entries);
        let nested =
            |entry: &[String]| (0..entry.len()).any(|depth| roots.contains_key(&entry[..depth]));
        // An archive inside a package is a project resource. Only look for downloads
        // outside package folders, and expand only one layer of container ZIP.
        let members = entries.iter().filter(|(member, entry)| {
            entry.kind == Kind::File
                && archive_name(member.last().unwrap())
                && !nested(member)
                && !member.last().unwrap().starts_with("._")
        });
        let mut members = members.peekable();
        if roots.is_empty() && members.peek().is_none() {
            self.attempted += 1;
            notice(Notice::Failed {
                path,
                reason: NO_DOCUMENT,
            });
            return Ok(());
        }

        let collection = roots.len() > 1 || members.peek().is_some();
        for (&root, &plist) in &roots {
            if self.attempted >= DOCUMENT_LIMIT {
                notice(Notice::Failed {
                    path,
                    reason: "Some documents were skipped at the 10,000 document limit.",
                });
                return Ok(());
            }
            let label = if root.is_empty() || !collection {
                path.to_owned()
            } else {
                format!("{path} / {}", root.join("/"))
            };
            let name = if collection && !root.is_empty() {
                let dirname = root.last().unwrap();
                if dirname.to_ascii_lowercase().ends_with(".hype") {
                    dirname.clone()
                } else {
                    format!("{dirname}.hype")
                }
            } else {
                path.to_owned()
            };
            self.add_package(
                &label,
                &name,
                &mut archive,
                &entries,
                root,
                plist,
                &mut notice,
            )?;
        }
        for (member, entry) in members {
            if self.attempted >= DOCUMENT_LIMIT {
                notice(Notice::Failed {
                    path,
                    reason: "Some documents were skipped at the 10,000 document limit.",
                });
                break;
            }
            let label = format!("{path} / {}", member.join("/"));
            let name = member.last().unwrap();
            let enclosed = (|| {
                if entry.len > INPUT_LIMIT {
                    return Err("The enclosed file exceeds the 1 GiB browser limit.".into());
                }
                let mut source = archive.reader(entry)?;
                let input = spool::<R>(
                    &mut source,
                    INPUT_LIMIT,
                    "The enclosed file exceeds the 1 GiB browser limit.",
                )?;
                Archive::open(input)
            })();
            match enclosed {
                Ok((mut archive, entries)) => match single_package(&entries) {
                    Ok((root, plist)) => self.add_package(
                        &label,
                        name,
                        &mut archive,
                        &entries,
                        root,
                        plist,
                        &mut notice,
                    )?,
                    Err(reason) => {
                        self.attempted += 1;
                        notice(Notice::Failed {
                            path: &label,
                            reason: &reason,
                        });
                    }
                },
                Err(reason) => {
                    self.attempted += 1;
                    notice(Notice::Failed {
                        path: &label,
                        reason: &reason,
                    });
                }
            }
        }
        Ok(())
    }

    fn add_package(
        &mut self,
        path: &str,
        name: &str,
        archive: &mut Archive<R>,
        entries: &Entries,
        root: &[String],
        plist: &Entry,
        notice: &mut impl FnMut(Notice<'_>),
    ) -> Result<(), String> {
        self.attempted += 1;
        let base = document_name(name);
        let top = self.available_name(&base);
        // Stage one package so a broken resource never leaves a partial document in
        // the batch. The browser stores these bytes outside Wasm linear memory.
        let staged = (|| {
            let mut staging = zip::ZipWriter::new_stream(R::create().map_err(build_err_from_io)?);
            write_package(
                archive,
                entries,
                root,
                plist,
                &top,
                self.stamp,
                &mut staging,
            )?;
            R::seal(staging.finish().map_err(build_err)?.into_inner()).map_err(build_err_from_io)
        })();
        let mut staged = match staged {
            Ok(staged) => staged,
            Err(reason) => {
                notice(Notice::Failed {
                    path,
                    reason: &reason,
                });
                return Ok(());
            }
        };
        let size = staged.seek(SeekFrom::End(0)).map_err(build_err_from_io)?;
        let mut staged = zip::ZipArchive::new(staged).map_err(build_err)?;
        if self.bytes + size > BATCH_LIMIT || self.entries + staged.len() > BATCH_ENTRY_LIMIT {
            notice(Notice::Failed {
                path,
                reason:
                    "This document would exceed the batch ZIP limit. Recover it in a smaller batch.",
            });
            return Ok(());
        }
        for index in 0..staged.len() {
            self.writer
                .raw_copy_file(staged.by_index(index).map_err(build_err)?)
                .map_err(build_err)?;
        }
        self.bytes += size;
        self.entries += staged.len();
        if self.names.is_empty() {
            self.first_name = top.clone();
        }
        self.names.insert(name_key(&top));
        notice(Notice::Recovered);
        Ok(())
    }

    fn available_name(&mut self, base: &str) -> String {
        let top = package_name(base, "");
        let key = name_key(&top);
        if !self.names.contains(&key) {
            return top;
        }
        let suffix = self.next_suffix.entry(key).or_insert(2);
        loop {
            let top = package_name(base, &format!(" (Recovered {suffix})"));
            *suffix += 1;
            if !self.names.contains(&name_key(&top)) {
                return top;
            }
        }
    }

    pub(crate) fn finish(self) -> Result<Option<(String, R)>, String> {
        if self.names.is_empty() {
            return Ok(None);
        }
        let name = if self.names.len() == 1 {
            format!("{}.zip", self.first_name)
        } else {
            "Recovered Hype Documents.zip".into()
        };
        let bytes = R::seal(self.writer.finish().map_err(build_err)?.into_inner())
            .map_err(build_err_from_io)?;
        Ok(Some((name, bytes)))
    }
}

fn build_err_from_io(err: io::Error) -> String {
    build_err(err.into())
}

fn name_key(name: &str) -> String {
    name.nfd().flat_map(char::to_lowercase).collect()
}

fn package_name(base: &str, suffix: &str) -> String {
    let end = base.floor_char_boundary(255 - suffix.len() - ".hype".len());
    format!("{}{suffix}.hype", &base[..end])
}
