//! Tests d'intégration du moteur : arborescences générées dans un dossier temporaire,
//! tailles attendues vérifiées.

// Fichier de tests : un échec doit faire paniquer immédiatement.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use scandisk_core::export::{self, ExportMeta};
use scandisk_core::{
    CancelToken, NodeFlags, NodeId, Progress, ScanEvent, ScanOptions, ScanOutcome, Tree, scan,
    spawn_scan,
};

/// Dossier temporaire supprimé à la fin du test (pas de dépendance `tempfile`).
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> TempDir {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("scandisk-test-{}-{n}", std::process::id()));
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

/// Contenu pseudo-aléatoire (incompressible) de `len` octets.
fn write_file(path: &Path, len: usize) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let mut state: u64 = 0x9E37_79B9_7F4A_7C15 ^ len as u64;
    let data: Vec<u8> = (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state as u8
        })
        .collect();
    let mut f = File::create(path).unwrap();
    f.write_all(&data).unwrap();
    f.sync_all().unwrap();
}

fn run(root: &Path, options: &ScanOptions) -> ScanOutcome {
    scan(root, options, &CancelToken::new(), &Progress::new()).unwrap()
}

fn run_default(root: &Path) -> ScanOutcome {
    run(root, &ScanOptions::default())
}

/// Cherche un nœud par chemin relatif à la racine.
fn find(tree: &Tree, rel: &str) -> NodeId {
    let target = tree.root_path().join(rel);
    tree.iter()
        .map(|(id, _)| id)
        .find(|&id| tree.path(id) == target)
        .unwrap_or_else(|| panic!("{rel} introuvable"))
}

#[test]
fn sizes_and_counts_are_aggregated() {
    let tmp = TempDir::new();
    write_file(&tmp.path().join("a.bin"), 1000);
    write_file(&tmp.path().join("sub/b.bin"), 5000);
    write_file(&tmp.path().join("sub/deeper/c.bin"), 0);
    fs::create_dir(tmp.path().join("empty")).unwrap();

    let out = run_default(tmp.path());
    let tree = &out.tree;
    assert!(!out.cancelled);
    assert_eq!(out.errors, 0);
    assert_eq!(tree.root().logical, 6000);
    assert_eq!(tree.root().files, 3);
    assert_eq!(tree.root().dirs, 3);
    let sub = tree.get(find(tree, "sub"));
    assert_eq!(sub.logical, 5000);
    assert_eq!((sub.files, sub.dirs), (2, 1));
    // La taille allouée d'un dossier est la somme de celles de ses fichiers.
    let alloc_sum: u64 = tree
        .iter()
        .filter(|(_, n)| !n.is_dir())
        .map(|(_, n)| n.allocated)
        .sum();
    assert_eq!(tree.root().allocated, alloc_sum);
    assert!(tree.root().modified_secs().is_some());
}

#[test]
fn allocated_covers_dense_files() {
    let tmp = TempDir::new();
    write_file(&tmp.path().join("dense.bin"), 1 << 20);
    let out = run_default(tmp.path());
    let node = out.tree.get(find(&out.tree, "dense.bin"));
    assert_eq!(node.logical, 1 << 20);
    assert!(node.allocated >= node.logical, "allouée {}", node.allocated);
}

// Sous Windows, `set_len` ne crée pas de fichier creux (il faut FSCTL_SET_SPARSE) :
// ce cas se vérifie à la main (`fsutil sparse setflag`, voir docs/DECISIONS.md).
#[cfg(unix)]
#[test]
fn sparse_file_has_small_allocation() {
    let tmp = TempDir::new();
    let path = tmp.path().join("sparse.img");
    let f = File::create(&path).unwrap();
    f.set_len(256 << 20).unwrap();
    drop(f);

    let out = run_default(tmp.path());
    let node = out.tree.get(find(&out.tree, "sparse.img"));
    assert_eq!(node.logical, 256 << 20);
    assert!(node.allocated < 1 << 20, "allouée {}", node.allocated);
    assert_eq!(out.tree.root().allocated, node.allocated);
}

#[test]
fn hard_links_are_counted_once() {
    let tmp = TempDir::new();
    write_file(&tmp.path().join("a/original.bin"), 100_000);
    fs::create_dir(tmp.path().join("b")).unwrap();
    fs::hard_link(
        tmp.path().join("a/original.bin"),
        tmp.path().join("b/link.bin"),
    )
    .unwrap();
    fs::hard_link(
        tmp.path().join("a/original.bin"),
        tmp.path().join("b/link2.bin"),
    )
    .unwrap();

    let out = run_default(tmp.path());
    let tree = &out.tree;
    assert_eq!(tree.root().logical, 100_000);
    assert_eq!(tree.root().files, 3);
    let dups = tree
        .iter()
        .filter(|(_, n)| n.flags.contains(NodeFlags::HARDLINK_DUP))
        .count();
    assert_eq!(dups, 2);
    // Chaque doublon garde sa taille affichable.
    for (_, n) in tree.iter().filter(|(_, n)| !n.is_dir()) {
        assert_eq!(n.logical, 100_000);
    }
}

