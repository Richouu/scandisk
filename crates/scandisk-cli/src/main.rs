//! ScanDisk en ligne de commande : scan d'un dossier, résumé, arborescence, plus gros
//! fichiers et export JSON/CSV. Pratique en SSH ou sur un serveur sans interface.

use std::fs::File;
use std::io::{self, BufWriter, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result};
use clap::Parser;
use scandisk_core::analysis::{error_nodes, sorted_children};
use scandisk_core::categories::type_stats;
use scandisk_core::duplicates::{
    DuplicateOptions, DuplicateProgress, collect_candidates, find_duplicates,
};
use scandisk_core::export::{self, ExportMeta, flag_labels};
use scandisk_core::filter::{DateFilter, FileFilter, NamePattern, age_stats, now_secs, search};
use scandisk_core::units::{format_percent, parse_size};
use scandisk_core::{
    CancelToken, NodeId, ProgressSnapshot, ScanEvent, ScanOptions, SizeKind, Tree, UnitSystem,
    format_size, spawn_scan, text,
};

/// Intervalle de rafraîchissement de la ligne de progression.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(200);
/// Longueur maximale du chemin affiché dans la ligne de progression.
const PROGRESS_PATH_MAX: usize = 60;

#[derive(Parser, Debug)]
#[command(name = "scandisk-cli", version, about = text::CLI_ABOUT)]
struct Args {
    #[arg(help = text::CLI_ARG_PATH)]
    path: PathBuf,
    #[arg(long, value_name = "N", help = text::CLI_ARG_DEPTH)]
    depth: Option<usize>,
    #[arg(long, value_name = "N", default_value_t = 10, help = text::CLI_ARG_TOP)]
    top: usize,
    #[arg(long, value_name = "FICHIER", help = text::CLI_ARG_JSON)]
    json: Option<PathBuf>,
    #[arg(long, value_name = "FICHIER", help = text::CLI_ARG_CSV)]
    csv: Option<PathBuf>,
    #[arg(long, short = 'x', help = text::CLI_ARG_ONE_FS, conflicts_with = "cross_mounts")]
    one_file_system: bool,
    #[arg(long, help = text::CLI_ARG_CROSS)]
    cross_mounts: bool,
    #[arg(long, short = 'L', help = text::CLI_ARG_FOLLOW)]
    follow_links: bool,
    #[arg(long, help = text::CLI_ARG_DECIMAL)]
    decimal: bool,
    #[arg(long, help = text::CLI_ARG_ALLOCATED)]
    allocated: bool,
    #[arg(long, value_name = "N", default_value_t = 0, help = text::CLI_ARG_THREADS)]
    threads: usize,
    #[arg(long, help = text::CLI_ARG_ERRORS)]
    show_errors: bool,
    #[arg(long, help = text::CLI_ARG_TYPES)]
    types: bool,
    #[arg(long, help = text::CLI_ARG_AGES)]
    ages: bool,
    #[arg(long, help = text::CLI_ARG_DUPLICATES)]
    duplicates: bool,
    #[arg(long, value_name = "MOTIF", help = text::CLI_ARG_PATTERN)]
    pattern: Option<String>,
    #[arg(long, value_name = "TAILLE", value_parser = parse_size_arg, help = text::CLI_ARG_MIN_SIZE)]
    min_size: Option<u64>,
    #[arg(long, value_name = "JOURS", help = text::CLI_ARG_OLDER, conflicts_with = "newer_than")]
    older_than: Option<u32>,
    #[arg(long, value_name = "JOURS", help = text::CLI_ARG_NEWER)]
    newer_than: Option<u32>,
    #[arg(long, short, help = text::CLI_ARG_QUIET)]
    quiet: bool,
}

/// Réglages d'affichage dérivés des arguments.
struct View {
    units: UnitSystem,
    sort: SizeKind,
}

impl View {
    fn size(&self, bytes: u64) -> String {
        format_size(bytes, self.units)
    }
}

