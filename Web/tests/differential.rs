//! Compares the web recovery with the reference tool, Source/recover-hype.sh, on
//! archives made by the macOS tools. Everything happens inside one new directory
//! under the temp directory; nothing outside it is touched.
#![cfg(target_os = "macos")]

use hype_file_recovery_web::recover;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

const PLIST: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict><key>k</key><string>v</string></dict></plist>\n";

/// The test's own directory. Dropping it removes that directory and nothing else.
struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let name = self
            .0
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let ours = self.0.parent() == Some(&env::temp_dir()) && name.starts_with("hype-web-diff.");
        if ours && fs::symlink_metadata(&self.0).is_ok_and(|meta| meta.is_dir()) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

fn run(command: &mut Command) -> String {
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "{command:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

/// Every path below `root`, relative to it. Links are listed, not followed.
fn list(root: &Path, dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        found.push(path.strip_prefix(root).unwrap().to_path_buf());
        if fs::symlink_metadata(&path).unwrap().is_dir() {
            list(root, &path, found);
        }
    }
}

/// Same number of entries, and every path of `a` is in `b` with the same kind, bytes
/// and permission bits. Paths are looked up in `b`, not compared as strings: macOS
/// tar may rewrite NFC names as NFD, and the file system ignores that difference.
fn same_tree(a: &Path, b: &Path) {
    let (mut in_a, mut in_b) = (Vec::new(), Vec::new());
    list(a, a, &mut in_a);
    list(b, b, &mut in_b);
    assert_eq!(
        in_a.len(),
        in_b.len(),
        "entry count: {in_a:?} against {in_b:?}"
    );
    for rel in &in_a {
        let meta_a = fs::symlink_metadata(a.join(rel)).unwrap();
        let meta_b = fs::symlink_metadata(b.join(rel))
            .unwrap_or_else(|_| panic!("{rel:?} is missing in the web output"));
        assert_eq!(meta_a.file_type(), meta_b.file_type(), "kind of {rel:?}");
        assert_eq!(
            meta_a.permissions().mode() & 0o7777,
            meta_b.permissions().mode() & 0o7777,
            "permissions of {rel:?}"
        );
        if meta_a.is_file() {
            assert!(
                fs::read(a.join(rel)).unwrap() == fs::read(b.join(rel)).unwrap(),
                "content of {rel:?}"
            );
        }
    }
    println!(
        "same tree, {} entries: {}",
        in_a.len(),
        a.file_name().unwrap().to_string_lossy()
    );
}

/// A: the shell tool's output for `archive`. B: recover() on the same bytes, unzipped by ditto.
fn compare(archive: &Path) {
    let name = archive.file_name().unwrap().to_str().unwrap();
    let helper = Path::new(env!("CARGO_MANIFEST_DIR")).join("../Source/recover-hype.sh");
    let a = PathBuf::from(run(Command::new("/bin/bash").arg(helper).arg(archive)));

    let recovered = recover(
        name,
        &fs::read(archive).unwrap(),
        (2026 - 1980) << 25 | 12 << 21 | 17 << 16,
    )
    .unwrap();
    let web = archive.parent().unwrap().join("web");
    fs::create_dir(&web).unwrap();
    let zip = web.join(&recovered.file_name);
    fs::write(&zip, &recovered.zip).unwrap();
    run(Command::new("/usr/bin/ditto")
        .arg("-x")
        .arg("-k")
        .arg(&zip)
        .arg(web.join("out")));
    let b = web
        .join("out")
        .join(recovered.file_name.strip_suffix(".zip").unwrap());

    same_tree(&a, &b);
}

#[test]
fn web_recovery_matches_the_shell_tool() {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .subsec_nanos();
    let temp = Temp(env::temp_dir().join(format!("hype-web-diff.{}.{nanos}", std::process::id())));
    fs::create_dir(&temp.0).unwrap();
    // Each archive gets its own download folder, because the shell tool writes next to its input.
    let download = |case: &str, file: &str| {
        fs::create_dir(temp.0.join(case)).unwrap();
        temp.0.join(case).join(file)
    };

    // Like mkpkg in Tests/run-tests.sh, plus a non-ASCII name and an executable file.
    let src = temp.0.join("src");
    let doc = src.join("Doc.hype");
    fs::create_dir_all(doc.join("Resources/emptydir")).unwrap();
    fs::create_dir(doc.join("Thumbnails")).unwrap();
    fs::write(doc.join("data.plist"), PLIST).unwrap();
    fs::write(doc.join("Resources/styles.css"), "css").unwrap();
    fs::write(doc.join("Thumbnails/1.jpg"), b"\xff\xd8binary\0").unwrap();
    fs::write(doc.join("Resources/.hidden"), "hidden").unwrap();
    fs::write(
        doc.join("Resources/Bild \u{fc} \u{65e5}\u{672c}.png"),
        "png",
    )
    .unwrap();
    fs::write(doc.join("Resources/run.sh"), "#!/bin/sh\n").unwrap();
    fs::set_permissions(
        doc.join("Resources/run.sh"),
        fs::Permissions::from_mode(0o755),
    )
    .unwrap();

    let plain = download("plain", "Plain.hype.pkgf");
    run(Command::new("/usr/bin/tar")
        .env("COPYFILE_DISABLE", "1")
        .arg("-cf")
        .arg(&plain)
        .arg("-C")
        .arg(&src)
        .arg("Doc.hype"));
    compare(&plain);

    let gzip = download("gzip", "Gz.hype.pkgf");
    run(Command::new("/usr/bin/tar")
        .env("COPYFILE_DISABLE", "1")
        .arg("-czf")
        .arg(&gzip)
        .arg("-C")
        .arg(&src)
        .arg("Doc.hype"));
    compare(&gzip);

    // zip stores UTF-8 names without the UTF-8 flag: the real test of the zip name rule
    let zip = download("zip", "Zip.hype.zip");
    run(Command::new("/usr/bin/zip")
        .current_dir(&src)
        .arg("-qry")
        .arg(&zip)
        .arg("Doc.hype"));
    compare(&zip);

    // An extended attribute makes macOS tar add a `._styles.css` AppleDouble entry.
    run(Command::new("/usr/bin/xattr")
        .args(["-w", "com.example.test", "v"])
        .arg(doc.join("Resources/styles.css")));
    let apple_double = download("appledouble", "Ad.hype.pkgf");
    run(Command::new("/usr/bin/tar")
        .env_remove("COPYFILE_DISABLE")
        .arg("-cf")
        .arg(&apple_double)
        .arg("-C")
        .arg(&src)
        .arg("Doc.hype"));
    let bytes = fs::read(&apple_double).unwrap();
    assert!(
        bytes.windows(12).any(|w| w == b"._styles.css"),
        "the archive has no AppleDouble entry"
    );
    compare(&apple_double);

    // A real cloud download, if one is given. It is copied, never processed in place.
    match env::var_os("HYPE_REAL_SAMPLE")
        .map(PathBuf::from)
        .filter(|path| path.is_file())
    {
        Some(sample) => {
            let copy = download("real", "Real.hype");
            fs::copy(&sample, &copy).unwrap();
            compare(&copy);
        }
        None => println!(
            "note: HYPE_REAL_SAMPLE does not name a file, the real sample comparison was skipped"
        ),
    }
}
