use super::*;

const PLIST: &[u8] = b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict><key>k</key><string>v</string></dict></plist>\n";
const STAMP: u32 = (2026 - 1980) << 25 | 12 << 21 | 17 << 16 | 14 << 11 | 30 << 5 | 10;
const EXTRACT: &str =
    "Could not extract the archive (incomplete, damaged or not a supported archive): ";
const LINK: &str = "The Hype package contains a link or special file. Use manual recovery only if you trust the archive.";

enum E {
    File(String, Vec<u8>, u32),
    Dir(String),
    Sym(String),
    Hard(String),
    Raw(Vec<u8>, Vec<u8>), // a file whose name bytes bypass the tar crate's checks
}

fn f(path: &str, data: &[u8]) -> E {
    E::File(path.into(), data.into(), 0o644)
}

/// The files of the test package: relative path, content, mode in the archive.
fn files() -> Vec<(String, Vec<u8>, u32)> {
    vec![
        ("data.plist".into(), PLIST.into(), 0o644),
        ("Resources/styles.css".into(), b"css".into(), 0o644),
        ("Resources/.hidden".into(), b"hidden".into(), 0o600),
        ("Resources/run.sh".into(), b"#!/bin/sh\n".into(), 0o700),
        (
            "Resources/Bild \u{fc} \u{65e5}\u{672c}.png".into(),
            b"png".into(),
            0o644,
        ),
        (
            format!("Resources/{}.png", "L".repeat(150)),
            b"long".into(),
            0o644,
        ), // needs a tar long-name entry
        ("Thumbnails/1.jpg".into(), b"\xff\xd8binary\0".into(), 0o444),
    ]
}

/// Like mkpkg in Tests/run-tests.sh. `Thumbnails` has no folder entry of its own.
fn pkg(dir: &str) -> Vec<E> {
    let mut entries = vec![
        E::Dir(dir.into()),
        E::Dir(format!("{dir}/Resources")),
        E::Dir(format!("{dir}/Resources/emptydir")),
    ];
    entries.extend(
        files()
            .into_iter()
            .map(|(name, data, mode)| E::File(format!("{dir}/{name}"), data, mode)),
    );
    entries
}

/// Zip entry name -> content (None for a folder) and permission bits.
type Tree = BTreeMap<String, (Option<Vec<u8>>, u32)>;

fn expected(base: &str) -> Tree {
    let mut tree: Tree = ["", "Resources/", "Resources/emptydir/", "Thumbnails/"]
        .iter()
        .map(|dir| (format!("{base}.hype/{dir}"), (None, 0o755)))
        .collect();
    tree.extend(files().into_iter().map(|(name, data, mode)| {
        (
            format!("{base}.hype/{name}"),
            (Some(data), if mode & 0o111 != 0 { 0o755 } else { 0o644 }),
        )
    }));
    tree
}

fn tar_of(entries: &[E]) -> Vec<u8> {
    let mut builder = tar::Builder::new(Vec::new());
    for entry in entries {
        let mut header = tar::Header::new_gnu();
        header.set_size(0);
        header.set_mode(0o700);
        match entry {
            E::File(path, data, mode) => {
                header.set_size(data.len() as u64);
                header.set_mode(*mode);
                builder.append_data(&mut header, path, &data[..]).unwrap();
            }
            E::Dir(path) => {
                header.set_entry_type(tar::EntryType::dir());
                builder
                    .append_data(&mut header, format!("{path}/"), &[][..])
                    .unwrap();
            }
            E::Sym(path) => {
                header.set_entry_type(tar::EntryType::symlink());
                builder
                    .append_link(&mut header, path, "data.plist")
                    .unwrap();
            }
            E::Hard(path) => {
                header.set_entry_type(tar::EntryType::hard_link());
                builder
                    .append_link(&mut header, path, "data.plist")
                    .unwrap();
            }
            E::Raw(name, data) => {
                header.as_old_mut().name[..name.len()].copy_from_slice(name);
                header.set_size(data.len() as u64);
                header.set_cksum();
                builder.append(&header, &data[..]).unwrap();
            }
        }
    }
    builder.into_inner().unwrap()
}

