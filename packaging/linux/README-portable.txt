ScanDisk — portable version for Linux (x86-64)
==============================================

Nothing to install: extract the archive wherever you like (a USB stick works too) and
run ./scandisk (interface) or ./scandisk-cli (command line). Each executable works on
its own. The preferences stay next to it (scandisk-preferences.json).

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
or newer. The interface uses the graphics libraries already present on a desktop:
Wayland or X11, libxkbcommon (and libxkbcommon-x11 on X11), and Vulkan or OpenGL.

Language
--------
English or French: Settings › Language (System, Français, English). The command-line
version follows the system language, or --lang en / --lang fr.

Command-line examples
---------------------
  ./scandisk-cli / --depth 1 --top 20
  ./scandisk-cli /home --pdf report.pdf --full-tree
  ./scandisk-cli /srv --duplicates --html report.html
  ./scandisk-cli smb://nas/photos    (share already opened in the file manager)
  ./scandisk-cli --help
