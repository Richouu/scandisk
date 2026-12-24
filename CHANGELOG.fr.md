# Nouveautés de ScanDisk

Ce fichier est affiché tel quel dans Réglages › Nouveautés : un titre « ## » par version,
puis une ligne « - » par changement. Version anglaise : CHANGELOG.md.

## 0.7.0 — 24 décembre 2026

- Doublons : les groupes sont répartis entre « Fichiers personnels », affiché en premier, et « Programmes et autres ». Cette seconde liste regroupe notamment les copies du système, des jeux et des logiciels, ainsi que les fichiers que ScanDisk ne sait pas classer avec certitude. Chaque liste indique le nombre de groupes et la taille des copies supplémentaires.
- Doublons : dans « Programmes et autres », ScanDisk dit pourquoi chaque fichier est rangé là. Avant d'en supprimer un, il prévient qu'un programme peut en avoir besoin.
- Doublons : quand ScanDisk ne trouve qu'une seule copie personnelle dans un groupe, il la signale. L'action reste dans le menu « ⋯ » et demande une confirmation.
- Migration : avant la copie, choisissez les éléments à copier pour voir leur taille, les durées estimées et les problèmes possibles. Copiez avec votre outil habituel. Ensuite, ScanDisk compare la copie à toute l'analyse d'origine, y compris aux éléments décochés.
- Migration : les problèmes affichés sont ceux des éléments cochés. Un bouton montre ceux de toute l'analyse.
- Une phrase courte sous le titre explique à quoi sert chaque page. Elle est aussi accessible au survol ou au clavier dans la barre latérale.
- Rapports HTML et PDF : les doublons personnels sont séparés de ceux de la liste « Programmes et autres ». Le rapport ne suggère de trier que les doublons personnels.
- Ligne de commande : `--duplicates` sépare aussi les deux listes, avec un total pour chacune.
- Windows : lors d'une analyse lancée en tant qu'administrateur, certains fichiers de Windows présents sur le disque étaient pris pour des fichiers en ligne uniquement et ignorés par la recherche de doublons. ScanDisk les inclut désormais dans cette recherche.
- Windows : lors d'une analyse lancée en tant qu'administrateur, des fichiers OneDrive présents sur le disque pouvaient être indiqués « en ligne uniquement ». C'est corrigé.
- Migration : « Vérifier aussi le contenu » ne télécharge plus les fichiers en ligne uniquement (OneDrive…). ScanDisk compare leur taille et leur date, et indique le nombre de fichiers dont le contenu n'a pas été comparé. S'il y en a, une case non cochée propose de les télécharger, avec leur nombre et leur taille.
- Scripts utilisant `--verify-content` : si la copie n'est pas incomplète mais que des fichiers en ligne uniquement n'ont pas pu être comparés sans téléchargement, la commande renvoie désormais 3 au lieu de 0. Prévoyez un traitement distinct pour le code 3 : le contenu n'a été vérifié qu'en partie. Pour autoriser les téléchargements et comparer aussi ces fichiers, ajoutez `--download-online`.
- Nettoyage : dans une fenêtre très basse, toute la page défile, et chaque catégorie reste accessible.

## 0.6.1 — 24 décembre 2026

- Linux : quand UDisks2 dispose d'un relevé SMART pour un disque, ScanDisk peut afficher son état de santé sans droits root. Il lit le dernier relevé enregistré par le service sans réveiller le disque. Si ce relevé date de plus de 30 minutes, son heure est affichée. Si UDisks2 est absent ou ne connaît pas l'état du disque, ScanDisk essaie smartctl, comme avant.
- Linux : quand un volume est réparti sur plusieurs disques (RAID logiciel, LVM ou Btrfs), la santé affichée est celle du moins bon. Avant, ScanDisk ne regardait que le premier.
- Linux : le menu des applications et les fichiers `.scandisk` ont maintenant le nouveau logo.
- Windows : quand un élément d'un dossier de programmes ne peut pas passer par la corbeille, l'avertissement parle bien de suppression.
- Windows : l'écran Nettoyage ne propose plus une corbeille déjà vide.