fn zip_of(entries: &[E]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for entry in entries {
        match entry {
            E::File(path, data, mode) => {
                writer
                    .start_file(path, options.unix_permissions(*mode))
                    .unwrap();
                writer.write_all(data).unwrap();
            }
            E::Dir(path) => writer.add_directory(path.as_str(), options).unwrap(),
            E::Sym(path) => writer.add_symlink(path, "data.plist", options).unwrap(),
            E::Hard(_) | E::Raw(..) => unreachable!("tar only"),
        }
    }
    writer.finish().unwrap().into_inner()
}

fn gz(data: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(data).unwrap();
    encoder.finish().unwrap()
}

/// Reads an output zip back. Every success case goes through here, so the checks
/// on names, method and timestamp hold for all of them.
fn unzip(zip: &[u8], stamp: zip::DateTime) -> Tree {
    let mut archive = zip::ZipArchive::new(Cursor::new(zip)).unwrap();
    let mut tree = Tree::new();
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).unwrap();
        let name = file.name().unwrap().into_owned();
        assert!(
            !name.starts_with('/') && !name.split('/').any(|c| c == ".."),
            "unsafe path {name}"
        );
        assert_eq!(file.compression(), zip::CompressionMethod::Stored, "{name}");
        assert_eq!(file.last_modified(), Some(stamp), "{name}");
        let mut data = Vec::new();
        file.read_to_end(&mut data).unwrap();
        let entry = (
            if file.is_dir() { None } else { Some(data) },
            file.unix_mode().unwrap() & 0o777,
        );
        assert!(
            tree.insert(name.clone(), entry).is_none(),
            "{name} is listed twice"
        );
    }
    tree
}

fn tree(file_name: &str, archive: &[u8]) -> Tree {
    unzip(
        &recover(file_name, archive, STAMP).unwrap().zip,
        zip::DateTime::try_from_msdos((STAMP >> 16) as u16, STAMP as u16).unwrap(),
    )
}

fn ok(file_name: &str, archive: &[u8], base: &str) {
    assert_eq!(
        recover(file_name, archive, STAMP).unwrap().file_name,
        format!("{base}.hype.zip")
    );
    let tree = tree(file_name, archive);
    assert!(tree
        .keys()
        .all(|name| name.starts_with(&format!("{base}.hype/"))));
    assert_eq!(tree, expected(base));
}

fn err(archive: &[u8]) -> String {
    recover("Doc.hype.pkgf", archive, STAMP)
        .err()
        .expect("recovery must fail")
}

#[test]
fn plain_tar_gzip_tar_and_zip() {
    let tar = tar_of(&pkg("Doc.hype"));
    ok("Plain.hype.pkgf", &tar, "Plain");
    ok("Gz.hype", &gz(&tar), "Gz");
    ok("Zip.hype.zip", &zip_of(&pkg("Doc.hype")), "Zip");
    // the content decides, not the name
    ok("Zip.hype.pkgf", &zip_of(&pkg("Doc.hype")), "Zip");
}

#[test]
fn wrapper_folders_and_odd_package_name() {
    ok("Wrap.hype.pkgf", &tar_of(&pkg("w/x/49588897")), "Wrap");
    ok("Wrap.hype.pkgf", &zip_of(&pkg("w/x/49588897")), "Wrap");
}

#[test]
fn package_at_the_archive_root_with_dot_and_absolute_names() {
    let archive = tar_of(&[
        E::Raw(b"./data.plist".to_vec(), PLIST.to_vec()),
        E::Raw(b"/Resources//a.txt".to_vec(), b"a".to_vec()),
    ]);
    let names: Vec<String> = tree("Root.hype.pkgf", &archive).into_keys().collect();
    assert_eq!(
        names,
        [
            "Root.hype/",
            "Root.hype/Resources/",
            "Root.hype/Resources/a.txt",
            "Root.hype/data.plist"
        ]
    );
}