#[cfg(unix)]
#[test]
fn symlinks_are_not_followed_by_default() {
    let tmp = TempDir::new();
    let outside = TempDir::new();
    write_file(&outside.path().join("big.bin"), 1 << 20);
    write_file(&tmp.path().join("small.bin"), 10);
    std::os::unix::fs::symlink(outside.path(), tmp.path().join("to_dir")).unwrap();
    std::os::unix::fs::symlink(outside.path().join("big.bin"), tmp.path().join("to_file")).unwrap();

    let out = run_default(tmp.path());
    let tree = &out.tree;
    let to_dir = tree.get(find(tree, "to_dir"));
    assert!(to_dir.flags.contains(NodeFlags::LINK));
    assert!(!to_dir.is_dir());
    // Taille d'un lien symbolique = longueur du chemin cible.
    let link_len = outside.path().as_os_str().len() as u64;
    assert_eq!(to_dir.logical, link_len);
    assert!(tree.root().logical < 1 << 20);
    assert_eq!(tree.root().files, 3);
    assert_eq!(tree.root().dirs, 0);
}

#[cfg(unix)]
#[test]
fn follow_links_counts_targets_once() {
    let tmp = TempDir::new();
    let outside = TempDir::new();
    write_file(&outside.path().join("big.bin"), 1 << 20);
    write_file(&tmp.path().join("inner/data.bin"), 4000);
    std::os::unix::fs::symlink(outside.path(), tmp.path().join("to_outside")).unwrap();
    // Deux liens vers un même fichier interne + un lien vers son dossier : pas de double compte.
    std::os::unix::fs::symlink(tmp.path().join("inner/data.bin"), tmp.path().join("l1")).unwrap();
    std::os::unix::fs::symlink(tmp.path().join("inner"), tmp.path().join("l_inner")).unwrap();

    let options = ScanOptions {
        follow_links: true,
        ..ScanOptions::default()
    };
    let out = run(tmp.path(), &options);
    let tree = &out.tree;
    assert_eq!(tree.root().logical, (1 << 20) + 4000);
    let to_outside = tree.get(find(tree, "to_outside"));
    assert!(to_outside.flags.contains(NodeFlags::LINK | NodeFlags::DIR));
    assert_eq!(to_outside.logical, 1 << 20);
}

#[cfg(unix)]
#[test]
fn symlink_loops_terminate() {
    let tmp = TempDir::new();
    write_file(&tmp.path().join("a/f.bin"), 123);
    std::os::unix::fs::symlink(tmp.path(), tmp.path().join("a/back_to_root")).unwrap();
    std::os::unix::fs::symlink("..", tmp.path().join("a/parent")).unwrap();

    let options = ScanOptions {
        follow_links: true,
        ..ScanOptions::default()
    };
    let out = run(tmp.path(), &options);
    assert_eq!(out.tree.root().logical, 123);
    assert!(out.tree.len() < 10, "{} nœuds", out.tree.len());
    let skipped = out
        .tree
        .iter()
        .filter(|(_, n)| n.flags.contains(NodeFlags::SKIPPED))
        .count();
    assert_eq!(skipped, 2);
}

#[cfg(unix)]
#[test]
fn unreadable_directory_is_reported_not_fatal() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = TempDir::new();
    write_file(&tmp.path().join("ok.bin"), 500);
    write_file(&tmp.path().join("locked/secret.bin"), 9999);
    let locked = tmp.path().join("locked");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    // Sous root, les permissions ne bloquent rien : le test n'a alors pas de sens.
    let is_root = fs::read_dir(&locked).is_ok();

    let out = run_default(tmp.path());
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    if is_root {
        return;
    }
    let tree = &out.tree;
    assert_eq!(out.errors, 1);
    assert!(
        tree.get(find(tree, "locked"))
            .flags
            .contains(NodeFlags::ERROR)
    );
    assert_eq!(tree.root().logical, 500);
    assert!(!out.cancelled);
}

#[cfg(target_os = "linux")]
#[test]
fn non_utf8_names_round_trip() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let tmp = TempDir::new();
    let name = OsStr::from_bytes(b"caf\xe9.txt");
    let path = tmp.path().join(name);
    // Certains systèmes de fichiers refusent les noms non UTF-8 : rien à tester alors.
    if File::create(&path).is_err() {
        return;
    }
    let out = run_default(tmp.path());
    let (id, _) = out.tree.iter().find(|(_, n)| n.name() == name).unwrap();
    assert_eq!(out.tree.path(id), path);
    assert!(out.tree.path(id).exists());
}