fn main() -> Result<()> {
    let args = Args::parse();
    let view = View {
        units: if args.decimal {
            UnitSystem::Decimal
        } else {
            UnitSystem::Binary
        },
        sort: if args.allocated {
            SizeKind::Allocated
        } else {
            SizeKind::Logical
        },
    };
    let options = ScanOptions {
        follow_links: args.follow_links,
        // `--one-file-system` est le comportement par défaut ; seul `--cross-mounts` le change.
        cross_mounts: args.cross_mounts && !args.one_file_system,
        threads: args.threads,
        ..ScanOptions::default()
    };

    let handle = spawn_scan(&args.path, options, PROGRESS_INTERVAL)?;
    let show_progress = !args.quiet && io::stderr().is_terminal();
    let mut summary = None;
    for event in handle.events() {
        match event {
            ScanEvent::Progress(p) if show_progress => print_progress(&p, &view),
            ScanEvent::Progress(_) => {}
            ScanEvent::Finished(s) => {
                summary = Some(s);
                break;
            }
        }
    }
    if show_progress {
        eprint!("\r\x1b[2K");
    }
    let tree = handle.join();
    let (cancelled, progress) = summary
        .map(|s| (s.cancelled, s.progress))
        .unwrap_or_default();

    let stdout_export = is_stdout(args.json.as_deref()) || is_stdout(args.csv.as_deref());
    if !stdout_export {
        print_report(&tree, &progress, cancelled, &args, &view)?;
    }
    let meta = ExportMeta {
        errors: progress.errors,
        cancelled,
        scanned_at: chrono::Utc::now().timestamp(),
    };
    if let Some(path) = &args.json {
        export_to(path, |w| {
            export::write_json(&tree, meta, args.depth, w).map_err(Into::into)
        })?;
    }
    if let Some(path) = &args.csv {
        export_to(path, |w| {
            export::write_csv(&tree, args.depth, w).map_err(Into::into)
        })?;
    }
    Ok(())
}

fn is_stdout(path: Option<&Path>) -> bool {
    path.is_some_and(|p| p.as_os_str() == "-")
}

/// Écrit un export dans un fichier ou sur la sortie standard (« - »).
fn export_to(path: &Path, write: impl FnOnce(&mut dyn Write) -> Result<()>) -> Result<()> {
    let failed = || format!("{} {}", text::CLI_EXPORT_FAILED, path.display());
    if path.as_os_str() == "-" {
        let mut out = io::stdout().lock();
        write(&mut out).with_context(failed)?;
        out.flush().with_context(failed)?;
        return Ok(());
    }
    let mut out = BufWriter::new(File::create(path).with_context(failed)?);
    write(&mut out).with_context(failed)?;
    out.flush().with_context(failed)?;
    eprintln!("{} {}", text::CLI_EXPORT_DONE, path.display());
    Ok(())
}

/// Ligne de progression sur stderr, réécrite sur place.
fn print_progress(p: &ProgressSnapshot, view: &View) {
    let path = p.current_path.to_string_lossy();
    let chars: Vec<char> = path.chars().collect();
    let shown: String = if chars.len() > PROGRESS_PATH_MAX {
        let tail: String = chars[chars.len() - (PROGRESS_PATH_MAX - 1)..]
            .iter()
            .collect();
        format!("…{tail}")
    } else {
        path.into_owned()
    };
    eprint!(
        "\r\x1b[2K{} {} · {} · {:.0} {} · {}",
        p.files + p.dirs,
        text::CLI_PROGRESS_ITEMS,
        view.size(p.bytes),
        p.items_per_sec(),
        text::CLI_ITEMS_PER_SEC,
        shown
    );
    let _ = io::stderr().flush();
}

/// Résumé, arborescence, plus gros fichiers et erreurs sur la sortie standard.
fn print_report(
    tree: &Tree,
    progress: &ProgressSnapshot,
    cancelled: bool,
    args: &Args,
    view: &View,
) -> Result<()> {
    let mut out = BufWriter::new(io::stdout().lock());
    let root = tree.root();
    let secs = progress.elapsed.as_secs_f64();
    if cancelled {
        writeln!(out, "{}", text::CLI_CANCELLED)?;
    }
    writeln!(
        out,
        "{:<16}{}",
        text::CLI_SUMMARY_ROOT,
        tree.root_path().display()
    )?;
    writeln!(
        out,
        "{:<16}{} ({} o)",
        text::CLI_SUMMARY_SIZE,
        view.size(root.logical),
        root.logical
    )?;
    writeln!(
        out,
        "{:<16}{} ({} o)",
        text::CLI_SUMMARY_ALLOCATED,
        view.size(root.allocated),
        root.allocated
    )?;
    writeln!(
        out,
        "{:<16}{} {}, {} {}",
        text::CLI_SUMMARY_CONTENT,
        root.files,
        text::CLI_FILES,
        root.dirs,
        text::CLI_DIRS
    )?;
    writeln!(
        out,
        "{:<16}{} s ({:.0} {})",
        text::CLI_SUMMARY_DURATION,
        format!("{secs:.2}").replace('.', ","),
        progress.items_per_sec(),
        text::CLI_ITEMS_PER_SEC
    )?;
    write!(out, "{:<16}{}", text::CLI_SUMMARY_ERRORS, progress.errors)?;
    if progress.errors > 0 && !args.show_errors {
        write!(out, " {}", text::CLI_ERRORS_HINT)?;
    }
    writeln!(out)?;

    writeln!(out)?;
    print_tree(&mut out, tree, args.depth.unwrap_or(1), view)?;
    if args.types {
        print_types(&mut out, tree, view)?;
    }
    if args.ages {
        print_ages(&mut out, tree, view)?;
    }
    if args.top > 0 {
        print_top(&mut out, tree, args.top, &file_filter(args), view)?;
    }
    if args.duplicates {
        out.flush()?;
        print_duplicates(&mut out, tree, args, view)?;
    }
    if args.show_errors && progress.errors > 0 {
        writeln!(out, "\n{}", text::CLI_ERRORS_TITLE)?;
        for id in error_nodes(tree) {
            writeln!(out, "  {}", tree.path(id).display())?;
        }
    }
    out.flush()?;
    Ok(())
}