#[test]
fn apple_double_and_macosx_are_dropped() {
    for build in [tar_of, zip_of] {
        let mut entries = pkg("Doc.hype");
        entries.push(f(
            "Doc.hype/Resources/._styles.css",
            b"\x00\x05\x16\x07\x00\x02\x00\x00Mac OS X",
        ));
        entries.push(f("Doc.hype/Resources/._notes", b"not AppleDouble"));
        entries.push(f("__MACOSX/Doc.hype/data.plist", PLIST)); // would be a second package
        entries.push(f("__MACOSX/Doc.hype/._data.plist", b"x"));
        let mut want = expected("Doc");
        want.insert(
            "Doc.hype/Resources/._notes".into(),
            (Some(b"not AppleDouble".to_vec()), 0o644),
        );
        assert_eq!(tree("Doc.hype.pkgf", &build(&entries)), want);
    }
}

#[test]
fn two_packages_are_rejected_but_a_nested_one_is_a_resource() {
    let mut two = pkg("A.hype");
    two.extend(pkg("B.hype"));
    assert_eq!(
        err(&tar_of(&two)),
        "More than one possible Hype document was found. Extract this archive manually to choose the correct document."
    );
    let mut nested = pkg("Doc.hype");
    nested.push(f("Doc.hype/Resources/inner/data.plist", b"not checked"));
    assert!(
        tree("Doc.hype.pkgf", &tar_of(&nested)).contains_key("Doc.hype/Resources/inner/data.plist")
    );
}

#[test]
fn links_inside_the_package_are_rejected_and_outside_ignored() {
    let with = |extra: E| {
        let mut entries = pkg("Doc.hype");
        entries.push(extra);
        entries
    };
    assert_eq!(err(&tar_of(&with(E::Sym("Doc.hype/link".into())))), LINK);
    assert_eq!(err(&tar_of(&with(E::Hard("Doc.hype/hard".into())))), LINK);
    assert_eq!(err(&zip_of(&with(E::Sym("Doc.hype/link".into())))), LINK);
    ok(
        "Doc.hype.pkgf",
        &tar_of(&with(E::Sym("Alias".into()))),
        "Doc",
    );
    ok(
        "Doc.hype.pkgf",
        &zip_of(&with(E::Sym("Alias".into()))),
        "Doc",
    );
}

#[test]
fn data_plist_is_required_and_checked() {
    let with_plist =
        |name: &str, data: &[u8]| tar_of(&[f(name, data), f("Doc.hype/Resources/a.txt", b"a")]);
    assert_eq!(
        err(&with_plist("Doc.hype/other.plist", PLIST)),
        "No Hype package containing data.plist was found in the archive."
    );
    assert_eq!(
        err(&with_plist("Doc.hype/data.plist", b"not a plist")),
        "The extracted data.plist is invalid. The original document may be damaged."
    );
    assert!(err(&with_plist(
        "Doc.hype/data.plist",
        &PLIST[..PLIST.len() - 20]
    ))
    .contains("data.plist is invalid"));
    let mut binary = Vec::new();
    plist::Value::String("v".into())
        .to_writer_binary(&mut binary)
        .unwrap();
    assert!(binary.starts_with(b"bplist00"));
    assert!(recover(
        "Doc.hype",
        &with_plist("Doc.hype/data.plist", &binary),
        STAMP
    )
    .is_ok());
    assert!(recover("Doc.hype", &with_plist("Doc.hype/data.plist", PLIST), STAMP).is_ok());
    // the shell tool matches the name without regard to case
    assert!(recover("Doc.hype", &with_plist("Doc.hype/Data.PLIST", PLIST), STAMP).is_ok());
}

#[test]
fn damaged_input() {
    let mut entries = pkg("Doc.hype");
    entries.push(f("Doc.hype/Resources/big.bin", &[7; 100_000]));
    let tar = tar_of(&entries);
    let tgz = gz(&tar);
    assert_eq!(
        err(&tgz[..tgz.len() / 2]),
        "This gzip archive is incomplete or damaged. Try downloading it again."
    );
    // cut in the middle of big.bin
    assert_eq!(
        err(&tar[..tar.len() - 50_000]),
        format!("{EXTRACT}the archive is truncated")
    );
    assert!(err(&gz(&tar[..tar.len() - 50_000])).starts_with(EXTRACT));
    assert!(err(b"hello, I am not an archive\n").starts_with(EXTRACT));
    assert!(err(&[b'x'; 2000]).starts_with(EXTRACT));
    let zip = zip_of(&entries);
    assert!(err(&zip[..zip.len() / 2]).starts_with(EXTRACT));
    assert_eq!(
        err(b""),
        "This file is empty. Download it again from your cloud service."
    );
}

