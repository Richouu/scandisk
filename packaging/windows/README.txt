ScanDisk — disk usage analysis
==============================

Portable version: nothing to install. scandisk.exe runs on its own: copy it to a
USB stick (with scandisk-cli.exe if needed) and start it. Its preferences stay next
to it (scandisk-preferences.json): nothing is written to the client's computer.

Contents
--------
  scandisk.exe       the application (graphical interface)
  scandisk-cli.exe   the command-line version (scripts, remote access)
  LICENSE.txt        ScanDisk license (GPL version 3 or later)
  LICENSE.dependencies.txt   licenses of the bundled components
  LISEZMOI.txt       this file, in French

Tips
----
- Started "as administrator", ScanDisk reads the NTFS file table (MFT) directly: a
  whole disk is scanned in a few seconds instead of several minutes, and protected
  folders are counted. Without administrator rights, it walks the folders as usual
  and simply reports the ones it cannot open.
- Nothing is ever deleted permanently: "Move to Recycle Bin" always asks for
  confirmation.
- OneDrive "online-only" files are never downloaded.
- "Export" tab: PDF or HTML report to give to the client, CSV table for Excel, JSON
  data. "Selected folder" exports a single tree (for example C:\Users); right-click
  on a folder: "Export this tree". "Full tree" lists every subfolder, at every depth.
- "Home" tab: save the scan (.scandisk) to compare it later and see what has grown.
- Language: Settings › Language (System, Français, English). The installer's choice
  applies until a language is chosen there. The command-line version follows the
  Windows language, or --lang fr / --lang en.

Command line (examples)
-----------------------
  scandisk-cli C:\ --depth 1 --top 20
  scandisk-cli C:\Users --types --ages
  scandisk-cli D:\ --duplicates --html report.html
  scandisk-cli C:\Users --pdf report.pdf --full-tree
  scandisk-cli C:\ --save before.scandisk
  scandisk-cli C:\ --compare before.scandisk
  scandisk-cli \\server\share --top 20   (or smb://server/share)
  scandisk-cli --help

Preferences: next to scandisk.exe in the portable version (scandisk-preferences.json),
%APPDATA%\ScanDisk\preferences.json for the installed version (kept when it is
uninstalled).