#[test]
fn excluded_directories_are_skipped() {
    let tmp = TempDir::new();
    write_file(&tmp.path().join("keep/a.bin"), 100);
    write_file(&tmp.path().join("skip/b.bin"), 100_000);
    let options = ScanOptions {
        excluded: vec![fs::canonicalize(tmp.path()).unwrap().join("skip")],
        ..ScanOptions::default()
    };
    let out = run(tmp.path(), &options);
    let skip = out.tree.get(find(&out.tree, "skip"));
    assert!(skip.flags.contains(NodeFlags::SKIPPED));
    assert_eq!(skip.logical, 0);
    assert_eq!(out.tree.root().logical, 100);
}

#[test]
fn cancelled_scan_returns_partial_tree() {
    let tmp = TempDir::new();
    write_file(&tmp.path().join("a/b.bin"), 10);
    let cancel = CancelToken::new();
    cancel.cancel();
    let out = scan(
        tmp.path(),
        &ScanOptions::default(),
        &cancel,
        &Progress::new(),
    )
    .unwrap();
    assert!(out.cancelled);
    assert_eq!(out.tree.len(), 1);
}

#[test]
fn root_errors_are_reported() {
    let tmp = TempDir::new();
    let missing = tmp.path().join("absent");
    assert!(
        scan(
            &missing,
            &ScanOptions::default(),
            &CancelToken::new(),
            &Progress::new()
        )
        .is_err()
    );
    write_file(&tmp.path().join("file.bin"), 1);
    let file = tmp.path().join("file.bin");
    assert!(
        scan(
            &file,
            &ScanOptions::default(),
            &CancelToken::new(),
            &Progress::new()
        )
        .is_err()
    );
}

#[test]
fn background_scan_matches_synchronous_scan() {
    let tmp = TempDir::new();
    for i in 0..50 {
        write_file(&tmp.path().join(format!("d{}/f{i}.bin", i % 7)), i * 100);
    }
    let sync = run_default(tmp.path());

    let handle = spawn_scan(tmp.path(), ScanOptions::default(), Duration::from_millis(5)).unwrap();
    let mut finished = false;
    for event in handle.events() {
        if let ScanEvent::Finished(summary) = event {
            assert!(!summary.cancelled);
            assert_eq!(summary.progress.files, 50);
            finished = true;
            break;
        }
    }
    assert!(finished);
    let tree = handle.join();
    assert_eq!(tree.root().logical, sync.tree.root().logical);
    assert_eq!(tree.root().allocated, sync.tree.root().allocated);
    assert_eq!(tree.len(), sync.tree.len());
}

#[test]
fn exports_are_well_formed() {
    let tmp = TempDir::new();
    write_file(&tmp.path().join("x/y.bin"), 2048);
    write_file(&tmp.path().join("z.bin"), 10);
    let out = run_default(tmp.path());

    let mut json = Vec::new();
    export::write_json(&out.tree, ExportMeta::default(), None, &mut json).unwrap();
    let value: serde_json::Value = serde_json::from_slice(&json).unwrap();
    assert_eq!(value["tree"]["logical"], 2058);
    assert_eq!(value["tree"]["children"][0]["name"], "x");
    assert_eq!(value["tree"]["children"][0]["children"][0]["logical"], 2048);

    let mut shallow = Vec::new();
    export::write_json(&out.tree, ExportMeta::default(), Some(0), &mut shallow).unwrap();
    let value: serde_json::Value = serde_json::from_slice(&shallow).unwrap();
    assert!(value["tree"].get("children").is_none());

    let mut csv = Vec::new();
    export::write_csv(&out.tree, &Default::default(), None, &mut csv).unwrap();
    let text = String::from_utf8(csv).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 1 + 4); // en-tête + racine, x, y.bin, z.bin
    assert!(lines[1].contains(";2058;"));
    assert!(lines[2].ends_with(";Dossier;1;2048;") || lines[2].contains(";Dossier;1;2048;"));
}

#[test]
fn csv_export_in_english_uses_commas() {
    let tmp = TempDir::new();
    write_file(&tmp.path().join("x/y.bin"), 2048);
    let out = run_default(tmp.path());
    let _en = scandisk_core::lang::scoped(scandisk_core::lang::Lang::En);
    let mut csv = Vec::new();
    export::write_csv(&out.tree, &Default::default(), None, &mut csv).unwrap();
    let text = String::from_utf8(csv).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines[0].starts_with("Path,Type,"), "{}", lines[0]);
    assert!(lines[2].contains(",Folder,1,2048,"), "{}", lines[2]);
}