## 0.6.0 — 23 décembre 2026

- Nouvel écran Programmes, sous Windows : les programmes installés, avec la place qu'ils occupent. « Désinstaller… » ouvre une confirmation, puis lance le désinstalleur du programme. ScanDisk ne supprime aucun fichier lui-même. Si ScanDisk ne peut pas lancer le désinstalleur en toute sécurité, il propose d'ouvrir Paramètres › Applications dans Windows. Les applications du Microsoft Store ne sont pas listées.
- Après avoir lancé le désinstalleur, « Vérifier le résultat » indique si le programme est encore listé. S'il ne l'est plus, ScanDisk indique ce qui reste dans son dossier et peut suggérer des dossiers d'AppData et de ProgramData au nom proche. Ces suggestions sont à vérifier : ScanDisk ne supprime pas ces dossiers.
- Le clic droit sur le dossier reconnu d'un programme propose « Désinstaller… ». Si ScanDisk peut lancer son désinstalleur, l'avertissement avant la mise à la corbeille nomme aussi le programme et conseille de le désinstaller plutôt que de mettre son dossier à la corbeille.
- Doublons : après la réanalyse d'un dossier, les fichiers disparus ou modifiés quittent les résultats. Les autres y restent, et un message conseille de relancer la recherche.
- Doublons : avant de supprimer un fichier depuis cet écran, ScanDisk vérifie si son contenu est identique à celui de l'autre exemplaire. Il avertit s'ils ne sont plus identiques, si l'autre exemplaire est introuvable ou si la comparaison est impossible.
- ScanDisk consulte automatiquement GitHub au plus une fois par jour pour signaler les nouvelles versions annoncées. Désactivable dans Réglages › Nouvelles versions.
- Linux : l'analyse de « / » compte aussi les sous-volumes Btrfs montés sous `/` sur le même système de fichiers, par exemple `/home`. Avant, ils étaient laissés de côté et le total était bien trop petit. Si `/home` est sur un autre système de fichiers, il reste à analyser séparément.
- Nouvelle présentation, commune aux logiciels de la suite : barre latérale bleu nuit, police Inter, contenu dans des cartes. Ce changement de présentation ne retire aucune fonction et ne modifie pas les raccourcis existants.
- Corbeille : si le contenu d'un dossier est accessible par deux chemins, ScanDisk recalcule sa taille avant la confirmation et prévient que, si la mise à la corbeille réussit, le contenu ne sera plus accessible par aucun des deux chemins. Si le dossier n'a pas pu être lu en entier, les chiffres affichés sont partiels. ScanDisk ne met pas directement un point de montage à la corbeille. Sous Linux, si le dossier choisi contient un point de montage, ScanDisk prévient avant de déplacer le dossier : le montage reste actif et vider ensuite la corbeille peut effacer les fichiers accessibles par ce montage. L'écran Nettoyage prévient aussi avant de vider la corbeille si elle contient encore un point de montage.
- Accueil : « Choisir un dossier… » et « Ouvrir une analyse… » sont maintenant dans la page. Sous Linux, votre dossier personnel est proposé en premier, et « / » s'appelle « Tout le système ».
- Un élément que ScanDisk n'a pas pu lire affiche « — » au lieu de « 0 o », et le résumé indique « total partiel ». Un clic sur le nombre d'éléments inaccessibles ouvre leur liste.
- Les noms longs sont coupés au milieu : la fin et l'extension restent lisibles. Le chemin de l'élément choisi s'affiche en bas. Le bouton le copie en entier, même s'il est tronqué à l'écran.
- La barre de gauche affiche les noms dès l'ouverture dans la plupart des cas. Un bouton la réduit aux icônes ou la déplie.
- Clavier : l'élément atteint avec Tab est entouré, Maj + F10 ou la touche Menu ouvre le menu du clic droit, et Ctrl + F ouvre la recherche.
- Dans une petite fenêtre, les filtres et les légendes passent à la ligne au lieu d'être coupés.
- Quand une analyse ne peut pas commencer, ScanDisk l'explique en une phrase. Le détail technique peut être copié.
- Le résumé distingue la taille du dossier analysé de l'espace utilisé sur le lecteur. L'écran Âge des fichiers sélectionne d'abord la tranche la plus ancienne qui contient des fichiers.
- Avec un zoom supérieur à 100 %, la fenêtre pouvait se rouvrir plus grande que l'écran. ScanDisk conserve désormais la taille de la fenêtre à la réouverture. Si la taille enregistrée est trop grande pour l'écran, il la corrige.
- Windows Server 2016 : l'interface de ScanDisk 0.4.1 à 0.5.1 ne démarrait pas quand `cldapi.dll` était absente. ScanDisk 0.6.0 corrige ce problème et peut aussi afficher l'interface sans carte graphique compatible DirectX 12 sur Server 2016. Windows 10 avant la version 1709 peut rencontrer le même problème de DLL ; le correctif n'y a pas été testé.

