//! Un même sous-volume btrfs monté à plusieurs endroits, dans un espace de noms de montage isolé
//! (`unshare`, sans droits root). Sauté sans btrfs ou sans `unshare`.
#![cfg(target_os = "linux")]
// Fichier de tests : un échec doit faire paniquer immédiatement.
#![allow(clippy::expect_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use scandisk_core::{CancelToken, NodeFlags, NodeId, Progress, ScanOptions, Tree, scan};

const INSIDE: &str = "SCANDISK_TEST_MOUNTS";

/// `b1`, `b2` et `b3` montrent le même sous-volume ; un tmpfs cache `b1/disque`.
const PLACES: &str = r#"
for place in b1 b2 b3; do mount --bind "$1/source" "$1/racine/$place"; done
mount -t tmpfs none "$1/racine/b1/disque"
"#;

/// Un fichier du sous-volume monté en `b1` se voit aussi à deux autres endroits : à la racine,
/// lue avant `b1`, et dans un dossier profond, lu après.
const FILES: &str = r#"
mount --bind "$1/source" "$1/racine/b1"
mkdir -p "$1/racine/z/1/2/3/4/5/6"
for file in lien.bin z/1/2/3/4/5/6/lien.bin; do
    : > "$1/racine/$file"; mount --bind "$1/source/commun.bin" "$1/racine/$file"
done
"#;

const RUN: &str = r#"SCANDISK_TEST_MOUNTS="$1/racine" exec "$2" --exact "$3" --nocapture"#;

fn runs(command: &mut Command) -> bool {
    command.output().is_ok_and(|output| output.status.success())
}

#[test]
fn rescanning_a_place_counted_elsewhere_keeps_the_totals() {
    let name = "rescanning_a_place_counted_elsewhere_keeps_the_totals";
    isolated(name, PLACES, places);
}

#[test]
fn a_file_mounted_on_another_is_counted_once() {
    isolated("a_file_mounted_on_another_is_counted_once", FILES, files);
}

/// Relance le test `name` après les montages de `script` ; là, `check` reçoit la racine.
fn isolated(name: &str, script: &str, check: fn(&Path)) {
    if let Some(root) = std::env::var_os(INSIDE) {
        return check(&PathBuf::from(root));
    }
    let base =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{}", std::process::id()));
    let source = base.join("source");
    for place in ["b1", "b2", "b3"] {
        fs::create_dir_all(base.join("racine").join(place)).expect("création");
    }
    let subvolume = runs(
        Command::new("btrfs")
            .args(["subvolume", "create"])
            .arg(&source),
    );
    if !subvolume || !runs(Command::new("unshare").args(["-rm", "true"])) {
        eprintln!("sauté : ni btrfs ni unshare ici");
        fs::remove_dir_all(&base).expect("nettoyage");
        return;
    }
    fs::create_dir_all(source.join("disque")).expect("création");
    fs::write(source.join("commun.bin"), [1u8; 3000]).expect("écriture");
    fs::write(source.join("disque/temoin.bin"), [1u8; 4000]).expect("écriture");
    let output = Command::new("unshare")
        .args(["-rm", "sh", "-c", &format!("set -e{script}{RUN}"), "sh"])
        .arg(&base)
        .arg(std::env::current_exe().expect("exécutable"))
        .arg(name)
        .output()
        .expect("unshare");
    fs::remove_dir_all(&base).expect("nettoyage");
    let text = String::from_utf8_lossy(&output.stdout);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{text}\n{errors}");
    assert!(text.contains("1 passed"), "{text}\n{errors}");
}

fn read(folder: &Path, whole: Option<&Path>, cross_mounts: bool) -> Tree {
    let options = ScanOptions {
        whole: whole.map(Path::to_path_buf),
        cross_mounts,
        ..ScanOptions::default()
    };
    let read = scan(folder, &options, &CancelToken::new(), &Progress::new());
    read.expect("analyse").tree
}

fn totals(tree: &Tree) -> (u64, u32) {
    (tree.root().logical, tree.root().files)
}

fn files(root: &Path) {
    let once = |follow_links: bool| {
        let options = ScanOptions {
            follow_links,
            ..ScanOptions::default()
        };
        let read = scan(root, &options, &CancelToken::new(), &Progress::new());
        totals(&read.expect("analyse").tree)
    };
    // Les deux fichiers du sous-volume, et deux autres entrées qui n'ajoutent pas d'octets.
    assert_eq!(once(false), (7000, 4));
    assert_eq!(once(true), (7000, 4), "liens suivis");
    fs::hard_link(root.join("b1/commun.bin"), root.join("b1/dur.bin")).expect("lien dur");
    assert_eq!(once(false), (7000, 5), "lien dur");
    assert_eq!(once(true), (7000, 5), "lien dur, liens suivis");
}

fn places(root: &Path) {
    for cross in [false, true] {
        let mut tree = read(root, None, cross);
        // Un fichier commun aux trois endroits, et celui que b1 cache : deux fichiers en tout.
        assert_eq!(totals(&tree), (7000, 2), "traversée : {cross}");
        for folder in ["b1", "b2", "b3", "b2/disque", "b3/disque"] {
            let id = folder.split('/').try_fold(NodeId::ROOT, |dir, name| {
                tree.children(dir).find(|&id| tree.get(id).name() == name)
            });
            // Un dossier laissé de côté n'est pas lu : ses enfants ne sont pas dans l'arbre.
            let Some(id) = id else {
                assert_eq!(folder, "b3/disque");
                continue;
            };
            let part = read(&root.join(folder), Some(root), cross);
            let elsewhere = part.root().flags.contains(NodeFlags::SKIPPED);
            assert_eq!(elsewhere, folder == "b2" || folder == "b3", "{folder}");
            assert!(tree.graft(id, part), "{folder}");
            assert_eq!(totals(&tree), (7000, 2), "{folder} réanalysé");
        }
        // À part, l'autre endroit se lit en entier.
        assert_eq!(totals(&read(&root.join("b2"), None, cross)), (7000, 2));
    }
}
