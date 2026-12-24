# Construction : `packaging/source-tarball.sh --vendor`, copier les deux archives de dist/ dans
# ~/rpmbuild/SOURCES, puis `rpmbuild -ba packaging/fedora/scandisk.spec`.
# Les crates sont embarquées (archive vendor) : la construction se fait hors ligne.
# À construire sur la version de Fedora visée (glibc de la cible), par exemple en conteneur.

Name:           scandisk
Version:        0.7.0
Release:        1%{?dist}
Summary:        Disk usage analyzer: size tree, size map, file types, duplicates
Summary(fr):    Analyse de l'occupation disque : arborescence, carte, types, doublons

# ScanDisk est sous GPL-3.0-or-later. Licences des crates embarquées (détail par crate dans
# LICENSE.dependencies) : quand une crate offre un choix « A OR B », MIT ou Apache-2.0 sont
# retenus. Polices embarquées : Inter (OFL-1.1) et Phosphor (MIT) ; celles d'egui : Ubuntu Font
# Licence, OFL-1.1 (emoji), MIT (Hack).
# rpmlint signale Ubuntu-font-1.0 (identifiant SPDX exact) comme absent de la liste Fedora :
# gardé, puisque la police est bien embarquée.
License:        GPL-3.0-or-later AND Apache-2.0 AND MIT AND Unicode-3.0 AND BSD-3-Clause AND BSD-2-Clause AND Zlib AND ISC AND BSL-1.0 AND MPL-2.0 AND OFL-1.1 AND Ubuntu-font-1.0 AND CC0-1.0
Source0:        %{name}-%{version}.tar.gz
Source1:        %{name}-%{version}-vendor.tar.gz

ExclusiveArch:  x86_64

BuildRequires:  cargo >= 1.95
BuildRequires:  rust >= 1.95
BuildRequires:  gcc
BuildRequires:  desktop-file-utils
BuildRequires:  libappstream-glib

# Chargées à l'exécution (dlopen) par winit et wgpu : RPM ne les voit pas seul.
# Déclarées par soname, comme le veut Fedora pour une bibliothèque.
Requires:       libwayland-client.so.0()(64bit)
Requires:       libwayland-egl.so.1()(64bit)
Requires:       libxkbcommon.so.0()(64bit)
Requires:       libxkbcommon-x11.so.0()(64bit)
Requires:       libX11.so.6()(64bit)
Requires:       libXcursor.so.1()(64bit)
Requires:       libXi.so.6()(64bit)
Requires:       libXrandr.so.2()(64bit)
Requires:       libEGL.so.1()(64bit)
Requires:       libvulkan.so.1()(64bit)
Requires:       hicolor-icon-theme
Requires:       shared-mime-info
# Recherche des nouvelles versions.
Requires:       curl

Recommends:     xdg-desktop-portal
Recommends:     glib2
Recommends:     xdg-utils
# Santé des disques : sans droits root, puis en secours.
Recommends:     udisks2
Suggests:       smartmontools

%description
ScanDisk shows what fills a disk: a tree sorted by size with logical and
allocated sizes, a size map colored by file type, the largest and oldest
files, duplicates, and how a folder grew between two scans. Reports export
to HTML, CSV or JSON.

%description -l fr
ScanDisk montre ce qui remplit un disque : arborescence triée par taille
(tailles logique et allouée), carte colorée par type de fichier, plus gros
et plus anciens fichiers, doublons, et évolution d'un dossier entre deux
analyses. Les rapports s'exportent en HTML, CSV ou JSON.

%prep
%autosetup -n %{name}-%{version} -a 1
# Sources publiques seulement : Source0, hors crates embarquées, ne doit contenir ni note
# interne à la racine ni code de suivi interne (voir packaging/source-tarball.sh).
sh packaging/source-tarball.sh --check . || exit 1
mkdir -p .cargo
cat > .cargo/config.toml << 'TOML'
[source.crates-io]
replace-with = "vendored-sources"

[source.vendored-sources]
directory = "vendor"
TOML

%build
# Options Rust de Fedora si les macros sont là ; sinon de quoi produire les infos de débogage.
export RUSTFLAGS="%{?build_rustflags}%{!?build_rustflags:-Copt-level=3 -Cdebuginfo=2}"
cargo build --release --frozen --workspace

%install
install -Dpm 0755 target/release/scandisk %{buildroot}%{_bindir}/scandisk
install -Dpm 0755 target/release/scandisk-cli %{buildroot}%{_bindir}/scandisk-cli
desktop-file-install --dir=%{buildroot}%{_datadir}/applications \
    packaging/linux/org.scandisk.ScanDisk.desktop
install -Dpm 0644 packaging/linux/org.scandisk.ScanDisk.svg \
    %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/org.scandisk.ScanDisk.svg
install -Dpm 0644 packaging/linux/org.scandisk.ScanDisk.xml \
    %{buildroot}%{_datadir}/mime/packages/org.scandisk.ScanDisk.xml
install -Dpm 0644 packaging/linux/org.scandisk.ScanDisk.metainfo.xml \
    %{buildroot}%{_metainfodir}/org.scandisk.ScanDisk.metainfo.xml
install -Dpm 0644 vendor/LICENSE.dependencies LICENSE.dependencies

%check
export RUSTFLAGS="%{?build_rustflags}%{!?build_rustflags:-Copt-level=3 -Cdebuginfo=2}"
cargo test --release --frozen --workspace
desktop-file-validate %{buildroot}%{_datadir}/applications/org.scandisk.ScanDisk.desktop
appstream-util validate-relax --nonet %{buildroot}%{_metainfodir}/org.scandisk.ScanDisk.metainfo.xml

