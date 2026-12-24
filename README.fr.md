# ScanDisk

[English](README.md) · **Français**

Analyse de l'occupation disque pour Linux et Windows, équivalent libre de TreeSize. Priorités, dans l'ordre : exactitude des tailles, rapidité du scan, faible consommation mémoire, puis interface. L'interface est en français et en anglais (Réglages › Langue, qui suit le système par défaut) ; la ligne de commande suit la langue du système, ou `--lang fr` / `--lang en`.

Version actuelle : **0.7.0** (nouveautés : `CHANGELOG.fr.md`, ou Réglages › Nouveautés dans ScanDisk). Licence : GPL-3.0-or-later.

**Voir quels dossiers prennent le plus de place**

![Fenêtre de ScanDisk : les sous-dossiers du dossier analysé sont triés par taille, avec un graphique en anneau qui montre la part de chacun.](docs/images/vue-ensemble-fr.png)

[Télécharger](https://github.com/Richouu/scandisk/releases) · [Installation](#installation)

## Fonctions

- Barre latérale (écrans, lecteurs, analyses récentes) et ligne de résumé avec l'occupation du disque.
- Arborescence triée par taille (logique et allouée), anneau par dossiers ou par types, carte des tailles.
- Plus gros fichiers, répartition par type et par âge, filtres par motif, taille et date.
- Recherche de doublons, par entonnoir : même taille, puis début du fichier, puis hash `blake3`. Les fichiers personnels sont listés à part des copies de programmes.
- Rapports PDF (A4) et HTML autonome avec le nom du client, du PC et de la session, et exports CSV et JSON, d'une sélection ou d'une arborescence complète.
- Analyses enregistrées (`.scandisk`) et comparaison de deux analyses pour voir ce qui a grossi.
- Nettoyage : ce qui peut libérer de la place (fichiers temporaires, caches, corbeille, Windows.old, points de restauration…), avec un renvoi vers l'outil de Windows. Ce sont des pistes à vérifier : supprimer Windows.old ou les points de restauration retire la possibilité de revenir en arrière. Dans cet écran, ScanDisk ne supprime rien lui-même, sauf la corbeille après confirmation. Les rapports commencent par ces recommandations chiffrées.
- Programmes (Windows) : programmes installés et place qu'ils occupent, puis lancement de leur propre désinstalleur, après confirmation. ScanDisk montre ensuite les dossiers restants et ceux qui portent un nom proche, sans rien supprimer. Les applications du Microsoft Store ne sont pas listées.
- Migration : problèmes de copie (chemins trop longs, fichiers trop gros pour le FAT32, noms refusés par OneDrive), durée de copie estimée, puis vérification de la copie (`--verify-copy`).
- Fichiers OneDrive « en ligne uniquement » comptés à part, santé du disque (SMART) dans la barre latérale, « Analyser avec ScanDisk » (« Scan with ScanDisk » si l'installation est en anglais) dans le clic droit de l'Explorateur (version installée), partages `smb://serveur/partage`.
- **Nouvelles versions** : ScanDisk consulte automatiquement GitHub au plus une fois par jour pour signaler les nouvelles versions annoncées. Vous pouvez désactiver cette vérification dans Réglages › Nouvelles versions.

### Règles d'exactitude

Deux tailles par élément (logique et allouée) ; liens durs comptés une seule fois ; liens symboliques, jonctions et points d'analyse jamais suivis par défaut ; parcours limité au même système de fichiers, y compris les sous-volumes Btrfs montés dans le dossier analysé (`/proc`, `/sys`, `/dev`, `/run` et montages réseau toujours ignorés) ; ScanDisk ne télécharge pas les fichiers OneDrive disponibles uniquement en ligne, sauf si vous l'autorisez pour comparer le contenu d'une copie ; erreurs d'accès comptées sans interrompre le scan. Unités binaires (Kio, Mio, Gio) par défaut, décimales en option. Les mesures et les choix techniques sont dans [`docs/DECISIONS.md`](docs/DECISIONS.md).

Une analyse enregistrée sert à consulter et comparer, pas à agir : la mise à la corbeille est refusée depuis une analyse ouverte, seuls les fichiers du disque analysé en direct s'y prêtent. Une analyse rechargée est bornée (8 millions d'éléments, 1 Gio) et l'erreur est signalée avant toute allocation disproportionnée.

## En images

**Repérer les gros fichiers d'un coup d'œil**

![Carte des tailles en thème sombre : les fichiers sont regroupés par dossier. Les plus gros occupent les plus grands rectangles, et la couleur indique le type de fichier.](docs/images/carte-tailles-fr.png)

**Voir où se trouvent les copies d'un même fichier**

![Écran Doublons : l'onglet « Fichiers personnels » est ouvert, à côté de « Programmes et autres ». Dans le groupe déplié, on voit le chemin des trois copies, la mention « À garder » pour l'une et les boutons « Corbeille » pour les deux autres.](docs/images/doublons-fr.png)

**Voir la place prise par les programmes (Windows)**

![Écran Programmes sous Windows : les programmes installés, triés par taille, avec un bouton « Désinstaller… ».](docs/images/programmes-fr.png)

## Installation

Les paquets sont sur la page [Releases](https://github.com/Richouu/scandisk/releases). Téléchargez celui de votre système, puis installez-le. Les commandes ci-dessous se lancent dans un terminal ouvert dans le dossier du téléchargement. Sinon, donnez le chemin complet du fichier.

### Arch Linux / CachyOS

```bash
sudo pacman -U scandisk-0.7.0-1-x86_64.pkg.tar.zst
```

pacman installe aussi les dépendances manquantes. Pour désinstaller : `sudo pacman -R scandisk`.

### Fedora

```bash
sudo dnf install ./scandisk-0.7.0-1.fc44.x86_64.rpm
```

Testé sous Fedora 44. Pour désinstaller : `sudo dnf remove scandisk`.

### Windows 10 et 11 (64 bits)

ScanDisk prend aussi en charge Windows Server 2016, 2019, 2022 et 2025 avec Expérience de bureau. L'interface graphique n'est pas disponible sous Server Core. Sur Windows Server 2016, elle a été testée sans carte graphique.

Si vous utilisez ScanDisk 0.5.0 ou une version antérieure sous Windows, passez à la version 0.5.1 ou ultérieure avant d'utiliser « Envoyer à la corbeille » sur un partage réseau ou une clé USB.

- **Installateur** `scandisk-0.7.0-windows-x64-setup.exe` (Inno Setup) : double-cliquer sur le fichier, choisir le français ou l'anglais, puis suivre l'assistant. ScanDisk apparaît alors dans le menu Démarrer, et « Analyser avec ScanDisk » (« Scan with ScanDisk » si l'installation est en anglais) dans le clic droit de l'Explorateur. Il dépose le marqueur `scandisk-installe.txt` qui fait passer les préférences dans `%APPDATA%\ScanDisk` ; ce marqueur note aussi la langue choisie, que ScanDisk reprend au démarrage tant qu'aucune langue n'est enregistrée dans ses préférences (Réglages › Langue).
- **Version portable, archive** : extraire `scandisk-0.7.0-windows-x64.zip` dans un dossier accessible en écriture, clé USB comprise, puis ouvrir `scandisk.exe` dans le sous-dossier `scandisk-0.7.0-windows-x64` créé par l'extraction.
- **Version portable, exécutable seul** : copier `scandisk-0.7.0-portable.exe` dans un dossier accessible en écriture, puis le lancer directement, sans extraction.
- Dans les deux versions portables, rien n'est installé. Les préférences sont alors gardées à côté de l'exécutable (`scandisk-preferences.json`). Le détail est dans la section Configuration.
- ScanDisk n'est pas signé numériquement : au premier lancement, Windows peut afficher « Windows a protégé votre ordinateur ». Ne poursuivez que si le fichier vient de la page Releases officielle et que son condensé SHA-256 correspond à celui de `SHA256SUMS` (voir « Vérifier le téléchargement » plus bas). Vérifiez le SHA-256 du fichier téléchargé ; pour la version ZIP, vérifiez l'archive avant de l'extraire. Cliquez alors sur « Informations complémentaires », puis sur « Exécuter quand même ».

### Linux, version portable

Extraire `scandisk-0.7.0-linux-x64-portable.tar.gz` dans un dossier accessible en écriture. L'archive crée le sous-dossier `scandisk-0.7.0-linux-x64-portable` : entrer dedans (`cd scandisk-0.7.0-linux-x64-portable`), puis lancer `./scandisk` (interface) ou `./scandisk-cli`. Rien à installer. Les préférences sont alors gardées à côté du binaire (`scandisk-preferences.json`). Le détail est dans la section Configuration. Prérequis : glibc 2.35 ou plus récente (Debian 12, Ubuntu 22.04, Fedora 36, Arch et CachyOS à jour), Wayland ou X11, libxkbcommon (et libxkbcommon-x11 sous X11), Vulkan ou OpenGL.

### Vérifier le téléchargement

Obligatoire avant de poursuivre après l'avertissement SmartScreen sous Windows, facultatif sinon. Téléchargez aussi `SHA256SUMS`.

- **Linux**, dans le dossier du téléchargement : `sha256sum -c --ignore-missing SHA256SUMS`. Le fichier téléchargé doit être marqué `OK`.
- **Windows**, dans PowerShell, depuis le dossier du téléchargement : `Get-FileHash -Algorithm SHA256 .\nom-du-fichier`. Comparez le condensé affiché avec celui de la ligne du fichier dans `SHA256SUMS` (les majuscules ne comptent pas).

## Configuration

| Situation | Fichier de préférences |
|---|---|
| Linux | `$XDG_CONFIG_HOME/scandisk/preferences.json`, sinon `~/.config/scandisk/preferences.json` |
| Windows, copie installée | `%APPDATA%\ScanDisk\preferences.json` |
| Version portable (aucun marqueur d'installation ; dossier inscriptible, ou `scandisk-preferences.json` déjà présent) | `scandisk-preferences.json` à côté de l'exécutable |

Les versions précédentes signalaient le mode portable par un `portable.txt` et nommaient les préférences `preferences.json`. Si `scandisk-preferences.json` manque et que `portable.txt` est présent, ScanDisk relit ce `preferences.json` à côté de l'exécutable, sans le supprimer.

ScanDisk garde l'état de la vérification des nouvelles versions dans `avis.json`, à côté de `preferences.json`. Le fichier `avis.lock` empêche deux instances de le modifier en même temps. En version portable, ces fichiers s'appellent `scandisk-avis.json` et `scandisk-avis.lock` et se trouvent à côté de l'exécutable.

`sh scripts/test-install-user.sh` vérifie `install-user.sh` dans un dossier jetable : marqueur déposé, anciennes préférences copiées, réglages existants jamais écrasés.

Sous Windows, une copie lancée « en tant qu'administrateur » peut lire directement la MFT NTFS, ce qui accélère en général beaucoup l'analyse d'un disque NTFS entier. Au lancement, `scandisk.exe` demande lui-même l'élévation à un administrateur (invite du contrôle de compte) ; si l'invite est refusée, il continue sans. Sans élévation, le parcours est classique. Dans les deux cas, les éléments inaccessibles sont signalés. Un partage réseau (`\\serveur\partage`, `smb://`, lecteur réseau) s'analyse toujours sans élévation, ni invite : la MFT n'y sert à rien, et une session élevée ne voit pas les lecteurs réseau de la session. `--no-mft` force le parcours classique.

## Ligne de commande

```bash
scandisk-cli / --depth 1 --top 20
scandisk-cli /home --pdf rapport.pdf --full-tree
scandisk-cli /srv --duplicates --html rapport.html
scandisk-cli /data --save avant.scandisk
scandisk-cli /data --compare avant.scandisk
scandisk-cli smb://nas/photos --top 20
scandisk-cli /srv/ancien --verify-copy /mnt/nouveau --verify-content
```

Un partage réseau s'analyse par son chemin (`\\serveur\partage` sous Windows, point de montage sous Linux) ou par son adresse `smb://serveur/partage`, avec l'interface comme avec `scandisk-cli`. Sous Windows, l'adresse devient `\\serveur\partage`. Sous Linux, ScanDisk prend le partage déjà ouvert par le gestionnaire de fichiers (gvfs, kio-fuse) ou monté en CIFS ; sinon, il demande de l'ouvrir d'abord, sans le monter lui-même.

Options : `--depth`, `--top` (10 par défaut), `--json`, `--csv`, `--html`, `--pdf` (`-` écrit JSON et CSV sur la sortie standard), `--full-tree`, `--with-files`, `--tree-depth`, `--save`, `--compare`, `--cross-mounts`, `--follow-links`, `--decimal`, `--allocated`, `--threads`, `--show-errors`, `--types`, `--ages`, `--duplicates`, `--copy-issues`, `--copy-time`, `--verify-copy`, `--verify-content`, `--download-online`, `--cleanup`, `--health`, `--pattern`, `--min-size`, `--older-than`, `--newer-than`, `--no-mft`, `--quiet`. Détail : `scandisk-cli --help`.

Codes de sortie : 0 si tout s'est bien passé, 1 en cas d'erreur (dossier ou copie introuvable, export impossible), 2 quand `--verify-copy` trouve la copie incomplète, 3 quand `--verify-content` ne trouve pas la copie incomplète, mais que le contenu de fichiers en ligne uniquement (OneDrive…) n'a pas été comparé. Pour autoriser leur téléchargement et comparer aussi ces fichiers, ajoutez `--download-online`. Un script de migration peut donc s'arrêter sur un code non nul.

## Construire depuis les sources

### Paquets Linux

```bash
sh packaging/source-tarball.sh            # dist/scandisk-<version>.tar.gz
cp dist/scandisk-0.7.0.tar.gz packaging/arch/
(cd packaging/arch && makepkg -si)
```

Pour un paquet diffusable, construire dans un conteneur (le `makepkg.conf` de CachyOS compile en `-C target-cpu=native`, ce qui peut planter ailleurs) :

```bash
sh packaging/build-in-container.sh arch      # dist/arch/
sh packaging/build-in-container.sh fedora    # dist/fedora/ (Fedora 44 par défaut)
```

### Installation utilisateur

```bash
cargo build --release -p scandisk-gui -p scandisk-cli
sh packaging/linux/install-user.sh
```

Le script pose le binaire dans `~/.local/bin/scandisk`, le lanceur, l'icône et le type de fichier `.scandisk` dans le profil de l'utilisateur, puis met à jour les bases du bureau. `packaging/linux/check-install.sh` ne sert pas ici : il vérifie une installation système (chemins `/usr`), depuis le conteneur de paquet.

Le script dépose le marqueur `scandisk-installe.txt` à côté du binaire. Cette copie utilise `$XDG_CONFIG_HOME/scandisk/preferences.json`, ou `~/.config/scandisk/preferences.json` par défaut. À la mise à jour d'une ancienne installation sans marqueur, le script copie les préférences de `~/.local/bin/scandisk-preferences.json` si la destination n'existe pas, sans supprimer l'original ni écraser les réglages existants. Une copie portable, sans marqueur et dans un dossier inscriptible, garde ses préférences à côté du binaire.

### Tous les livrables

- **Sources** : `sh packaging/source-tarball.sh` (et `--vendor` pour les crates, nécessaire hors ligne sous Fedora).
- **Portable Linux** : `sh packaging/linux/build-portable.sh` — conteneur Debian 12 par podman, pour que le binaire ne demande que la glibc 2.35.
- **Paquets** : `makepkg` pour Arch, `sh packaging/build-in-container.sh fedora` pour le RPM.
- **Windows** : `sh packaging/windows/build-windows.sh` (archive `.zip` et exécutable portable), `--installer` pour l'installateur Inno Setup sous Wine. Prérequis : `x86_64-pc-windows-gnu`, `mingw-w64-gcc`, `python3`.

Une nouvelle version se déclare dans `Cargo.toml`, `packaging/arch/PKGBUILD`, `packaging/fedora/scandisk.spec` et `packaging/windows/`.

## Développement

Workspace de trois crates : `scandisk-core` (le moteur, sans interface), `scandisk-cli` et `scandisk-gui` (egui).

```bash
cargo run -p scandisk-gui --release
cargo run -p scandisk-cli --release -- /
cargo test --workspace
cargo clippy --all-targets -- -D warnings
sh scripts/test-mounts.sh               # montages liés et sous-volumes btrfs
bash scripts/windows-vm/vm.sh test      # batterie de tests dans la VM Windows (QEMU)
```
