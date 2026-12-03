# Nouveautés de ScanDisk

Ce fichier est affiché tel quel dans Réglages › Nouveautés : un titre « ## » par version,
puis une ligne « - » par changement.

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
