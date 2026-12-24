# What's new in ScanDisk

This file is shown as is in Settings › What's new: one "##" heading per version, then one
"-" line per change. French version: CHANGELOG.fr.md.

## 0.7.0 — December 24, 2026

- Duplicates: groups are split between "Personal files", shown first, and "Programs and other files". The second list includes system, game, and app copies, along with files ScanDisk can't confidently classify. Each list shows the number of groups and the size of the additional copies.
- Duplicates: under "Programs and other files", ScanDisk says why each file is listed there. Before you delete one, it warns you that a program may need it.
- Duplicates: if ScanDisk finds only one personal copy in a group, it flags that copy. The action is still available in the "⋯" menu and requires confirmation.
- Migration: before copying, select the items you want to copy to see their size, estimated copy times, and potential issues. Copy them with your usual tool. Then ScanDisk compares the copy with the entire original scan, including unchecked items.
- Migration: the problems shown are those of the checked items. A button shows the problems for the whole scan.
- A short sentence under each page title explains what the page is for. A description is also available on hover or with the keyboard in the sidebar.
- HTML and PDF reports: personal duplicates are shown separately from "Programs and other files". The report only suggests reviewing personal duplicates for removal.
- Command line: `--duplicates` also separates the two lists and shows a total for each.
- Windows: when scanning as administrator, some Windows files stored on the drive were mistaken for online-only files and skipped by the duplicate search. ScanDisk now includes them in the search.
- Windows: when scanning as administrator, OneDrive files stored on the drive could be shown as online-only. This is fixed.
- Migration: "Also check the content" no longer downloads online-only files (OneDrive…). ScanDisk compares their size and date, and shows how many files were skipped during content comparison. If there are any, an unchecked box offers to download them and shows their number and size.
- Scripts using `--verify-content`: if the copy is not incomplete but some online-only files were skipped during content comparison, the command now exits with 3 instead of 0. Handle exit code 3 separately: the content check was partial. To allow downloads and compare those files too, add `--download-online`.
- Cleanup: when the window is too short to show all categories, you can scroll to reach them.

## 0.6.1 — December 24, 2026

- Linux: when UDisks2 has a SMART reading for a disk, ScanDisk can show its health without root privileges. It uses the service's last recorded reading without waking the disk. If that data is more than 30 minutes old, its time is shown. If UDisks2 is missing or doesn't know the disk's condition, ScanDisk tries smartctl, as before.
- Linux: when a volume spans several disks (software RAID, LVM or Btrfs), the health shown is that of the worst disk. ScanDisk used to check only the first one.
- Linux: the applications menu and `.scandisk` files now use the new logo.
- Windows: when an item in a program folder can't go to the Recycle Bin, the warning now correctly refers to deletion.
- Windows: the Cleanup screen no longer offers a Recycle Bin that is already empty.

## 0.6.0 — December 23, 2026