#[test]
fn type_statistics_match_folder_totals() {
    use scandisk_core::SizeKind;
    use scandisk_core::categories::{Category, TypeFilter, largest_files_of_type, type_stats};
    let tmp = TempDir::new();
    write_file(&tmp.path().join("mail/Archive.PST"), 50_000);
    write_file(&tmp.path().join("mail/cache.ost"), 30_000);
    write_file(&tmp.path().join("dl/setup.zip"), 20_000);
    write_file(&tmp.path().join("dl/data.7z"), 5_000);
    write_file(&tmp.path().join("LISEZMOI"), 100);
    fs::hard_link(
        tmp.path().join("dl/setup.zip"),
        tmp.path().join("copie.zip"),
    )
    .unwrap();

    let out = run_default(tmp.path());
    let stats = type_stats(&out.tree, NodeId::ROOT, SizeKind::Logical);
    assert_eq!(
        stats.total.logical,
        out.tree.root().logical,
        "liens durs comptés une fois"
    );
    let cats: Vec<_> = stats.categories.iter().map(|c| c.category).collect();
    assert_eq!(cats, [Category::Mail, Category::Archive, Category::Other]);
    assert_eq!(stats.categories[0].total.logical, 80_000);
    assert_eq!(
        stats.categories[0].extensions[0].extension.as_deref(),
        Some("pst")
    );
    assert_eq!(stats.categories[1].total.files, 2);

    let mail = largest_files_of_type(
        &out.tree,
        NodeId::ROOT,
        &TypeFilter::Category(Category::Mail),
        10,
        SizeKind::Logical,
    );
    let names: Vec<_> = mail
        .iter()
        .map(|&id| out.tree.get(id).name().to_owned())
        .collect();
    assert_eq!(names, ["Archive.PST", "cache.ost"]);
    let zips = largest_files_of_type(
        &out.tree,
        NodeId::ROOT,
        &TypeFilter::Extension(Some("zip".into())),
        10,
        SizeKind::Logical,
    );
    assert_eq!(zips.len(), 1, "le doublon de lien dur n'est pas listé");
}

#[test]
fn ages_and_filtered_search() {
    use scandisk_core::SizeKind;
    use scandisk_core::filter::{
        AgeBucket, DateFilter, FileFilter, NamePattern, age_stats, now_secs, search,
    };
    use std::time::{Duration as D, SystemTime};

    let tmp = TempDir::new();
    let day = 86_400;
    let set_age = |name: &str, len: usize, days: u64| {
        let path = tmp.path().join(name);
        write_file(&path, len);
        let when = SystemTime::now() - D::from_secs(days * day);
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(when)
            .unwrap();
    };
    set_age("logs/recent.log", 1_000, 2);
    set_age("logs/vieux.log", 50_000, 500);
    set_age("logs/tres_vieux.log", 200_000, 2_000);
    set_age("photos/IMG_0001.jpg", 80_000, 100);

    let out = run_default(tmp.path());
    let now = now_secs();
    let ages = age_stats(&out.tree, NodeId::ROOT, now);
    let by = |b: AgeBucket| ages.iter().find(|(x, _)| *x == b).map(|(_, t)| *t).unwrap();
    assert_eq!(by(AgeBucket::LessThanMonth).logical, 1_000);
    assert_eq!(by(AgeBucket::OneToSixMonths).logical, 80_000);
    assert_eq!(by(AgeBucket::OneToThreeYears).logical, 50_000);
    assert_eq!(by(AgeBucket::MoreThanThreeYears).logical, 200_000);
    let all: u64 = ages.iter().map(|(_, t)| t.logical).sum();
    assert_eq!(all, out.tree.root().logical);

    // Journaux de plus de 10 Kio non modifiés depuis plus d'un an.
    let filter = FileFilter {
        pattern: NamePattern::parse("*.LOG"),
        min_size: 10_000,
        date: DateFilter::OlderThan(365),
        category: None,
    };
    let result = search(&out.tree, NodeId::ROOT, &filter, 10, SizeKind::Logical, now);
    assert_eq!(result.total.files, 2);
    assert_eq!(result.total.logical, 250_000);
    let names: Vec<_> = result
        .largest
        .iter()
        .map(|&id| out.tree.get(id).name().to_owned())
        .collect();
    assert_eq!(names, ["tres_vieux.log", "vieux.log"]);
}

