ScanDisk — disk usage analysis
==============================

Portable version: nothing to install. scandisk.exe runs on its own: copy it to a
folder you can write to, a USB stick for example (with scandisk-cli.exe if needed),
and start it. Its preferences are then kept next to it (scandisk-preferences.json).

Contents
--------
  scandisk.exe       the application (graphical interface)
  scandisk-cli.exe   the command-line version (scripts, remote access)
  LICENSE.txt        ScanDisk license (GPL version 3 or later)
  LICENSE.dependencies.txt   licenses of the bundled components
  LISEZMOI.txt       this file, in French

Tips
----
- On an NTFS disk, ScanDisk started "as administrator" can read the file table (MFT)
  directly, which usually makes the scan much faster. Without administrator rights,
  it walks the folders as usual. Items it cannot open are reported.
- "Move to Recycle Bin" asks for confirmation. Emptying the Recycle Bin permanently
  deletes its contents.
- ScanDisk doesn't download online-only OneDrive files unless you enable downloads when
  comparing the contents of a copy.
- "Reports" screen: "Generate report…" for a PDF or HTML report to give to the
  client, "Export data…" for a CSV table (Excel) or JSON data. "Selected folder"
  exports a single tree (for example C:\Users); right-click on a folder: "Export this
  tree". "All levels" lists every subfolder, at every depth.
- Sidebar, "Saved scans › Save…": save the scan (.scandisk) to compare it later and
  see what has grown.
- Language: Settings › Language (System, Français, English). The language chosen in
  the installer is used at startup as long as no language is saved in the
  preferences. The command-line version follows the
  Windows language, or --lang fr / --lang en.

Command line (examples)
-----------------------
Open a terminal (PowerShell) in the folder that holds scandisk-cli.exe, then:
  .\scandisk-cli.exe C:\ --depth 1 --top 20
  .\scandisk-cli.exe C:\Users --types --ages
  .\scandisk-cli.exe D:\ --duplicates --html report.html
  .\scandisk-cli.exe C:\Users --pdf report.pdf --full-tree
  .\scandisk-cli.exe C:\ --save before.scandisk
  .\scandisk-cli.exe C:\ --compare before.scandisk
  .\scandisk-cli.exe \\server\share --top 20
  .\scandisk-cli.exe smb://server/share --top 20
  .\scandisk-cli.exe --help

Preferences: next to scandisk.exe in the portable version (scandisk-preferences.json),
%APPDATA%\ScanDisk\preferences.json for the installed version (kept when it is
uninstalled).
