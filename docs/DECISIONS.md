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
- Sur btrfs avec `compress=zstd`, `st_blocks` renvoie la taille **non compressée**. La taille allouée affichée est donc celle que donne `du`, pas l'occupation réelle après compression.
- La mesure exacte demanderait les ioctl `FIEMAP` / btrfs (ce que fait `compsize`). C'est à évaluer en phase 7, et c'est plus coûteux.

### Dépendances
- Toutes les dépendances viennent de la liste autorisée : `rayon`, `crossbeam-channel`, `thiserror`, `anyhow`, `serde`, `serde_json`, `csv`, `chrono` (dates de l'export CSV), `clap` et `windows-sys`.
- **Pas de `tempfile` pour les tests de la phase 1** : ils utilisent un petit `TempDir` maison. Pour les sauvegardes atomiques, voir la décision du 25 novembre 2026.
- **Pas de `humansize`** : il ne sait pas produire les unités françaises (« Kio », virgule décimale). Un formateur maison d'environ 30 lignes est testé dans `units.rs`.
- **Pas de `nix` ni de `rustix`** : `std::os::unix::fs::MetadataExt` suffit (`blocks`, `dev`, `ino`, `nlink`).

### Export
- JSON imbriqué, écrit en flux sans copie de l'arbre, avec un champ `format: 1` pour versionner. Les indicateurs utilisent des identifiants anglais stables.
- CSV à plat, séparateur `;` (ouvrable directement dans Excel en français), tailles en octets bruts, date locale `AAAA-MM-JJ HH:MM:SS`.
- `--depth` limite aussi la profondeur exportée s'il est précisé. Sinon, tout l'arbre est exporté.

### Chaînes affichées
- Toutes les chaînes vues par l'utilisateur (unités, erreurs, CLI, en-têtes CSV) sont dans `scandisk-core/src/text.rs`, pour que l'interface graphique puisse les réutiliser.

---

## 2026-11-10 — Phase 2 : interface graphique de base

### Pile graphique : `eframe` 0.37 avec son moteur de rendu par défaut (wgpu)
- **Raison** : wgpu bascule sur un rendu logiciel quand il n'y a pas de carte graphique. Vérifié dans la VM Windows Server 2025, qui n'a qu'un adaptateur d'affichage de base : l'interface démarre et s'affiche (capture `results/gui.png`).
- **Écarté** : le moteur `glow` (OpenGL). Son binaire est plus petit, mais il échoue sur les machines où OpenGL se limite au pilote logiciel 1.1 de Windows (VM, serveurs, vieux postes), soit exactement le terrain d'un technicien.
- Binaire Linux en release : environ 19 Mio. Il fonctionne sous Wayland et sous X11 (vérifiés tous les deux sur KDE Plasma).

### Pas de nouvelle dépendance hors liste
- **Tableau dessiné à la main** (`view.rs`) plutôt qu'`egui_extras`, qui n'est pas dans la liste. On garde le contrôle complet du rendu (barres de pourcentage, triangles, alternance des lignes) et seules les lignes visibles sont dessinées (`ScrollArea::show_rows`).
- **« Afficher dans le gestionnaire de fichiers » sans la feature `reveal` d'`opener`**, qui tirerait `zbus` :
  - Windows : `explorer.exe /select,"chemin"`.
  - Linux : l'interface D-Bus standard `org.freedesktop.FileManager1.ShowItems` via `gdbus` (Dolphin, Nautilus, Nemo…), avec repli sur l'ouverture du dossier.
  - Le tout est lancé dans un thread, pour ne jamais figer l'interface.
- **`rfd` avec le portail XDG uniquement** : pas de dépendance GTK, et le sélecteur natif du bureau est utilisé (KDE, GNOME).
- **`rustix`**, déjà autorisé, sert à `statvfs` pour l'espace des volumes.
- **Icône dessinée par le code** (`icon.rs`, sans fichier image) :
  - elle sert d'icône de fenêtre ;
  - `build.rs` en tire un `.ico` en BMP 32 bits, compilé avec le manifeste par `windres` (MinGW) ou `rc.exe` (MSVC), sans crate de ressources ;
  - le manifeste déclare `asInvoker`, la prise en charge DPI PerMonitorV2, `longPathAware`, la page de code UTF-8 et les contrôles communs v6.

### Vue arborescente paresseuse
- Seuls les dossiers dépliés produisent des lignes ; leurs enfants sont triés au moment de la construction. Pendant un scan, les lignes sont reconstruites toutes les 400 ms, car les tailles bougent ; sinon, uniquement après un changement (dépliage, tri, réanalyse, corbeille).
- Le tri par nom ignore la casse (exigence Windows). Par défaut, les tailles et les nombres sont triés en ordre décroissant, et le nom de A à Z.
- Navigation au clavier : ↑ et ↓ pour changer de ligne, ← pour replier ou remonter au parent, → et Entrée pour déplier.
- La flèche de tri est **dessinée** et non écrite avec un glyphe : `⏷` s'affichait en carré vide sous Windows, faute de police qui le contienne.

### Réanalyser un dossier et envoyer à la corbeille : modification de l'arbre
- `Tree::graft(id, sous_arbre)` remplace le contenu d'un dossier par un nouveau scan de ce dossier, puis corrige les totaux de tous ses ancêtres. `Tree::detach(id)` retire un élément mis à la corbeille et soustrait sa contribution.
- **Choix** : les nœuds remplacés ou retirés **restent dans l'arène**, détachés. Les `NodeId` déjà distribués (sélection, dossiers dépliés) restent donc valides, et rien n'est copié. Contrepartie : une réanalyse répétée laisse de la mémoire morte, et les parcours globaux passent par `Tree::descendants` au lieu de `Tree::iter`.
- **Écarté** : compacter l'arène après chaque modification. Cela invaliderait tous les identifiants et coûterait un parcours complet ; c'est à reconsidérer si la mémoire morte devient gênante (mesurer d'abord).
- **Limite connue** : un fichier qui a un lien dur à l'intérieur du dossier réanalysé **et** un autre à l'extérieur peut être compté deux fois après la réanalyse, car la déduplication ne voit que le nouveau scan. Une réanalyse complète corrige le total.
- La corbeille passe par la crate `trash` (depuis la 0.5.1 : `IFileOperation` sous Windows, renommage dans une corbeille freedesktop du même système de fichiers sous Linux) : jamais de suppression définitive sans la confirmer explicitement (voir « Suppression définitive confirmée »), une boîte de confirmation est toujours affichée, et c'est interdit pendant un scan et sur la racine.

### Volumes
- Linux : `mountinfo`, en ne gardant que les systèmes de fichiers réels ou réseau, hors pseudo-systèmes (`/run` est masqué, sauf `/run/media`).
  - Le type « amovible » vient de sysfs : drapeau `removable` du disque, ou bus USB ou MMC.
  - La première version supposait « sous `/mnt`, donc amovible », ce qui classait à tort un NVMe interne monté sur `/mnt/data`.
- Windows : `GetLogicalDriveStringsW`, `GetDriveTypeW`, `GetDiskFreeSpaceExW` et `GetVolumeInformationW`. Les lecteurs optiques vides sont masqués.
- La liste est construite dans un thread, car un montage réseau injoignable peut bloquer `statvfs` ou `GetDiskFreeSpaceExW`.

### Tests de l'interface sans fenêtre
- egui est exécuté sans écran (`Context::run_ui`) avec des clics et des touches simulés : déplier par le triangle, trier par l'en-tête, naviguer au clavier, ouvrir le menu contextuel, réanalyser un dossier modifié sur le disque, envoyer à la corbeille. Les fichiers de test mis à la corbeille sont ensuite purgés.
- Sous Windows (VM), la suite comprend en plus le lancement réel de `scandisk.exe C:\Windows` et une capture d'écran.

### Linux : intégration au bureau (facultative)
- `packaging/linux/install-user.sh` installe, sans droits root, le binaire dans `~/.local/bin`, plus un lanceur `.desktop` et une icône SVG. Sous Wayland, c'est le seul moyen d'afficher l'icône de ScanDisk (le compositeur l'associe par l'`app_id` `scandisk`). Sans installation, le binaire seul fonctionne.

## 2026-11-10 — Répartition par type de fichiers (avancée de la phase 4, à ta demande)

Demandée explicitement avant la validation de la phase 2. Elle reprend le point « Stats par extension, catégories regroupées » de la phase 4, dans des modules séparés (`categories.rs`, `types_view.rs`) pour rester facile à relire. La treemap (phase 3) n'est pas commencée.

### Classement
- Extension en minuscules (`Path::extension`). Ainsi `Boîte.PST` donne `pst`, et `archive.tar.gz` donne `gz` (archive). Sont classés « sans extension » les fichiers cachés du type `.bashrc` et les extensions de plus de 12 caractères.
- Douze catégories, chaque extension n'appartenant qu'à une seule (vérifié par un test) :
  - Vidéos ; Images et photos ; Musique et audio ;
  - Archives et fichiers compressés ;
  - **Messagerie** (`pst`, `ost`, `msg`, `eml`, `mbox`, `nsf`, `olm`…) ;
  - Documents ;
  - Images disque et machines virtuelles (`iso`, `vhdx`, `vmdk`, `qcow2`, `wim`…) ;
  - Programmes et installateurs ; Bases de données ; Sauvegardes ;
  - Temporaires, caches et journaux ;
  - Autres.
- Mêmes règles que les totaux des dossiers : les dossiers et les doublons de liens durs sont exclus. Le total par type est donc égal à la taille du dossier analysé (vérifié par un test).
- **Écarté** : détecter le type par le contenu (nombres magiques). Ce serait beaucoup plus lent (une ouverture et une lecture par fichier) pour un gain faible sur les cas visés (Outlook, archives, vidéos).

### Interface
- Onglet « Types de fichiers » :
  - à gauche, les catégories triées par taille (selon la taille de référence des options), dépliables en extensions ;
  - à droite, les **200 plus gros fichiers** de la catégorie ou de l'extension sélectionnée, avec le même menu contextuel que l'arborescence, plus « Afficher dans l'arborescence ». Un double-clic y mène aussi : l'arbre se déplie jusqu'au fichier et le sélectionne.
- Dans l'arborescence, clic droit sur un dossier → « Types de fichiers de ce dossier » limite la répartition à ce dossier.
- Les statistiques sont calculées à la fin de l'analyse, puis mises en cache. Elles sont recalculées après une réanalyse, une mise à la corbeille ou un changement de taille de référence. Pendant un scan, l'onglet affiche simplement un message d'attente. Mesuré sur un dossier personnel (1,25 million de fichiers) : calcul instantané à l'œil.
- `scandisk --types <dossier>` ouvre directement cet onglet ; `scandisk-cli --types` affiche la même répartition dans le terminal.
- **Bug trouvé à l'écran et corrigé** : le tableau des types était vide. Sa zone héritait de la disposition horizontale du conteneur, si bien que la liste se plaçait à côté de l'en-tête, avec une largeur nulle. Le test sans fenêtre ne l'avait pas vu, car il vérifiait seulement que les lignes existaient. Les tests vérifient maintenant que les lignes ont une largeur réelle.

## 2026-11-10 — Lisibilité de l'interface

- **Thème** (`style.rs`) : couleur d'accent turquoise reprise de l'icône (sélection, barres), textes agrandis (corps 14,5 pt), espacements et coins arrondis plus généreux, fonds légèrement contrastés en clair comme en sombre. Le choix Système / Clair / Sombre est dans Options (pas encore mémorisé : préférences prévues en phase 6).
- **Bandeau de résumé** en haut d'une analyse : chemin, puis des cartes Taille, Allouée, Fichiers, Dossiers et Erreurs. Au survol, la carte des erreurs liste les 25 premiers éléments inaccessibles. La barre d'état se limite désormais à la progression, puis à la durée, sans répéter ces chiffres.
- **Couleur et icône par catégorie de fichiers**, partout :
  - pastille colorée et barres dans l'onglet Types, plus une barre de répartition empilée cliquable en haut de l'onglet ;
  - icône selon le type dans l'arborescence (vidéo, archive, messagerie…).
- **Contraste du texte** : le gris par défaut d'egui manquait de contraste sur fond sombre (retour utilisateur). Les couleurs sont maintenant fixées : texte quasi blanc et texte secondaire gris clair en thème sombre, texte quasi noir et secondaire gris foncé en thème clair.
- **Loupe** dans la barre d'outils (`🔍−`, pourcentage cliquable qui ramène à 100 %, `🔍+`), plus **Ctrl + molette** (et le pincement du pavé tactile). Le zoom est borné de 70 % à 250 % ; Ctrl +, Ctrl − et Ctrl 0 sont gérés par eframe. Comme tout le reste est en points, le zoom agrandit l'interface entière, y compris les tableaux dessinés à la main. Il n'est pas encore mémorisé entre deux lancements (phase 6).
- **Pourcentages** : une barre fine, et le texte à droite. Le texte posé sur la barre devenait illisible quand celle-ci passait sous les chiffres.
- **Arborescence** : lignes plus hautes (24 px), valeurs nulles atténuées, chemin complet en bulle d'aide au survol.
- **Accueil** :
  - titre, pourcentage d'occupation, barre qui passe à l'orange au-delà de 75 % et au rouge au-delà de 90 % ;
  - deux colonnes quand la fenêtre est large ;
  - **une carte par disque** : les points de montage d'un même périphérique (sous-volumes btrfs `/`, `/home`, `/var/log`…) deviennent des pastilles cliquables dans la carte, avec une pastille « +N » s'ils ne tiennent pas tous. Le regroupement ne se fait que sur les périphériques `/dev/…` de même espace, jamais sur les noms de volumes Windows, qui peuvent se répéter (vérifié par un test).

## 2026-11-11 — Phase 3 : carte des tailles (treemap)

### Algorithme
- *Squarified* (Bruls, Huizing et van Wijk, 2000) dans `scandisk-core/src/treemap.rs`. C'est de la géométrie pure, sans dépendance graphique, testée : aires proportionnelles, aucun chevauchement, couverture complète, carrés pour des poids égaux, rapport d'aspect inférieur à 4 sur 40 poids décroissants, poids nuls et zone vide.
- La disposition imbriquée est calculée dans l'interface (`treemap_view.rs`), **en largeur** : si la limite de 60 000 rectangles est atteinte, ce sont les niveaux les plus profonds qui manquent, jamais un dossier entier du premier niveau.
- Les rectangles de moins de 2 px ne sont ni calculés ni dessinés : leur place reste visible comme fond du dossier parent.
- **Mesuré** sur un dossier personnel (1,38 million d'entrées) : 9 101 rectangles calculés en 7,5 ms. La disposition est mise en cache tant que la zone, la racine affichée, la taille de référence et l'arbre ne changent pas. Une image ordinaire ne fait donc que dessiner les rectangles déjà calculés.
- **Pendant un scan, la carte n'est ni calculée ni dessinée** : un message d'attente la remplace jusqu'à la fin de l'analyse. Dans la VM Windows, une première version la recalculait chaque seconde en tenant le verrou de l'arbre ; `C:\\Windows` n'était toujours pas fini au bout de 20 s, contre environ 9 s sans la carte. L'arborescence reste progressive, comme le demande la phase 2.

### Présentation
- Fichiers colorés par catégorie (mêmes couleurs que l'onglet Types), avec une légère variation de teinte selon la profondeur pour que les blocs voisins restent distincts. Le nom s'affiche sur les grands rectangles, en noir ou blanc selon la luminosité du fond.
- Dossiers en cadres, à fond alterné selon la profondeur. **Seuls les trois premiers niveaux portent un titre**, et seulement à partir de 80×48 px. Une première version titrait tous les niveaux : les bandeaux imbriqués (`share › Steam › steamapps › common…`) mangeaient la place des fichiers.
- La carte est sous l'arborescence, et l'interrupteur « Carte des tailles » l'affiche ou la masque. Le séparateur se déplace à la souris et garde une **proportion** (50 % par défaut). Avec un panneau de hauteur fixe, la carte restait minuscule quand la fenêtre était agrandie après son ouverture.

### Interactions — écart volontaire au cahier des charges
- Le cahier des charges prévoit « clic = zoom dans le dossier ». **Choix retenu** :
  - **clic = sélection**, synchronisée avec l'arborescence, qui se déplie et défile jusqu'à l'élément ;
  - **double-clic = entrer dans le dossier** (ou dans le dossier du fichier double-cliqué) ;
  - **clic droit** = « Entrer dans ce dossier » et les actions habituelles.
- **Raison** : dans une carte, les fichiers couvrent presque toute la surface. Avec « clic = zoom », il serait impossible de sélectionner un fichier, et chaque clic changerait la vue. C'est aussi le comportement de WinDirStat et de TreeSize.
- La synchronisation joue dans les deux sens : l'élément sélectionné dans l'arborescence est encadré dans la carte (cadre noir et blanc, visible sur toutes les couleurs).
- Survol : bulle avec le nom, le chemin, la taille et la part de la vue. Fil d'Ariane cliquable de la racine de l'analyse jusqu'au dossier affiché.
- Testé sans fenêtre : clic → sélection dans l'arborescence, double-clic → entrée dans le dossier et dépliage de l'arborescence, fil d'Ariane → retour à la racine, carte masquée.

## 2026-11-11 — Phase 4 : analyses (âge, recherche, filtres)

La répartition par type avait été avancée le 2026-11-10 (section plus haut). Cette étape ajoute le reste de la phase 4.

### Moteur (`filter.rs`)
- **Tranches d'âge** de la dernière modification : moins d'un mois, 1–6 mois, 6–12 mois, 1–3 ans, plus de 3 ans, avec un mois compté pour 30 jours et une année pour 365. Les dates futures (horloge déréglée, fichiers copiés depuis un autre fuseau) comptent comme récentes. Une tranche « Date inconnue » n'apparaît que si elle n'est pas vide. Le total des tranches est égal à la taille du dossier (vérifié par un test sur des fichiers datés avec `File::set_modified`).
- **Filtre combiné** `FileFilter` : motif de nom, taille minimale (selon la taille de référence choisie), ancienneté (« modifié il y a moins / plus de N jours » ; une date inconnue n'est jamais retenue par « plus de ») et catégorie. `search` renvoie le total de **tous** les fichiers retenus et les N plus gros.
- **Motifs sans dépendance** (`globset` n'est pas dans la liste autorisée) :
  - `*` et `?`, plusieurs motifs séparés par `;` ou `,`, sans tenir compte de la casse ;
  - correspondance en temps linéaire (retour arrière sur la dernière étoile) ;
  - **un motif sans joker cherche le texte n'importe où dans le nom** : « rapport » trouve « Rapport_2024.pdf ». C'est ce qu'attend quelqu'un qui tape un mot, plutôt qu'une correspondance exacte du nom entier.
- **Tailles saisies** (`units::parse_size`) : virgule ou point décimal. `K`, `M`, `G`, `T` et `Kio`, `Mio`… sont binaires ; `Ko`, `Mo`, `Go`, `To` (et `KB`, `MB`…) sont décimaux, cohérents avec l'affichage.
- La recherche des plus gros fichiers existait en deux exemplaires (tout l'arbre, et par type) ; elle est devenue une seule fonction à critère, `largest_files_where`.

### CLI
- `--ages` affiche la répartition par âge.
- `--pattern`, `--min-size`, `--older-than JOURS` et `--newer-than JOURS` filtrent la liste `--top` et affichent le nombre et la taille totale des fichiers trouvés. Exemple réel : `--pattern '*.zip;*.rar' --min-size 1G` trouve 11 fichiers pour 94,7 Gio dans un dossier personnel.

### Interface
- Onglet **« Âge des fichiers »** : tranches colorées du turquoise (récent) au rouge (très ancien) ; un clic sur une tranche liste ses 200 plus gros fichiers.
- Onglet **« Recherche »** :
  - filtres nom, taille minimale (en rouge, avec une explication au survol, si la saisie est illisible ; le dernier résultat valide reste alors affiché), date (préréglages) et type ;
  - total des fichiers trouvés et part de l'analyse, puis les 500 plus gros ;
  - la recherche n'est relancée que si un critère change.
- La liste de fichiers (colonnes, sélection, double-clic vers l'arborescence, menu contextuel) est un composant partagé par les onglets Types, Âge et Recherche (`file_list.rs`).
- Lancement direct sur un onglet : `scandisk --types | --ages | --search <dossier>`.
- **À savoir** : le nombre de fichiers de la recherche (1 213 938 sur un dossier personnel) est inférieur à celui du résumé (1 268 570). La recherche ne compte pas les doublons de liens durs ni les liens symboliques, comme les totaux de taille. Les tailles, elles, concordent (100 %).

## 2026-11-11 — Phase 5 : doublons

### Entonnoir (`scandisk-core/src/duplicates.rs`)
1. **Taille exacte** : regroupement sans aucune lecture disque ; seuls les fichiers dont au moins un autre a exactement la même taille deviennent candidats.
2. **Empreinte des 64 premiers Kio** (`blake3`, dépendance de la liste autorisée). Les fichiers de 64 Kio au plus sont alors entièrement lus : leurs groupes sont définitifs.
3. **Empreinte complète**, seulement pour les gros fichiers dont le début coïncide encore. Lecture par blocs de 1 Mio.
- **Écartés** :
  - fichiers vides ;
  - liens durs supplémentaires : c'est le même fichier, déjà exclu des totaux ;
  - liens symboliques ;
  - éléments en erreur d'accès ;
  - **fichiers « en ligne uniquement »** (OneDrive…) : lire leur contenu déclencherait leur téléchargement.
- **Fichiers modifiés depuis le scan** : la taille est revérifiée à l'ouverture. Un fichier modifié, supprimé, verrouillé ou illisible est écarté et compté, sans interrompre la recherche.
- **Lecture seule** : aucun fichier n'est jamais modifié.
- **Parallélisme** : 4 lectures simultanées dans un pool dédié. C'est assez pour un SSD, sans écrouler un disque dur à plateaux par des accès dispersés. À mesurer sur un vrai disque dur avant d'affiner.
- **Hors du verrou de l'arbre** : `collect_candidates` relève les candidats (identifiants, chemins, tailles) en un instant, sous le verrou ; `find_duplicates` lit ensuite les fichiers sans toucher à l'arbre, dans un autre thread pour l'interface. Les résultats peuvent donc viser des éléments retirés entre-temps (corbeille, réanalyse) : l'affichage ne garde que les fichiers encore présents (`Tree::is_attached`) et masque les groupes devenus inutiles.
- **Espace récupérable** d'un groupe = taille × (nombre d'exemplaires − 1).
- **Testé** sur un cas piège : deux copies identiques, un faux doublon qui ne diffère qu'au **dernier** octet (éliminé seulement à l'étape complète), un autre qui diffère dès le premier octet (éliminé à l'étape partielle), petits fichiers identiques, fichiers vides, lien dur, lien symbolique, fichier modifié après le scan, annulation.

### Mesure réelle
Sur un dossier personnel (1,27 million de fichiers), avec une taille minimale de 1 Mio : **1 503 groupes, 23,3 Gio récupérables**, en 9 à 11 s. Seuls 22 097 fichiers ont été lus sur 64 Kio, et 5 548 en entier. Par exemple : `Valheim-SteamRIP.com.rar` en double dans Downloads (5,9 Gio), et une DLL d'AMD copiée dans 12 préfixes Proton (689 Mio).

### Interface et CLI
- Onglet **« Doublons »** :
  - taille minimale (1 Mio par défaut, pour ne pas lire des milliers de petits fichiers) ;
  - progression par étape, avec le nombre de fichiers lus et le volume ;
  - groupes triés par espace récupérable, dépliables, avec l'icône du type de fichier ;
  - sur chaque fichier : double-clic vers l'arborescence, clic droit pour les actions (corbeille, afficher, copier).
- `scandisk --duplicates <dossier>` lance la recherche dès la fin de l'analyse.
- `scandisk-cli --duplicates` (taille minimale avec `--min-size`, 1 Mio par défaut ; `--top` règle le nombre de groupes affichés).
- **Pas de sélection automatique de l'exemplaire à garder** : c'est un choix à faire au cas par cas (quel dossier est le « bon » ?). La suppression reste une mise à la corbeille, fichier par fichier, avec confirmation.

## 2026-11-11 — Phase 6 : export, analyses enregistrées, préférences

### Format d'enregistrement maison plutôt que `bincode` (écart au cahier des charges, à valider)
- Le cahier des charges prévoit `bincode` « à valider avec moi ». J'ai écrit un **format binaire maison** (`snapshot.rs`, environ 150 lignes, sans dépendance) :
  - en-tête `SCANDISK` + version (u16) + système d'origine ;
  - entiers LEB128, dates en zigzag ;
  - nœuds **en largeur**, chaque dossier suivi du bloc de ses enfants.
- **Raisons** :
  - `bincode` 1 et 2 ne sont pas compatibles entre eux, et une mise à jour de la crate pourrait rendre illisibles les analyses déjà enregistrées ;
  - le parcours en largeur reproduit exactement les lots d'enfants de l'arène, si bien que le chargement reconstruit l'arbre directement, totaux compris ;
  - on garde la main sur la compatibilité ascendante (champ de version).
- **Robustesse** : un fichier étranger, d'une autre version, tronqué ou corrompu (nombre mal codé, compteur ou nom aberrant) est refusé avec un message clair, sans planter ni allouer une mémoire démesurée.
- Les noms sont enregistrés octet pour octet (`OsStr::as_encoded_bytes`). Sur le même système, ils se relisent à l'identique, noms non UTF-8 compris ; d'un système à l'autre, ils passent par l'UTF-8.
- Les nœuds détachés (corbeille, réanalyse) ne sont pas enregistrés.
- **Mesuré** sur un dossier personnel : 1,28 million d'entrées → 51 Mio (environ 40 octets par entrée, nom compris), analyse plus enregistrement en 2,5 s.
- Si tu préfères `bincode`, seul ce module est à changer.

### Comparaison (`compare.rs`)
- Les deux arbres sont parcourus ensemble, les enfants étant appariés par nom. Chaque élément est classé ajouté, supprimé ou modifié. Seuls les écarts d'au moins 1 Mio sont gardés, avec au plus 300 enfants par dossier, les plus forts écarts d'abord : le résultat reste petit même entre deux analyses de millions de fichiers.
- Essai réel : un fichier de 50 Mio ajouté dans `~/.cache` entre deux analyses est isolé exactement (« +50,0 Mio [nouveau] »).
- Interface : onglet **« 📈 Évolution »** en arbre dépliable (avant, maintenant, écart en rouge s'il grossit, en vert s'il diminue). Un avertissement s'affiche si l'analyse enregistrée porte sur un autre dossier ; un double-clic mène à l'élément dans l'arborescence.

### Rapport HTML autonome (`report.rs`)
- Un seul fichier, styles intégrés, **sans JavaScript ni ressource externe** (vérifié par un test), imprimable.
- Contenu : résumé, occupation du disque (barre orange au-delà de 75 %, rouge au-delà de 90 %), dossiers principaux avec leurs 5 premiers sous-dossiers, types, âges, 30 plus gros fichiers, doublons (si la recherche a été faite) et éléments inaccessibles.
- Tout nom de fichier est échappé (test avec un fichier nommé `<script>…</script>.txt`).
- Les couleurs des catégories sont définies dans le moteur (`Category::rgb`) et partagées avec l'interface.

### Exports depuis l'interface
- Menu « 💾 Exporter » : rapport HTML, CSV, JSON, enregistrer l'analyse, comparer avec une analyse enregistrée. Bouton « 📂 Ouvrir une analyse… ».
- Nom proposé : « rapport-scandisk-Documents-2026-11-11.html ».
- **Exports en arrière-plan** : l'arbre est copié sous le verrou (rapide), puis écrit par un autre thread. Mesuré : JSON complet d'un dossier personnel = 583 Mio en environ 1 s, CSV = 242 Mio en environ 1 s. Sur une clé USB lente, une écriture directe aurait figé l'interface.
- Lancement : `scandisk analyse.scandisk` rouvre une analyse, et `scandisk --compare ancienne.scandisk <dossier>` compare dès la fin de l'analyse.
- CLI : `--save`, `--compare` et `--html` (doublons inclus avec `--duplicates`).

### Préférences (`prefs.rs`)
- JSON lisible dans le dossier de configuration standard : `$XDG_CONFIG_HOME/scandisk` (par défaut `~/.config/scandisk`) sous Linux, `%APPDATA%\ScanDisk` sous Windows. Pas de crate `dirs` (absente de la liste) : on lit les variables d'environnement standard.
- Mémorisés : thème, zoom, unités, taille de référence, suivi des liens, traversée des montages, affichage et hauteur de la carte, taille minimale des doublons.
- Enregistrement une seconde après le dernier changement (Ctrl + molette en produit des dizaines), puis à la fermeture. Écriture atomique (fichier temporaire puis renommage).
- **Robustesse** : un fichier absent, illisible ou incomplet ramène les valeurs par défaut, et des valeurs aberrantes (zoom 99) sont ramenées dans leurs bornes (testé).
- Les tests de l'interface n'écrivent jamais dans le vrai fichier de préférences.

## 2026-11-11 — Phase 7 : accélérations

### Linux : pas de changement (mesuré)
- Sans `strace` ni `perf` sur la machine, la mesure se fait par comparaison, cache chaud, sur `/usr` (521 000 entrées) :

| Outil | Threads | Temps | Entrées/s |
|---|---|---|---|
| ScanDisk | 1 | 0,373 s | 1,40 M |
| `du -sx` | 1 | 0,341 s | 1,53 M |
| `find -printf '%s %b'` | 1 | 0,379 s | 1,37 M |
| ScanDisk | 2 / 4 / 8 / 16 | 0,199 / 0,111 / 0,092 / 0,078 s | jusqu'à 6,7 M |

- Sur un thread, ScanDisk va aussi vite que `du` et `find`, qui font exactement un appel `stat` par entrée : il est déjà au minimum d'appels système (lecture du dossier, puis un `statx` par entrée via la bibliothèque standard). La montée en charge est quasi linéaire jusqu'à 4 threads.
- `statx` et `getdents64` en direct n'économiseraient **aucun** appel. Seul `io_uring` pourrait regrouper les `statx`, au prix d'une dépendance hors liste et d'une complexité élevée, pour un gain incertain à froid (le disque domine alors).
- **Décision** : ne rien changer. C'est à revoir si une mesure à froid (`drop_caches`, droits root) sur un disque à plateaux montrait un autre goulot.

### Windows : lecture directe de la MFT (comme WizTree)
- **Principe** : en administrateur, sur un volume NTFS à lettre de lecteur, ScanDisk ouvre le volume brut (`\\.\C:`), lit sa géométrie (`FSCTL_GET_NTFS_VOLUME_DATA`), puis lit **toute la MFT par blocs de 4 Mio**, au lieu d'ouvrir chaque dossier et chaque fichier. L'arborescence est reconstruite en mémoire à partir des liens « parent » des noms.
- **Repli automatique** sur le parcours classique, sans message d'erreur, si :
  - le programme n'est pas administrateur ;
  - le volume n'est pas NTFS ou n'a pas de lettre ;
  - le dossier est introuvable dans la MFT ;
  - la MFT est incohérente ;
  - les options demandent de suivre les liens ou de traverser les montages, ce que la MFT d'un seul volume ne permet pas.
- Désactivable : option de l'interface (mémorisée) et `--no-mft` en CLI.
- **Code** :
  - `mft.rs` contient le décodage, **en code sûr et indépendant du système**, testé sous Linux avec des enregistrements fabriqués à la main : fixups (enregistrement écrit à moitié refusé), noms DOS 8.3 ignorés, liens durs (plusieurs noms), fichiers WOF, jonctions, attribut hors ligne, data runs (décalage négatif, fragment creux, données tronquées), enregistrements libres, dossiers exclus ;
  - seuls l'ouverture du volume et l'appel `DeviceIoControl` sont dans `platform/windows.rs` (un bloc `unsafe`).
- **Fidèle au parcours classique** :
  - les enregistrements 0 à 23 (métafichiers `$MFT`, `$LogFile`, `$Extend` et son `$UsnJrnl`…) sont ignorés, comme ils sont invisibles à un parcours normal ;
  - points d'analyse « substituts de nom » (liens symboliques, jonctions, dossiers de montage) : jamais suivis ;
  - fichiers WOF/CompactOS : taille allouée du flux principal + flux `WofCompressedData` ;
  - placeholders OneDrive et fichiers hors ligne : indicateur « en ligne uniquement » ;
  - liens durs : le premier nom rencontré compte, dans l'ordre du parcours en largeur ;
  - dossiers exclus : marqués « ignorés ».
- **Différences assumées** :
  - les **petits fichiers résidents dans la MFT** (moins de ~700 octets) ont 0 octet alloué, ce qui est la vérité sur disque ; le parcours classique leur compte un cluster. D'où une taille allouée inférieure de 0,1 à 1,2 % ;
  - la MFT **ignore les droits d'accès** : les dossiers protégés (`System Volume Information`, dossiers de Defender…) sont comptés au lieu d'apparaître en erreur.

### Validation dans la VM (Windows Server 2025, session administrateur)

| Dossier | Fichiers / dossiers | Taille logique | Allouée |
|---|---|---|---|
| `C:\Windows\WinSxS` | 98 622 / 26 569, identiques | 11 379 724 139 o, identique | −1,20 % |
| `C:\Program Files` | 2 172 / 349, identiques | 601 067 725 o, identique | −0,12 % |
| Cas de test (compression, creux, WOF, liens durs, chemins longs, jonctions…) | 19 / 38, identiques | identique | −0,11 % |
| `C:\Windows` | 11 fichiers de plus, ceux des 3 dossiers protégés que le parcours classique ne lit pas | | −1,06 % |

**Scan complet de `C:\` : 0,27 s par la MFT contre 3,8 à 4,0 s en parcours classique (meilleur de 3), soit environ 14 fois plus vite.** Le premier passage sur `C:\Windows` juste après le démarrage de la VM (cache plutôt froid) prend 0,42 s par la MFT, contre 8,9 s en parcours classique (mesuré en Phase 2), soit 21 fois plus vite. Sur un vrai poste chargé (plusieurs millions de fichiers, disque dur), l'écart devrait être bien plus grand, car la MFT se lit d'un bloc au lieu de millions d'accès dispersés : à mesurer chez un client.

Un premier passage dans la VM a révélé que la MFT ignorait les **dossiers exclus** du scan (test d'intégration en échec, car les tests tournent eux aussi en administrateur). Corrigé et couvert par un test.

## 2026-11-11 — Empaquetage Arch, Fedora et Windows

Fichiers dans `packaging/`, calqués sur ceux de NetScout (même dépôt). Tout ce qui est produit va dans `dist/` (ignoré par Git).

| Cible | Construction | Résultat |
|---|---|---|
| Sources | `packaging/source-tarball.sh [--vendor]` | `scandisk-<v>.tar.gz` (fichiers suivis par Git) et, avec `--vendor`, `scandisk-<v>-vendor.tar.gz` (crates embarquées + `LICENSE.dependencies`) |
| Arch / CachyOS | `packaging/build-in-container.sh arch` (conteneur `archlinux`, `makepkg` sur `packaging/arch/PKGBUILD`) | `dist/arch/scandisk-<v>-1-x86_64.pkg.tar.zst` |
| Fedora | `packaging/build-in-container.sh fedora [version]` (conteneur `fedora:44` par défaut, `rpmbuild` sur `packaging/fedora/scandisk.spec`) | `dist/fedora/scandisk-<v>-1.fc44.x86_64.rpm`, construit hors ligne grâce à l'archive vendor |
| Windows | `packaging/windows/build-windows.sh [--installer]` | `scandisk-<v>-windows-x64.zip` (portable) et `…-setup.exe` (Inno Setup 6 sous Wine) |

`build-in-container.sh` refait les archives des sources, construit dans le conteneur (scripts `container-build.sh`), puis installe le paquet et le vérifie (`packaging/linux/check-install.sh`) : bibliothèques, `.desktop`, type `.scandisk`. Il échoue à la première anomalie. Inno Setup 6.7.4 est installé dans un préfixe Wine dédié, `~/.cache/scandisk-innosetup` (installateur `innosetup-6.7.4.exe` de la page GitHub de jrsoftware, SHA-256 `a549929319f9…8e30e8c`), que `build-windows.sh` utilise par défaut. Le premier essai l'avait placé dans un dossier temporaire, effacé ensuite.

Décisions :

- **Identifiant d'application `org.scandisk.ScanDisk`** pour le `.desktop`, l'icône, la fiche AppStream et l'`app_id` Wayland (`with_app_id`) : sous Wayland, le gestionnaire de fenêtres relie la fenêtre à son icône par ce nom.
- **Type de fichier `application/x-scandisk`** (`org.scandisk.ScanDisk.xml`) reconnu par l'extension `.scandisk` **et** par la signature `SCANDISK` en tête de fichier. Le `.desktop` s'y déclare (`MimeType=`, `Exec=scandisk %f`) : un double-clic sur une analyse enregistrée l'ouvre. Sous Windows, même association par le registre (`ScanDisk.Analyse`), retirée à la désinstallation.
- **Bibliothèques chargées à l'exécution** : winit et wgpu ouvrent Wayland, X11, xkbcommon, EGL et Vulkan par `dlopen`, que ni RPM ni pacman ne détectent. Elles sont déclarées à la main : par soname côté Fedora (`libwayland-client.so.0()(64bit)`…), par paquet côté Arch (namcap les dit « peut-être inutiles » parce qu'il ne voit pas ces chargements).
- **Construire en conteneur** : un binaire compilé sur CachyOS demande la glibc 2.44 (absente de Fedora 44) et le `makepkg.conf` de CachyOS ajoute `-C target-cpu=native` (le binaire planterait sur un processeur plus ancien). Le RPM se construit donc dans un conteneur `fedora:44`, le paquet Arch dans un conteneur `archlinux` (réglages génériques `x86-64`).
- **Installateur Windows sans droits administrateur** par défaut (`PrivilegesRequired=lowest`), avec choix « pour tous les utilisateurs » (`/ALLUSERS` en silencieux). L'application reste lançable « en tant qu'administrateur » pour la lecture de la MFT. `AppId` fixe : il relie mises à jour et désinstallation. Préférences gardées à la désinstallation.
- **Licence Fedora** : l'expression liste aussi `Ubuntu-font-1.0` (police d'egui embarquée). rpmlint la signale comme absente de la liste Fedora ; gardée parce qu'exacte. Autres remarques rpmlint et namcap restantes : pas d'URL de projet ni de page de manuel (comme NetScout).

### Vérifications

- **Fedora 44 (conteneur)** : construction hors ligne, `cargo test` dans `%check`, `desktop-file-validate`, `appstream-util validate-relax` ; installation par `dnf` (les dépendances déclarées tirent bien Wayland, EGL, Vulkan, X11) ; `ldd` sans bibliothèque manquante ; CLI installé fonctionnel ; `gio` reconnaît `application/x-scandisk` par l'extension et par la signature, application par défaut `org.scandisk.ScanDisk.desktop`.
- **Arch (conteneur `archlinux`)** : `makepkg` avec `check()`, `namcap`, installation par `pacman -U`, mêmes contrôles qu'en Fedora.
- **Windows Server 2025 (VM, `scripts/windows-vm/vm.sh package`, script `test-package.ps1`)** : 0 échec. Installation silencieuse pour l'utilisateur puis pour tous : fichiers, raccourci du menu Démarrer, association `.scandisk`, entrée « Programmes et fonctionnalités », CLI installé ; ouverture d'un `.scandisk` par l'association (comme un double-clic, l'interface s'ouvre sur l'analyse) ; désinstallation complète (fichiers, raccourci, registre). Archive portable : contenu, LISEZMOI en CRLF, CLI et interface lancés depuis le dossier extrait.

Non couvert : l'interface graphique n'a pas été affichée depuis les paquets Linux (conteneurs sans écran) ; c'est le même binaire que celui testé sous KDE, seules les dépendances changent, et elles sont vérifiées par `ldd` et la présence des bibliothèques ouvertes à l'exécution.

## 2026-11-13 — Affichage simplifié : disque et diagramme circulaire

Demande : une vue plus simple, façon TreeSize, avec le disque (capacité, utilisé, libre), les sous-dossiers en dessous, et un diagramme « où est stocké quoi ».

- **Carte des tailles masquée par défaut** (bouton « ▦ Carte des tailles » pour la réafficher). La préférence change de nom (`show_treemap` → `show_size_map`) : l'ancienne valeur, `true` chez tous ceux qui avaient lancé la 0.1.0, est ignorée, sinon la carte serait restée affichée.
- **Bandeau du disque** sous les chiffres clés : point de montage ou lecteur, barre d'occupation (couleurs d'alerte de l'accueil), utilisé / libre / total. Le disque est le volume dont le point de montage est le plus long préfixe du dossier analysé. Si l'analyse porte sur un dossier, le bandeau le précise. Il est absent pour une analyse rouverte d'un fichier : l'espace actuel du disque ne correspondrait pas à cette date, voire à cette machine.
- **Diagramme circulaire** à droite de l'arborescence (bouton « ◔ Diagramme », affiché par défaut). Il détaille le dossier sélectionné, ou le dossier du fichier sélectionné. Ses parts : les sous-dossiers, les fichiers directs regroupés (« [N fichiers] »), les éléments sous 1 % ou au-delà de 10 parts dans « Autres ». Un clic sur une part sélectionne ce dossier dans l'arborescence, et le diagramme le détaille à son tour ; le bouton ⬆ remonte. Le calcul est dans `scandisk-core/src/chart.rs` (testé seul), le dessin dans `chart_view.rs`.
- **Disque entier** : à la racine, le diagramme ajoute l'espace libre **et une part « Non analysé »**, l'espace occupé que l'analyse n'a pas vu. Les parts font alors la taille du disque (case « Tout le disque »). Sans cette part, `/` sur btrfs montrait 85 % d'espace libre pour un disque plein à 83 % : `/home` et les autres sous-volumes sont des montages que le scan ne traverse pas. Sous Windows, cette part regroupe les fichiers système (MFT, fichier d'échange) et les dossiers inaccessibles.
- **Dessin** : chaque part est un éventail de triangles, car une part de plus d'un demi-cercle n'est pas convexe. Les étiquettes sont placées à l'extérieur, de part et d'autre du cercle, reliées par un trait coudé et espacées pour ne pas se chevaucher. Si la place manque, on n'affiche que le disque, avec les infobulles. Le diagramme est calculé à chaque image, mais il ne parcourt que les enfants d'un dossier : il reste à jour pendant le scan, contrairement à la carte.
- Écarté : un diagramme en anneau ou en barres. Le camembert est ce que montrait la capture de TreeSize demandée, et les parts restent lisibles grâce au regroupement dans « Autres ».

## 2026-11-16 — Bandeau, export PDF d'une arborescence, types dans le diagramme, portable

- **Bandeau à onglets** (comme TreeSize) à la place de la barre de boutons : Accueil (analyser, analyses enregistrées, élément sélectionné), Affichage (vue, panneau de droite, tailles), Exporter (rapport, données, portée, contenu), Options (thème, réglages d'analyse). Chaque groupe a de grands boutons à icône et son nom dessous. Le code est dans `app/ribbon.rs`, sous-module d'`app` pour accéder à l'état de l'application sans l'exposer.
- **Export d'une seule arborescence** (par exemple `C:\Users`), par le clic droit sur un dossier (« Exporter cette arborescence » ▸ PDF, HTML, CSV, JSON) ou par l'onglet Exporter, portée « Dossier sélectionné ». `Tree::subtree` copie la branche en arbre autonome : tous les exports (et leurs tests) servent tels quels. Les doublons ne suivent que l'export de l'analyse entière, car leurs identifiants désignent l'arbre complet. Les erreurs sont recomptées dans la branche.
- **Arborescence complète** dans les rapports HTML et PDF (option, activée par défaut) : tous les sous-dossiers à toutes les profondeurs, triés par taille, en retrait selon le niveau, avec barre et pourcentage du dossier parent. Les fichiers ne sont listés que sur demande (« Avec les fichiers »), car un dossier utilisateur en compte des centaines de milliers. Sans l'option, on retrouve la section des plus gros éléments.
- **PDF écrit sans dépendance** (`pdf.rs`, `pdf_report.rs`, environ 600 lignes). Les bibliothèques PDF (printpdf, genpdf…) ne sont pas dans la liste autorisée. Un rapport en tableaux n'a besoin que de texte, de rectangles et de traits. On utilise les polices standard Helvetica et Helvetica-Bold, présentes dans tout lecteur PDF : rien à embarquer, et l'encodage WinAnsi couvre le français. Le prix à payer : un nom de fichier en caractères hors de ce jeu (idéogrammes, emoji) s'affiche avec des « ? ». Les flux ne sont pas compressés (pas de bibliothèque de compression autorisée) : environ 25 Ko par page. Les chasses Helvetica sont tabulées pour aligner les nombres à droite et raccourcir les noms avec « … ». L'en-tête des colonnes est répété à chaque page, avec « Page n / total » en pied. Le titre du document est en UTF-16, comme le veut la norme pour les métadonnées. Vérification : `pdfinfo` et `pdftoppm` (rendu relu à l'œil), tests de structure (table des renvois), test d'intégration sur une branche.
- **Types de fichiers dans le panneau de droite** : le diagramme a deux modes, Dossiers et Types (sélecteur en tête du panneau et boutons du bandeau). Le mode Types montre la place de chaque catégorie dans tout le dossier sélectionné ; un clic ouvre l'onglet Types sur ce dossier. Ce calcul parcourt tout le sous-arbre : il est mis en cache par dossier et taille de référence, et recalculé au plus une fois par seconde pendant un scan.
- **Version portable** : un fichier `portable.txt` à côté de l'exécutable fait enregistrer les préférences dans ce dossier, sans rien écrire sur l'ordinateur (clé USB chez un client). Le titre de la fenêtre l'indique (« ScanDisk (portable) »). L'archive Windows le contient ; l'installateur, non. Linux : `packaging/linux/build-portable.sh` produit `scandisk-<v>-linux-x64-portable.tar.gz`, construit dans un conteneur Debian 12 : le binaire ne demande que la glibc 2.35 (mesuré avec `objdump -T`), donc Debian 12, Ubuntu 22.04, Fedora 36 et plus récents. Vérifié : CLI lancé dans des conteneurs Debian 12 et Fedora 44, et interface sur CachyOS avec le titre « (portable) » et sans écriture dans `~/.config`.
- CLI : `--pdf FICHIER`, `--full-tree` et `--with-files` (rapports HTML et PDF).

## 2026-11-16 — Classement des types plus précis (« Autres » trop gros)

Constat : « Autres » prenait la majorité de l'espace (74 % de `/usr`, 64 % d'un dossier personnel). Mesure des extensions concernées : fichiers sans extension (exécutables Linux, binaires compilés), bibliothèques versionnées (`libfoo.so.6` donnait l'extension « 6 »), données de jeux (`.pak`, `.ucas`, `.bnk`, `.wem`, `.dat0`…), artefacts de développement (`.rlib`, `.o`, `.rmeta`, `.h`, `.pyc`), polices, traductions et données d'applications.

Décision : la catégorie dépend du **nom**, puis du **dossier**, puis de l'**extension** (`categories::Classifier`).

- **Nom** : mémoire virtuelle (`pagefile.sys`, `hiberfil.sys`, `swapfile`) en Système ; `*.so.N` en Programmes ; `*.log.N` en Temporaires.
- **Dossier**, qui l'emporte sur l'extension pour tout son contenu :
  - bibliothèques de jeux (`steamapps`, Epic, GOG, Battle.net, Xbox, `Games`, `.xlcore`…) ;
  - développement (`node_modules`, `.git`, `.venv`, `.cargo`, `target/debug`…) ;
  - caches et temporaires ;
  - corbeilles (`$Recycle.Bin`, `.Trash-*`, `~/.local/share/Trash`) ;
  - à la racine d'un disque seulement : `Windows`, `System Volume Information`, `Recovery`, `boot` (Système) et `Windows.old` (Sauvegardes).
- **Extension** : table élargie et six nouvelles catégories : Jeux, Développement, Polices, Données d'applications, Système, Corbeille. `.pak` reste en Données d'applications : c'est aussi le format des ressources de Chromium, Edge et Electron. Une VM Windows sans jeux en comptait 148 Mio en « Jeux ». Les `.pak` des jeux sont rattrapés par leur dossier (Steam…).
- **Sans extension** dans `bin`, `sbin` ou `libexec` : Programmes.

Seuls les dossiers **sous** le dossier détaillé comptent. Ainsi, les types de `C:\Windows` ou d'une bibliothèque Steam restent répartis par extension au lieu de former un seul bloc « Système » ou « Jeux ». Pour la même raison, un dossier analysé qui se trouve lui-même sous `/tmp` n'est pas classé entièrement en « Temporaires ». Le contexte de chaque dossier est mémorisé : le classement reste linéaire.

Mesures, part de « Autres » avant → après :

| Dossier | Avant | Après |
|---|---|---|
| `/usr` | 74 % | 15 % |
| `/` (sans `/home`) | ≈ 70 % | 15 % |
| Dossier personnel (jeux, développement) | 64 % | 9 % |
| `C:\` (Windows Server 2025, VM) | — | 2,7 % (« Système » 83 %) |

Ce qui reste dans « Autres » : surtout des fichiers sans extension hors des dossiers de programmes, et des formats propres à une application. Écarté : lire l'en-tête des fichiers (signatures ELF, PE…). Ce serait plus précis, mais il faudrait ouvrir chaque fichier, ce qui ralentirait fortement l'analyse et réveillerait les fichiers OneDrive « en ligne uniquement ».

## 2026-11-16 — Profondeur de l'export, portable avec le seul .exe, vitesse sur serveur

- **Profondeur de l'arborescence exportée** (onglet Exporter, liste « Sous-dossiers ») : 1, 2, 3 ou 5 niveaux, tous les niveaux, ou « les plus volumineux » (ancien résumé). Le défaut est **1 niveau** : exporter `C:\Users` donne la liste des comptes, sans leur contenu. La profondeur s'applique aux rapports PDF et HTML comme aux exports CSV et JSON. CLI : `--tree-depth N` avec `--full-tree`.
- **Portable avec le seul exécutable** : le mode portable est le comportement par défaut. Un `scandisk.exe` copié seul range ses préférences à côté de lui (`scandisk-preferences.json`) et n'écrit rien d'autre. Une copie *installée* utilise le dossier du système : l'installateur dépose `scandisk-installe.txt` à côté de l'exécutable, et un paquet Linux installe sous `/usr` ou `/opt`. Si le dossier de l'exécutable n'est pas modifiable, repli sur le dossier du système. `portable.txt` est supprimé. Les constructions produisent aussi l'exécutable seul : `scandisk-<v>-portable.exe` et `scandisk-<v>-linux-x64-portable`. L'exécutable Windows ne dépend que de DLL fournies avec Windows 10 et ultérieur (UCRT comprise), vérifié avec `objdump -p`.
- **Vitesse** (mesures dans la VM, 4 processeurs virtuels) :
  - Lecture de la MFT (administrateur) : 0,22 s pour tout `C:\`, contre 3,2 s en parcours classique. Le parcours classique ouvre chaque fichier (identité pour les liens durs, taille compressée pour WOF) : c'est là que part le temps, dans le noyau.
  - Plus de threads que de processeurs **ralentit** ce parcours (8, 16 ou 32 threads : 4,7 à 5 s, contre 3 s par défaut) : le nombre de threads n'est pas changé.
  - Sous Linux, l'interface analyse 1,6 million d'éléments aussi vite que la ligne de commande (0,2 s) : l'affichage ne freine pas le scan.
  - D'où : un bouton **« Mode rapide (admin) »** dans l'onglet Accueil sous Windows sans droits administrateur. Il relance ScanDisk élevé (invite UAC) sur le même dossier : `is_elevated` et `relaunch_elevated` dans `platform/windows.rs`, par `ShellExecuteW` « runas ». Après une analyse classique de plus de 5 s, un message le suggère.
  - Les entrées d'un grand dossier (64 et plus) sont maintenant examinées en parallèle : un dossier de serveur de fichiers de dizaines de milliers d'éléments ne repose plus sur un seul thread. L'ordre est conservé. Mesuré : dossier de 20 000 fichiers en 0,09 s au lieu de 0,27 s (3 fois plus vite) ; `C:\Windows` en 2,86 s au lieu de 3,05 s. Tailles allouées toujours identiques à `GetCompressedFileSizeW` sur tout System32.
  - Le diagramme par types n'est plus recalculé pendant un scan : ce calcul parcourt tout le dossier en tenant l'arbre verrouillé.
- **Droits administrateur demandés au lancement** : le manifeste de `scandisk.exe` passe de `asInvoker` à `highestAvailable`. Un administrateur reçoit l'invite du contrôle de compte et ScanDisk lit directement la MFT. Un compte standard lance toujours ScanDisk, sans droits : rien n'est exigé, comme le veut le cahier des charges. Limite : si un administrateur refuse l'invite, Windows ne lance pas le programme. Le bouton « Mode rapide (admin) » reste pour un compte standard. L'installateur lance ScanDisk avec `shellexec`, car `CreateProcess` refuse un exécutable qui demande l'élévation.
- Reporté à une prochaine version (voir « Pistes pour une prochaine version » plus bas) : accélérer le parcours sans droits administrateur.

## 2026-11-25 — `tempfile` approuvé pour les sauvegardes atomiques

L'auteur a approuvé la dépendance `tempfile` pour ScanDisk et NetScout. Le fichier temporaire est créé de façon exclusive dans le dossier de destination, puis renommé atomiquement. Les permissions Unix `0600` des fichiers ainsi écrits (lecture et écriture réservées au propriétaire) sont acceptées. Cette approbation couvre la sauvegarde des préférences de ScanDisk (`32aee09`) et les écritures atomiques de NetScout (`0e0040e`).

## 2026-12-02 — Nom du PC et session de l'utilisateur dans les rapports

Demande de l'auteur : savoir à qui appartient le PC analysé. Chaque analyse porte désormais le **nom de l'ordinateur**, l'**identifiant de la session** (avec le nom complet s'il est renseigné) et, s'il diffère, le **compte sous lequel l'analyse a tourné**.

- **Où** : en-tête de la fenêtre (sous le dossier analysé), résumé du CLI, rapports HTML et PDF (en-tête, titre du document, pied de page du PDF), JSON (objet `machine` : `computer`, `user`, `full_name`, `run_as`, `null` si inconnus ; `format` reste 1, l'ajout est additif), CSV (deux colonnes en fin de ligne, « Ordinateur » et « Session », répétées sur chaque ligne pour que des CSV de plusieurs postes mis bout à bout restent attribuables), comparaison (CLI et onglet « Évolution » : « Avant » et « Maintenant », chacun avec son poste).
- **Linux** : nom d'hôte par `uname` (`rustix`, fonctions `system` et `process` ajoutées à la crate déjà présente). Session : `SUDO_USER`, sinon `PKEXEC_UID`, sinon `/proc/self/loginuid` (qui survit à `su`), sinon le compte effectif. Nom complet : premier champ du GECOS de `/etc/passwd`, ou `getent passwd` pour un compte d'annuaire (LDAP, sssd). Sous `sudo` : « raphael, analyse lancée en tant que root ».
- **Windows** : `GetComputerNameExW` (nom DNS avec sa casse, repli NetBIOS). Session : utilisateur de la session Windows du processus (`WTSQuerySessionInformationW`), ou de la console pour un processus de la session 0 (service, SYSTEM) ; un compte de domaine s'écrit `DOMAINE\nom`. Compte effectif : `GetUserNameW`. Nom complet : `NetUserGetInfo` niveau 10, pour les comptes locaux seulement (interroger le contrôleur de domaine pourrait bloquer chez un client hors réseau). Une élévation par le contrôle de compte garde le même compte ; une élévation par un autre administrateur ou une tâche SYSTEM donne « scandisk, analyse lancée en tant que … ».
- **Analyse enregistrée : format 2.** Le bloc du poste (quatre chaînes, vide = inconnu) suit la date et le nombre d'erreurs. Les fichiers de version 1 se lisent toujours : poste « inconnu », session « inconnue ». Une version antérieure de ScanDisk refuse un fichier de version 2 avec le message de version incompatible. Écarté : un bloc facultatif après `END`, que les anciennes versions auraient ignoré, parce qu'un fichier coupé juste avant ce bloc passerait pour complet (le test de troncature l'interdit).
- Une analyse rouverte, exportée ou comparée garde le poste d'origine, même ouverte sur un autre PC.
- Aucune nouvelle crate : `rustix` et `windows-sys` étaient déjà là (fonctions `NetManagement`, `RemoteDesktop`, `SystemInformation` et `WindowsProgramming` ajoutées), `Cargo.lock` inchangé.

## 2026-12-02 — Refonte visuelle de la 0.3.0 (variante « Sobre »)

Choix de l'auteur sur la maquette : la variante **Sobre** (façon Windows 11), avec la **carte des tailles de la variante Dense** en second diagramme. Le travail avance par étapes, un commit chacune, sans nouvelle crate.

- **Palette** : une seule couleur d'accent, le bleu `#3b5bdb` (au lieu du turquoise), et des gris neutres. Les couleurs vives sont réservées aux données (une couleur fixe par type de fichier, déjà commune à la fenêtre et au rapport HTML). L'orange et le rouge ne servent plus qu'aux alertes : la jauge d'un disque reste bleue jusqu'à 90 %, puis passe à l'orange, et au rouge à 95 % (avant : orange dès 75 %, si bien qu'un disque rempli à 82 % avait l'air en danger). Sélection et survol en bleu très pâle plutôt qu'en turquoise saturé.
- **Texte** : trois tailles, 20 px pour la taille clé, 13 px pour le texte et 12 px pour le texte secondaire (avant : 14,5 px partout et 22 px pour le titre). Espacements de 4, 8 et 16 px. La police reste celle d'egui : charger Inter ou Segoe UI demanderait d'embarquer un fichier de police, pour un gain faible.
- **Icônes dessinées** (`icons.rs`) : un seul jeu d'icônes au trait, d'une couleur, tracées avec le `Painter` d'egui dans un carré de 16 px (lignes, arcs, rectangles arrondis), à la place de tous les emoji (ruban, onglets, menus, lignes du tableau, catégories, lecteurs). L'affichage devient identique sous Windows et sous Linux, police emoji installée ou non. Les boutons passent par les « atomes » d'egui 0.37 (`Atom::custom`), qui réservent la place de l'icône dans le bouton. Écarté : `egui-phosphor`, une nouvelle crate. Dans le tableau, les dossiers sont en bleu d'accent et les fichiers en gris.
- **Anneau à la place du camembert** : la taille totale et le nom du dossier au centre, les dossiers en nuances de la couleur d'accent (de la plus foncée pour la plus grosse part à la plus claire), « Autres », l'espace non analysé et l'espace libre en gris, et les types de fichiers dans leur couleur fixe. Les étiquettes reliées par des traits, illisibles sous 5 %, laissent la place à une légende dessous, cliquable comme les parts. L'anneau garde au moins 45 % de la hauteur ; si la légende ne tient pas, seules les plus grosses parts y figurent (les autres restent visibles et survolables dans l'anneau).
- **Carte des tailles** (second diagramme, celle de la variante Dense) : coins arrondis, nom et taille lisibles dans les grandes cases, et une légende des types les plus présents au-dessus de la carte, tant qu'elle tient à droite du fil d'Ariane. Les couleurs par type n'ont pas changé : ce sont celles du rapport HTML.
- **Tableaux** : plus de lignes alternées, un fond léger arrondi au survol et à la sélection, en-têtes en gris avec un trait dessous, barre de pourcentage fine. Dates relatives dans la fenêtre (« aujourd'hui », « hier », « il y a 3 j », « il y a 2 sem. », « il y a 5 mois », puis « 18 avr. 2025 » au-delà d'un an), la date exacte restant dans l'infobulle et dans tous les exports. Pastilles dans la colonne du nom : « Ancienne installation » (Windows.old), « Erreur d'accès », « En ligne uniquement », lien, point de montage… Les colonnes secondaires (Fichiers, Allouée, Dossiers, dans cet ordre) ne s'affichent que si le nom garde 320 px : sur un écran de 1366 px, aucune colonne n'est coupée ; sur un grand écran, tout est visible.
- **Barre latérale à la place du ruban** : de haut en bas, « Analyser un dossier… », les écrans de l'analyse (Vue d'ensemble, Types, Âge des fichiers, Recherche, Doublons, Évolution après une comparaison, Rapports), les lecteurs avec leur jauge et « 389 Gio sur 476 Gio » (un clic lance l'analyse du lecteur), puis les analyses enregistrées : les 5 dernières enregistrées ou rouvertes (nouvelle préférence `recent_scans`, une analyse dont le fichier a disparu sort de la liste), suivies d'Ouvrir…, Enregistrer… et Comparer…. Les actions sur l'élément sélectionné (ouvrir le dossier, copier le chemin, corbeille) ne restent que dans le menu du clic droit, où elles étaient déjà.
- **Barre d'outils** au-dessus de l'écran : son titre, puis le poste et la session analysés (même texte que dans les rapports) ; à droite, deux boutons à bascule pour l'anneau et la carte des tailles (Vue d'ensemble seulement : la carte reste « au choix », sous le tableau), Réanalyser (ou Arrêter pendant un scan, et « Mode rapide (admin) » sous Windows sans droits), « Créer le rapport », qui ouvre l'écran Rapports, et « Réglages ». Ce menu regroupe ce qui était dans les onglets Affichage, Options et Aide du ruban : thème, taille ou taille allouée, unités, zoom, options d'analyse, Nouveautés et numéro de version.
- **Ligne de résumé à la place des 5 cartes** : la taille clé (taille allouée au survol), le nombre de fichiers et de dossiers, une pastille « N éléments inaccessibles » qui les liste au survol ; dessous, le chemin de l'analyse seul sur sa ligne (avec l'état du disque à la suite, la ligne était longue et répétait le chemin), puis une barre d'occupation sur toute la largeur. Elle montre les 8 plus gros éléments de l'analyse en nuances de l'accent (comme l'anneau), le reste de l'analyse, l'espace occupé hors de l'analyse (« Non analysé » pour un disque entier, « Reste du disque » pour un dossier) et l'espace libre. La légende dessous donne ces deux derniers, et à droite l'état du disque (« Disque /home : 798 Gio utilisés sur 950 Gio »). Les tailles de la barre sont allouées : c'est la place réelle sur le disque.
- **Écran Types** : la plus grosse catégorie est choisie d'office, ses plus gros fichiers s'affichent à droite (plus de panneau « Sélectionnez une catégorie »). Un champ cherche dans les catégories et les extensions (« pst » montre la messagerie, dépliée sur `.pst`). La barre de répartition est fine, chaque catégorie a une pastille teintée de sa couleur avec son icône, et le tableau n'a plus que Taille, Part et Fichiers : la colonne Taille suit le réglage taille ou taille allouée, comme les pourcentages. Le chemin de l'analyse n'est plus répété (il est dans la ligne de résumé) ; seul un sous-dossier choisi par « Types de fichiers de ce dossier » est rappelé.
- **Listes de fichiers** (Types, Âge, Recherche) : le nom du fichier d'abord, suivi en gris de son dossier relatif à l'analyse, puis la taille et la date. Avant, la colonne « Emplacement » commençait par le chemin de l'analyse, toujours le même, et le nom du fichier était coupé au bout. Le chemin complet est dans l'infobulle.
- **Écran Doublons** : une seule ligne en tête, « 6 groupes de doublons · 101 Mio récupérables », avec dans l'infobulle (i) les explications techniques (64 premiers Kio, BLAKE3, fichiers ignorés) et le nombre de fichiers lus ; ces explications restent affichées tant qu'aucune recherche n'a été lancée. Chaque groupe a la pastille de sa catégorie. Dans un groupe déplié, les exemplaires vont du plus ancien au plus récent : le plus ancien, sans doute l'original, est coché et marqué « À garder » ; les autres ont un bouton « Corbeille » (avec la confirmation habituelle, et absent pour une analyse rouverte). Les chemins sont relatifs à l'analyse, le chemin complet est au survol.
- **Écran Rapports** (étape 8, d'après la maquette « sobre-report ») : à gauche, le client (champ libre et facultatif, non mémorisé d'une fois sur l'autre), l'ordinateur et la session de l'analyse (en lecture seule : ceux d'origine pour une analyse rouverte), le format (PDF, HTML, CSV, JSON), la portée (toute l'analyse ou le dossier sélectionné), les sous-dossiers et « Avec les fichiers », puis un seul bouton « Générer le rapport… » (« Exporter les données… » pour CSV et JSON). Le client est nommé dans le titre et en tête des rapports HTML et PDF, avant le poste (`ReportInput::client`, absent du CLI pour l'instant). Dessous, les 5 derniers rapports et exports produits (nouvelle préférence `recent_reports`, ceux dont le fichier a disparu ne s'affichent pas) : nom, dossier, date relative ; un clic ouvre le fichier, l'icône l'affiche dans le gestionnaire de fichiers. À droite (dessous si la fenêtre est étroite), un aperçu tiré de l'analyse : en-tête, poste, barre du disque, dossiers principaux, trois premiers types, doublons (ou « recherche non lancée »), éléments inaccessibles ; pour CSV et JSON, les dossiers seuls avec une phrase sur le contenu du fichier. Les cases de sections de la maquette (« Résumé et disque », « Types de fichiers »…) ne sont pas reprises : le rapport n'a pas encore de sections optionnelles. `scandisk --reports <dossier>` ouvre directement cet écran.
- **Barre latérale réduite** (après la recette Windows à 1024 × 768) : sous 1200 points de large, la barre latérale passe à 52 points et ne garde que ses icônes (libellés au survol, lecteurs avec une jauge sous l'icône, titres de section remplacés par un trait). La fenêtre par défaut fait 1100 × 700 sur un écran de 1366 × 768 et 922 × 648 sur un écran de 1024 × 768 : avec la barre complète, il restait 880 et 700 points au contenu, ce qui coupait la colonne « Dernière modification », serrait le panneau des fichiers de Types et d'Âge et faisait déborder Doublons. Une fenêtre agrandie sur 1366 × 768 garde la barre complète. Colonne de date de la Vue d'ensemble : l'anneau, d'habitude 42 % de la largeur (320 points au moins), cède de la place jusqu'à 280 points pour que le tableau garde ses colonnes obligatoires (taille, pourcentage, date) et un nom de 320 points (`chart_width`, `view::comfortable_width`). À 1024 × 768, le nom passe ainsi de 160 à environ 200 points et la date est entière. Si le nom descend malgré tout sous 160 points (fenêtre minimale de 760 points), la date est masquée plutôt que coupée (`column_widths`). Écarté : masquer la date dès 1024 × 768, alors que l'anneau peut céder un peu de place.
- **États vides** (étape 9) : un seul modèle partout (`view::empty_state`, et `view::paint_empty` pour l'anneau et la carte dessinés au pinceau) : icône discrète, phrase courte, détail facultatif, le tout centré dans la place restante, texte limité à 420 px et renvoyé à la ligne. Il remplace les phrases isolées en haut à gauche : analyse en cours (Types, Âge, Recherche, Doublons, anneau des types, carte), dossier sans fichier de taille non nulle (« Rien à afficher »), Types et Âge sans aucun fichier (au lieu d'un tableau vide et d'un panneau « Sélectionnez… »), listes de fichiers vides, recherche sans résultat (au lieu de « 0 fichiers correspondent »), Doublons avant la première recherche (les explications deviennent le détail, sous la taille minimale et le bouton) et sans doublon, comparaison sans changement, aucun lecteur sur l'accueil.
- **Petits écrans** : la barre latérale fait 220 px. Sur un écran de 1366 px, l'onglet Types garde 360 px à la liste des fichiers en raccourcissant si besoin la colonne des types (libellés coupés au-delà de 180 px), et une pastille qui ne tient plus dans la colonne du nom est omise plutôt que coupée. Le chemin affiché au-dessus de l'anneau est raccourci au lieu d'élargir le panneau.

## 2026-12-03 — 0.4.0, lot 1 : interventions rapides

- **Dépendances X11 des paquets Linux** : winit charge à l'exécution libxkbcommon-x11, en plus de libX11, libXcursor, libXi et libXrandr. Sans elle, ScanDisk s'arrête au lancement dans une session X11 (constaté en simulant la mise à jour 0.2.0 → 0.3.0 dans un conteneur Arch). Elle est ajoutée au PKGBUILD et au spec (par soname), comme pour NetScout (b020307). Le `container-build.sh` d'Arch n'installe plus que les outils de construction (`makepkg --nodeps`) : les bibliothèques arrivent par le `depends` au moment de `pacman -U`, et `check-install.sh` contrôle aussi libxkbcommon-x11, libXi et libXrandr. Avec le PKGBUILD de la 0.3.0, ce contrôle échoue (« absente : libxkbcommon-x11.so.0 »).
- **Fichiers système expliqués** (D2, `system_items.rs`) : l'infobulle d'une ligne ajoute une explication en français pour pagefile.sys, swapfile.sys, hiberfil.sys, WinSxS, Windows.old, $Recycle.Bin et System Volume Information : ce que c'est, et comment le réduire sans risque (Nettoyage de disque, `powercfg`…). L'élément est reconnu à son nom, sans tenir compte de la casse, et selon qu'il est un fichier ou un dossier.
- **Problèmes de copie** (D5, `copy_issues.rs`, écran « Migration », option `--copy-issues`) : chemins de plus de 259 caractères UTF-16 (MAX_PATH moins le zéro final ; seul le premier élément qui dépasse est listé, puisque tout son contenu dépasse aussi), fichiers de plus de 4 Gio moins un octet (limite du FAT32), noms refusés par OneDrive et SharePoint (caractères " * : < > ? / \ |, espace au début ou à la fin, point final, CON, PRN, AUX, NUL, COM0 à COM9 et LPT0 à LPT9 avec ou sans extension, `.lock`, `_vti_`, `~$`), éléments illisibles. desktop.ini n'est pas signalé : OneDrive l'ignore sans erreur, et presque chaque dossier en a un. La longueur est mesurée sur le chemin analysé ; elle change si la destination est plus longue. L'écran « Migration » de la barre latérale accueillera aussi D4 et D6.
- **Type mis en évidence dans la carte** (D8) : un clic sur un type de la légende de la carte des tailles estompe tous les autres fichiers (leur couleur est mêlée à 80 % au fond) ; un second clic rend toutes les couleurs.
- **En-tête de l'anneau sur deux lignes** (réserve de la recette sur la 0.3.0) : quand le chemin n'a plus 90 points, « (taille allouée) » et la case « Tout le disque » passent sur une seconde ligne. Avant, dans la fenêtre par défaut d'un écran de 1024 × 768, la case sortait du panneau (x = 930 à 1030 pour une fenêtre de 906 points), le panneau s'élargissait d'autant et l'anneau comme la colonne des valeurs de sa légende étaient rognés à droite.
- **Partage réseau affiché comme tel** (note de NetScout) : un partage `\\serveur\partage` (ou `\\?\UNC\…`), un partage ouvert par le gestionnaire de fichiers sous Linux (gvfs `/run/user/N/gvfs/smb-share:…`, kio-fuse) ou un volume réseau (lecteur réseau, NFS, CIFS, sshfs) est décrit comme « Partage réseau », avec l'espace libre annoncé par le serveur. La barre d'occupation, l'anneau et le rapport n'y ajoutent plus de part « Non analysé » : le volume du serveur contient bien d'autres choses que le partage, et son espace occupé ne dit rien du dossier analysé.
- **Adresse `smb://` en argument** (demande de NetScout, choix 6 de l'auteur) : `scandisk` et `scandisk-cli` acceptent `smb://[compte@]serveur/partage[/chemin]`, avec les `%XX` décodés. Sous Windows, elle devient `\\serveur\partage\chemin`, que Windows ouvre avec les identifiants de la session. Sous Linux, ScanDisk cherche le partage déjà ouvert, sans tenir compte de la casse : gvfs (`/run/user/UID/gvfs/smb-share:server=…,share=…`), kio-fuse (`kio-fuse-…/smb/[compte@]serveur/partage`) ou montage CIFS (source `//serveur/partage`). S'il ne le trouve pas, il demande de l'ouvrir d'abord dans le gestionnaire de fichiers : il ne monte rien lui-même (identifiants, droits). Vérifié sur ce poste avec un vrai partage gvfs (`smb://nas/partage/…`) et un montage CIFS local.
- **Partage réseau analysé sans élévation** (demande de l'auteur, note de NetScout) : le manifeste passe de `highestAvailable` à `asInvoker`. Au lancement, `scandisk.exe` demande lui-même l'élévation (`ShellExecuteW` « runas ») quand la session est celle d'un administrateur avec un jeton filtré (`TokenElevationTypeLimited`), sauf si l'argument est un partage réseau : `\\serveur\partage`, `smb://…` ou un lecteur réseau. Sur un partage, la MFT ne sert à rien, et une session élevée ne voit ni les lecteurs réseau de la session ni toujours ses identifiants SMB. Les chemins relatifs sont complétés avant la relance, car l'instance élevée ne démarre pas dans le même dossier. Différence avec `highestAvailable` : une invite refusée ne bloque plus le lancement, ScanDisk continue sans élévation. Sur un partage, le bouton « Relancer en administrateur » et le conseil d'analyse rapide sont masqués. Vérifié dans la VM avec l'UAC activé (EnableLUA 1, invite par défaut), passe log14uac2 : 0 échec, « Terminé ». `\\localhost\sdtest`, `smb://localhost/sdtest` et le lecteur `Z:` s'ouvrent sans invite, dans le même processus non élevé ; `scandisk-cli` analyse le partage ; un dossier local montre toujours l'invite.

## 2026-12-03 — 0.4.0, lot 2 : migration

- **Durée de copie estimée** (D4, choix 4 de l'auteur) : en tête de l'écran « Migration », les éléments de la racine sont cochés (tous par défaut), avec le volume choisi (taille logique, celle que la copie transfère ; fichiers et dossiers) et la durée pour une clé USB 3 et un réseau à 1 Gbit/s. Durée = volume ÷ débit + nombre de fichiers × temps fixe par fichier ; arrondie à la minute supérieure (« moins d'une minute », « 2 h 05 », « 3 j 4 h »). Débits par défaut : 100 Mo/s (10⁶ octets) pour les deux supports, choix de l'auteur ; temps par fichier de 10 ms pour une clé (création de fichiers lente) et de 5 ms en réseau (échanges SMB), estimations à corriger avec des chiffres de terrain. Les quatre valeurs se règlent dans Réglages › Migration et sont gardées dans les préférences. Seuls les éléments de la racine se cochent : c'est le choix courant avant une migration (quels dossiers partent), sans arborescence à cases. `scandisk-cli --copy-time` donne la durée du dossier analysé entier, aux débits par défaut.
- **Vérification après la copie** (D6, choix 5 de l'auteur) : l'écran « Migration » a deux volets, « Avant la copie » (D4, D5) et « Après la copie ». Le second analyse la copie choisie (mêmes options d'analyse que la source, dans un thread) et la confronte à la source analysée. Les enfants sont appariés par nom, puis sans tenir compte de la casse, sauf si le nom exact revient à un autre élément de la source. Écarts : absents de la copie (un dossier absent est listé seul, avec ses fichiers), taille différente, contenu différent, illisibles, date différente (plus de 2 secondes, la précision du FAT32 et de l'exFAT), en plus dans la copie. La copie est « complète » s'il ne manque rien et que rien ne diffère en taille ou en contenu ; une date différente ou un fichier en plus ne la rend pas incomplète. Par défaut, seules la taille et la date comptent. L'option « Vérifier aussi le contenu » relit les fichiers de même taille des deux côtés, par blocs de 1 Mio comparés octet par octet, sans empreinte : comme chaque fichier est relu en entier de toute façon, une empreinte n'apporterait rien. Un fichier de date différente mais de même contenu reste un simple écart de date ; s'il diffère, il passe en « contenu différent ». `scandisk SOURCE --verify-copy COPIE [--verify-content]` ouvre directement ce volet et lance la vérification, et `scandisk-cli` accepte les mêmes options.

## 2026-12-03 — 0.4.0, lot 3 : nettoyage

- **« Ce qui peut partir »** (D1, choix 1 de l'auteur) : nouvel écran « Nettoyage » (`scandisk --cleanup`, `scandisk-cli --cleanup`). Les emplacements connus sont cherchés dans l'analyse, sans tenir compte de la casse : Windows.old, fichiers temporaires (Windows\Temp, AppData\Local\Temp de chaque utilisateur), fichiers de Windows Update (SoftwareDistribution\Download), corbeille ($Recycle.Bin, ~/.local/share/Trash), caches de Chrome, Edge, Brave et Firefox, cache de Teams (classique et nouveau), points de restauration (System Volume Information) ; sous Linux, ~/.cache, le cache des paquets (pacman, apt, dnf) et le journal de systemd. Les emplacements sont des chemins absolus à jokers, confrontés à la racine de l'analyse : une analyse de `C:\` ou de `C:\Users\Jean` trouve ce qui est sous elle, et une analyse faite à l'intérieur d'un emplacement le compte en entier. Le chemin de la racine est découpé aux deux séparateurs, donc une analyse Windows rouverte sous Linux se lit pareil. Un dossier déjà compté dans une catégorie ne l'est pas une seconde fois. La place affichée est la taille allouée, celle que le nettoyage libère vraiment. ScanDisk ne supprime rien lui-même : chaque catégorie a son explication et renvoie à l'outil de Windows (Nettoyage de disque `cleanmgr /d C`, Protection du système) ou à un conseil (réglage du navigateur, commande Linux). Seule exception, la corbeille : « Vider la corbeille… » demande une confirmation, puis la vide par le système (`SHEmptyRecycleBinW` sous Windows, `gio trash --empty` sous Linux) et relit sa taille.
- **Recommandations chiffrées en tête des rapports** (D3) : juste après les chiffres clés, les rapports HTML et PDF ont une section « Recommandations ». Elle commence par une phrase (« Vous pouvez libérer 33 Go sans risque : Ancienne installation de Windows 22 Go, Fichiers temporaires 11 Go. »), suivie d'un tableau : ce qui peut partir, la place, et comment (la marche à suivre en une ligne, par exemple « Nettoyage de disque › Nettoyer les fichiers système › Installation(s) précédente(s) de Windows »). Les calculs sont ceux de l'écran Nettoyage. Si une recherche de doublons a été faite, ils ont aussi leur ligne, « à trier avec l'utilisateur ». La section n'apparaît pas quand il n'y a rien à recommander. Les catégories sont triées de la plus grosse à la plus petite, dans le rapport comme dans l'écran Nettoyage.
- **Raccourcis vers Windows** (D9, choix 2 de l'auteur) : sous Windows, le menu d'un élément (clic droit, dans toutes les vues) gagne une entrée quand l'élément, ou un de ses dossiers parents, est un emplacement connu. Sur Program Files et Program Files (x86), « Désinstaller un programme » ouvre `control.exe appwiz.cpl`. Sur Windows.old, les dossiers temporaires et les téléchargements de Windows Update, « Nettoyage de disque » ouvre `cleanmgr /d X` ; ce sont les mêmes emplacements que ceux de l'écran Nettoyage qui renvoient à cet outil. Sur un dossier OneDrive de l'utilisateur (`Users\*\OneDrive`, ou `OneDrive - Entreprise`), « Libérer de l'espace » demande une confirmation, puis marque le dossier et tout son contenu « non épinglés » (`FILE_ATTRIBUTE_UNPINNED`, sans `FILE_ATTRIBUTE_PINNED`), comme l'Explorateur : OneDrive ne garde plus ces fichiers qu'en ligne, et un fichier rouvert se télécharge de nouveau. Les liens et jonctions ne sont ni marqués ni suivis. Le message final donne le nombre d'éléments marqués (et en échec), et invite à relancer l'analyse pour voir la place gagnée. Les entrées n'apparaissent ni hors de Windows, ni sur une analyse rouverte, qui peut venir d'un autre poste. Le classement des chemins est dans le cœur (`cleanup::shortcut`), avec la même lecture que l'écran Nettoyage : lettre de lecteur, deux séparateurs, casse ignorée. Pas de nouvelle crate : `SetFileAttributesW` vient de windows-sys.
- **Casse différente** (D6, demandé en recette) : un élément retrouvé sans tenir compte de la casse est toujours apparié, mais il est aussi listé « Casse différente », sous la forme « Notes.TXT → notes.txt ». Ce n'est pas un manque, donc la copie peut rester complète, mais elle n'est plus « identique ». Le chemin dans la copie suit ces noms : la relecture du contenu ouvre le fichier sous son nom dans la copie. Sous Linux, un fichier de casse différente était avant déclaré illisible.
- **Liens durs de plus de 4 Gio** (D5, signalé en recette) : chaque chemin d'un lien dur est signalé « trop gros pour une clé FAT32 », pas seulement le premier compté. Sur la clé, chaque chemin devient un fichier entier. Les totaux de l'analyse ne comptent toujours le fichier qu'une fois.
- **Dossiers OneDrive reconnus plus strictement** (D9, signalé en recette) : « Libérer de l'espace… » n'est proposé que sous `Users\<compte>\OneDrive` ou `Users\<compte>\OneDrive - <organisation>`. OneDrive.bak, OneDriveBackup et les autres noms qui commencent seulement par « OneDrive » n'y ont plus droit, ni les profils partagés (Public, Default, Default User, All Users), qui n'ont pas de compte OneDrive.
- **Petits fichiers résidents dans la MFT** (D1, signalé en recette) : un fichier de moins de 700 octets environ tient dans son enregistrement MFT, sans cluster. Windows lui compte comme taille allouée sa taille arrondie à 8 octets (AllocationSize de `FileStandardInfo`). La lecture de la MFT lui comptait 0, le parcours un cluster entier : sur une corbeille de 63 petits fichiers, 221,2 Kio et 491,5 Kio pour 229,6 Kio réels. Les deux comptent maintenant AllocationSize : la lecture de la MFT arrondit la taille d'un attribut résident à 8 octets, le parcours lit `FileStandardInfo` quand la taille sur le disque est sous un cluster. C'est la mesure déjà utilisée pour les autres catégories du Nettoyage.
- **Corbeille vidée seulement en direct** (D1, signalé en recette) : « Vider la corbeille… » n'est proposé que sur une analyse en direct, comme « Envoyer à la corbeille ». Sur une analyse rouverte, qui peut venir d'un autre poste, une ligne l'explique à la place du bouton.
- **Débits de copie bornés** (D4, signalé en recette) : un `ms_per_file` de 1e13 écrit à la main dans les préférences faisait paniquer `Duration::from_secs_f64`. À la lecture, les débits sont ramenés dans les bornes de la fenêtre (1 à 10 000 Mo/s, 0 à 1 000 ms par fichier) ; une valeur non finie reprend le défaut. `CopyRate::duration` ne panique plus non plus : une durée hors de portée vaut `Duration::MAX`.
- **Adresse smb:// confinée au partage** (sécurité, signalé en recette) : `smb://serveur/partage/../..` sortait du partage (sous Linux, l'analyse partait dans /run/user/UID). L'adresse est refusée (« adresse incomplète ou invalide ») si un élément vaut `..`, contient un séparateur encodé (`%2F`, `%5C`) ou un `:` après le serveur, puisque `C:` remplacerait le chemin sous Windows. Les éléments `.` et vides sont ignorés. La règle vaut sous Linux et sous Windows, où l'adresse devient UNC.
- **NFC et NFD** (D6, demandé en recette) : un nom écrit avec des lettres précomposées (Windows, Linux) et le même avec lettre et accent séparés (macOS, certains NAS) désignent le même élément, listé « Forme Unicode différente » au lieu d'« absent » plus « en plus ». La copie peut rester complète. Pas de nouvelle crate : le module `nfd` porte une table de décomposition canonique pour les blocs latins (Latin-1, étendus A et B, étendu additionnel ; 497 lettres, produite avec unicodedata de Python, Unicode 16). Les autres écritures (grec, cyrillique, hangul…) restent comparées telles quelles ; unicode-normalization ferait tout, mais c'est une dépendance à faire valider. Le parcours de la vérification n'est plus récursif (pile explicite) : avec 512 niveaux, la pile de 2 Mio d'un thread de test débordait.
- **Arbres trop profonds** (D6, demandé en recette) : au-delà de 512 niveaux, la vérification s'arrête comme avant (garde-fou), mais le dossier est maintenant listé « Non comparés (trop profonds) », et la copie n'est pas déclarée complète.
- **Code de sortie de la vérification** (D6, demandé en recette) : `scandisk-cli --verify-copy` sort avec le code 2 quand la copie est incomplète, 1 en cas d'erreur (copie introuvable), 0 sinon. Une copie complète mais avec des fichiers en plus ou des dates différentes sort avec 0, comme le verdict « Copie complète ». Documenté dans le README et dans `--help`.
- **Vérification de copie et liens** (correctifs de D6, le second demandé en recette) : aucun lien ne doit donner un faux « Copie complète ». Un lien (jonction, lien symbolique) de la copie à la place d'un vrai dossier ou fichier de la source est un écart, « Liens au lieu de copies », qui rend la copie incomplète, que les liens soient suivis ou non. Deux liens se comparent par leur cible, lue sans la suivre (`read_link`) : même cible, la copie est fidèle ; autre cible, ou cible illisible, c'est un écart. Un lien cassé n'est donc accepté que s'il reproduit exactement celui de la source. Une copie dont la racine, une fois les liens résolus, est le dossier source lui-même est un écart à la racine. Dans l'autre sens, un lien de la source recopié en vrai dossier (Explorateur, Copy-Item) n'est pas un écart ; son contenu n'est comparé que si l'analyse suit les liens.

## 2026-12-03 — 0.4.0, lot 4 : OneDrive, Explorateur, santé du disque

- **OneDrive : local ou en ligne** (D7) : quand l'analyse contient des fichiers « en ligne uniquement » (OneDrive et autres fournisseurs de fichiers à la demande, déjà reconnus par leurs attributs), l'arborescence gagne une colonne « En ligne », après « Allouée » : la taille de ces fichiers sous chaque dossier. « Taille » compte tout, « Allouée » ce qui est vraiment sur le disque, « En ligne » ce qui n'y est pas. La colonne passe avant les colonnes secondaires ; dans une fenêtre très étroite, elle s'efface après la date, et les fichiers gardent leur pastille « en ligne uniquement ». Elle se trie comme les autres. Sans fichier en ligne, rien ne change. La CLI ajoute la même colonne à son tableau, et une ligne « En ligne » au résumé. Les tailles sont recalculées avec les lignes (un passage sur l'arbre), donc elles suivent une analyse en cours, une suppression ou une réanalyse.
- **« Analyser avec ScanDisk » dans l'Explorateur** (D11) : la version installée ajoute l'entrée au clic droit d'un dossier, du fond d'un dossier ouvert et d'un lecteur (`HKA\Software\Classes\Directory\shell`, `Directory\Background\shell` et `Drive\shell`, clé `ScanDisk`, icône de l'application), retirée à la désinstallation. Installation pour l'utilisateur : rien dans HKLM, pas de droits administrateur. La version portable n'y touche pas. Sous Windows 11, l'entrée est dans « Afficher d'autres options » : le menu court n'accepte que les applications empaquetées (MSIX), hors de portée d'Inno Setup. L'Explorateur passe un lecteur sous la forme `"C:\"`, que la ligne de commande lit `C:"` ; la fenêtre rend la barre oblique inverse à un argument qui finit par un guillemet (sous Windows seulement : un nom Windows n'en contient jamais).
- **Santé du disque** (D10, choix de l'auteur : SMART gardé) : dans la barre latérale, chaque lecteur local gagne une ligne « Santé : bonne », « à surveiller », « mauvaise » ou « non disponible », avec le détail au survol (usure, heures de fonctionnement, secteurs défectueux, température, modèle, et la raison quand elle n'est pas lisible). Dans la barre réduite aux icônes (fenêtre de moins de 1 200 points, donc toujours sur un écran de 1024 × 768), une pastille orange ou rouge sur l'icône signale un disque à surveiller ou en mauvais état, et le survol donne le même détail. « À surveiller » : un secteur réalloué, en attente ou irrécupérable (ATA), une erreur du support (NVMe), ou un SSD usé à 90 % ou plus ; « mauvaise » : le disque annonce lui-même un seuil dépassé (ou un avertissement critique NVMe). `scandisk-cli --health` ajoute la même ligne au résumé. La lecture suit la liste des lecteurs, dans le même thread, et l'affichage n'attend pas. Windows : SMART des disques SATA et ATA, lu sur `\\.\PhysicalDriveN` (`IOCTL_STORAGE_GET_DEVICE_NUMBER`, `IOCTL_STORAGE_QUERY_PROPERTY` pour le type de bus et le modèle, `SMART_RCV_DRIVE_DATA` et `SMART_SEND_DRIVE_COMMAND`), en administrateur. NVMe (décision de l'auteur du 3 déc. : la plupart des PC récents en ont un, et l'usure du SSD est ce qu'on cherche) : journal de santé (page 02h) par `IOCTL_STORAGE_QUERY_PROPERTY`, `StorageDeviceProtocolSpecificProperty`, `NVMeDataTypeLogPage` ; usure, heures, erreurs du support, température et avertissement critique. Windows le donne sans élévation : la poignée est d'abord ouverte sans droits, puis en lecture-écriture. USB et disques virtuels : « non disponible ». Seule la fonctionnalité `Win32_System_Ioctl` de windows-sys est ajoutée, sans nouvelle crate ni changement de Cargo.lock. Linux : `smartctl -j -a -n standby` (smartmontools) sur le disque entier, retrouvé depuis la source du montage en remontant `/sys/class/block` (partition, LUKS, LVM, RAID logiciel) ; un disque en veille n'est pas réveillé. smartctl demande les droits root : lancé en utilisateur, la santé est « non disponible », avec la commande à taper. Un dossier sans disque physique derrière lui (partage réseau, tmpfs, FUSE, /proc, image montée en boucle, zram) n'a pas de ligne « Santé » : la barre latérale de Linux en compte souvent plusieurs, et « non disponible » sur chacun n'apprendrait rien.
- **Onglet demandé à la réouverture** (constaté pendant la recette des correctifs) : `scandisk --cleanup analyse.scandisk` ouvrait la Vue d'ensemble ; l'onglet demandé (`--cleanup`, `--types`, `--migration`…) vaut maintenant pour une analyse rouverte comme pour une nouvelle.

## 2026-12-03 — 0.4.0, réserves de la recette sur la version finale

- **Jamais « bonne » sans preuve** (D10, Linux) : une sortie de smartctl sans état (`smart_status.passed`, ou pour un NVMe l'avertissement critique de son journal) donnait « bonne », comme une table d'attributs ATA vide. Les deux donnent maintenant « non disponible ».
- **smartctl limité à 10 s** (D10, Linux) : un smartctl qui ne répond plus (disque ou pont USB bloqué) retenait `--health` et la ligne de la barre latérale jusqu'aux délais du noyau, 40 s observées en recette. Il est arrêté au bout de 10 s, et la santé est « non disponible : le disque n'a pas répondu en 10 s ». Sans nouvelle crate : le processus est surveillé par `try_wait`, sa sortie lue dans un thread.
- **Lecteur réseau** (D10, Windows) : un lecteur réseau (`Z:` sur `\\serveur\partage`) recevait « le disque ne la donne pas (clé ou boîtier USB, disque virtuel) ». `GetDriveTypeW` le reconnaît maintenant avant toute ouverture du volume, et il reçoit la même raison qu'un chemin UNC : « pas de disque physique derrière ce dossier (partage réseau…) ». Vérifié dans la VM (`net use Z:`), le test unitaire ne pouvant pas monter de partage.
- **`scandisk-cli "N:\"`** (Windows, signalé en recette) : saisi dans cmd, l'argument arrive en `N:"` (la barre oblique inverse protège le guillemet), d'où l'erreur 123 (nom invalide). La règle de la fenêtre pour le clic droit de l'Explorateur passe dans le cœur (`platform::path_arg`) : un guillemet final redevient la barre oblique inverse. Avec des options derrière (`"N:\" --health -q`), Windows rend tout le reste en un seul argument (`N:" --health -q`), puisque la suite reste entre guillemets : `platform::command_line` coupe un argument au premier guillemet, qui redevient la barre oblique inverse, et redécoupe la suite aux espaces. La CLI et la fenêtre passent leurs arguments par là ; la fenêtre garde `path_arg` pour ses trois chemins. Limite : un argument entre guillemets placé après `"N:\"` est redécoupé aux espaces.
- **Espaces réservés OneDrive, fournisseur arrêté** (D7, constaté en recette) : dans une racine de synchronisation dont le fournisseur ne tourne pas (OneDrive fermé), Windows refuse d'ouvrir les espaces réservés (« le fournisseur de fichier cloud n'est pas en cours d'exécution »), `GetCompressedFileSizeW` compris. Le parcours classique, le mode sans élévation, se repliait alors sur la taille logique : 5 423 104 o alloués pour 5 416 336 o en ligne, quand la MFT dit 0. Pour un fichier marqué en ligne (attributs de l'énumération du dossier, sans ouvrir le fichier), le repli vaut maintenant 0, comme la MFT. Rien n'est ouvert ni rappelé de plus. Reproduit dans la VM avec de vrais espaces réservés (cldapi : `CfRegisterSyncRoot` sans `CfConnectSyncRoot`, peuplement à la demande) : parcours 5 423 104 o avec 7ce5075, 0 o avec le correctif, la MFT donnant 0 o dans les deux cas. Limite : un fichier partiellement rapatrié dont le fournisseur est arrêté compte aussi 0, la part locale étant illisible sans lui.

## 2026-12-13 — 0.4.1, relecture du code de la 0.4.0

- **Vider la corbeille : le total annoncé est celui que le système va vider** (D1). Le système ne vide pas « la corbeille de l'analyse » : sous Linux, `gio trash --empty` vide toute la corbeille de la session, celle du dossier personnel et celles des autres disques (`.Trash-UID`) ; sous Windows, `SHEmptyRecycleBinW` vide celle de la session sur tout le lecteur. La confirmation affichait pourtant la taille trouvée dans l'arbre analysé : une analyse d'un seul sous-dossier de la corbeille annonçait ce sous-dossier et vidait tout. Reproduit dans un conteneur jetable (compte jetable, vraie corbeille gvfs) : 492 Kio annoncés, 4,5 Mo vidés. Désormais, un clic sur « Vider la corbeille… » mesure d'abord ce que le système va vider (Linux : `files/` de `$XDG_DATA_HOME/Trash` et des `.Trash/UID` et `.Trash-UID` des volumes montés, pour le compte qui lance ScanDisk, liens non suivis ; Windows : `SHQueryRecycleBinW` sur le même lecteur), et la confirmation annonce ce total et le nombre d'éléments, précise que tout est vidé même hors de l'analyse, et rappelle ce qu'en montre l'analyse. Mesure impossible : pas de vidage. Corbeille déjà vide : rien à confirmer.
- **Corbeille et liens suivis**. La crate trash (5.2.9) résout les dossiers parents du chemin avant de déplacer l'élément. Avec l'option qui suit les liens, un fichier affiché sous `analyse/lien/` (lien vers `../ailleurs`) est donc pris dans `ailleurs/`, hors de l'arbre analysé : reproduit dans un conteneur jetable (le `.trashinfo` indiquait `Path=…/ailleurs/f.txt`). La mise à la corbeille n'est plus proposée pour un élément vu à travers un lien suivi (`Tree::under_link`), dans aucune vue. Et juste avant d'agir, la cible est revérifiée sur le disque (`actions::trash_target`) : aucun dossier entre la racine et l'élément ne doit être un lien ou une jonction, et l'élément doit avoir le type, la taille et la date de l'analyse. Sinon, rien n'est déplacé et le message demande une nouvelle analyse. Le lien lui-même reste proposé : la corbeille déplace alors le lien, pas sa cible.
- **Adresse `smb://` et montage lié** : un sous-dossier d'un partage CIFS remonté ailleurs (`mount --bind`) a la même source `//serveur/partage` que le partage entier. Sans le partage entier monté, `smb://serveur/partage` ouvrait ce sous-dossier et présentait ses totaux comme ceux du partage. La racine interne du montage (4e champ de `mountinfo`) est maintenant lue, et seul un montage de racine `/` est retenu.
- **« Libérer de l'espace » vérifié auprès de Windows** : le nom du dossier ne suffit plus. Un ancien dossier « OneDrive », gardé après la dissociation du compte, recevait l'attribut « non épinglé » sans effet, et ScanDisk annonçait pourtant la libération (constaté dans la VM sur un dossier non synchronisé). Au clic, `free_up_check` demande à l'API Cloud Files si le chemin est dans une racine de synchronisation (`CfGetSyncRootInfoByPath`), et refuse un chemin dont l'élément ou un dossier parent est un lien ou une jonction. Le refus est expliqué tout de suite, sans fenêtre de confirmation. Pendant le parcours, seuls les placeholders du service sont marqués, ainsi que la racine de synchronisation elle-même quand c'est elle qui est demandée (son identifiant de fichier est celui que donne `CfGetSyncRootInfoByPath`). Un placeholder se reconnaît à son attribut et à sa balise, lus sans ouvrir le contenu (`CfGetPlaceholderStateFromAttributeTag`), ou, à défaut, à la réponse du filtre Cloud Files sur la poignée déjà ouverte (`CfGetPlaceholderInfo`) : Windows cache par défaut le point d'analyse des placeholders aux processus, et dans la VM la balise seule ne reconnaissait qu'un des trois éléments du test. Les autres éléments sont comptés « hors synchronisation » et laissés tels quels, et un dossier ordinaire, même sélectionné, est parcouru sans être marqué. Le menu reste proposé d'après le nom : la vérification coûte un appel système, elle se fait au clic plutôt qu'à chaque image. Fonction `Win32_Storage_CloudFilters` de windows-sys, pas de nouvelle crate. Le test Windows inscrit une racine de synchronisation jetable (`CfRegisterSyncRoot`) et convertit deux éléments en placeholders.
- **Corbeille : identité de la racine et de la cible** : la vérification des dossiers parents commençait sous la racine. Une racine analysée à travers un lien, qui pointe ensuite vers un autre dossier ayant un « photos » de même forme, laissait viser cet autre « photos » (pour un enfant direct, seul le type était comparé). L'arbre garde maintenant l'identité de la racine, lien résolu (périphérique et inode, ou volume et index de fichier sous Windows), relevée à l'analyse. Elle est comparée avant d'agir. Si elle est inconnue (analyse rouverte, identité illisible), la corbeille est refusée. L'identité de l'élément lui-même n'est pas gardée pour chaque nœud, pour ne pas alourdir l'arbre. Elle est relevée à l'ouverture de la confirmation, après la vérification face à l'analyse, et comparée au clic : un fichier remplacé entre-temps par un autre de même taille et de même date est refusé. À l'ouverture de la confirmation, un dossier est aussi réanalysé avec les options de l'analyse (sans lecture de la MFT) : sa taille et ses nombres de fichiers et de dossiers doivent être ceux de l'arbre, sinon il faut relancer l'analyse. Un dossier remplacé avant l'ouverture est ainsi refusé. Ce contrôle est refait au clic : un dossier modifié entre l'ouverture de la confirmation et le clic est refusé aussi. Limites acceptées : un dossier remplacé par une copie exacte passe, puisque son contenu est celui affiché ; un très gros dossier fait attendre l'ouverture de la confirmation le temps de cette réanalyse ; enfin, il reste l'instant entre la dernière vérification et le déplacement par le système.
- **Vidage de la corbeille revérifié au clic** : la confirmation gardait le total mesuré à l'ouverture, et un élément arrivé ensuite dans la corbeille était vidé sans avoir été annoncé. Au clic sur « Vider », un seul thread mesure de nouveau la corbeille, puis la fait vider par le système seulement si elle n'a pas changé. Aucun résultat resté en attente (onglet quitté, par exemple) ne peut donc déclencher un vidage plus tard, sans clic. Si le total ou le nombre d'éléments a changé, la confirmation affiche le nouveau contenu, avec un avertissement, et il faut confirmer encore. Une mise à la corbeille faite par ScanDisk annule aussi la confirmation ouverte. Il reste l'instant entre cette dernière mesure et le vidage par le système. Sous Linux, un élément illisible de la corbeille faisait présenter un total partiel comme complet : la mesure échoue maintenant avec le chemin de l'élément, et le vidage n'est pas proposé. Essai dans un conteneur jetable (glib2 2.90.2, gvfs 1.62.0), avec un dossier sans droit de lecture dans la corbeille : `gio trash --empty` supprime ce qu'il peut lire, laisse les dossiers illisibles et leur contenu, et sort avec le code 1. Il ne vide donc jamais plus que ce que la mesure aurait pu lire. À la découverte des corbeilles aussi, une erreur d'accès n'est plus prise pour une absence : la corbeille du dossier personnel ou un `files/` qu'on ne peut pas examiner bloque la mesure. Seule exception, un volume dont le point de montage n'est pas traversable par le compte (`/root`, `/boot`, `/sys/kernel/debug`…) : ni ScanDisk ni `gio` n'atteignent sa corbeille, elle n'est pas comptée. Sans cette exception, aucune mesure n'aboutirait sur un poste ordinaire. Un point de montage qui n'est pas un dossier (un fichier monté seul, comme `/etc/hosts` dans un conteneur) est ignoré lui aussi. Enfin, la mesure relève d'abord la liste de premier niveau de chaque `files/` : noms et identités (périphérique, inode) des éléments, en une empreinte. Juste avant le vidage, après le parcours, cette liste est relue (`recycle_bin_listing`, sans parcours). Si elle a changé, rien n'est vidé et le nouveau total est présenté. Sous Windows, l'empreinte est faite de la taille et du nombre d'éléments que donne `SHQueryRecycleBinW`, immédiat.
- **Nettoyage : des pistes à vérifier, plus « sans risque »** : supprimer Windows.old ou les points de restauration retire une possibilité de revenir en arrière. L'écran Nettoyage (« peuvent être libérés : des pistes à vérifier »), la sortie de `--cleanup` et son aide, et la phrase de tête des rapports (« Vous pouvez libérer jusqu'à 33 Go, à vérifier avant de supprimer : … ») ne disent plus « sans risque ». Quand Windows.old ou les points de restauration sont dans la liste, une mise en garde suit (`cleanup::caveat`) : leur suppression empêche de revenir en arrière. Les fichiers temporaires gardent leur explication, où « sans risque » reste exact.

## 2026-12-13 — 0.4.2, démarrage sans moteur d'affichage

- **Erreur de démarrage visible et journalisée** : sous Windows, l'interface n'a pas de console. Une erreur d'eframe au démarrage (aucun moteur d'affichage utilisable : pas de carte graphique, pilote défaillant, certaines sessions Bureau à distance) ou une panique fermait ScanDisk sans un mot, et un double-clic semblait ne rien faire. `crash::install` ajoute un journal des paniques à la sortie d'erreur habituelle, et l'erreur renvoyée par `run_native` passe par `crash::report_error`. Chaque incident est ajouté à `crash.log`, dans le dossier des préférences, ou à `scandisk-crash.log` à côté de l'exécutable en mode portable, avec la version et l'heure ; au-delà d'une taille fixe, l'ancien journal est gardé en `.log.old`. Un arrêt est annoncé par une boîte de dialogue (rfd, déjà utilisé pour les sélecteurs de fichiers) qui donne le chemin du journal, et le code de sortie est 1. Pour une panique, la boîte s'affiche depuis un thread à part, qui ne dépend pas de l'état de la boucle d'affichage.
- **Un seul repli, sur le rendu logiciel de Windows** : si la première tentative échoue sur une erreur wgpu, et sous Windows seulement, ScanDisk réessaie une fois en DirectX 12 sur l'adaptateur logiciel WARP (`DeviceType::Cpu`), qui ne dépend d'aucun pilote. Le repli est noté dans le journal avec l'erreur de la première tentative. S'il échoue aussi, la boîte d'erreur s'affiche. Les autres erreurs ne déclenchent pas de repli : elles ne viennent pas du moteur d'affichage. Vérifié dans la VM (Windows Server 2025, sans carte graphique) : rendu par défaut normal, journal vide ; Vulkan forcé (`WGPU_BACKEND=vulkan`, aucun pilote Vulkan) : repli réussi et noté ; Vulkan forcé avec DirectX 12 indisponible : boîte d'erreur avec le chemin du journal, code de sortie 1. Non vérifié en session Bureau à distance.

## 2026-12-15 — Retours sur la 0.5.0

- **Corbeille du compte, comme dans Windows** : l'écran Nettoyage comptait tout `$Recycle.Bin` de chaque lecteur, c'est-à-dire les corbeilles de tous les comptes, y compris celles d'un compte supprimé ou d'une ancienne installation de Windows (dossiers `S-1-5-21-…` restés sur le disque). En session administrateur, ScanDisk affichait donc plus que Windows (Propriétés de la corbeille, `SHQueryRecycleBin`), qui ne compte que la corbeille du compte, et plus que ce que « Vider la corbeille… » efface. La catégorie « Corbeille » ne retient plus que `$Recycle.Bin\<SID>` du compte qui exécute ScanDisk (SID lu dans son jeton, `platform::current_user_sid`). Les autres dossiers forment la catégorie « Corbeilles des autres comptes », avec une explication et sans bouton : chaque compte vide la sienne. Sans SID (Linux, jeton illisible), rien ne change. Une analyse rouverte sur un autre poste range toute la corbeille dans « autres comptes » : elle n'appartient pas au compte qui la regarde, et le vidage n'y est de toute façon pas proposé.
- **Pas de « Mettre à la corbeille » sur la corbeille ni sur le système** : le menu contextuel proposait de mettre `$Recycle.Bin` à la corbeille, comme n'importe quel dossier. `system_items::is_protected` reconnaît, à son chemin depuis la lettre de lecteur et sans tenir compte de la casse, ce qu'on ne peut pas mettre à la corbeille : `$Recycle.Bin`, `System Volume Information`, `Recovery`, `$WinREAgent`, `Boot` et `Config.Msi` avec tout leur contenu ; `Windows\System32`, `SysWOW64`, `WinSxS` et `servicing` avec leur contenu ; à la racine, `Windows`, `Program Files`, `Program Files (x86)`, `ProgramData`, `Users`, `Documents and Settings`, `pagefile.sys`, `hiberfil.sys`, `swapfile.sys`, `bootmgr`, `BOOTNXT` et `DumpStack.log.tmp`, sans leur contenu (`Windows\Temp` ou un dossier de `Program Files` restent proposés). Sur ces éléments, l'entrée disparaît du menu au lieu d'être grisée, et la mise à la corbeille est refusée partout (onglet Doublons compris). Le vidage de la corbeille reste dans l'écran Nettoyage, sans entrée « Vider la corbeille » dans ce menu.
- **Carte des tailles étirée pendant un redimensionnement** : la disposition de la carte était recalculée à chaque changement de taille de sa zone, donc à chaque image pendant qu'on agrandit la fenêtre ou qu'on tire le séparateur. Pendant le mouvement, les rectangles déjà calculés sont maintenant étirés à la nouvelle zone. La disposition est recalculée une fois, quand la zone n'a pas bougé depuis 150 ms. Mesure (`app::tests::resize_speed`, ignoré par défaut, release, Linux, 199 719 entrées, 60 images en agrandissant de 900 × 600 à 1785 × 1013) : avec la carte, 6,8 ms par image en moyenne (9,2 ms au plus) avant, 1,5 ms (2,1 ms) après. Sans la carte, l'image coûte 0,2 ms avant comme après : l'arborescence et les listes sont virtualisées.
- **Carte des tailles légère pour le rendu** : sous Windows, dans une machine virtuelle sans carte graphique (rendu logiciel WARP, comme en session Bureau à distance), chaque pas de redimensionnement coûtait environ 1,5 s avec la carte, contre 0,19 s sans. La logique de l'image ne prenait que 1 à 7 ms : le temps partait dans le rendu des triangles. Chaque rectangle était dessiné arrondi, avec un liseré et le lissage d'egui, soit une centaine de triangles. Sur 199 719 entrées, une image de la carte en comptait 321 603. Les rectangles de 40 points de côté ou moins, de loin les plus nombreux, vont maintenant dans un seul maillage, alignés sur les pixels, sans arrondi ni lissage : fond et liseré en deux à quatre triangles. Les grands rectangles gardent leur arrondi, et tous les textes sont dessinés après les rectangles. Résultat : 31 935 triangles pour la même image (test `small_tiles_cost_a_few_triangles_each` : moins de 6 triangles par rectangle, contre 106 avant).
- **« Afficher dans le gestionnaire de fichiers » sur la corbeille** : `explorer /select` n'affiche pas `$Recycle.Bin` ni la corbeille du compte (`$Recycle.Bin\<SID>`), que l'Explorateur cache. Il ouvrait donc le dossier parent sans rien sélectionner. Pour ces chemins et leur contenu, ScanDisk ouvre maintenant la Corbeille de Windows (`shell:RecycleBinFolder`), où se trouvent ces fichiers (`system_items::shown_in_recycle_bin`). Les corbeilles des autres comptes restent visibles dans `$Recycle.Bin` et gardent l'ouverture habituelle. Les autres entrées du menu (Types, Copier le chemin, Rescanner, Exporter) fonctionnent sur ces éléments et restent proposées.
- **Éléments système atteints par un détour** : la racine d'une analyse peut être une jonction, un lien symbolique ou un lecteur substitué (`subst`) vers `C:\Windows`. ScanDisk la suit, mais affichait les éléments sous le chemin de la jonction. `System32` n'était alors pas reconnu comme protégé, et « Envoyer à la corbeille… » était proposé. Le chemin réel de la racine est maintenant relevé à l'analyse (`Tree::root_real`, chemin canonique), et un élément est protégé si son chemin affiché ou son chemin réel l'est. Sans chemin réel connu, rien n'est proposé à la corbeille. Au clic et à la confirmation, le chemin réel de la racine est relevé de nouveau et doit être le même qu'à l'analyse. Les dossiers sous la racine ne peuvent pas être des détours : un lien suivi est déjà refusé (`under_link`), et un dossier devenu lien depuis l'analyse aussi (`trash_target`).
- **Carte revenue à sa taille avant 150 ms** : pendant l'étirement, la clé de cache restait celle du dernier calcul. Une zone revenue à cette taille avant la fin du délai gardait donc les rectangles et les zones de clic étirés à la taille intermédiaire, même après le délai. La carte compare maintenant aussi la zone des rectangles affichés à la zone actuelle, et recalcule aussitôt la disposition quand la zone revient à la taille du dernier calcul (test `treemap_back_to_its_size_before_settling_matches_a_direct_layout`).
- **Tout le dossier Windows du système protégé, partages administratifs compris** : la liste (`System32`, `SysWOW64`, `WinSxS`, `servicing`) laissait proposer `assembly`, `Microsoft.NET\assembly`, `Installer`, `SystemApps`, `explorer.exe`, etc. Le dossier Windows du système en marche (%SystemRoot%, lu par `GetSystemWindowsDirectoryW` ; `C:\Windows` sans réponse du système) est maintenant protégé en entier, `Temp` compris. Il est comparé au chemin affiché comme au chemin réel. Un autre dossier `Windows` (ancienne installation, disque d'un autre poste) garde la liste. Un partage administratif compte comme le lecteur qu'il expose : `\\poste\C$\…` (ou `\\?\UNC\poste\C$\…`) comme `C:\…`, et `\\poste\ADMIN$\…` comme le dossier Windows en entier. La détection n'exige plus de lettre de lecteur. `Program Files`, `Program Files (x86)` et `ProgramData` restent protégés eux-mêmes, sans leur contenu (voir l'entrée suivante).
- **Avertissement avant de mettre à la corbeille le contenu d'un dossier de programmes** (choix de l'auteur : avertir sans interdire) : un élément de `Program Files`, `Program Files (x86)` ou `ProgramData` reste proposé, mais la confirmation affiche d'abord, en couleur d'avertissement, qu'un programme installé peut cesser de fonctionner et qu'il vaut mieux le désinstaller depuis Windows. Pas d'option pour ne plus l'afficher. `system_items::in_program_folder` le reconnaît comme `is_protected` (lettre de lecteur, `\\poste\C$`, casse ignorée), au chemin affiché comme au chemin réel (jonction, lecteur substitué). Les trois dossiers eux-mêmes restent sans entrée. Le dossier Windows du système reste bloqué en entier.
- **Partage administratif d'une autre lettre** : sur `\\poste\X$`, la lettre du système du serveur est inconnue (elle peut différer de celle du poste qui analyse). Tout dossier `Windows` à la racine d'un partage administratif, quelle que soit la lettre, est donc protégé en entier, et les dossiers de programmes à sa racine donnent l'avertissement. Sur un lecteur local, un dossier `Windows` qui n'est pas celui du système garde la liste. Limite connue : un partage ordinaire (`\\serveur\partage`) qui pointe dans le dossier Windows ou dans ProgramData d'un autre poste ne peut pas être reconnu de façon sûre depuis le client ; il n'est ni protégé ni averti.
- **Suppression définitive confirmée là où il n'y a pas de corbeille** (choix de l'auteur : demander confirmation). Mesuré sur dossiers d'essai : sur un partage réseau, une clé FAT32 (lecteur amovible), un volume dont la corbeille est désactivée (`NukeOnDelete`), ou pour un élément plus grand que la corbeille du volume (`MaxCapacity`), Windows supprime définitivement, et ScanDisk annonçait pourtant « Envoyé à la corbeille ». Pour l'élément trop gros, Windows ouvrait en plus sa propre fenêtre, qui permettait de supprimer. Avant d'ouvrir la confirmation, `platform::recycle_check` regarde maintenant le lecteur (`GetDriveTypeW` : réseau ou amovible, chemin UNC) et les réglages de la corbeille du volume (`HKCU\…\Explorer\BitBucket\Volume\{GUID}` : `NukeOnDelete`, `MaxCapacity` comparé à la taille de l'élément). S'il n'y a pas de corbeille, la boîte devient « Supprimer définitivement ? », donne la raison en couleur d'erreur et propose « Supprimer définitivement » et Annuler, choisi par défaut (Entrée et Échap annulent). La suppression est alors faite par ScanDisk : un lien est retiré sans toucher à sa cible. Le message de fin dit « Supprimé définitivement », ou en cas d'échec qu'une partie du contenu a pu être supprimée. La mise à la corbeille passe par `IFileOperation` sans fenêtre de Windows, avec un suivi (`IFileOperationProgressSink`) qui arrête l'opération avant tout élément que Windows supprimerait au lieu de le recycler (`PreDeleteItem` sans `TSF_DELETE_RECYCLE_IF_POSSIBLE`). Cela couvre ce que la vérification préalable ne voit pas, par exemple une stratégie de groupe : rien n'est supprimé, et la boîte se rouvre en suppression définitive. Le résultat de chaque élément (`PostDeleteItem`) est relevé : un effet partiel est annoncé tel quel (éléments déjà mis à la corbeille, éléments supprimés définitivement), jamais comme un refus sans effet. Une opération dont le système ne rend compte d'aucun élément, ou dont l'état d'arrêt ne peut pas être lu, donne « issue inconnue, vérifiez l'emplacement », jamais une réussite, et l'élément est réanalysé. Une erreur sans message du système est affichée par son code. Dans la boîte « Supprimer définitivement ? », Annuler reçoit le focus à chaque ouverture, et le bouton de suppression ne répond qu'après une seconde et une fois tout relâché : un double-clic sur « Envoyer à la corbeille » ou une touche Entrée maintenue ne confirment pas la boîte rouverte après un refus tardif. Juste avant l'action, mise à la corbeille comme suppression, l'identité de l'élément (volume et identifiant de fichier) est relue ; si elle a changé, rien n'est fait. Sous Linux, la crate trash (5.2.9) recopiait l'élément quand le renommage vers la corbeille changeait de système de fichiers (corbeille du dossier personnel sur un autre volume, sous-volume btrfs, corbeille du volume refusée), puis supprimait l'arbre source, y compris un fichier arrivé après la copie. Son repli ne se désactive pas. ScanDisk fait donc lui-même la mise à la corbeille (`platform::trash_same_volume`) : corbeille du dossier personnel, sinon `.Trash/UID` (dossier `.Trash` collant) ou `.Trash-UID` au point de montage de l'élément, à condition qu'elle soit sur le même système de fichiers (même `st_dev`) ; `.trashinfo` réservé en création exclusive, puis renommage sans écrasement (`RENAME_NOREPLACE`). Jamais de copie : sans corbeille sur le même volume (partage SMB par gvfs, autre volume non inscriptible), c'est un refus, et l'élément ne bouge pas. La crate trash ne sert plus qu'aux tests. Ce refus reste un refus, sans proposer de suppression définitive, et le message ajoute « L'élément est toujours à son emplacement d'origine. » quand il y est encore (seule sa présence est vérifiée, pas l'intégrité du contenu d'un dossier). La raison affichée sous Windows nomme la cause, puis précise : « Si la suppression est confirmée, elle sera définitive. »

## Pistes pour une prochaine version

- **Parcours Windows sans droits administrateur plus rapide** (demandé le 2026-11-16, reporté par l'utilisateur). Aujourd'hui, chaque fichier est ouvert (`CreateFileW`) pour lire son identité (liens durs) et sa taille compressée (WOF) : c'est l'essentiel du temps, environ 60 000 éléments/s dans la VM. Piste : énumérer chaque dossier par `GetFileInformationByHandleEx(FileIdExtdDirectoryInfo)` ou `NtQueryDirectoryFile`. On obtient en une fois l'identité (dédoublonnage des liens durs par un ensemble d'identifiants, sans nombre de liens), la taille logique, la taille allouée et les attributs. Il ne faudrait ouvrir un fichier qu'en cas de doute (compressé, creux, point d'analyse, taille allouée nulle pour une taille logique non nulle). Risque : le pilote WOF masque les fichiers compressés dans l'énumération. À valider fichier par fichier contre `GetCompressedFileSizeW` sur System32 et les cas de test (`run-tests.ps1`, section « Cohérence de la taille allouée ») avant de l'activer.

## Benchmarks

Machine : ordinateur de bureau, processeur 8 cœurs / 16 threads, SSD NVMe, Linux, btrfs avec compression.
Toutes les mesures sont faites **cache chaud** : vider le cache demande les droits root, à refaire avec `sync; echo 3 | sudo tee /proc/sys/vm/drop_caches`.

| Cible | Entrées | ScanDisk (8 threads) | ScanDisk (1 thread) | `du -sx` |
|---|---|---|---|---|
| `/usr` | 495 867 fichiers + 25 322 dossiers | **0,067 s** | 0,337 s | 0,290 s |
| Dossier personnel | 1 214 748 fichiers + 109 871 dossiers | **0,188 s** | — | — |

Pic mémoire (RSS) pour ce dossier personnel : 146 Mio, soit environ 110 octets par entrée.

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