fn print_tree(out: &mut impl Write, tree: &Tree, max_depth: usize, view: &View) -> io::Result<()> {
    writeln!(
        out,
        "{:>11} {:>11} {:>8} {:>10} {:>9}  {}",
        text::CLI_HEADER_SIZE,
        text::CLI_HEADER_ALLOCATED,
        text::CLI_HEADER_PERCENT,
        text::CLI_HEADER_FILES,
        text::CLI_HEADER_DIRS,
        text::CLI_HEADER_NAME
    )?;
    let mut stack = vec![(NodeId::ROOT, 0usize)];
    while let Some((id, depth)) = stack.pop() {
        print_tree_row(out, tree, id, depth, view)?;
        if depth < max_depth {
            let children = sorted_children(tree, id, view.sort);
            stack.extend(children.into_iter().rev().map(|c| (c, depth + 1)));
        }
    }
    Ok(())
}

fn print_tree_row(
    out: &mut impl Write,
    tree: &Tree,
    id: NodeId,
    depth: usize,
    view: &View,
) -> io::Result<()> {
    let node = tree.get(id);
    let parent_size = node
        .parent()
        .map_or(view.sort.of(node), |p| view.sort.of(tree.get(p)));
    let (files, dirs) = if node.is_dir() {
        (node.files.to_string(), node.dirs.to_string())
    } else {
        (String::new(), String::new())
    };
    let mut name = node.name().to_string_lossy().into_owned();
    if node.is_dir() && depth > 0 {
        name.push(std::path::MAIN_SEPARATOR);
    }
    let labels = flag_labels(node.flags);
    let suffix = if labels.is_empty() {
        String::new()
    } else {
        format!("  [{}]", labels.join(", "))
    };
    writeln!(
        out,
        "{:>11} {:>11} {:>8} {:>10} {:>9}  {}{}{}",
        view.size(node.logical),
        view.size(node.allocated),
        format_percent(view.sort.of(node), parent_size),
        files,
        dirs,
        "  ".repeat(depth),
        name,
        suffix
    )
}

/// Nombre d'extensions détaillées sous chaque catégorie.
const TYPES_EXTENSIONS_SHOWN: usize = 4;

fn print_types(out: &mut impl Write, tree: &Tree, view: &View) -> io::Result<()> {
    let stats = type_stats(tree, NodeId::ROOT, view.sort);
    let whole = stats.total.size(view.sort);
    writeln!(out, "\n{}", text::CLI_TYPES_TITLE)?;
    for cat in &stats.categories {
        writeln!(
            out,
            "{:>11} {:>11} {:>8} {:>10}  {}",
            view.size(cat.total.logical),
            view.size(cat.total.allocated),
            format_percent(cat.total.size(view.sort), whole),
            cat.total.files,
            cat.category.label()
        )?;
        for ext in cat.extensions.iter().take(TYPES_EXTENSIONS_SHOWN) {
            let name = ext
                .extension
                .as_deref()
                .map_or_else(|| text::NO_EXTENSION.to_string(), |e| format!(".{e}"));
            writeln!(
                out,
                "{:>11} {:>11} {:>8} {:>10}      {}",
                view.size(ext.total.logical),
                view.size(ext.total.allocated),
                format_percent(ext.total.size(view.sort), whole),
                ext.total.files,
                name
            )?;
        }
    }
    Ok(())
}

/// Taille minimale par défaut des doublons : évite de lire des milliers de petits fichiers.
const DUP_DEFAULT_MIN: u64 = 1 << 20;