%files
%license LICENSE LICENSE.dependencies
%{_bindir}/scandisk
%{_bindir}/scandisk-cli
%{_datadir}/applications/org.scandisk.ScanDisk.desktop
%{_datadir}/icons/hicolor/scalable/apps/org.scandisk.ScanDisk.svg
%{_datadir}/mime/packages/org.scandisk.ScanDisk.xml
%{_metainfodir}/org.scandisk.ScanDisk.metainfo.xml

%changelog
* Fri Dec 25 2026 ScanDisk <scandisk@localhost> - 0.7.0-1
- Doublons : fichiers personnels d'abord, programmes et autres dans une liste à part
- Migration : étapes avant et après la copie, taille, durées et problèmes visibles tout de suite
- Une phrase sous le titre de chaque page

* Thu Dec 24 2026 ScanDisk <scandisk@localhost> - 0.6.1-1
- Santé des disques sans droits root si UDisks2 dispose d'un relevé ; smartctl en secours
- Volume réparti sur plusieurs disques : santé du moins bon
- Menu des applications et fichiers .scandisk : nouveau logo

* Wed Dec 23 2026 ScanDisk <scandisk@localhost> - 0.6.0-1
- Windows : nouvel écran Programmes, lancement du désinstalleur après confirmation, puis bilan ; ScanDisk ne supprime lui-même aucun fichier
- Doublons : après une réanalyse, seuls les fichiers disparus ou modifiés quittent les résultats ; depuis l'écran Doublons, comparaison avec l'autre exemplaire avant une suppression
- Analyse de « / » : les sous-volumes Btrfs montés sous « / » sur le même système de fichiers, par exemple /home, sont comptés
- Nouvelle présentation, commune aux logiciels de la suite
- Interface : sous Linux, dossier personnel proposé en premier ; éléments non lus signalés et listés, noms longs lisibles, barre latérale repliable, navigation au clavier
- Vérification automatique des nouvelles versions sur GitHub, au plus une fois par jour ; désactivable dans Réglages › Nouvelles versions

* Mon Dec 21 2026 ScanDisk <scandisk@localhost> - 0.5.1-1
- Windows : corbeille du compte comptée à part dans le Nettoyage, corbeilles des autres comptes listées à part
- Windows : pas de mise à la corbeille de la corbeille, des fichiers système ni du dossier Windows du système ; avertissement avant de toucher aux dossiers de programmes
- Suppression définitive seulement après confirmation explicite quand Windows ne peut pas mettre l'élément à la corbeille ; sous Linux, pas de copie vers une corbeille d'un autre volume
- Redimensionnement plus fluide avec la carte des tailles

* Mon Dec 14 2026 ScanDisk <scandisk@localhost> - 0.5.0-1
- Interface en français et en anglais (Réglages › Langue), rapports et exports compris
- Ligne de commande dans la langue du système, ou --lang fr / --lang en ; codes de sortie et JSON inchangés
- Tailles saisies lues et converties selon la langue ; seuil des doublons enregistré en octets

* Sun Dec 13 2026 ScanDisk <scandisk@localhost> - 0.4.2-1
- Windows : second essai avec le processeur plutôt que la carte graphique si la fenêtre ne s'ouvre pas à cause d'un problème graphique
- Erreurs d'arrêt signalées (boîte de dialogue sous Windows, terminal sous Linux) et notées dans un journal

* Sun Dec 13 2026 ScanDisk <scandisk@localhost> - 0.4.1-1
- Vidage de la corbeille : contenu réel annoncé, revérifié au clic
- Mise à la corbeille refusée à travers un lien, cible revérifiée avant d'agir
- smb:// n'ouvre plus un sous-dossier monté à la place du partage entier
- « Libérer de l'espace » réservé aux dossiers vraiment synchronisés
- Nettoyage : des pistes à vérifier, mise en garde pour Windows.old et les points de restauration

* Thu Dec 03 2026 ScanDisk <scandisk@localhost> - 0.4.0-1
- Écran Nettoyage : ce qui peut libérer de la place ; recommandations dans les rapports
- Écran Migration : problèmes de copie, durée estimée, vérification de la copie
- Fichiers OneDrive en ligne, santé du disque (SMART), partages smb://

* Thu Dec 03 2026 ScanDisk <scandisk@localhost> - 0.3.0-1
- Nouvelle présentation : barre latérale, ligne de résumé, icônes dessinées
- Écrans Types, Doublons et Rapports revus ; client nommé dans les rapports
- États vides expliqués ; Réglages › Nouveautés
- Icônes dessinées par ScanDisk : la police emoji n'est plus requise

* Wed Dec 02 2026 ScanDisk <scandisk@localhost> - 0.2.1-1
- Nom du PC et session de l'utilisateur dans les rapports, exports et analyses
- Liste des nouveautés (Aide › Nouveautés) ; fenêtre adaptée aux petits écrans
- Police emoji requise ; message d'erreur de la CLI en français ; correctifs

* Mon Nov 16 2026 ScanDisk <scandisk@localhost> - 0.2.0-1
- Bandeau à onglets, bandeau du disque et diagramme circulaire (dossiers ou types)
- Rapport PDF, export d'une seule arborescence, arborescence complète dans les rapports
- Carte des tailles masquée par défaut ; mode portable (portable.txt)

* Wed Nov 11 2026 ScanDisk <scandisk@localhost> - 0.1.0-1
- Première version : moteur de scan, interface, carte des tailles, types et âge des
  fichiers, recherche, doublons, exports, analyses enregistrées, lecture MFT sous Windows