#[test]
fn duplicate_funnel() {
    use scandisk_core::duplicates::{
        DuplicateOptions, DuplicateProgress, collect_candidates, find_duplicates,
    };
    let tmp = TempDir::new();
    let p = |name: &str| tmp.path().join(name);
    // Contenu de 200 Kio : au-delà de l'empreinte partielle (64 Kio).
    let big: Vec<u8> = (0..200 * 1024).map(|i| (i * 7 % 251) as u8).collect();
    fs::create_dir_all(p("copies")).unwrap();
    fs::write(p("a.bin"), &big).unwrap();
    fs::write(p("copies/a2.bin"), &big).unwrap();
    let mut last_differs = big.clone();
    *last_differs.last_mut().unwrap() ^= 0xff;
    fs::write(p("b.bin"), &last_differs).unwrap();
    let mut first_differs = big.clone();
    first_differs[0] ^= 0xff;
    fs::write(p("c.bin"), &first_differs).unwrap();
    fs::write(p("petit1.txt"), b"bonjour").unwrap();
    fs::write(p("copies/petit2.txt"), b"bonjour").unwrap();
    fs::write(p("vide1"), b"").unwrap();
    fs::write(p("vide2"), b"").unwrap();
    fs::hard_link(p("a.bin"), p("lien_dur.bin")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(p("a.bin"), p("lien_symbolique.bin")).unwrap();

    let out = run_default(tmp.path());
    let tree = &out.tree;
    let name = |id| tree.get(id).name().to_string_lossy().into_owned();

    let candidates = collect_candidates(tree, NodeId::ROOT, DuplicateOptions::default());
    // a (ou son lien dur, une seule fois), a2, b, c, petit1, petit2.
    assert_eq!(
        candidates.len(),
        6,
        "{:?}",
        candidates.iter().map(|c| &c.path).collect::<Vec<_>>()
    );
    let progress = DuplicateProgress::default();
    let report = find_duplicates(candidates, &CancelToken::new(), &progress);
    assert!(!report.cancelled);
    assert_eq!(report.errors, 0);
    assert_eq!(report.read_partial, 6);
    assert_eq!(
        report.read_full, 3,
        "a, a2 et b passent l'étape partielle ; c est éliminé"
    );
    assert_eq!(report.groups.len(), 2);
    let first: Vec<String> = report.groups[0].files.iter().map(|&id| name(id)).collect();
    assert!(
        first.contains(&"a2.bin".to_string()) && first.len() == 2,
        "{first:?}"
    );
    assert_eq!(report.groups[0].wasted(), 200 * 1024);
    let second: Vec<String> = report.groups[1].files.iter().map(|&id| name(id)).collect();
    assert_eq!(second.len(), 2);
    assert!(second.iter().all(|n| n.starts_with("petit")));
    assert_eq!(report.wasted(), 200 * 1024 + 7);

    // Taille minimale : les petits fichiers ne sont plus candidats.
    let options = DuplicateOptions { min_size: 1024 };
    assert_eq!(collect_candidates(tree, NodeId::ROOT, options).len(), 4);

    // Fichier modifié après le scan : écarté et compté, le groupe disparaît.
    fs::write(p("copies/a2.bin"), b"autre contenu").unwrap();
    let candidates = collect_candidates(tree, NodeId::ROOT, options);
    let report = find_duplicates(
        candidates,
        &CancelToken::new(),
        &DuplicateProgress::default(),
    );
    assert_eq!(report.errors, 1);
    assert!(report.groups.is_empty());

    // Annulation.
    let cancel = CancelToken::new();
    cancel.cancel();
    let candidates = collect_candidates(tree, NodeId::ROOT, DuplicateOptions::default());
    let report = find_duplicates(candidates, &cancel, &DuplicateProgress::default());
    assert!(report.cancelled);
    assert!(report.groups.is_empty());
}

#[test]
fn snapshot_round_trip() {
    use scandisk_core::snapshot::{SnapshotMeta, load, save};
    let tmp = TempDir::new();
    write_file(&tmp.path().join("a/b/c.bin"), 3000);
    write_file(&tmp.path().join("a/d.txt"), 10);
    write_file(&tmp.path().join("e.zip"), 70_000);
    write_file(&tmp.path().join("retire/f.bin"), 500);
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::ffi::OsStrExt;
        let _ = File::create(tmp.path().join(std::ffi::OsStr::from_bytes(b"caf\xe9")));
    }
    let mut tree = run_default(tmp.path()).tree;
    let removed = find(&tree, "retire");
    assert!(tree.detach(removed));

    let meta = SnapshotMeta {
        scanned_at: 1_700_000_000,
        errors: 3,
        machine: scandisk_core::Machine::current(),
    };
    let mut buf = Vec::new();
    save(&tree, &meta, &mut buf).unwrap();
    let (loaded, loaded_meta) = load(buf.as_slice()).unwrap();
    assert_eq!(loaded_meta, meta);
    assert_eq!(loaded.root_path(), tree.root_path());

    // Mêmes nœuds (dans le même ordre de parcours), mêmes chemins et mêmes données.
    let original: Vec<NodeId> = tree.descendants(NodeId::ROOT).collect();
    let reloaded: Vec<NodeId> = loaded.descendants(NodeId::ROOT).collect();
    assert_eq!(original.len(), reloaded.len());
    for (&a, &b) in original.iter().zip(&reloaded) {
        let (na, nb) = (tree.get(a), loaded.get(b));
        assert_eq!(tree.path(a), loaded.path(b));
        assert_eq!(
            (
                na.logical,
                na.allocated,
                na.files,
                na.dirs,
                na.modified,
                na.flags
            ),
            (
                nb.logical,
                nb.allocated,
                nb.files,
                nb.dirs,
                nb.modified,
                nb.flags
            )
        );
    }
    assert!(
        loaded
            .descendants(NodeId::ROOT)
            .all(|id| loaded.get(id).name() != "retire")
    );
    assert_eq!(
        loaded.len(),
        original.len(),
        "les nœuds détachés ne sont pas enregistrés"
    );
}