- New Programs screen on Windows: installed programs and the space they use. "Uninstall…" asks for confirmation, then starts the program's own uninstaller. ScanDisk itself doesn't delete any files. If ScanDisk can't safely start the uninstaller, it offers to open Windows Settings › Apps. Microsoft Store apps are not listed.
- After launching the uninstaller, "Check result" shows whether the program is still listed. If it's no longer listed, ScanDisk shows what remains in its folder and may suggest folders in AppData and ProgramData with similar names. Check these suggestions before taking any action: ScanDisk doesn't delete these folders.
- Right-clicking a recognized program folder offers "Uninstall…". If ScanDisk can launch the program's uninstaller, the Recycle Bin warning also names the program and recommends uninstalling it instead of moving its folder to the Recycle Bin.
- Duplicates: after a folder is rescanned, files that are gone or have changed leave the results. The others stay, and a message suggests searching again.
- Duplicates: before deleting a file from this screen, ScanDisk checks whether its contents match the other copy's. It warns you if they are no longer identical, if the other copy can't be found, or if they can't be compared.
- ScanDisk automatically checks GitHub at most once a day for new release announcements. You can turn this off in Settings › New versions.
- Linux: scanning "/" now includes Btrfs subvolumes mounted under `/` on the same file system, such as `/home`. They used to be left out, so the total was far too small. If `/home` is on a different file system, scan it separately.
- New look, shared with the other apps in the suite: dark blue sidebar, Inter font, content in cards. The new look doesn't remove any features or change existing shortcuts.
- Trash: if a folder's contents are accessible through two paths, ScanDisk recalculates its size before asking for confirmation and warns that if the move to the trash succeeds, the contents will no longer be accessible through either path. If the folder couldn't be read in full, the figures shown are incomplete. ScanDisk won't move a mount point itself to the trash. On Linux, if the selected folder contains a mount point, ScanDisk warns before moving the folder: the mount stays active, and emptying the trash later can delete files on that mount. The Cleanup screen also warns before emptying the trash if it still contains a mount point.
- Home screen: "Choose a folder…" and "Open a scan…" are now on the page. On Linux, your home folder comes first, and "/" is called "Whole system".
- An item ScanDisk couldn't read shows "—" instead of "0 B", and the summary says "partial total". Click the number of inaccessible items to see the list.
- Long names are shortened in the middle, so the ending and the extension stay readable. The selected item's path appears at the bottom. The copy button copies the full path, even if it's shortened on screen.
- The sidebar shows names from the start in most cases. A button collapses it to icons or expands it.
- Keyboard: the item reached with Tab is outlined, Shift + F10 or the Menu key opens the right-click menu, and Ctrl + F opens the search.
- In a small window, filters and legends wrap onto a new line instead of being cut off.
- When a scan can't start, ScanDisk explains why in one sentence. The technical details can be copied.
- The summary distinguishes the scanned folder's size from the space used on the drive. The File Age screen initially selects the oldest age range that contains files.
- With a zoom level above 100%, the window could reopen larger than the screen. ScanDisk now preserves the window size when it reopens. If the saved size is too large for the screen, ScanDisk adjusts it.
- Windows Server 2016: the ScanDisk 0.4.1 through 0.5.1 interface failed to start when `cldapi.dll` was missing. ScanDisk 0.6.0 fixes this and can also display the interface without a DirectX 12–compatible graphics card on Server 2016. Windows 10 versions before 1709 can have the same missing-DLL issue; the fix was not tested on those versions.

## 0.5.1 — December 21, 2026

- Cleanup now counts your own Recycle Bin separately. On Windows, the Cleanup screen used to add up every Recycle Bin on the drive: yours, those of the other accounts on the computer, and those left over from a deleted account or a previous Windows installation. "Recycle Bin" now counts only the Recycle Bin of the account running ScanDisk. The other bins are listed apart, under "Other accounts' Recycle Bins", with an explanation; ScanDisk does not empty them.
- No "Move to Recycle Bin…" on the Recycle Bin or on protected system items: the Recycle Bin and its contents, System Volume Information, pagefile.sys and other system files, and the Windows folder of the running system with everything inside it, even when reached through a link, a drive letter pointing to that folder, or a Windows administrative share. The Program Files, Program Files (x86) and ProgramData folders themselves are also protected. To free space in Windows\Temp, the Cleanup screen still points to the Windows Disk Cleanup tool.
- The contents of Program Files, Program Files (x86) and ProgramData can still be moved to the Recycle Bin, but the confirmation now warns first that an installed program may stop working, and suggests uninstalling the program from Windows instead.
- On Windows, ScanDisk 0.5.0 and earlier could permanently delete an item on a network share or USB drive while reporting "Moved to the Recycle Bin." Starting with 0.5.1, if Windows can't move the item to the Recycle Bin, ScanDisk explains why and only deletes it permanently if you explicitly confirm. Cancel is selected by default. On Linux, ScanDisk does not offer permanent deletion when moving an item to the trash fails.
- "Show in file manager" on your Recycle Bin now opens the Windows Recycle Bin. Before, File Explorer opened the parent folder without showing anything, because it hides these folders.
- Smoother resizing with the size map open: ScanDisk reuses the existing layout while you resize and recalculates it when the window size settles. The map is also much lighter to draw.

## 0.5.0 — December 14, 2026

