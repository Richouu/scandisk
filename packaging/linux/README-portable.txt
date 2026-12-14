ScanDisk — portable version for Linux (x86-64)
==============================================

Nothing to install: extract the archive into a folder you can write to (a USB stick
works too), open the scandisk-<version>-linux-x64-portable folder it creates, then run
./scandisk (interface) or ./scandisk-cli (command line). Each executable works on its
own. The preferences are kept next to it (scandisk-preferences.json) when its folder
can be written to.

Contents
--------
  scandisk                   the application (Wayland or X11)
  scandisk-cli               the command-line version (SSH, servers)
  LICENSE                    ScanDisk license (GPL version 3 or later)
  LICENSE.dependencies.txt   licenses of the bundled components
  LISEZMOI.txt               this file, in French

Requirements
------------
glibc 2.35 or newer: Debian 12, Ubuntu 22.04, Fedora 36, up-to-date Arch and CachyOS,
or newer. The interface also needs Wayland or X11, libxkbcommon (and
libxkbcommon-x11 on X11), and Vulkan or OpenGL; desktop installations usually
provide them.

Language
--------
English or French: Settings › Language (System, Français, English). The command-line
version follows the system language, or --lang en / --lang fr.

Command-line examples
---------------------
  ./scandisk-cli / --depth 1 --top 20
  ./scandisk-cli /home --pdf report.pdf --full-tree
  ./scandisk-cli /srv --duplicates --html report.html
  ./scandisk-cli smb://nas/photos
  ./scandisk-cli --help

An smb:// address works once the share is open in the file manager.