#[test]
fn compare_two_scans() {
    use scandisk_core::SizeKind;
    use scandisk_core::compare::{ChangeKind, CompareOptions, compare};
    let tmp = TempDir::new();
    write_file(&tmp.path().join("docs/grossit.bin"), 10_000);
    write_file(&tmp.path().join("docs/stable.bin"), 5_000);
    write_file(&tmp.path().join("vieux/supprime.bin"), 20_000);
    let before = run_default(tmp.path()).tree;

    write_file(&tmp.path().join("docs/grossit.bin"), 60_000);
    fs::remove_dir_all(tmp.path().join("vieux")).unwrap();
    write_file(&tmp.path().join("nouveau/ajoute.bin"), 7_000);
    let after = run_default(tmp.path()).tree;

    let options = CompareOptions {
        min_delta: 1,
        max_children: 100,
    };
    let diff = compare(&before, &after, SizeKind::Logical, options);
    assert_eq!(diff.delta(), 60_000 - 10_000 - 20_000 + 7_000);
    let child = |name: &str| {
        diff.children
            .iter()
            .find(|c| &*c.name == name)
            .unwrap()
            .clone()
    };
    let docs = child("docs");
    assert_eq!((docs.kind, docs.delta()), (ChangeKind::Changed, 50_000));
    assert_eq!(docs.children.len(), 1, "stable.bin n'a pas changé");
    assert_eq!(&*docs.children[0].name, "grossit.bin");
    assert_eq!(
        (child("vieux").kind, child("vieux").delta()),
        (ChangeKind::Removed, -20_000)
    );
    let nouveau = child("nouveau");
    assert_eq!((nouveau.kind, nouveau.delta()), (ChangeKind::Added, 7_000));
    assert_eq!(nouveau.children[0].kind, ChangeKind::Added);
    // Tri : les plus forts écarts d'abord.
    assert_eq!(&*diff.children[0].name, "docs");

    // Seuil : sous 8 000 octets d'écart, « nouveau » disparaît.
    let coarse = compare(
        &before,
        &after,
        SizeKind::Logical,
        CompareOptions {
            min_delta: 8_000,
            max_children: 100,
        },
    );
    assert!(coarse.children.iter().all(|c| &*c.name != "nouveau"));
}

#[test]
fn html_report_is_self_contained_and_escaped() {
    use scandisk_core::SizeKind;
    use scandisk_core::duplicates::{
        DuplicateOptions, DuplicateProgress, collect_candidates, find_duplicates,
    };
    use scandisk_core::report::{Listing, ReportInput, write_html};
    use scandisk_core::units::UnitSystem;
    let tmp = TempDir::new();
    // Windows interdit < > " dans les noms : on y vérifie l'échappement de & et '.
    #[cfg(unix)]
    let (tricky, escaped) = (
        "docs/<script>alert(1)</script>.txt",
        "&lt;script&gt;alert(1)&lt;/script&gt;.txt",
    );
    #[cfg(windows)]
    let (tricky, escaped) = ("docs/Tom & Jerry's.txt", "Tom &amp; Jerry&#39;s.txt");
    write_file(&tmp.path().join(tricky), 2000);
    write_file(&tmp.path().join("copie1.bin"), 4000);
    fs::copy(tmp.path().join("copie1.bin"), tmp.path().join("copie2.bin")).unwrap();
    let out = run_default(tmp.path());
    let dups = find_duplicates(
        collect_candidates(&out.tree, NodeId::ROOT, DuplicateOptions::default()),
        &CancelToken::new(),
        &DuplicateProgress::default(),
    );
    let input = ReportInput {
        tree: &out.tree,
        scanned_at: 1_700_000_000,
        machine: Default::default(),
        client: None,
        errors: 0,
        units: UnitSystem::Binary,
        kind: SizeKind::Logical,
        volume: scandisk_core::platform::space_of_path(tmp.path()),
        duplicates: Some(&dups),
        listing: Listing::default(),
    };
    let mut html = Vec::new();
    write_html(&input, &mut html).unwrap();
    let html = String::from_utf8(html).unwrap();
    assert!(html.starts_with("<!doctype html>"));
    assert!(html.trim_end().ends_with("</html>"));
    assert!(html.contains("Rapport d'occupation disque"));
    assert!(html.contains(escaped), "nom de fichier non échappé");
    assert!(!html.contains("<script>"));
    assert!(html.contains("copie2.bin"), "section doublons");
    // Autonome : aucune ressource externe.
    assert!(!html.contains("http://") && !html.contains("https://") && !html.contains("<link"));
}