## 0.5.1 — 21 décembre 2026

- La corbeille du compte est comptée à part dans le Nettoyage. Sous Windows, l'écran Nettoyage additionnait toutes les corbeilles du lecteur : celle du compte, celles des autres comptes du PC et celles laissées par un ancien compte ou une ancienne installation de Windows. « Corbeille » ne compte plus que celle du compte qui lance ScanDisk. Les autres apparaissent à part, sous « Corbeilles des autres comptes », avec une explication ; ScanDisk ne les vide pas.
- Plus de « Envoyer à la corbeille… » sur la corbeille ni sur les éléments système protégés : la corbeille et son contenu, System Volume Information, pagefile.sys et les autres fichiers système, et le dossier de l'installation de Windows en cours d'utilisation avec tout son contenu, même atteint par un lien, une lettre de lecteur qui pointe vers ce dossier ou un partage administratif Windows. Les dossiers Program Files, Program Files (x86) et ProgramData eux-mêmes sont aussi protégés. Pour faire de la place dans Windows\Temp, l'écran Nettoyage renvoie toujours vers le Nettoyage de disque de Windows.
- Le contenu de Program Files, Program Files (x86) et ProgramData peut toujours être mis à la corbeille, mais la confirmation commence par un avertissement : un programme installé peut cesser de fonctionner, et il vaut mieux le désinstaller depuis Windows.
- Sous Windows, ScanDisk 0.5.0 et les versions antérieures pouvaient supprimer définitivement un élément sur un partage réseau ou une clé USB tout en affichant « Envoyé à la corbeille ». Depuis la 0.5.1, si Windows ne peut pas mettre l'élément à la corbeille, ScanDisk en explique la raison et ne le supprime définitivement qu'après confirmation explicite. Annuler est le choix par défaut. Sous Linux, ScanDisk ne propose pas de suppression définitive lorsque la mise à la corbeille échoue.
- « Afficher dans le gestionnaire de fichiers » sur la corbeille du compte ouvre maintenant la Corbeille de Windows. Avant, l'Explorateur ouvrait le dossier parent sans rien montrer, parce qu'il cache ces dossiers.
- Redimensionnement plus fluide avec la carte des tailles : pendant le mouvement, ScanDisk étire la disposition déjà calculée et ne la recalcule qu'une fois la taille stabilisée. La carte est aussi beaucoup plus légère à dessiner.

## 0.5.0 — 14 décembre 2026

