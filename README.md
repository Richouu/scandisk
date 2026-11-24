# ScanDisk

Analyse de l'occupation disque pour Linux et Windows, équivalent libre de TreeSize. Priorités : exactitude des tailles, vitesse du scan, faible mémoire, puis interface.

Version actuelle : **0.2.0**. Licence : GPL-3.0-or-later.

## Fonctions

- Arborescence triée par taille (logique et allouée), treemap, bandeau du disque et diagramme par types.
- Plus gros fichiers, répartition par type et par âge, filtres (motif, taille, date).
- Recherche de doublons (taille, puis début du fichier, puis hash blake3).
- Exports CSV, JSON, HTML autonome et PDF (arborescence complète possible) ; enregistrement d'analyses `.scandisk` et comparaison de deux analyses.
- Corbeille uniquement (jamais de suppression définitive), confirmation demandée.

### Règles d'exactitude

Deux tailles par élément (logique et allouée) ; liens durs comptés une fois ; liens symboliques, jonctions et points d'analyse jamais suivis par défaut ; reste sur le même système de fichiers (`/proc`, `/sys`, `/dev`, `/run` et montages réseau ignorés) ; fichiers OneDrive « à la demande » jamais téléchargés ; erreurs d'accès comptées sans interrompre le scan. Unités binaires (Kio, Mio, Gio) par défaut, décimales en option. Les choix techniques et mesures sont dans [`docs/DECISIONS.md`](docs/DECISIONS.md).

## Installation

### Version portable (aucune installation)

- **Linux x86-64** : extraire `scandisk-<version>-linux-x64-portable.tar.gz`, lancer `./scandisk` (interface) ou `./scandisk-cli`. Prérequis : glibc 2.35 ou plus (Debian 12, Ubuntu 22.04, Fedora 36, Arch/CachyOS à jour), Wayland ou X11, libxkbcommon, Vulkan ou OpenGL.
- **Windows 10/11** : copier `scandisk-<version>-portable.exe` (ou l'archive `.zip`) et lancer. Rien n'est écrit sur l'ordinateur du client.

### Paquets Linux

```bash
packaging/build-in-container.sh arch      # dist/arch/
packaging/build-in-container.sh fedora    # dist/fedora/ (Fedora 44 par défaut)
sudo pacman -U dist/arch/scandisk-*.pkg.tar.zst
sudo dnf install dist/fedora/scandisk-*.rpm
```

### Installation utilisateur depuis les sources (sans root)

```bash
cargo build --release -p scandisk-gui -p scandisk-cli
packaging/linux/install-user.sh
```

Installe le binaire dans `~/.local/bin`, le lanceur, l'icône et le type de fichier `.scandisk`. `packaging/linux/check-install.sh` vérifie l'installation.

### Windows : installateur

`scandisk-<version>-windows-x64-setup.exe` (Inno Setup).

## Configuration

Les préférences (thème, unités, etc.) sont enregistrées dans le dossier de configuration standard de chaque système. En version portable, elles restent à côté de l'exécutable dans `scandisk-preferences.json`.

Sous Windows, lancé « en tant qu'administrateur », ScanDisk lit directement la MFT NTFS : un disque entier se scanne en quelques secondes et les dossiers protégés sont comptés. Sans droits administrateur, il fait un parcours classique et signale les dossiers inaccessibles. `--no-mft` force le parcours classique.

## Ligne de commande

```bash
scandisk-cli / --depth 1 --top 20
scandisk-cli /home --pdf rapport.pdf --full-tree
scandisk-cli /srv --duplicates --html rapport.html
scandisk-cli /data --save avant.scandisk
scandisk-cli /data --compare avant.scandisk
```

Options : `--depth`, `--top`, `--json`, `--csv`, `--html`, `--pdf` (`-` = sortie standard pour JSON et CSV), `--full-tree` / `--with-files` / `--tree-depth`, `--save`, `--compare`, `--cross-mounts`, `--follow-links`, `--decimal`, `--allocated`, `--threads`, `--show-errors`, `--types`, `--ages`, `--duplicates`, `--pattern`, `--min-size`, `--older-than`, `--newer-than`, `--no-mft`, `--quiet`. Détail : `scandisk-cli --help`.

## Développement

Workspace : `scandisk-core` (moteur, sans GUI), `scandisk-cli`, `scandisk-gui` (egui).

```bash
cargo run -p scandisk-gui --release
cargo run -p scandisk-cli --release -- /
cargo test --workspace
cargo clippy --all-targets -- -D warnings
scripts/test-mounts.sh                  # montages liés, sous-volumes
scripts/windows-vm/vm.sh                # tests dans la VM Windows (QEMU)
```

Construction des livrables : `packaging/source-tarball.sh` (sources + dépendances), `packaging/linux/build-portable.sh` (conteneur Debian 12, via podman), `packaging/windows/build-windows.sh` (cible `x86_64-pc-windows-gnu`, installateur Inno Setup sous Wine).