#[test]
fn subtree_export_lists_the_whole_branch_in_html_and_pdf() {
    use scandisk_core::SizeKind;
    use scandisk_core::pdf_report::write_pdf;
    use scandisk_core::report::{Listing, ReportInput, write_html};
    use scandisk_core::units::UnitSystem;
    let tmp = TempDir::new();
    write_file(
        &tmp.path().join("Users/alice/Documents/Rapport été.docx"),
        3000,
    );
    write_file(&tmp.path().join("Users/alice/Images/photo.jpg"), 5000);
    write_file(&tmp.path().join("Users/bob/notes.txt"), 100);
    write_file(&tmp.path().join("Windows/system.dll"), 9000);
    let out = run_default(tmp.path());
    let users = out
        .tree
        .children(NodeId::ROOT)
        .find(|&c| out.tree.get(c).name() == "Users")
        .expect("Users");
    let sub = out.tree.subtree(users);
    assert_eq!(sub.root_path(), tmp.path().join("Users"));
    assert_eq!(sub.root().logical, 8100);

    let input = |files| ReportInput {
        tree: &sub,
        scanned_at: 1_700_000_000,
        machine: Default::default(),
        client: None,
        errors: 0,
        units: UnitSystem::Binary,
        kind: SizeKind::Logical,
        volume: None,
        duplicates: None,
        listing: Listing {
            full: true,
            files,
            levels: None,
        },
    };
    let mut html = Vec::new();
    write_html(&input(false), &mut html).unwrap();
    let html = String::from_utf8(html).unwrap();
    // Toute la profondeur, mais rien hors de Users.
    for name in ["alice", "Documents", "Images", "bob"] {
        assert!(html.contains(name), "{name} absent");
    }
    assert!(!html.contains("system.dll") && !html.contains("Windows"));
    // Sans les fichiers, photo.jpg n'apparaît que dans « Plus gros fichiers » ; avec, aussi
    // dans l'arborescence.
    assert_eq!(html.matches("photo.jpg").count(), 1);
    let mut html = Vec::new();
    write_html(&input(true), &mut html).unwrap();
    assert_eq!(
        String::from_utf8(html)
            .unwrap()
            .matches("photo.jpg")
            .count(),
        2
    );

    // Un seul niveau : les comptes, sans leur contenu (export de C:\\Users).
    let one_level = Listing {
        full: true,
        files: false,
        levels: Some(1),
    };
    let rows = scandisk_core::report::listing_rows(&sub, SizeKind::Logical, one_level);
    let names: Vec<_> = rows
        .iter()
        .map(|(id, depth)| (sub.get(*id).name().to_string_lossy().into_owned(), *depth))
        .collect();
    assert_eq!(names, [("alice".to_string(), 1), ("bob".to_string(), 1)]);
    assert!(one_level.note().contains("un seul niveau"));
    let mut csv = Vec::new();
    scandisk_core::export::write_csv(&sub, &Default::default(), one_level.max_depth(), &mut csv)
        .unwrap();
    let csv = String::from_utf8(csv).unwrap();
    assert!(csv.contains("alice") && !csv.contains("Documents"));

    let mut pdf = Vec::new();
    write_pdf(&input(true), &mut pdf).unwrap();
    assert!(pdf.starts_with(b"%PDF-1.4") && pdf.ends_with(b"%%EOF\n"));
    let contains = |needle: &[u8]| pdf.windows(needle.len()).any(|w| w == needle);
    // Nom accentué encodé en WinAnsi dans le flux de la page.
    assert!(contains(b"(Rapport \xe9t\xe9.docx) Tj"));
    assert!(contains(b"(Documents"));
    assert!(!contains(b"system.dll"));
}

#[test]
fn file_categories_use_names_and_folders() {
    use scandisk_core::SizeKind;
    use scandisk_core::categories::{Category, type_stats};
    let tmp = TempDir::new();
    let files = [
        ("steamapps/common/Jeu/data.bin", 7000, Category::Games),
        ("steamapps/common/Jeu/intro.mp4", 3000, Category::Games),
        (
            "projet/node_modules/lib/logo.png",
            500,
            Category::Development,
        ),
        ("projet/target/debug/outil", 900, Category::Development),
        ("projet/src/main.rs", 100, Category::Development),
        ("cache/vignette.jpg", 300, Category::Temporary),
        (".Trash-1000/files/film.mkv", 4000, Category::Trash),
        ("bin/outil", 800, Category::Program),
        ("lib/libfoo.so.6", 600, Category::Program),
        ("journaux/syslog.log.1", 200, Category::Temporary),
        ("polices/belle.ttf", 150, Category::Font),
        ("locale/fr.mo", 120, Category::AppData),
        ("rapport.pdf", 110, Category::Document),
        ("inconnu.xyz", 50, Category::Other),
    ];
    for (path, size, _) in files {
        write_file(&tmp.path().join(path), size);
    }
    let out = run_default(tmp.path());
    let stats = type_stats(&out.tree, NodeId::ROOT, SizeKind::Logical);
    for category in Category::ALL {
        let expected: u64 = files
            .iter()
            .filter(|(_, _, c)| *c == category)
            .map(|(_, size, _)| *size as u64)
            .sum();
        let got = stats
            .categories
            .iter()
            .find(|c| c.category == category)
            .map_or(0, |c| c.total.logical);
        assert_eq!(got, expected, "{category:?}");
    }
}

