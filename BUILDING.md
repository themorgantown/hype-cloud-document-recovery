# Building and releasing Hype File Recovery

End users: read `README.md` (it ships inside the release zip). This file is for developers.

## Requirements

The Mac installer and its tests use built-in macOS tools. The browser build requires stable Rust with the `wasm32-unknown-unknown` target. The generated HTML runs in a modern browser and can be opened from disk.

## Layout

```
Install Hype File Recovery.command   builds and installs the droplet app into ~/Applications
Source/recover-hype.sh               core recovery logic (the app calls it per file)
Source/Hype File Recovery.applescript  droplet / file picker (compiled by osacompile)
Tests/run-tests.sh                   test suite (not shipped)
make-release.sh                      builds dist/Hype File Recovery <version>.zip
make-web.sh                          builds dist/web/index.html
Web/                                 Rust recovery library, tests, and browser page template
README.md, CHANGES.txt               end-user docs (shipped)
.github/workflows/release.yml        builds and publishes the release when a v* tag is pushed
BUILDING.md                          this file (not shipped)
```

## Run the tests

```
Tests/run-tests.sh
```

The Mac suite works inside its own temporary directory and exits non-zero on failure. Set `HYPE_REAL_SAMPLE` to a real cloud download to include it. The suite also looks for `~/Downloads/HypeFiles/300x600_VideoRX_Halfpage 3.hype` by default.

```sh
cargo test --locked --manifest-path Web/Cargo.toml
```

The Rust suite checks recovery and ZIP output. On macOS it also compares recovered file trees with the shell tool. Set `HYPE_REAL_SAMPLE` to include the same real download in that comparison.

## Build the browser app

```sh
rustup target add wasm32-unknown-unknown
./make-web.sh
```

Open `dist/web/index.html` in your browser. The build embeds the WebAssembly, worker, and guide in one HTML file. The worker reads input and builds temporary data in chunks, using browser-managed blobs outside WebAssembly memory. To keep an earlier build, pass a different output directory to `make-web.sh`.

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

Change the version (currently 1.4) in these files. `make-release.sh` checks the shipped files against its version.

- `Source/recover-hype.sh` header comment
- `Source/Hype File Recovery.applescript` header comment
- `Install Hype File Recovery.command` header comment and `version=` (sets the app's `CFBundleShortVersionString` and `CFBundleVersion`)
- `make-release.sh` `version=` (also names the zip)
- `README.md` title line
- `CHANGES.txt` (new section at the top)

Run both test suites and both build scripts. The release workflow also runs them on pull requests.

## Publish a GitHub release

This repository uses a single `main` branch and tags releases from `main` (`v<version>`). Do not create release branches.

1. Commit the version bump and merge it into `main`.
2. Tag that commit on `main` and push the tag:

```
git tag -a v<version> -m "Hype File Recovery <version>"
git push origin v<version>
```

The workflow checks the tag against `make-release.sh`, runs both test suites, and builds the Mac ZIP and standalone `Hype-File-Recovery-Web-<version>.html`. It publishes both assets with `CHANGES.txt` as the release notes and deploys the same HTML to GitHub Pages.

The project’s Pages source is **GitHub Actions**. If the `github-pages` deployment environment restricts deployments, allow release tags matching `v*`.
