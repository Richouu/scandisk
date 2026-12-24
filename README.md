# ScanDisk

**English** · [Français](README.fr.md)

Disk usage analyzer for Linux and Windows, a free alternative to TreeSize. Priorities, in this order: accurate sizes, fast scans, low memory use, then the interface. The interface is in English and French (Settings › Language, which follows the system by default); the command line follows the system language, or `--lang en` / `--lang fr`.

Current version: **0.7.0** (what's new: `CHANGELOG.md`, or Settings › What's new in ScanDisk). License: GPL-3.0-or-later.

**See which folders take up the most space**

![ScanDisk window: the scanned folder's subfolders are sorted by size, with a ring chart showing each one's share.](docs/images/overview-en.png)

[Download](https://github.com/Richouu/scandisk/releases) · [Installation](#installation)

## Features

- Sidebar (screens, drives, recent scans) and a summary line with disk usage.
- Tree sorted by size (logical and allocated), ring chart by folder or by file type, size map.
- Largest files, breakdown by file type and by age, filters by name pattern, size and date.
- Duplicate finder that narrows down step by step: same size, then same start of file, then a `blake3` hash. Personal files are listed separately from program copies.
- PDF (A4) and self-contained HTML reports with the client, computer and session names, plus CSV and JSON exports, for a selection or a whole tree.
- Saved scans (`.scandisk`) and comparison of two scans to see what grew.
- Cleanup: what can free up space (temporary files, caches, Recycle Bin, Windows.old, restore points…). These are leads to check: deleting Windows.old or restore points removes the option to roll back. Follow the suggested action for each item. On this screen, ScanDisk only deletes files when you confirm that you want to empty the Recycle Bin. Reports start with these recommendations and their sizes.
- Programs (Windows): installed programs and the space they use, then their own uninstaller, started after you confirm. ScanDisk then shows the folders left behind and those with a similar name, without deleting anything. Microsoft Store apps are not listed.
- Migration: copy problems (paths too long, files too large for FAT32, names OneDrive refuses), estimated copy time, then checking the copy (`--verify-copy`).
- OneDrive "online-only" files counted separately, disk health (SMART) in the sidebar, "Scan with ScanDisk" ("Analyser avec ScanDisk" when installed in French) in the Explorer right-click menu (installed version), `smb://server/share` network shares.
- **New versions**: ScanDisk automatically checks GitHub at most once a day for new release announcements. You can turn this off in Settings › New versions.

### Accuracy rules

Two sizes per item (logical and allocated); hard links counted once; symbolic links, junctions and reparse points never followed by default; the scan stays on the same file system, including Btrfs subvolumes mounted under the scanned folder (`/proc`, `/sys`, `/dev`, `/run` and network mounts are always skipped); ScanDisk doesn't download online-only OneDrive files unless you enable downloads when comparing the contents of a copy; access errors counted without stopping the scan. Binary units by default (KiB, MiB, GiB, shown as Kio, Mio, Gio in the French interface), decimal units as an option. Measurements and technical choices are in [`docs/DECISIONS.md`](docs/DECISIONS.md) (in French).

A saved scan is for viewing and comparing, not for acting on: moving items to the Recycle Bin is refused from an opened scan, and only files of a disk scanned live can be moved there. A reloaded scan is capped (8 million items, 1 GiB), and the error is reported before any oversized allocation.

## Screenshots

**Spot large files at a glance**

![Size map in dark mode: files are grouped by folder. Larger files take up larger rectangles, and colors indicate file type.](docs/images/size-map-en.png)

**See where duplicate copies are stored**

![Duplicates screen with the 'Personal files' tab selected next to 'Programs and other files'. The expanded group shows the paths of three copies: one marked 'Keep' and two with 'Trash' buttons.](docs/images/duplicates-en.png)

**See how much space programs use (Windows)**

![Programs screen on Windows: installed programs sorted by size, each with an "Uninstall…" button.](docs/images/programs-en.png)

## Installation

The packages are on the [Releases](https://github.com/Richouu/scandisk/releases) page. Download the one for your system, then install it. Run the commands below in a terminal opened in your download folder, or give the full path of the file.

### Arch Linux / CachyOS

```bash
sudo pacman -U scandisk-0.7.0-1-x86_64.pkg.tar.zst
```

pacman also installs any missing dependencies. To uninstall: `sudo pacman -R scandisk`.

### Fedora

```bash
sudo dnf install ./scandisk-0.7.0-1.fc44.x86_64.rpm
```

Tested on Fedora 44. To uninstall: `sudo dnf remove scandisk`.

### Windows 10 and 11 (64-bit)

ScanDisk also supports Windows Server 2016, 2019, 2022 and 2025 with Desktop Experience. The graphical interface is not available on Server Core. On Windows Server 2016, it was tested without a graphics card.

If you're using ScanDisk 0.5.0 or earlier on Windows, update to version 0.5.1 or later before using 'Move to Recycle Bin' on a network share or USB drive.

- **Installer** `scandisk-0.7.0-windows-x64-setup.exe` (Inno Setup): double-click the file, choose English or French, then follow the wizard. ScanDisk then appears in the Start menu, and "Scan with ScanDisk" ("Analyser avec ScanDisk" when installed in French) in the Explorer right-click menu. The installer adds a marker (`scandisk-installe.txt`) so the installed copy stores its preferences in `%APPDATA%\ScanDisk`; it also records the language chosen, which ScanDisk uses at startup as long as no language is saved in its preferences (Settings › Language).
- **Portable version, archive**: extract `scandisk-0.7.0-windows-x64.zip` into a folder you can write to (a USB stick works too), then open `scandisk.exe` in the `scandisk-0.7.0-windows-x64` subfolder created by the extraction.
- **Portable version, single file**: copy `scandisk-0.7.0-portable.exe` into a folder you can write to, then run it directly, with nothing to extract.
- With either portable version, nothing is installed. The preferences are kept next to the program (`scandisk-preferences.json`). See the Configuration section for details.
- ScanDisk is not digitally signed: on first launch, Windows may show "Windows protected your PC". Only continue if the file comes from the official Releases page and its SHA-256 checksum matches the one in `SHA256SUMS` (see "Check the download" below). Check the SHA-256 of the file you downloaded; for the ZIP version, check the archive before extracting it. Then click "More info", then "Run anyway".

### Linux, portable version

Extract `scandisk-0.7.0-linux-x64-portable.tar.gz` into a folder you can write to. The archive creates the `scandisk-0.7.0-linux-x64-portable` subfolder: go into it (`cd scandisk-0.7.0-linux-x64-portable`), then run `./scandisk` (interface) or `./scandisk-cli`. Nothing to install. The preferences are kept next to the program (`scandisk-preferences.json`). See the Configuration section for details. Requirements: glibc 2.35 or newer (Debian 12, Ubuntu 22.04, Fedora 36, up-to-date Arch and CachyOS), Wayland or X11, libxkbcommon (and libxkbcommon-x11 on X11), Vulkan or OpenGL.

### Check the download

Required before continuing past the SmartScreen warning on Windows, optional otherwise. Also download `SHA256SUMS`.

- **Linux**, in the download folder: `sha256sum -c --ignore-missing SHA256SUMS`. The downloaded file must be marked `OK`.
- **Windows**, in PowerShell, from the download folder: `Get-FileHash -Algorithm SHA256 .\file-name`. Compare the checksum shown with the one on the file's line in `SHA256SUMS` (upper or lower case does not matter).

## Configuration

| Situation | Preferences file |
|---|---|
| Linux | `$XDG_CONFIG_HOME/scandisk/preferences.json`, otherwise `~/.config/scandisk/preferences.json` |
| Windows, installed copy | `%APPDATA%\ScanDisk\preferences.json` |
| Portable version (no install marker; writable folder, or `scandisk-preferences.json` already there) | `scandisk-preferences.json` next to the program |

Earlier versions marked portable mode with a `portable.txt` file and named the preferences `preferences.json`. If `scandisk-preferences.json` is missing and `portable.txt` is present, ScanDisk reads that `preferences.json` next to the program, without deleting it.

ScanDisk stores update check information in `avis.json`, next to `preferences.json`. The `avis.lock` file prevents two instances from changing it at the same time. In the portable version, these files are named `scandisk-avis.json` and `scandisk-avis.lock` and are stored next to the executable.

`sh scripts/test-install-user.sh` checks `install-user.sh` in a throwaway folder: marker added, old preferences copied, existing settings never overwritten.

On Windows, a copy run "as administrator" can read the NTFS MFT directly, which usually makes scanning a whole NTFS disk much faster. At launch, `scandisk.exe` asks an administrator for elevation itself (User Account Control prompt); if the prompt is declined, it carries on without it. Without elevation, the scan walks the folders normally. In both cases, items that cannot be accessed are reported. A network share (`\\server\share`, `smb://`, network drive) is always scanned without elevation or prompt: the MFT is of no use there, and an elevated session does not see the session's network drives. `--no-mft` forces the normal folder walk.

## Command line

```bash
scandisk-cli / --depth 1 --top 20
scandisk-cli /home --pdf report.pdf --full-tree
scandisk-cli /srv --duplicates --html report.html
scandisk-cli /data --save before.scandisk
scandisk-cli /data --compare before.scandisk
scandisk-cli smb://nas/photos --top 20
scandisk-cli /srv/old --verify-copy /mnt/new --verify-content
```

A network share is scanned by its path (`\\server\share` on Windows, its mount point on Linux) or by its `smb://server/share` address, in the interface as with `scandisk-cli`. On Windows, the address becomes `\\server\share`. On Linux, ScanDisk uses the share already opened by the file manager (gvfs, kio-fuse) or mounted as CIFS; otherwise it asks you to open it first, and does not mount it itself.

Options: `--depth`, `--top` (10 by default), `--json`, `--csv`, `--html`, `--pdf` (`-` writes JSON and CSV to standard output), `--full-tree`, `--with-files`, `--tree-depth`, `--save`, `--compare`, `--cross-mounts`, `--follow-links`, `--decimal`, `--allocated`, `--threads`, `--show-errors`, `--types`, `--ages`, `--duplicates`, `--copy-issues`, `--copy-time`, `--verify-copy`, `--verify-content`, `--download-online`, `--cleanup`, `--health`, `--pattern`, `--min-size`, `--older-than`, `--newer-than`, `--no-mft`, `--quiet`. Details: `scandisk-cli --help`.

Exit codes: 0 if everything went well, 1 on error (folder or copy not found, export failed), 2 when `--verify-copy` finds the copy incomplete, 3 when `--verify-content` does not find the copy incomplete, but some online-only files (OneDrive…) were skipped during content comparison. To allow downloads and compare those files too, add `--download-online`. A migration script can therefore stop on a non-zero code.

## Building from source

### Linux packages

```bash
sh packaging/source-tarball.sh            # dist/scandisk-<version>.tar.gz
cp dist/scandisk-0.7.0.tar.gz packaging/arch/
(cd packaging/arch && makepkg -si)
```

For a package to share with others, build in a container (CachyOS's `makepkg.conf` compiles with `-C target-cpu=native`, which can crash on other processors):

```bash
sh packaging/build-in-container.sh arch      # dist/arch/
sh packaging/build-in-container.sh fedora    # dist/fedora/ (Fedora 44 by default)
```

### Per-user install

```bash
cargo build --release -p scandisk-gui -p scandisk-cli
sh packaging/linux/install-user.sh
```

The script puts the program in `~/.local/bin/scandisk`, and the launcher, icon and `.scandisk` file type in the user's profile, then updates the desktop databases. `packaging/linux/check-install.sh` is not for this case: it checks a system install (`/usr` paths), from the package container.

The script adds the `scandisk-installe.txt` marker next to the program. This copy uses `$XDG_CONFIG_HOME/scandisk/preferences.json`, or `~/.config/scandisk/preferences.json` by default. When updating an older install without a marker, the script copies the preferences from `~/.local/bin/scandisk-preferences.json` if the destination does not exist yet, without deleting the original or overwriting existing settings. A portable copy, with no marker and in a writable folder, keeps its preferences next to the program.

### All deliverables

- **Sources**: `sh packaging/source-tarball.sh` (add `--vendor` for the crates, needed to build offline on Fedora).
- **Linux portable**: `sh packaging/linux/build-portable.sh`, in a Debian 12 container run by podman, so that the program only needs glibc 2.35.
- **Packages**: `makepkg` for Arch, `sh packaging/build-in-container.sh fedora` for the RPM.
- **Windows**: `sh packaging/windows/build-windows.sh` (`.zip` archive and portable program), `--installer` for the Inno Setup installer under Wine. Requirements: `x86_64-pc-windows-gnu`, `mingw-w64-gcc`, `python3`.

A new version is declared in `Cargo.toml`, `packaging/arch/PKGBUILD`, `packaging/fedora/scandisk.spec` and `packaging/windows/`.

## Development

A workspace of three crates: `scandisk-core` (the engine, with no interface), `scandisk-cli` and `scandisk-gui` (egui).

```bash
cargo run -p scandisk-gui --release
cargo run -p scandisk-cli --release -- /
cargo test --workspace
cargo clippy --all-targets -- -D warnings
sh scripts/test-mounts.sh               # bind mounts and btrfs subvolumes
bash scripts/windows-vm/vm.sh test      # test suite in the Windows VM (QEMU)
```