#[test]
fn reports_and_exports_name_the_computer_and_the_session() {
    use scandisk_core::Machine;
    use scandisk_core::SizeKind;
    use scandisk_core::pdf_report::write_pdf;
    use scandisk_core::report::{Listing, ReportInput, write_html};
    use scandisk_core::snapshot::{SnapshotMeta, load, save};
    use scandisk_core::units::UnitSystem;
    let tmp = TempDir::new();
    write_file(&tmp.path().join("a/b.bin"), 100);
    let out = run_default(tmp.path());
    let machine = Machine {
        computer: Some("PC-COMPTA".into()),
        user: Some("jdupont".into()),
        full_name: Some("Jean Dupont".into()),
        run_as: Some("root".into()),
    };
    let session = "jdupont (Jean Dupont), analyse lancée en tant que root";

    // Enregistrée puis relue (sur ce poste ou un autre) : le poste d'origine est gardé.
    let mut saved = Vec::new();
    let meta = SnapshotMeta {
        scanned_at: 1_700_000_000,
        errors: 0,
        machine: machine.clone(),
    };
    save(&out.tree, &meta, &mut saved).unwrap();
    let (tree, meta) = load(saved.as_slice()).unwrap();
    assert_eq!(meta.machine, machine);

    let input = |machine: Machine| ReportInput {
        tree: &tree,
        scanned_at: meta.scanned_at,
        machine,
        client: None,
        errors: 0,
        units: UnitSystem::Binary,
        kind: SizeKind::Logical,
        volume: None,
        duplicates: None,
        listing: Listing::default(),
    };
    let html = |machine: Machine| {
        let mut html = Vec::new();
        write_html(&input(machine), &mut html).unwrap();
        String::from_utf8(html).unwrap()
    };
    let known = html(meta.machine.clone());
    assert!(known.contains("<title>Rapport d'occupation disque — PC-COMPTA — "));
    assert!(known.contains(&format!(
        "Ordinateur : <b>PC-COMPTA</b> · Session : <b>{session}</b>"
    )));
    assert!(
        html(Machine::default())
            .contains("Ordinateur : <b>inconnu</b> · Session : <b>inconnue</b>")
    );
    assert!(!known.contains("Client :"));

    // Client facultatif : nommé dans le titre et en tête, avant le poste.
    let for_client = ReportInput {
        client: Some("Cabinet <Dupuis>"),
        ..input(meta.machine.clone())
    };
    let mut client_html = Vec::new();
    write_html(&for_client, &mut client_html).unwrap();
    let client_html = String::from_utf8(client_html).unwrap();
    assert!(
        client_html
            .contains("<title>Rapport d'occupation disque — Cabinet &lt;Dupuis&gt; — PC-COMPTA — ")
    );
    let client_line = client_html
        .find("Client : <b>Cabinet &lt;Dupuis&gt;</b>")
        .expect("client");
    assert!(client_line < client_html.find("Ordinateur : <b>PC-COMPTA</b>").unwrap());
    let mut client_pdf = Vec::new();
    write_pdf(&for_client, &mut client_pdf).unwrap();
    let in_pdf = |needle: &[u8]| client_pdf.windows(needle.len()).any(|w| w == needle);
    assert!(in_pdf(b"Client : Cabinet <Dupuis>"));

    let mut pdf = Vec::new();
    write_pdf(&input(meta.machine.clone()), &mut pdf).unwrap();
    let count = |needle: &[u8]| pdf.windows(needle.len()).filter(|w| *w == needle).count();
    // En-tête de la première page et pied de chaque page.
    assert!(count(b"PC-COMPTA") >= 2);
    assert_eq!(count(b"jdupont"), 1);
    assert_eq!(count(b"en tant que root"), 1);

    let mut json = Vec::new();
    let export_meta = ExportMeta {
        machine: machine.clone(),
        ..ExportMeta::default()
    };
    export::write_json(&tree, export_meta, None, &mut json).unwrap();
    let value: serde_json::Value = serde_json::from_slice(&json).unwrap();
    assert_eq!(value["machine"]["computer"], "PC-COMPTA");
    assert_eq!(value["machine"]["user"], "jdupont");
    assert_eq!(value["machine"]["full_name"], "Jean Dupont");
    assert_eq!(value["machine"]["run_as"], "root");
    let mut json = Vec::new();
    export::write_json(&tree, ExportMeta::default(), None, &mut json).unwrap();
    let value: serde_json::Value = serde_json::from_slice(&json).unwrap();
    assert!(value["machine"]["computer"].is_null() && value["machine"]["user"].is_null());

    let csv = |machine: &Machine| {
        let mut csv = Vec::new();
        export::write_csv(&tree, machine, None, &mut csv).unwrap();
        String::from_utf8(csv).unwrap()
    };
    let known = csv(&machine);
    let lines: Vec<&str> = known.lines().collect();
    assert!(lines[0].ends_with(";Indicateurs;Ordinateur;Session"));
    assert_eq!(lines.len(), 1 + 3);
    for line in &lines[1..] {
        assert!(line.ends_with(&format!(";PC-COMPTA;{session}")), "{line}");
    }
    assert!(
        csv(&Machine::default())
            .lines()
            .skip(1)
            .all(|l| l.ends_with(";inconnu;inconnue"))
    );
}
