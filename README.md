# Hype File Recovery 1.2

Fix Tumult Hype documents that a cloud service turned into a single file.

> Unofficial. Not made by Tumult or Microsoft.

## What is wrong with my file?

A Hype document is really a folder. When you store it in OneDrive, Google Drive or a similar service and download it again, you may get one single file instead, for example:

- `MyProject.hype.pkgf`
- `MyProject.hype` (that Hype will not open)

This little app turns that file back into a normal Hype document. Your downloaded file is never changed or deleted.

## Download

Get the latest `Hype File Recovery <version>.zip` from the [Releases page](https://github.com/themorgantown/hype-cloud-document-recovery/releases).

## Set up (one time, about a minute)

1. Unzip **Hype File Recovery 1.2.zip** (double-click it).
2. Double-click **Install Hype File Recovery.command**.
   macOS will probably say it cannot check the file. That is normal for free tools that are not sold through Apple. Click **Done**, then:
   - open **System Settings > Privacy & Security**,
   - scroll down and click **Open Anyway** next to the installer,
   - confirm.

   Stuck? See [If the installer will not open](#if-the-installer-will-not-open).
3. A Finder window opens showing **Hype File Recovery** in your Applications folder. Drag it to your Dock so it is easy to find.

## Recover a document

1. Download the broken file from your cloud service to your **Downloads** folder.
2. Drag the file onto the **Hype File Recovery** icon (or double-click the app and pick the file).
3. Click **Open Documents**. Your document opens in Hype.

The recovered document is saved next to the file you dropped, with the same name, for example `MyProject.hype`. If that name is taken, it is called `MyProject (Recovered).hype` instead. Nothing is ever overwritten.

You can drop several files at once.

## Tips

- Work in Downloads, not inside your OneDrive or Google Drive folder.
- Keep the downloaded file until you have checked the recovered document.
- To update the app: drag the old app to the Trash, then run the new installer.
- To remove the app: drag it to the Trash.

---

## More details

You do not need to read this section to use the app.

### If the installer will not open

Files downloaded with a browser are "quarantined", so macOS blocks a double-click on the installer ("Apple could not verify ..."). Do not use `sudo` and do not turn Gatekeeper off. Either of these works:

- **System Settings > Privacy & Security > Open Anyway** (shown for a short time after you tried to open it). On macOS 15 and later the older Control-click > Open shortcut no longer works for this.
- **Terminal:** type `/bin/bash` followed by a space, drag the installer file into the Terminal window, then press Return.

The installer and the `Source` folder are plain text if you want to read them first. The installer only writes into `~/Applications`. It builds the app on your Mac and signs it locally (ad-hoc), so it is not Apple-notarized. Because the app is built on your Mac rather than downloaded, macOS should not ask again. If a security prompt does appear, read it rather than disabling Gatekeeper. If the app already exists, the installer stops and changes nothing.

### Files it accepts

| Name | Notes |
| --- | --- |
| `.hype.pkgf`, `.hype.tar.gz`, `.hype.tgz`, `.hype.tar`, `.hype.zip` | Any of these |
| `.hype` | Only when it is a single file (a download that lost its package folder). A real `.hype` document is a folder; if you drop one, the app tells you it is already a Hype document. |

The archive may be plain tar, gzip tar or zip; the format is detected from the content, not the name.

### Never deletes your files

The tool does not delete, move or overwrite your archives, your existing `.hype` documents, an installed app or an earlier release zip. The only things it ever removes are its own temporary folders (`.hype-recovery.*`, `.hype-install.*`) that it created in the same run, after checking their location and name, and a half-copied output folder it created in that run after a failed copy. No upload or network access is used.

### Using it from Terminal (no app needed)

Type `/bin/bash` followed by a space in Terminal. Drag `Source/recover-hype.sh` into the window, type a space, then drag the downloaded archive into the window. Press Return. On success the script prints the recovered path (without a newline).

### How it works

Extracts the archive with the macOS `tar` utility into a private temporary folder next to it, finds a single package by its internal `data.plist` (whatever its original name or wrapper folders), checks the plist syntax, and copies the package to a unique `.hype` path using `ditto`. Recovered packages get normal permissions (folders 755, files 644). Temporary files are removed on normal completion, handled errors, and Ctrl-C or termination.

### Limitations and test status

**Tested** on macOS 27.2.1 (Apple silicon) with Tumult Hype 4 installed, using `Tests/run-tests.sh` from the project (not part of the download). The tests cover:

- plain tar, gzip tar and zip input; a real cloud download (a plain tar named `.hype`); wrapper folders; AppleDouble and `__MACOSX` entries;
- damaged, truncated, empty and non-archive input; links and special files; path traversal; name collisions;
- unchanged input files; no leftover temporary folders after success, failure, Ctrl-C and termination; file permissions;
- foreign-character and odd names (German, French, Japanese, Chinese, Korean, Russian, Arabic, emoji, quotes, `$`, backtick, newline, leading dash, long names, the C locale);
- the same call the app makes; the installer; and the release zip.

The recovered copy of the real download was opened in Tumult Hype 4 and its document window appeared.

**Not tested:** a genuine OneDrive or Google Drive `.pkgf` file (none was available; only a `.hype`-named download of the same kind); macOS versions other than 27.2.1; Intel Macs; non-APFS volumes; clicking through the app's own windows (drag and drop, file picker, buttons); the Gatekeeper prompts described above (they follow Apple's documented behavior; only the quarantine flag and `spctl --assess`, which reports the ad-hoc signed app as "rejected", were checked); and checking inside Hype that every resource of a recovered document displays correctly.

**Known limits:**

- The plist check is not a Hype schema check, nor proof that all resources survived. The tool cannot restore files missing from the archive.
- Archives with more than one document, malformed archives, and packages containing links or special files are rejected. Links elsewhere in the archive are ignored.
- Large archives need free space for both a temporary extraction and the recovered document.
- A forced kill (`kill -9`) may leave a temporary folder; the original archive stays unchanged.
- Non-ASCII file names: macOS `tar` stores names inside the package in decomposed form (for example "u-umlaut" in a resource name becomes u plus a combining accent). macOS treats both spellings as the same file name, and reading the recovered file by its original spelling works (tested), so the document should be unaffected, but this was not verified inside Hype. Zip archives keep the original spelling. The document's own name comes from the archive's file name and is kept exactly.
- macOS only. Uses built-in `bash`, `tar`, `plutil`, `ditto`, `osacompile` and `codesign`; nothing else needs to be installed.

### Files in this download

| File | Purpose |
| --- | --- |
| `Install Hype File Recovery.command` | Builds and installs the app |
| `Source/Hype File Recovery.applescript` | The app's windows and drag and drop |
| `Source/recover-hype.sh` | The recovery itself |
| `CHANGES.txt` | What changed between versions |

Developers: see `BUILDING.md` in the [project repository](https://github.com/themorgantown/hype-cloud-document-recovery).

### References

- https://forums.tumult.com/t/mac-os-golden-gate/25569/4
- https://forums.tumult.com/t/speicherung-von-hype-dateien-auf-einem-microsoft-onedrive/23519
- https://forums.tumult.com/t/reverse-engineer-a-hype-document/14823/2
- https://developer.apple.com/library/archive/documentation/LanguagesUtilities/Conceptual/MacAutomationScriptingGuide/ProcessDroppedFilesandFolders.html

---

## For maintainers: branches and releases

This repository has one long-lived branch, `main`. Releases are Git tags on `main` (`v<version>`, for example `v1.3`); there are no release branches. Build and test steps are in `BUILDING.md`.

### Cut a release

1. Bump the version everywhere listed in `BUILDING.md`, run `Tests/run-tests.sh`, and merge to `main`.
2. Tag the merge commit on `main` and push the tag:

   ```sh
   git tag -a v1.3 -m "Hype File Recovery 1.3"
   git push origin v1.3
   ```

3. The **Release** GitHub Actions workflow (`.github/workflows/release.yml`) builds `Hype File Recovery 1.3.zip` with `make-release.sh` and publishes it as a GitHub release for that tag, with `CHANGES.txt` as the notes. It fails if the tag does not match the version in `make-release.sh`.

### One-time cleanup: move from release branches to tags

Earlier versions lived on `release/v1.1` and `release/v1.2`. To finish the move to `main` plus tags:

- [ ] Confirm `main` holds everything from `release/v1.1` and `release/v1.2` (`git log main..origin/release/v1.2` prints nothing).
- [ ] Tag the existing releases on `main` if they have no tag yet (`v1.1`, `v1.2`).
- [ ] Set the GitHub default branch to `main` (Settings > General > Default branch).
- [ ] Retarget open pull requests that point at a release branch to `main`.
- [ ] Delete the remote release branches:

  ```sh
  git push origin --delete release/v1.1
  git push origin --delete release/v1.2
  ```

- [ ] Tell contributors to branch from `main`.

**Rollback:** a deleted branch can be recreated from its last commit or tag, for example `git push origin v1.2:refs/heads/release/v1.2`. Avoid bringing release branches back once the policy is in place.