/// Recherche et affiche les doublons (progression sur la sortie d'erreur si terminal).
fn print_duplicates(out: &mut impl Write, tree: &Tree, args: &Args, view: &View) -> io::Result<()> {
    let options = DuplicateOptions {
        min_size: args.min_size.unwrap_or(DUP_DEFAULT_MIN),
    };
    let candidates = collect_candidates(tree, NodeId::ROOT, options);
    let progress = DuplicateProgress::default();
    let show = !args.quiet && io::stderr().is_terminal();
    let start = std::time::Instant::now();
    let report = std::thread::scope(|scope| {
        let worker = scope.spawn(|| find_duplicates(candidates, &CancelToken::new(), &progress));
        while show && !worker.is_finished() {
            let p = progress.snapshot();
            eprint!(
                "\r\x1b[2K{} : {}/{} · {}",
                p.stage.label(),
                p.done,
                p.total,
                view.size(p.bytes)
            );
            let _ = io::stderr().flush();
            std::thread::sleep(PROGRESS_INTERVAL);
        }
        worker.join().unwrap_or_default()
    });
    if show {
        eprint!("\r\x1b[2K");
    }
    writeln!(
        out,
        "\n{} : {} {}, {} {} ({} {}, {} {} ; {} s)",
        text::CLI_DUP_TITLE,
        report.groups.len(),
        text::CLI_DUP_GROUPS,
        view.size(report.wasted()),
        text::CLI_DUP_RECOVERABLE,
        report.read_partial,
        text::CLI_DUP_READ,
        report.read_full,
        text::CLI_DUP_READ_FULL,
        format!("{:.1}", start.elapsed().as_secs_f64()).replace('.', ",")
    )?;
    if report.errors > 0 {
        writeln!(out, "  {} {}", report.errors, text::CLI_DUP_SKIPPED)?;
    }
    let shown = args.top.max(1);
    for group in report.groups.iter().take(shown) {
        writeln!(
            out,
            "\n{:>11}  {} {} {}",
            view.size(group.wasted()),
            group.files.len(),
            text::CLI_DUP_COPIES,
            view.size(group.size)
        )?;
        for &id in &group.files {
            writeln!(out, "             {}", tree.path(id).display())?;
        }
    }
    if report.groups.len() > shown {
        writeln!(
            out,
            "\n… {} {}",
            report.groups.len() - shown,
            text::CLI_DUP_MORE
        )?;
    }
    Ok(())
}

/// Lecture d'une taille en argument (« 100M », « 2 Go »…).
fn parse_size_arg(input: &str) -> Result<u64, String> {
    parse_size(input).ok_or_else(|| text::CLI_ERR_SIZE.to_string())
}

/// Filtre des fichiers listés par `--top`, d'après les arguments.
fn file_filter(args: &Args) -> FileFilter {
    let date = match (args.older_than, args.newer_than) {
        (Some(days), _) => DateFilter::OlderThan(days),
        (None, Some(days)) => DateFilter::NewerThan(days),
        (None, None) => DateFilter::Any,
    };
    FileFilter {
        pattern: args.pattern.as_deref().and_then(NamePattern::parse),
        min_size: args.min_size.unwrap_or(0),
        date,
        category: None,
    }
}

fn print_ages(out: &mut impl Write, tree: &Tree, view: &View) -> io::Result<()> {
    let ages = age_stats(tree, NodeId::ROOT, now_secs());
    let whole: u64 = ages.iter().map(|(_, t)| t.size(view.sort)).sum();
    writeln!(out, "\n{}", text::CLI_AGES_TITLE)?;
    for (bucket, total) in ages {
        writeln!(
            out,
            "{:>11} {:>11} {:>8} {:>10}  {}",
            view.size(total.logical),
            view.size(total.allocated),
            format_percent(total.size(view.sort), whole),
            total.files,
            bucket.label()
        )?;
    }
    Ok(())
}

fn print_top(
    out: &mut impl Write,
    tree: &Tree,
    n: usize,
    filter: &FileFilter,
    view: &View,
) -> io::Result<()> {
    let filtered = *filter != FileFilter::default();
    let result = search(tree, NodeId::ROOT, filter, n, view.sort, now_secs());
    let top = result.largest;
    if filtered {
        writeln!(
            out,
            "\n{} {} {}",
            result.total.files,
            text::CLI_FILTER_MATCHES,
            view.size(result.total.size(view.sort))
        )?;
    }
    if top.is_empty() {
        return Ok(());
    }
    writeln!(out, "\n{} ({})", text::CLI_TOP_TITLE, top.len())?;
    for id in top {
        let node = tree.get(id);
        writeln!(
            out,
            "{:>11} {:>11}  {}",
            view.size(node.logical),
            view.size(node.allocated),
            tree.path(id).display()
        )?;
    }
    Ok(())
}