- ScanDisk est désormais disponible en anglais comme en français : menus, messages, erreurs, rapports HTML et PDF, export CSV et cette liste. Réglages › Langue propose Système (le choix par défaut : le français pour un système en français, l'anglais sinon), Français et English ; le changement s'applique aussitôt, sans redémarrer.
- L'installateur Windows demande l'anglais ou le français. ScanDisk démarre ensuite dans cette langue tant qu'aucune langue n'est enregistrée dans ses préférences (Réglages › Langue). README.txt, en anglais, accompagne LISEZMOI.txt.
- La ligne de commande suit la langue du système ; `--lang fr` ou `--lang en` l'impose. Les codes de sortie et l'export JSON (clés et valeurs) ne changent pas : les scripts qui les lisent continuent de fonctionner. Le texte affiché et l'export CSV suivent la langue : en anglais, le CSV sépare les colonnes par des virgules ; `--lang fr` conserve les en-têtes français et le séparateur point-virgule.
- Les tailles saisies (taille minimale des doublons et de la recherche) se lisent comme la langue les écrit, « 1,5 Go » en français et « 1.5 GB » en anglais, et sont converties au changement de langue. La taille minimale des doublons est désormais enregistrée en octets ; l'ancien réglage est repris.
- Les comptes passent au singulier quand il n'y en a qu'un : « 1 groupe », « 1 fichier », « 1 dossier ».

## 0.4.2 — 13 décembre 2026

- Sous Windows, si ScanDisk ne parvient pas à ouvrir sa fenêtre à cause d'un problème graphique, il réessaie une fois en utilisant le processeur plutôt que la carte graphique. S'il échoue encore, une boîte de dialogue l'explique, au lieu d'une fermeture sans rien dire.
- Les erreurs qui arrêtent ScanDisk sont signalées dans une boîte de dialogue sous Windows et dans le terminal sous Linux, et notées dans un journal : `crash.log` à côté des préférences, ou `scandisk-crash.log` à côté de l'exécutable en version portable. Sous Windows, le message indique où trouver le journal s'il a pu être créé.

## 0.4.1 — 13 décembre 2026

- Vider la corbeille : la confirmation annonce le contenu réel (taille et nombre d'éléments) de la corbeille que le système va vider, y compris ce que l'analyse ne montre pas. Sous Windows, c'est la corbeille du lecteur analysé ; sous Linux, celle de la session, dans le dossier personnel et sur les autres disques. Le contenu est mesuré de nouveau au clic sur « Vider » : si la taille ou le nombre d'éléments a changé, le nouveau contenu est présenté et il faut confirmer encore. Sous Linux, une corbeille qui ne peut pas être lue entièrement n'est plus vidée par ScanDisk.
- Mise à la corbeille : refusée pour un élément vu à travers un lien suivi, qui viserait un fichier hors de l'analyse. À l'ouverture de la confirmation, un dossier est analysé de nouveau. Juste avant d'agir, ScanDisk revérifie le dossier analysé, les dossiers parents et l'élément lui-même. Si ScanDisk détecte un changement depuis l'analyse ou depuis la confirmation, la mise à la corbeille est refusée.
- `smb://serveur/partage` sous Linux : un sous-dossier du partage monté ailleurs n'est plus pris pour le partage entier.
- « Libérer de l'espace » (OneDrive) : seuls les éléments reconnus par Windows comme synchronisés peuvent être rendus disponibles uniquement en ligne ; les fichiers purement locaux sont laissés en place. Un dossier hors synchronisation, comme un ancien dossier OneDrive après la dissociation du compte, est refusé avec une explication.
- Nettoyage, `--cleanup` et rapports : des pistes à vérifier, et non plus de la place à libérer « sans risque ». Une mise en garde accompagne Windows.old et les points de restauration : les supprimer empêche de revenir en arrière.

## 0.4.0 — 3 décembre 2026

- Nouvel écran Nettoyage : ce qui peut libérer de la place (ancienne installation de Windows, fichiers temporaires, téléchargements de Windows Update, corbeille, caches des navigateurs et de Teams, points de restauration ; sous Linux, ~/.cache, cache des paquets et journal), avec la place libérée et l'outil de Windows à utiliser. Ce sont des pistes à vérifier : supprimer l'ancienne installation de Windows ou les points de restauration empêche de revenir en arrière. ScanDisk ne supprime rien lui-même, sauf la corbeille, après confirmation et seulement sur une analyse en direct. `scandisk --cleanup` l'ouvre directement, y compris sur une analyse enregistrée.
- Rapports HTML et PDF : une section « Recommandations » en tête, avec la place qu'on peut libérer et la marche à suivre.
- Sous Windows, le clic droit sur Program Files, Windows.old, les fichiers temporaires ou un dossier OneDrive propose « Désinstaller un programme », « Nettoyage de disque » ou « Libérer de l'espace » (fichiers gardés en ligne seulement).
- Nouvel écran Migration. Avant la copie : chemins trop longs, fichiers trop gros pour une clé FAT32, noms refusés par OneDrive, et durée de copie estimée vers une clé USB ou par le réseau (débits dans Réglages › Migration). Après la copie : vérification de la copie (taille et date, contenu en option), avec les fichiers manquants, différents, en plus, de casse ou de forme Unicode différente, et les liens à la place de vrais fichiers. `scandisk-cli --verify-copy` sort avec le code 2 si la copie est incomplète.
- Fichiers OneDrive « en ligne uniquement » : une colonne « En ligne » donne leur taille sous chaque dossier, à côté de ce qui est vraiment sur le disque. Ils ne comptent rien dans la taille allouée, même quand OneDrive est fermé.
- Santé du disque dans la barre latérale (bonne, à surveiller, mauvaise), avec l'usure du SSD, les heures de fonctionnement, les secteurs défectueux et la température au survol ; une pastille la signale dans la barre réduite. Disques SATA (en administrateur) et NVMe sous Windows, smartctl sous Linux. `scandisk-cli --health` l'ajoute au résumé.
- Version installée : « Analyser avec ScanDisk » dans le clic droit de l'Explorateur, sur un dossier, le fond d'un dossier ou un lecteur (sous Windows 11, dans « Afficher d'autres options »).
- Partages réseau : une adresse `smb://serveur/partage` s'ouvre directement (sous Linux, partage déjà ouvert dans le gestionnaire de fichiers), le partage est présenté comme tel, sans part « Non analysé », et il s'analyse sans demande d'élévation.
- L'infobulle de pagefile.sys, hiberfil.sys, WinSxS, Windows.old et des autres fichiers système de Windows explique ce que c'est et comment les réduire.
- Carte des tailles : un clic sur un type de la légende met ses fichiers en évidence.
- Taille allouée exacte des tout petits fichiers rangés dans la MFT (Windows), par exemple ceux de la corbeille.
- Paquets Linux : libxkbcommon-x11 fait partie des dépendances ; sans elle, ScanDisk ne démarrait pas dans une session X11.
- En 1024 × 768, l'en-tête de l'anneau passe sur deux lignes au lieu de rogner l'anneau.

## 0.3.0 — 3 décembre 2026

- Nouvelle présentation, plus sobre. Une barre latérale remplace le ruban : les écrans de l'analyse, les lecteurs avec leur jauge (un clic lance l'analyse) et les dernières analyses enregistrées. En haut, une ligne résume l'analyse avec la barre d'occupation du disque.
- Les icônes sont dessinées par ScanDisk au lieu d'être des emoji : identiques sous Linux et sous Windows, sans police à installer.
- L'anneau est en nuances d'une seule couleur, le plus gros dossier ressort seul. La carte des tailles s'affiche à côté, d'un clic dans la barre d'outils.
- Tableaux plus aérés, dates relatives (« il y a 3 j ») et pastilles pour les éléments particuliers (accès refusé, en ligne uniquement…). Thèmes clair et sombre revus ; tout tient sur un écran de 1366 × 768. Dans une fenêtre de moins de 1200 points de large (fenêtre par défaut d'un écran de 1024 × 768 ou de 1366 × 768), la barre latérale se réduit à ses icônes, libellés au survol. À côté de l'anneau, la colonne de date reste entière ; dans une fenêtre très étroite, elle est masquée au lieu d'être coupée.
- Types : la plus grosse catégorie s'ouvre d'office, un champ cherche un type ou une extension, et les fichiers sont listés avec leur dossier et leur date.
- Doublons : la place récupérable en tête. Dans chaque groupe, le plus ancien exemplaire est marqué « À garder » ; les autres ont un bouton Corbeille.
- Rapports : nom du client en tête des rapports PDF et HTML, aperçu du rapport avant de le produire, et liste des derniers rapports (un clic les ouvre).
- Les écrans vides s'expliquent : analyse en cours, dossier vide, aucun fichier ne correspond, aucun doublon.
- Les nouveautés sont dans Réglages › Nouveautés. Après une mise à jour depuis la 0.2.0, l'annonce commence à la 0.2.1 au lieu de reprendre tout le journal.
- Un fichier de préférences retouché sous Windows (Bloc-notes, PowerShell) et enregistré avec une marque d'ordre des octets est de nouveau lu ; il était ignoré en entier, et tous les réglages revenaient à leur valeur par défaut.

## 0.2.1 — 2 décembre 2026

- Nom du PC et session de l'utilisateur : la fenêtre, le résumé de la ligne de commande, les rapports HTML et PDF et les exports CSV et JSON indiquent l'ordinateur analysé et la session (avec le nom complet s'il est renseigné), pour savoir à qui appartient le PC. Lancé avec sudo, par un autre compte administrateur ou par SYSTEM, ScanDisk indique la vraie session et le compte utilisé.
- Une analyse enregistrée garde le PC d'où elle vient : rouverte, exportée ou comparée plus tard, sur un autre PC, elle l'affiche toujours. La comparaison montre les deux postes. Les analyses des versions précédentes s'ouvrent toujours (ordinateur « inconnu ») ; une version précédente de ScanDisk ne peut pas ouvrir celles de la 0.2.1.
- Aide › Nouveautés : cette liste, affichée une fois après chaque mise à jour.
- Sur un petit écran (1024 × 768, 1366 × 768), la fenêtre s'ouvre à sa taille au lieu de dépasser. Sa taille et sa position sont gardées d'un lancement à l'autre ; sous Windows, une fenêtre restée sur un écran débranché revient sur l'écran.
- Ligne de commande : les erreurs s'affichent en français, sans cause répétée (« Erreur : Impossible de lire /x : introuvable »).
- Corbeille : depuis une analyse enregistrée, la mise à la corbeille est refusée, pour ne jamais supprimer un fichier actuel à partir d'une ancienne analyse.
- Une analyse enregistrée tronquée ou démesurée est refusée rapidement, sans réserver d'énormes quantités de mémoire.
- Le bouton Arrêter interrompt aussi le traitement de grands dossiers, sans attendre la fin du lot en cours.
- Version portable : le test d'écriture du dossier n'écrase plus jamais un fichier existant.
- Version portable : les préférences d'une ancienne version portable (portable.txt et preferences.json) sont relues.
- Les préférences sont écrites dans un fichier temporaire puis renommées : jamais de fichier à moitié écrit.
- Une réinstallation pour l'utilisateur seul garde ses préférences.

## 0.2.0 — 16 novembre 2026

- Bandeau à onglets, bandeau du disque et diagramme circulaire (dossiers ou types).
- Rapport PDF, export d'une seule arborescence, arborescence complète dans les rapports.
- Carte des tailles masquée par défaut ; version portable.

## 0.1.0 — 11 novembre 2026

- Première version : moteur de scan, interface, carte des tailles, types et âge des fichiers, recherche, doublons, exports, analyses enregistrées, lecture directe de la MFT sous Windows.