- ScanDisk is now available in English as well as French: menus, messages, errors, HTML and PDF reports, CSV export and this list. Settings › Language offers System (the default: French for a French system, English otherwise), Français and English; the change applies at once, without restarting.
- The Windows installer asks for English or French. ScanDisk then starts in that language as long as no language is saved in its preferences (Settings › Language). README.txt, in English, comes with LISEZMOI.txt.
- The command line follows the system language; `--lang en` or `--lang fr` sets it. Exit codes and the JSON export (keys and values) do not change, so scripts that read them keep working. The text output and the CSV export follow the language: in English, the CSV uses commas between columns; `--lang fr` keeps the French headers and the semicolon separator.
- Sizes typed in (minimum size for duplicates and for search) are read the way the language writes them, "1.5 GB" in English and "1,5 Go" in French, and are converted when the language changes. The minimum size of duplicates is now saved in bytes; the previous setting is carried over.
- Counts use the singular when there is only one: "1 group", "1 file", "1 folder".

## 0.4.2 — December 13, 2026

- On Windows, if ScanDisk cannot open its window because of a graphics problem, it tries once more using the processor instead of the graphics card. If it fails again, a dialog box explains it, instead of closing without a word.
- Errors that stop ScanDisk are reported in a dialog box on Windows and in the terminal on Linux, and written to a log: `crash.log` next to the preferences, or `scandisk-crash.log` next to the executable in the portable version. On Windows, the message says where to find the log if it could be created.

## 0.4.1 — December 13, 2026

- Emptying the Recycle Bin: the confirmation states the real contents (size and number of items) of the bin the system is about to empty, including what the scan does not show. On Windows, this is the Recycle Bin of the scanned drive; on Linux, the session's Trash, in the home folder and on the other disks. The contents are measured again when "Empty" is clicked: if the size or the number of items has changed, the new contents are shown and must be confirmed again. On Linux, a Trash that cannot be read in full is no longer emptied by ScanDisk.
- Moving to the Recycle Bin: refused for an item seen through a followed link, which would point to a file outside the scan. When the confirmation opens, a folder is scanned again. Just before acting, ScanDisk checks the scanned folder, the parent folders and the item itself once more. If ScanDisk detects a change since the scan or since the confirmation, the move to the Recycle Bin is refused.
- `smb://server/share` on Linux: a subfolder of the share mounted elsewhere is no longer taken for the whole share.
- "Free up space" (OneDrive): only items that Windows recognizes as synced can be made online-only; purely local files are left in place. A folder outside sync, such as an old OneDrive folder after the account was unlinked, is refused with an explanation.
- Cleanup, `--cleanup` and reports: leads to check, and no longer space to free "safely". A warning comes with Windows.old and restore points: deleting them makes it impossible to go back.

## 0.4.0 — December 3, 2026

- New Cleanup screen: what can free up space (previous Windows installation, temporary files, Windows Update downloads, Recycle Bin, browser and Teams caches, restore points; on Linux, ~/.cache, package cache and journal), with the space freed and the Windows tool to use. These are leads to check: deleting the previous Windows installation or the restore points makes it impossible to go back. ScanDisk deletes nothing itself, except the Recycle Bin, after confirmation and only on a live scan. `scandisk --cleanup` opens it directly, including on a saved scan.
- HTML and PDF reports: a "Recommendations" section at the top, with the space that can be freed and the steps to follow.
- On Windows, right-clicking Program Files, Windows.old, the temporary files or a OneDrive folder offers "Uninstall a program", "Disk Cleanup" or "Free up space" (files kept online only).
- New Migration screen. Before copying: paths that are too long, files too big for a FAT32 USB stick, names refused by OneDrive, and estimated copy time to a USB stick or over the network (speeds in Settings › Migration). After copying: copy check (size and date, contents as an option), with missing, different and extra files, files differing in case or Unicode form, and links in place of real files. `scandisk-cli --verify-copy` exits with code 2 if the copy is incomplete.
- OneDrive "online-only" files: an "Online" column gives their size under each folder, next to what is really on the disk. They count for nothing in the allocated size, even when OneDrive is closed.
- Disk health in the sidebar (good, to watch, bad), with SSD wear, power-on hours, bad sectors and temperature on hover; a dot shows it in the collapsed sidebar. SATA disks (as administrator) and NVMe on Windows, smartctl on Linux. `scandisk-cli --health` adds it to the summary.
- Installed version: "Scan with ScanDisk" in the Explorer right-click menu, on a folder, the background of a folder or a drive (on Windows 11, under "Show more options").
- Network shares: a `smb://server/share` address opens directly (on Linux, a share already opened in the file manager), the share is presented as such, without a "Not scanned" part, and it is scanned without asking for elevation.
- The tooltip of pagefile.sys, hiberfil.sys, WinSxS, Windows.old and the other Windows system files explains what they are and how to shrink them.
- Treemap: clicking a type in the legend highlights its files.
- Exact allocated size of very small files stored in the MFT (Windows), such as those in the Recycle Bin.
- Linux packages: libxkbcommon-x11 is now a dependency; without it, ScanDisk did not start in an X11 session.
- At 1024 × 768, the ring header wraps onto two lines instead of cropping the ring.

