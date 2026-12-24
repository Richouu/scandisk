//! Tests de cas limites : comparaison, filtres, unités, enregistrement et doublons.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use scandisk_core::compare::{CompareOptions, compare};
use scandisk_core::duplicates::{
    DuplicateOptions, DuplicateProgress, Recheck, collect_candidates, find_duplicates, recheck,
};
use scandisk_core::filter::{AgeBucket, DateFilter, NamePattern};
use scandisk_core::snapshot::{self, SnapshotMeta};
use scandisk_core::units::{UnitSystem, format_delta, format_size, parse_size};
use scandisk_core::{CancelToken, NodeId, Progress, ScanOptions, SizeKind, Tree, scan};

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> TempDir {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("scandisk-edge-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        TempDir(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn scan_tree(root: &Path) -> Tree {
    scan(
        root,
        &ScanOptions::default(),
        &CancelToken::new(),
        &Progress::new(),
    )
    .unwrap()
    .tree
}

// --- compare --------------------------------------------------------------------------

#[test]
fn compare_reports_changes_that_cancel_out_at_the_root() {
    let tmp = TempDir::new();
    fs::write(tmp.path().join("ancien.bin"), vec![1u8; 10_000]).unwrap();
    let before = scan_tree(tmp.path());
    fs::remove_file(tmp.path().join("ancien.bin")).unwrap();
    fs::write(tmp.path().join("nouveau.bin"), vec![2u8; 10_000]).unwrap();
    let after = scan_tree(tmp.path());

    let options = CompareOptions {
        min_delta: 1,
        max_children: 100,
    };
    let diff = compare(&before, &after, SizeKind::Logical, options);
    assert_eq!(diff.delta(), 0);
    let names: Vec<_> = diff
        .children
        .iter()
        .map(|c| c.name.to_string_lossy().into_owned())
        .collect();
    assert!(
        names.contains(&"ancien.bin".to_string()) && names.contains(&"nouveau.bin".to_string()),
        "un fichier supprimé et un fichier ajouté de même taille doivent apparaître : {names:?}"
    );
}

#[test]
fn compare_reports_changes_that_cancel_out_in_a_subfolder() {
    let tmp = TempDir::new();
    fs::create_dir(tmp.path().join("d")).unwrap();
    fs::write(tmp.path().join("d/a.bin"), vec![1u8; 10_000]).unwrap();
    fs::write(tmp.path().join("grossit.bin"), vec![1u8; 10]).unwrap();
    let before = scan_tree(tmp.path());
    fs::remove_file(tmp.path().join("d/a.bin")).unwrap();
    fs::write(tmp.path().join("d/b.bin"), vec![2u8; 10_000]).unwrap();
    fs::write(tmp.path().join("grossit.bin"), vec![1u8; 5_000]).unwrap();
    let after = scan_tree(tmp.path());

    let options = CompareOptions {
        min_delta: 1,
        max_children: 100,
    };
    let diff = compare(&before, &after, SizeKind::Logical, options);
    let d = diff.children.iter().find(|c| &*c.name == "d");
    assert!(
        d.is_some_and(|d| d.children.len() == 2),
        "le dossier d (un fichier remplacé par un autre de même taille) doit être détaillé"
    );
}

#[test]
fn compare_identical_trees_has_no_children() {
    let tmp = TempDir::new();
    fs::write(tmp.path().join("a.bin"), vec![1u8; 100]).unwrap();
    let tree = scan_tree(tmp.path());
    let diff = compare(&tree, &tree, SizeKind::Logical, CompareOptions::default());
    assert_eq!(diff.delta(), 0);
    assert!(diff.children.is_empty());
}

#[test]
fn compare_honours_max_children() {
    let tmp = TempDir::new();
    let before = scan_tree(tmp.path());
    for i in 0..10 {
        fs::write(
            tmp.path().join(format!("f{i}.bin")),
            vec![0u8; 1_000 * (i + 1)],
        )
        .unwrap();
    }
    let after = scan_tree(tmp.path());
    let options = CompareOptions {
        min_delta: 1,
        max_children: 3,
    };
    let diff = compare(&before, &after, SizeKind::Logical, options);
    let sizes: Vec<_> = diff.children.iter().map(|c| c.delta()).collect();
    assert_eq!(
        sizes,
        [10_000, 9_000, 8_000],
        "les trois plus forts écarts, dans l'ordre"
    );
}

// --- filtres --------------------------------------------------------------------------

#[test]
fn name_pattern_edge_cases() {
    let m = |p: &str, n: &str| {
        NamePattern::parse(p).is_some_and(|p| p.matches(std::ffi::OsStr::new(n)))
    };
    assert!(m("*", ""));
    assert!(m("*", "n'importe quoi"));
    assert!(!m("?", ""));
    assert!(m("?", "é"));
    assert!(
        m("ÉTÉ*", "été 2024.txt"),
        "insensible à la casse, accents compris"
    );
    assert!(m("a**b", "ab"));
    assert!(!m("a?b", "ab"));
    assert!(
        m(".", "fichier.txt"),
        "sans joker, le point est littéral et cherché dans le nom"
    );
    assert!(!m(".", "fichiertxt"));
    assert!(m("*.tar.gz", "archive.tar.gz"));
    assert!(!m("*.tar.gz", "archive.tar.gz.part"));
}

#[test]
fn age_and_date_filters_survive_extreme_dates() {
    let now = 1_700_000_000;
    for modified in [i64::MIN + 1, i64::MAX, -1, 0] {
        let _ = AgeBucket::of(Some(modified), now);
        let _ = DateFilter::NewerThan(u32::MAX).matches(Some(modified), now);
        let _ = DateFilter::OlderThan(0).matches(Some(modified), now);
    }
}

#[test]
fn date_filter_boundaries() {
    let day = 86_400;
    let now = 1_000 * day;
    assert!(!DateFilter::NewerThan(0).matches(Some(now), now));
    assert!(DateFilter::OlderThan(0).matches(Some(now), now));
    assert!(DateFilter::NewerThan(1).matches(Some(now - day + 1), now));
    assert!(!DateFilter::NewerThan(1).matches(Some(now - day), now));
    assert!(
        DateFilter::NewerThan(1).matches(Some(now + 5 * day), now),
        "date future = récent"
    );
    assert!(!DateFilter::OlderThan(1).matches(Some(now + 5 * day), now));
}

// --- unités ---------------------------------------------------------------------------

#[test]
fn format_size_boundaries() {
    use UnitSystem::{Binary, Decimal};
    assert_eq!(format_size(0, Binary), "0 o");
    assert_eq!(format_size(1023, Binary), "1023 o");
    assert_eq!(format_size(1024, Binary), "1,0 Kio");
    assert_eq!(format_size(999, Decimal), "999 o");
    assert_eq!(format_size(1000, Decimal), "1,0 Ko");
    assert_eq!(
        format_size(1024 * 1024 - 1, Binary),
        "1,0 Mio",
        "pas de « 1024,0 Kio »"
    );
    assert_eq!(
        format_size(1_000_000 - 1, Decimal),
        "1,0 Mo",
        "pas de « 1000,0 Ko »"
    );
    assert!(!format_size(u64::MAX, Binary).contains("NaN"));
    assert!(!format_size(u64::MAX, Decimal).is_empty());
    assert_eq!(format_delta(i128::MIN, Binary).chars().next(), Some('−'));
    assert_eq!(format_delta(0, Binary), "0 o");
}

#[test]
fn parse_size_edge_cases() {
    assert_eq!(parse_size("1,5 Go"), Some(1_500_000_000));
    assert_eq!(parse_size("1.5 Gio"), Some(1_610_612_736));
    assert_eq!(parse_size("1 000"), Some(1_000));
    assert_eq!(parse_size("0"), Some(0));
    assert_eq!(parse_size("512"), Some(512));
    assert_eq!(parse_size("10k"), Some(10_240));
    assert_eq!(parse_size("10KB"), Some(10_000));
    assert_eq!(parse_size(""), None);
    assert_eq!(parse_size("   "), None);
    assert_eq!(parse_size("abc"), None);
    assert_eq!(parse_size("-5"), None);
    assert_eq!(parse_size("1.2.3"), None);
    assert_eq!(parse_size("."), None);
    assert_eq!(parse_size("5 xyz"), None);
    assert_eq!(parse_size("99999999999999999999 To"), None, "dépassement");
    assert_eq!(parse_size("1e3"), None);
}

// --- enregistrement ---------------------------------------------------------------------

#[test]
fn truncated_or_corrupted_snapshots_never_panic() {
    let tmp = TempDir::new();
    fs::create_dir_all(tmp.path().join("a/b")).unwrap();
    fs::write(tmp.path().join("a/b/f.bin"), vec![7u8; 300]).unwrap();
    fs::write(tmp.path().join("g.bin"), vec![8u8; 12]).unwrap();
    let tree = scan_tree(tmp.path());
    let mut bytes = Vec::new();
    snapshot::save(
        &tree,
        &SnapshotMeta {
            scanned_at: 1,
            errors: 2,
            machine: scandisk_core::Machine::current(),
        },
        &mut bytes,
    )
    .unwrap();
    assert!(snapshot::load(&bytes[..]).is_ok());

    for cut in 0..bytes.len() {
        assert!(
            snapshot::load(&bytes[..cut]).is_err(),
            "un fichier tronqué à {cut}/{} octets doit être refusé",
            bytes.len()
        );
    }
    for i in 0..bytes.len() {
        let mut broken = bytes.clone();
        broken[i] ^= 0xff;
        let _ = snapshot::load(&broken[..]);
    }
}

// --- doublons ---------------------------------------------------------------------------

#[test]
fn duplicates_ignore_files_changed_or_removed_after_the_scan() {
    let tmp = TempDir::new();
    let p = |n: &str| tmp.path().join(n);
    fs::write(p("a.bin"), vec![5u8; 4_000]).unwrap();
    fs::write(p("b.bin"), vec![5u8; 4_000]).unwrap();
    fs::write(p("c.bin"), vec![5u8; 4_000]).unwrap();
    fs::write(p("d.bin"), vec![9u8; 4_000]).unwrap();
    let tree = scan_tree(tmp.path());
    let candidates = collect_candidates(&tree, NodeId::ROOT, DuplicateOptions::default());
    assert_eq!(candidates.len(), 4);

    fs::write(p("b.bin"), vec![5u8; 10]).unwrap();
    fs::remove_file(p("c.bin")).unwrap();

    let progress = DuplicateProgress::default();
    let report = find_duplicates(candidates, &CancelToken::new(), &progress);
    assert!(!report.cancelled);
    assert_eq!(
        report.errors, 2,
        "b.bin (taille changée) et c.bin (supprimé)"
    );
    assert!(
        report.groups.is_empty(),
        "il ne reste plus aucun couple identique"
    );
}

/// Un fichier passé « en ligne uniquement » après l'analyse n'est pas lu : Windows le
/// téléchargerait.
#[cfg(windows)]
#[test]
fn duplicates_do_not_read_a_file_moved_online_after_the_scan() {
    let tmp = TempDir::new();
    for name in ["a.bin", "b.bin", "c.bin"] {
        fs::write(tmp.path().join(name), vec![5u8; 4_000]).unwrap();
    }
    let tree = scan_tree(tmp.path());
    let candidates = collect_candidates(&tree, NodeId::ROOT, DuplicateOptions::default());
    assert_eq!(candidates.len(), 3);
    // Par .NET : `attrib +O` n'existe pas sur toutes les versions de Windows.
    let moved = tmp.path().join("c.bin");
    let script = format!("[IO.File]::SetAttributes('{}', 'Offline')", moved.display());
    let set = std::process::Command::new("powershell")
        .args(["-NoProfile", "-Command", &script])
        .status();
    assert!(set.unwrap().success());
    let attributes =
        std::os::windows::fs::MetadataExt::file_attributes(&fs::metadata(&moved).unwrap());
    assert_ne!(attributes & 0x1000, 0, "attribut hors connexion posé");
    let progress = DuplicateProgress::default();
    let report = find_duplicates(candidates, &CancelToken::new(), &progress);
    assert_eq!(report.errors, 1);
    assert_eq!(report.groups.len(), 1);
    assert_eq!(report.groups[0].files.len(), 2);
}

/// Deux exemplaires, puis un retiré de l'arbre : plus aucun groupe dans le résultat ni dans le
/// rapport.
#[test]
fn a_group_with_one_file_left_is_dropped_from_the_reports() {
    let tmp = TempDir::new();
    fs::write(tmp.path().join("a.bin"), vec![1u8; 500]).unwrap();
    fs::write(tmp.path().join("b.bin"), vec![1u8; 500]).unwrap();
    let mut tree = scan_tree(tmp.path());
    let candidates = collect_candidates(&tree, NodeId::ROOT, DuplicateOptions::default());
    let progress = DuplicateProgress::default();
    let mut report = find_duplicates(candidates, &CancelToken::new(), &progress);
    assert_eq!(report.groups.len(), 1);
    assert_eq!(report.prune(&tree), None, "rien de retiré");
    let removed = report.groups[0].files[0];
    assert!(tree.detach(removed));
    assert_eq!(report.prune(&tree), Some(vec![]));
    assert!(report.groups.is_empty());
    assert_eq!(report.wasted(), 0);
}

/// Avant la suppression d'un doublon, les deux fichiers sont relus en entier : une différence
/// à la fin d'un gros fichier de même taille et de même date est vue.
#[test]
fn a_duplicate_is_read_again_before_it_is_deleted() {
    let tmp = TempDir::new();
    let p = |n: &str| tmp.path().join(n);
    let check = |other: &str| recheck(&p("a.bin"), &p(other), &CancelToken::new());
    let mut content = vec![5u8; 3 << 20];
    fs::write(p("a.bin"), &content).unwrap();
    fs::write(p("b.bin"), &content).unwrap();
    assert_eq!(check("b.bin"), Some(Recheck::Identical));

    let date = fs::metadata(p("b.bin")).unwrap().modified().unwrap();
    *content.last_mut().unwrap() = 6;
    fs::write(p("b.bin"), &content).unwrap();
    let file = fs::File::options().write(true).open(p("b.bin")).unwrap();
    file.set_modified(date).unwrap();
    drop(file);
    assert_eq!(check("b.bin"), Some(Recheck::Different));

    assert_eq!(check("absent.bin"), Some(Recheck::OtherMissing));
    assert_eq!(
        check("a.bin"),
        Some(Recheck::OtherMissing),
        "le même fichier"
    );
    fs::create_dir(p("dossier")).unwrap();
    assert_eq!(check("dossier"), Some(Recheck::OtherMissing));

    let target_gone = recheck(&p("absent.bin"), &p("a.bin"), &CancelToken::new());
    assert_eq!(target_gone, Some(Recheck::Unreadable), "rien n'est prouvé");

    let stopped = CancelToken::new();
    stopped.cancel();
    assert_eq!(recheck(&p("a.bin"), &p("b.bin"), &stopped), None);
}

/// L'autre exemplaire est devenu un lien vers le fichier à supprimer : il n'en reste qu'un.
#[cfg(unix)]
#[test]
fn a_link_to_the_deleted_file_is_not_another_copy() {
    let tmp = TempDir::new();
    let p = |n: &str| tmp.path().join(n);
    fs::create_dir(p("a")).unwrap();
    fs::write(p("a/f.bin"), b"contenu").unwrap();
    std::os::unix::fs::symlink(p("a/f.bin"), p("lien.bin")).unwrap();
    std::os::unix::fs::symlink(p("a"), p("b")).unwrap();
    for other in ["lien.bin", "b/f.bin"] {
        let found = recheck(&p("a/f.bin"), &p(other), &CancelToken::new());
        assert_eq!(found, Some(Recheck::OtherMissing), "{other}");
    }
}

/// Un fichier qui ne peut pas être ouvert ne passe jamais pour identique.
#[test]
fn an_unreadable_copy_is_reported() {
    let tmp = TempDir::new();
    let (a, b) = (tmp.path().join("a.bin"), tmp.path().join("b.bin"));
    fs::write(&a, b"contenu").unwrap();
    fs::write(&b, b"contenu").unwrap();
    #[cfg(windows)]
    let _held = {
        use std::os::windows::fs::OpenOptionsExt;
        let mut options = fs::File::options();
        options.read(true).share_mode(0).open(&b).unwrap()
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&b, fs::Permissions::from_mode(0o000)).unwrap();
        if fs::read(&b).is_ok() {
            return;
        }
    }
    for (target, other) in [(&a, &b), (&b, &a)] {
        let found = recheck(target, other, &CancelToken::new());
        assert_eq!(found, Some(Recheck::Unreadable));
    }
}

#[test]
fn duplicate_groups_are_sorted_by_wasted_space() {
    let tmp = TempDir::new();
    let p = |n: &str| tmp.path().join(n);
    for n in ["p1", "p2"] {
        fs::write(p(n), vec![1u8; 100]).unwrap();
    }
    for n in ["g1", "g2", "g3"] {
        fs::write(p(n), vec![2u8; 1_000]).unwrap();
    }
    let tree = scan_tree(tmp.path());
    let candidates = collect_candidates(&tree, NodeId::ROOT, DuplicateOptions::default());
    let report = find_duplicates(
        candidates,
        &CancelToken::new(),
        &DuplicateProgress::default(),
    );
    let wasted: Vec<_> = report.groups.iter().map(|g| g.wasted()).collect();
    assert_eq!(wasted, [2_000, 100]);
    assert_eq!(report.wasted(), 2_100);
}
