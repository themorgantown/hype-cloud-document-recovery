# Building and releasing Hype File Recovery

End users: read `README.md` (it ships inside the release zip). This file is for developers.

## Requirements

macOS only. Built-in tools only: `bash` 3.2, `tar` (bsdtar), `ditto`, `plutil`, `osacompile`, `codesign`, `shasum`, `xattr`. Nothing to install. `gh` is needed only to publish a release.

## Layout

```
Install Hype File Recovery.command   builds and installs the droplet app into ~/Applications
Source/recover-hype.sh               core recovery logic (the app calls it per file)
Source/Hype File Recovery.applescript  droplet / file picker (compiled by osacompile)
Tests/run-tests.sh                   test suite (not shipped)
make-release.sh                      builds dist/Hype File Recovery <version>.zip
README.md, CHANGES.txt               end-user docs (shipped)
.github/workflows/release.yml        builds and publishes the release when a v* tag is pushed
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

Writes `dist/Hype File Recovery <version>.zip` (README.md, CHANGES.txt, the installer with its executable bit, `Source/`). It writes only inside `dist/`, refuses to overwrite an existing zip, and refuses to run if a shipped file does not carry the version. `dist/` is git-ignored.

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
- `README.md` title line
- `CHANGES.txt` (new section at the top)

Then run `Tests/run-tests.sh` and `./make-release.sh`.

## Publish a GitHub release

This repository uses a single `main` branch and tags releases from `main` (`v<version>`). Do not create release branches.

1. Commit the version bump and merge it into `main`.
2. Tag that commit on `main` and push the tag:

```
git tag -a v<version> -m "Hype File Recovery <version>"
git push origin v<version>
```

Pushing the tag runs `.github/workflows/release.yml` on a macOS runner. It checks that the tag matches `version=` in `make-release.sh`, runs `./make-release.sh`, and creates the GitHub release with the zip attached and `CHANGES.txt` as notes. Do not also run `gh release create` by hand; the workflow would then fail because the release already exists.

The zip is the release asset; the README links users to the Releases page.