## 0.3.0 — December 3, 2026

- New, plainer look. A sidebar replaces the ribbon: the scan screens, the drives with their gauge (one click starts a scan) and the latest saved scans. At the top, one line sums up the scan with the disk usage bar.
- Icons are drawn by ScanDisk instead of being emoji: identical on Linux and Windows, with no font to install.
- The ring uses shades of a single color; the biggest folder alone stands out. The treemap is shown next to it, with one click in the toolbar.
- Airier tables, relative dates ("3 d ago") and badges for special items (access denied, online-only…). Light and dark themes reworked; everything fits on a 1366 × 768 screen. In a window less than 1200 points wide (default window on a 1024 × 768 or 1366 × 768 screen), the sidebar shrinks to its icons, with labels on hover. Next to the ring, the date column stays whole; in a very narrow window, it is hidden instead of being cut off.
- Types: the biggest category opens by default, a field searches for a type or an extension, and files are listed with their folder and date.
- Duplicates: the space that can be recovered comes first. In each group, the oldest copy is marked "Keep"; the others have a Recycle Bin button.
- Reports: client name at the top of PDF and HTML reports, report preview before producing it, and list of the latest reports (one click opens them).
- Empty screens explain themselves: scan in progress, empty folder, no matching file, no duplicates.
- What's new is in Settings › What's new. After an update from 0.2.0, the announcement starts at 0.2.1 instead of repeating the whole log.
- A preferences file edited on Windows (Notepad, PowerShell) and saved with a byte order mark is read again; it was ignored entirely, and every setting went back to its default value.

## 0.2.1 — December 2, 2026

- PC name and user session: the window, the command-line summary, the HTML and PDF reports and the CSV and JSON exports show the scanned computer and the session (with the full name if set), to know whose PC it is. Started with sudo, by another administrator account or by SYSTEM, ScanDisk shows the real session and the account used.
- A saved scan keeps the PC it comes from: reopened, exported or compared later, on another PC, it still shows it. The comparison shows both computers. Scans from previous versions still open ("unknown" computer); a previous version of ScanDisk cannot open those from 0.2.1.
- Help › What's new: this list, shown once after each update.
- On a small screen (1024 × 768, 1366 × 768), the window opens at a size that fits instead of overflowing. Its size and position are kept from one launch to the next; on Windows, a window left on a disconnected screen comes back onto the screen.
- Command line: errors are shown in French, without a repeated cause.
- Recycle Bin: from a saved scan, moving to the Recycle Bin is refused, so that a current file is never deleted on the basis of an old scan.
- A truncated or oversized saved scan is refused quickly, without reserving huge amounts of memory.
- The Stop button also interrupts the processing of large folders, without waiting for the current batch to finish.
- Portable version: the folder write test never overwrites an existing file.
- Portable version: the preferences of an old portable version (portable.txt and preferences.json) are read again.
- Preferences are written to a temporary file and then renamed: never a half-written file.
- A reinstallation for the current user only keeps their preferences.

## 0.2.0 — November 16, 2026

- Tabbed ribbon, disk banner and pie chart (folders or types).
- PDF report, export of a single tree, full tree in reports.
- Treemap hidden by default; portable version.

## 0.1.0 — November 11, 2026

- First version: scan engine, interface, treemap, file types and ages, search, duplicates, exports, saved scans, direct MFT reading on Windows.