#[test]
fn unsafe_and_unreadable_names_fail() {
    let with = |extra: E| {
        let mut entries = pkg("Doc.hype");
        entries.push(extra);
        entries
    };
    let dotdot = "the path \"Doc.hype/../../evil.txt\" contains \"..\"";
    assert_eq!(
        err(&tar_of(&with(E::Raw(
            b"Doc.hype/../../evil.txt".to_vec(),
            b"evil".to_vec()
        )))),
        format!("{EXTRACT}{dotdot}")
    );
    assert_eq!(
        err(&zip_of(&with(f("Doc.hype/../../evil.txt", b"evil")))),
        format!("{EXTRACT}{dotdot}")
    );
    assert_eq!(
        err(&tar_of(&with(E::Raw(
            b"Doc.hype/\xff.txt".to_vec(),
            b"x".to_vec()
        )))),
        format!("{EXTRACT}a file name is not valid UTF-8")
    );
}

#[test]
fn the_last_of_two_entries_with_one_path_wins() {
    let archive = tar_of(&[
        f("Doc.hype/data.plist", PLIST),
        f("Doc.hype/a.txt", b"old"),
        f("Doc.hype/./a.txt", b"new"),
    ]);
    assert_eq!(
        tree("Doc.hype.pkgf", &archive)["Doc.hype/a.txt"]
            .0
            .as_deref(),
        Some(&b"new"[..])
    );
}

#[test]
fn conflicting_package_paths_are_rejected() {
    let entries = [
        f("Doc.hype/data.plist", PLIST),
        f("Doc.hype/Resources", b"file"),
        f("Doc.hype/Resources/style.css", b"css"),
    ];
    for archive in [tar_of(&entries), zip_of(&entries)] {
        assert_eq!(
            err(&archive),
            format!("{EXTRACT}a file and a folder share the same path")
        );
    }
}

#[test]
fn copying_respects_the_remaining_budget() {
    let mut output = Vec::new();
    let error =
        copy_bounded(&mut Cursor::new(PLIST), &mut output, PLIST.len() as u64 - 1).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::FileTooLarge);
    assert_eq!(output, &PLIST[..PLIST.len() - 1]);
}

#[test]
fn permissions() {
    for archive in [tar_of(&pkg("Doc.hype")), zip_of(&pkg("Doc.hype"))] {
        let tree = tree("Doc.hype.pkgf", &archive);
        assert_eq!(tree["Doc.hype/Resources/run.sh"].1, 0o755); // 0700 in the archive
        assert_eq!(tree["Doc.hype/Resources/styles.css"].1, 0o644);
        assert_eq!(tree["Doc.hype/Resources/.hidden"].1, 0o644); // 0600 in the archive
        assert_eq!(tree["Doc.hype/Thumbnails/1.jpg"].1, 0o644); // 0444 in the archive
        assert!(tree
            .iter()
            .filter(|(name, _)| name.ends_with('/'))
            .all(|(_, (data, mode))| data.is_none() && *mode == 0o755));
    }
}

#[test]
fn an_invalid_timestamp_falls_back_to_the_default() {
    let recovered = recover("Doc.hype.pkgf", &tar_of(&pkg("Doc.hype")), 0).unwrap();
    assert_eq!(
        unzip(&recovered.zip, zip::DateTime::default()),
        expected("Doc")
    );
}

#[test]
fn document_names() {
    for (file_name, base) in [
        ("My.hype.pkgf", "My"),
        ("My.hype (1).pkgf", "My"),
        ("My.hype-1.pkgf", "My"),
        ("My.HYPE.PKGF", "My"),
        ("My.hype", "My"),
        ("My.hype.tar.gz", "My"),
        ("multi.dot.name.v1.2.hype.pkgf", "multi.dot.name.v1.2"),
        ("Doc.zip", "Doc"),
        (".hype", "Recovered"),
        ("Ü ärger 日本.hype.pkgf", "Ü ärger 日本"),
        ("/Users/me/Downloads/My.hype.pkgf", "My"),
        ("a\\b\tc.hype.pkgf", "a_b_c"),
        (".hidden", ".hidden"),
        ("  .pkgf", "Recovered"),
        ("", "Recovered"),
    ] {
        assert_eq!(document_name(file_name), base, "{file_name:?}");
    }
}

