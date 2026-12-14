# Building and releasing Hype File Recovery

End users: read `README.txt` (it ships inside the release zip). This file is for developers.

## Requirements

macOS only. Built-in tools only: `bash` 3.2, `tar` (bsdtar), `ditto`, `plutil`, `osacompile`, `codesign`, `shasum`, `xattr`. Nothing to install. `gh` is needed only to publish a release.

## Layout

```
Install Hype File Recovery.command   builds and installs the droplet app into ~/Applications
Source/recover-hype.sh               core recovery logic (the app calls it per file)
Source/Hype File Recovery.applescript  droplet / file picker (compiled by osacompile)
Tests/run-tests.sh                   test suite (not shipped)
make-release.sh                      builds dist/Hype File Recovery <version>.zip
README.txt, CHANGES.txt              end-user docs (shipped)
BUILDING.md                          this file (not shipped)
```

## Run the tests

```
Tests/run-tests.sh
```

Works inside its own `mktemp` directory only. Prints pass/fail counts and exits non-zero on any failure. One test uses a real cloud download if `~/Downloads/HypeFiles/300x600_VideoRX_Halfpage 3.hype` exists, otherwise it is skipped with a note. Takes under a minute and about 1 GB of temporary disk.

## Build the release zip

```
./make-release.sh
```

Writes `dist/Hype File Recovery <version>.zip` (README.txt, CHANGES.txt, the installer with its executable bit, `Source/`). It writes only inside `dist/`, refuses to overwrite an existing zip, and refuses to run if a shipped file does not carry the version. `dist/` is git-ignored.

## Build and install locally without the zip

```
bash "Install Hype File Recovery.command"
```

Builds into `~/Applications/Hype File Recovery.app` (ad-hoc signed). It refuses if the app already exists; move the old app to the Trash first. To try it without touching your real `~/Applications`: `HOME=/some/scratch/dir bash "Install Hype File Recovery.command"`.

## Version bump checklist

Change the version (currently 1.2) in all of these; `make-release.sh` checks them:

- `Source/recover-hype.sh` header comment
- `Source/Hype File Recovery.applescript` header comment
- `Install Hype File Recovery.command` header comment and `version=` (sets the app's `CFBundleShortVersionString` and `CFBundleVersion`)
- `make-release.sh` `version=` (also names the zip)
- `README.txt` title line
- `CHANGES.txt` (new section at the top)

Then run `Tests/run-tests.sh` and `./make-release.sh`.

## Publish a GitHub release

This repository uses a single `main` branch and tags releases from `main` (`v<version>`). Do not create separate release branches.

Instructions only; commands are not run by any script here:

1. Commit and push the version bump to `main` (or merge your PR into `main` first).
2. Create the tagged GitHub release from `main` and attach the zip:

```
gh release create v<version> "dist/Hype File Recovery <version>.zip" --target main --title "Hype File Recovery <version>" --notes-file CHANGES.txt
```

The zip is the release asset; the README tells users to download it from the Releases page.
