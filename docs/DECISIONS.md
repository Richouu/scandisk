# Journal des décisions techniques — ScanDisk

Format : date — décision — raison — alternatives écartées.

---

## 2026-11-10 — Phase 1 : moteur de scan (core + CLI)

### Nom des nœuds en `Box<OsStr>` (et non `Box<str>`)
- **Raison** : le cahier des charges demande `Box<str>`, mais aussi de ne jamais perdre les noms non UTF-8 sous Linux. Un `Box<str>` imposerait une conversion avec perte : le chemin reconstruit ne correspondrait plus au fichier réel (impossible de l'ouvrir ou de le supprimer ensuite). `Box<OsStr>` a la même taille (16 octets) et garde les octets exacts ; `to_string_lossy()` ne sert qu'à l'affichage et aux exports.
- **Écarté** : `Box<str>` avec une conversion avec perte ; `Box<str>` plus un drapeau « nom non UTF-8 » et une table annexe (plus complexe pour rien).

### Arène : `Node` de 64 octets, enfants insérés par lot
- `Node` = nom (16) + logique (8) + allouée (8) + date (8, sentinelle `i64::MIN` au lieu d'`Option`, qui aurait coûté 8 octets de plus) + parent, premier enfant, frère suivant (3 × u32) + fichiers et dossiers (2 × u32) + indicateurs (u8). Un test vérifie que la taille reste ≤ 64 octets.
- Chaque dossier lu insère tous ses enfants d'un seul coup, à des indices contigus. Le chaînage `next_sibling` du cahier des charges est conservé, ce qui permettra de trier sans déplacer les nœuds.
- **Mesuré** : environ 110 octets par entrée au total, noms et surcoût du processus compris (1,32 M d'entrées → 146 Mio de pic RSS). Cible < 150 respectée.

### Agrégation au fil de l'eau (pas de passe finale)
- Après chaque dossier lu, les totaux de ses enfants directs (fichiers seulement) sont ajoutés au dossier et à tous ses ancêtres, sous le même verrou que l'insertion. Le coût est O(profondeur) par dossier, négligeable.
- **Raison** : l'arbre partagé (`Arc<Mutex<Tree>>`) est cohérent à tout instant, ce qui donne l'affichage progressif de la phase 2 sans travail supplémentaire. Un scan annulé laisse aussi des totaux justes pour la partie déjà vue.
- **Écarté** : une passe ascendante après le scan (pas d'affichage progressif), ou des arbres locaux fusionnés à la fin (pic mémoire plus élevé).

### Parallélisme : `rayon::scope`, une tâche par dossier, un verrou par dossier
- Une tâche lit le dossier et les métadonnées de toutes ses entrées sans verrou, puis verrouille l'arbre une seule fois pour insérer le lot. Les sous-dossiers deviennent de nouvelles tâches.
- Le pool de threads est dédié au scan (`--threads`, 0 = tous les cœurs), pour ne pas gêner le pool global qu'utilisera l'interface.
- Les ensembles de déduplication (`seen_files`, `seen_dirs`) sont protégés par un `Mutex` et ne sont touchés que pour les fichiers avec `nlink > 1` (ou tous les fichiers en mode `--follow-links`).

### Taille d'un dossier = somme de son contenu
- La taille propre de l'inode d'un dossier (4 Kio sous ext4, index NTFS) n'est **pas** comptée. C'est le comportement de TreeSize et de l'Explorateur Windows.
- Conséquence : `du` compte en plus les blocs des dossiers. Sur btrfs, où ces blocs valent 0, les totaux sont identiques à l'octet près (voir plus bas).
- **À valider avec toi** : on pourrait ajouter ces blocs à la seule taille allouée, si tu veux coller à `du` sur ext4.

### Points de montage : table `/proc/self/mountinfo` plutôt que `st_dev`
- Sous Linux, un dossier est un point de montage s'il figure dans `mountinfo` (chemins comparés au chemin canonique de la racine).
- **Raison** :
  1. Les **sous-volumes btrfs** (CachyOS par défaut, snapper, Docker…) ont un `st_dev` différent sans être des montages. `du -x` les exclut à tort, alors qu'ils font partie du même système de fichiers et que l'utilisateur veut les voir.
  2. Les **montages liés (bind mounts)** ont le même `st_dev` : `st_dev` ne les voit pas et ils seraient comptés deux fois.
- Les montages réseau sont reconnus par leur type dans `mountinfo` (nfs, cifs, smb3, sshfs, rclone, davfs, 9p, ceph…). Ils sont toujours ignorés, même avec `--cross-mounts`. Même chose pour `/proc`, `/sys`, `/dev` et `/run`.
- Avec `--cross-mounts`, chaque dossier n'est parcouru qu'une fois, comme avec `--follow-links` : un montage lié réexpose un dossier déjà compté, avec le même `(dev, ino)`. Bug trouvé et corrigé le 2026-11-10 grâce à `scripts/test-mounts.sh` (280 000 octets obtenus au lieu de 180 000).
- Repli sur la comparaison `st_dev` si `mountinfo` est illisible (autres Unix), et en complément quand on suit les liens (les chemins ne sont alors plus canoniques).
- Windows : les autres volumes ne sont joignables que par des jonctions ou des dossiers de montage, qui sont des points d'analyse jamais suivis par défaut. Aucune comparaison n'est donc nécessaire.

### `--one-file-system` accepté mais redondant
- La règle 4 du cahier des charges fait de « même système de fichiers » le comportement **par défaut**. L'option `--one-file-system` (`-x`, comme `du`) est acceptée par habitude mais ne change rien. C'est la nouvelle option `--cross-mounts` qui active la traversée.

### Liens durs
- Unix : clé `(st_dev, st_ino)`, uniquement si `nlink > 1`. Windows : clé `(numéro de série du volume, index de fichier)` via `GetFileInformationByHandle`.
- La première occurrence rencontrée compte. Les suivantes restent visibles avec leur taille, mais portent l'indicateur `HARDLINK_DUP` et sont exclues des totaux et du top N. Avec le scan parallèle, *quelle* occurrence compte peut varier d'un scan à l'autre, mais les totaux, eux, ne varient pas.

### `--follow-links`
- Les liens vers des fichiers sont dédupliqués par identité (tous les fichiers, pas seulement `nlink > 1`). Les dossiers ne sont parcourus qu'une fois (`seen_dirs`, protection contre les boucles). Un dossier atteint une seconde fois porte l'indicateur `SKIPPED`.
- Limite : en parallèle, le contenu peut apparaître sous le lien plutôt que sous le dossier réel. Les totaux restent justes.

### Windows : tailles allouées
- La taille allouée de **chaque** fichier est la taille compressée (`FileCompressionInfo`), lue sur la poignée que l'on ouvre de toute façon pour les liens durs, puis arrondie au cluster du volume racine (`GetDiskFreeSpaceW`). Si la poignée ne donne rien, on se rabat sur `GetCompressedFileSizeW`.
- **Correction du 2026-11-10, trouvée dans la VM Windows.** Au départ, l'appel était réservé aux fichiers marqués compressés, creux, points d'analyse ou cloud. Or le pilote WOF **masque** à la fois l'attribut « point d'analyse » et l'attribut « compressé » : après `compact /exe`, le fichier n'affiche que `Archive`, alors que `GetCompressedFileSizeW` renvoie 598 016 octets au lieu de 16 Mio.
  - Sur `C:\Windows` (Server 2025), la taille allouée passe de 12,2 Gio (faux) à **7,5 Gio**.
  - Premier correctif : appeler `GetCompressedFileSizeW` (par le chemin) pour chaque fichier. Juste, mais le scan est passé de 2,95 s à 5,0 s à cache chaud, car chaque fichier était ouvert deux fois.
  - **Optimisation mesurée et retenue** : lire la taille compressée sur la poignée déjà ouverte. Le banc de la VM a comparé trois variantes à la référence `GetCompressedFileSizeW`, fichier par fichier (System32, puis les cas de test) : par le chemin (5,0 s), sur la poignée ouverte avec `FILE_FLAG_OPEN_REPARSE_POINT` (**3,0 s**), et sur une poignée qui suit les points d'analyse (3,1 s). Le total est identique dans les trois cas : 8 087 306 240 octets alloués sur `C:\Windows`. Le pilote WOF répond correctement même quand on ouvre le point d'analyse lui-même. On garde donc la variante avec `FILE_FLAG_OPEN_REPARSE_POINT`, la plus prudente : elle n'ouvre jamais la cible d'un placeholder cloud.
- Une seule poignée par fichier (`FILE_READ_ATTRIBUTES`, `FILE_FLAG_OPEN_REPARSE_POINT`) donne l'identité, le nombre de liens et la taille compressée : le parcours du dossier ne fournit pas ces informations. C'est le coût principal sous Windows. La lecture de la MFT est prévue en phase 7.
- Fichiers OneDrive « à la demande » : on n'ouvre jamais leur contenu, donc aucun téléchargement. L'indicateur `CLOUD` est posé d'après `RECALL_ON_DATA_ACCESS`, `RECALL_ON_OPEN` ou `OFFLINE`.
- Limite connue : les très petits fichiers résidents dans la MFT (< ~700 octets) sont affichés à 1 cluster alloué, alors qu'ils n'occupent réellement aucun cluster.
- Chemins longs : préfixe `\\?\` (et `\\?\UNC\`) ajouté pour les appels FFI ; la bibliothèque standard le gère pour ses propres appels.

### Limite connue sous Linux : compression btrfs invisible
- Sur btrfs avec `compress=zstd` (ton cas), `st_blocks` renvoie la taille **non compressée**. La taille allouée affichée est donc celle que donne `du`, pas l'occupation réelle après compression.
- La mesure exacte demanderait les ioctl `FIEMAP` / btrfs (ce que fait `compsize`). C'est à évaluer en phase 7, et c'est plus coûteux.

### Dépendances
- Toutes les dépendances viennent de la liste autorisée : `rayon`, `crossbeam-channel`, `thiserror`, `anyhow`, `serde`, `serde_json`, `csv`, `chrono` (dates de l'export CSV), `clap` et `windows-sys`.
- **Pas de `tempfile`** : les tests utilisent un petit `TempDir` maison (environ 20 lignes) pour ne pas ajouter de dépendance non validée.
- **Pas de `humansize`** : il ne sait pas produire les unités françaises (« Kio », virgule décimale). Un formateur maison d'environ 30 lignes est testé dans `units.rs`.
- **Pas de `nix` ni de `rustix`** : `std::os::unix::fs::MetadataExt` suffit (`blocks`, `dev`, `ino`, `nlink`).

### Export
- JSON imbriqué, écrit en flux sans copie de l'arbre, avec un champ `format: 1` pour versionner. Les indicateurs utilisent des identifiants anglais stables.
- CSV à plat, séparateur `;` (ouvrable directement dans Excel en français), tailles en octets bruts, date locale `AAAA-MM-JJ HH:MM:SS`.
- `--depth` limite aussi la profondeur exportée s'il est précisé. Sinon, tout l'arbre est exporté.

### Chaînes affichées
- Toutes les chaînes vues par l'utilisateur (unités, erreurs, CLI, en-têtes CSV) sont dans `scandisk-core/src/text.rs`, pour que l'interface graphique puisse les réutiliser.

---

## Benchmarks

Machine : processeur x86-64 à 8 cœurs (16 threads), NVMe, btrfs avec compression.
Toutes les mesures sont faites **cache chaud** : vider le cache demande les droits root, à refaire avec `sync; echo 3 | sudo tee /proc/sys/vm/drop_caches`.

| Cible | Entrées | ScanDisk (8 threads) | ScanDisk (1 thread) | `du -sx` |
|---|---|---|---|---|
| `/usr` | 495 867 fichiers + 25 322 dossiers | **0,067 s** | 0,337 s | 0,290 s |
| `/home/raphael` | 1 214 748 fichiers + 109 871 dossiers | **0,188 s** | — | — |

Pic mémoire (RSS) pour `/home/raphael` : 146 Mio, soit environ 110 octets par entrée.

### Vérification d'exactitude sur `/usr`
Comparaison avec un script Python indépendant (`lstat`, sans suivre les liens, même `st_dev`, liens durs dédupliqués) et avec `du` :

| | ScanDisk | Référence Python | `du -sxB1` / `du -sxb` |
|---|---|---|---|
| Taille logique | 19 850 029 981 | 19 850 029 981 | 19 850 029 981 |
| Taille allouée | 21 200 945 152 | 21 200 945 152 | 21 200 945 152 |
| Fichiers / dossiers | 495 867 / 25 322 | 495 867 / 25 322 | — |

### Points de montage (`scripts/test-mounts.sh`, sans droits root)
Le script crée un espace de noms de montage isolé (`unshare -rm`) avec `data/` (100 000 o), un sous-volume btrfs (30 000 o), un tmpfs (50 000 o) et un montage lié de `data/`.

| | ScanDisk | `du -sxb` |
|---|---|---|
| Par défaut | **130 000** (data + sous-volume) | 200 000 (compte le montage lié en double, ignore le sous-volume) |
| `--cross-mounts` | **180 000** (+ tmpfs, montage lié compté une fois) | — |

### Autre distribution : conteneur Fedora 44 (podman)
Les binaires de test sont compilés sur l'hôte puis exécutés dans le conteneur (overlayfs, utilisateur root). Les 22 tests passent ; le test « dossier illisible » se désactive de lui-même sous root, comme prévu. Le scan du `/usr` du conteneur est identique à `du -sxb` et `du -sxB1` (182 356 186 et 193 941 504 octets).

### Windows : VM Windows Server 2025 (`scripts/windows-vm/vm.sh`)
VM QEMU/KVM installée sans intervention : 4 processeurs virtuels, 6 Gio de mémoire, disque SATA émulé (image brute sur le NVMe de l'hôte), sans réseau. Les fichiers passent par une clé USB virtuelle FAT32. `vm.sh test` recompile, démarre la VM sans écran, exécute `run-tests.ps1` et rapatrie les résultats ; compter 2 à 3 minutes.

Chaque taille allouée est comparée à une référence calculée directement par l'API Win32, depuis PowerShell, sans passer par ScanDisk.

| Cas | Résultat |
|---|---|
| Tests cargo (unitaires et intégration) | OK |
| Compression NTFS (16 Mio) | OK : 2 097 152 alloués = référence |
| Compression WOF / CompactOS (16 Mio) | OK : 598 016 alloués = référence (échouait avant la correction) |
| Fichier creux (256 Mio) | OK : 0 alloué = référence |
| Liens durs (3 noms) | OK : comptés une fois, 2 doublons |
| Chemin de 489 caractères | OK : aucune erreur |
| Jonction en boucle, jonction et lien symbolique vers l'extérieur | OK : non suivis par défaut ; avec `-L`, boucle stoppée et cible comptée une fois |
| Attribut hors ligne (comme les placeholders OneDrive) | OK : indicateur `cloud` |
| Dossier interdit (refus pour Tout le monde) | OK : 1 erreur, scan poursuivi |
| Fichier ouvert sans partage par un autre processus | OK : lu sans erreur |
| Taille allouée de **chaque** fichier de System32 comparée à `GetCompressedFileSizeW` | OK : 19 958 fichiers, 0 écart. 4 alias d'exécution d'applications sont ignorés (la référence échoue sur eux), ainsi que les journaux modifiés pendant le test |

Benchmark dans la VM, après correction WOF :

| Cible | Entrées | Premier passage après démarrage | Cache chaud |
|---|---|---|---|
| `C:\Windows` | 152 758 fichiers + 34 011 dossiers | 8,9 s | **3,0 s** (≈ 60 000 éléments/s) |
| `C:\` | 158 036 fichiers + 35 411 dossiers | — | 3,3 s, 17 erreurs d'accès (dossiers système protégés, normal) |

Ces chiffres valent pour une VM à 4 processeurs virtuels : une vraie machine ira plus vite. Le coût dominant reste l'ouverture d'une poignée par fichier pour les liens durs (voir plus haut), d'où l'intérêt de la lecture de la MFT en phase 7.

Non couvert par la VM : les vrais fichiers OneDrive « à la demande », qui demandent un compte OneDrive connecté.