#[test]
fn batch_accepts_multiple_package_archives_and_reports_damaged_members() {
    use crate::batch::{Batch, Notice};

    let tar = tar_of(&pkg("Cloud wrapper"));
    let gzip = gz(&tar);
    let mut entries = vec![
        f("Downloads/First/Résumé.hype.pkgf", &tar),
        f("Downloads/Second/Re\u{301}sume\u{301}.hype.tgz", &gzip),
        f("Downloads/Damaged.hype", b"not a document"),
        f("Downloads/notes.txt", b"unrelated file"),
    ];
    entries.extend(pkg("Downloads/Third.hype"));
    entries.push(f("Downloads/Third.hype/Resources/archive.zip", &tar));
    let collection = zip_of(&entries);
    let mut batch = Batch::new(STAMP).unwrap();
    let mut recovered = 0;
    let mut errors = Vec::new();
    batch
        .add(
            "Downloads.zip",
            Cursor::new(Cow::Borrowed(collection.as_slice())),
            |notice| match notice {
                Notice::Recovered => recovered += 1,
                Notice::Failed { path, reason } => {
                    errors.push((path.to_owned(), reason.to_owned()))
                }
            },
        )
        .unwrap();
    assert_eq!(recovered, 3);
    assert_eq!(errors.len(), 1);
    assert!(errors[0].0.ends_with("Damaged.hype"));
    let (name, output) = batch.finish().unwrap().unwrap();
    assert_eq!(name, "Recovered Hype Documents.zip");
    let tree = unzip(output.get_ref(), zip_stamp(STAMP));
    assert!(tree.contains_key("Résumé.hype/data.plist"));
    assert!(tree.contains_key("Re\u{301}sume\u{301} (Recovered 2).hype/data.plist"));
    assert_eq!(
        tree["Third.hype/Resources/archive.zip"].0.as_deref(),
        Some(tar.as_slice())
    );
    assert_eq!(tree["Third.hype/Resources/run.sh"].1, 0o755);
}

#[test]
fn a_broken_package_cannot_leave_partial_files_in_the_batch() {
    use crate::batch::{Batch, Notice};

    let mut broken = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    broken.start_file("Bad.hype/data.plist", options).unwrap();
    broken.write_all(PLIST).unwrap();
    broken
        .start_file("Bad.hype/Resources/first.css", options)
        .unwrap();
    broken.write_all(b"first file").unwrap();
    broken
        .start_file("Bad.hype/Resources/second.css", options)
        .unwrap();
    broken.write_all(b"unique payload").unwrap();
    let mut unfit = broken.finish().unwrap().into_inner();
    let offset = unfit
        .windows(b"unique payload".len())
        .position(|bytes| bytes == b"unique payload")
        .unwrap();
    unfit[offset] = b'U'; // Simulate transport damage to a resource after the ZIP was built.
    let good = tar_of(&pkg("Cloud wrapper"));
    let mut batch = Batch::new(STAMP).unwrap();
    batch
        .add(
            "Bad.hype.zip",
            Cursor::new(Cow::Borrowed(unfit.as_slice())),
            |notice| {
                assert!(
                    matches!(notice, Notice::Failed { reason, .. } if reason.starts_with(EXTRACT))
                );
            },
        )
        .unwrap();
    batch
        .add(
            "Good.hype.pkgf",
            Cursor::new(Cow::Borrowed(good.as_slice())),
            |notice| {
                assert!(matches!(notice, Notice::Recovered));
            },
        )
        .unwrap();
    let (name, output) = batch.finish().unwrap().unwrap();
    assert_eq!(name, "Good.hype.zip");
    assert_eq!(unzip(output.get_ref(), zip_stamp(STAMP)), expected("Good"));
}
