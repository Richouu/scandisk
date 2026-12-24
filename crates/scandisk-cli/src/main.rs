//! ScanDisk en ligne de commande : scan d'un dossier, résumé, arborescence, plus gros
//! fichiers et export JSON/CSV. Pratique en SSH ou sur un serveur sans interface.

use std::ffi::OsString;
use std::fs::File;
use std::io::{self, BufWriter, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use anyhow::{Context, Result};
use clap::Parser;
use scandisk_core::analysis::{error_nodes, online_sizes, sorted_children};
use scandisk_core::categories::type_stats;
use scandisk_core::cleanup;
use scandisk_core::compare::{ChangeKind, CompareOptions, DiffNode, compare};
use scandisk_core::copy_check::{self, Online, Verdict};
use scandisk_core::copy_estimate::{self, CopyRate};
use scandisk_core::copy_issues;
use scandisk_core::duplicates::{
    DuplicateOptions, DuplicateProgress, DuplicateReport, collect_candidates, find_duplicates,
};
use scandisk_core::export::{self, ExportMeta, flag_labels};
use scandisk_core::filter::{DateFilter, FileFilter, NamePattern, age_stats, now_secs, search};
use scandisk_core::pdf_report::write_pdf;
use scandisk_core::report::{Listing, ReportInput, write_html};
use scandisk_core::sides::{Places, Side};
use scandisk_core::snapshot::{self, SnapshotMeta};
use scandisk_core::units::{decimal_point, format_delta, format_percent, parse_size};
use scandisk_core::{
    CancelToken, Machine, NodeId, ProgressSnapshot, ScanEvent, ScanOptions, SizeKind, Tree,
    UnitSystem, format_size,
    lang::{self, Lang},
    platform, spawn_scan,
    text::{self, COLON, SEMICOLON},
};

/// Intervalle de rafraîchissement de la ligne de progression.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(200);
/// Longueur maximale du chemin affiché dans la ligne de progression.
const PROGRESS_PATH_MAX: usize = 60;

#[derive(Parser, Debug)]
#[command(name = "scandisk-cli", version, about = text::CLI_ABOUT.get())]
struct Args {
    #[arg(help = text::CLI_ARG_PATH.get())]
    path: PathBuf,
    #[arg(long, value_name = "N", help = text::CLI_ARG_DEPTH.get())]
    depth: Option<usize>,
    #[arg(long, value_name = "N", default_value_t = 10, help = text::CLI_ARG_TOP.get())]
    top: usize,
    #[arg(long, value_name = text::CLI_VALUE_FILE.get(), help = text::CLI_ARG_JSON.get())]
    json: Option<PathBuf>,
    #[arg(long, value_name = text::CLI_VALUE_FILE.get(), help = text::CLI_ARG_CSV.get())]
    csv: Option<PathBuf>,
    #[arg(long, value_name = text::CLI_VALUE_FILE.get(), help = text::CLI_ARG_HTML.get())]
    html: Option<PathBuf>,
    #[arg(long, value_name = text::CLI_VALUE_FILE.get(), help = text::CLI_ARG_PDF.get())]
    pdf: Option<PathBuf>,
    #[arg(long, help = text::CLI_ARG_FULL_TREE.get())]
    full_tree: bool,
    #[arg(long, help = text::CLI_ARG_WITH_FILES.get(), requires = "full_tree")]
    with_files: bool,
    #[arg(long, value_name = "N", help = text::CLI_ARG_TREE_DEPTH.get(), requires = "full_tree")]
    tree_depth: Option<usize>,
    #[arg(long, value_name = text::CLI_VALUE_FILE.get(), help = text::CLI_ARG_SAVE.get())]
    save: Option<PathBuf>,
    #[arg(long, value_name = text::CLI_VALUE_FILE.get(), help = text::CLI_ARG_COMPARE.get())]
    compare: Option<PathBuf>,
    #[arg(long, value_name = text::CLI_VALUE_COPY.get(), help = text::CLI_ARG_VERIFY_COPY.get())]
    verify_copy: Option<PathBuf>,
    #[arg(long, requires = "verify_copy", help = text::CLI_ARG_VERIFY_CONTENT.get())]
    verify_content: bool,
    #[arg(long, requires = "verify_content", help = text::CLI_ARG_DOWNLOAD_ONLINE.get())]
    download_online: bool,
    #[arg(long, short = 'x', help = text::CLI_ARG_ONE_FS.get(), conflicts_with = "cross_mounts")]
    one_file_system: bool,
    #[arg(long, help = text::CLI_ARG_CROSS.get())]
    cross_mounts: bool,
    #[arg(long, short = 'L', help = text::CLI_ARG_FOLLOW.get())]
    follow_links: bool,
    #[arg(long, help = text::CLI_ARG_DECIMAL.get())]
    decimal: bool,
    #[arg(long, help = text::CLI_ARG_ALLOCATED.get())]
    allocated: bool,
    #[arg(long, value_name = "N", default_value_t = 0, help = text::CLI_ARG_THREADS.get())]
    threads: usize,
    #[arg(long, help = text::CLI_ARG_ERRORS.get())]
    show_errors: bool,
    #[arg(long, help = text::CLI_ARG_TYPES.get())]
    types: bool,
    #[arg(long, help = text::CLI_ARG_AGES.get())]
    ages: bool,
    #[arg(long, help = text::CLI_ARG_DUPLICATES.get())]
    duplicates: bool,
    #[arg(long, help = text::CLI_ARG_COPY_ISSUES.get())]
    copy_issues: bool,
    #[arg(long, help = text::CLI_ARG_COPY_TIME.get())]
    copy_time: bool,
    #[arg(long, help = text::CLI_ARG_CLEANUP.get())]
    cleanup: bool,
    #[arg(long, help = text::CLI_ARG_HEALTH.get())]
    health: bool,
    #[arg(long, value_name = text::CLI_VALUE_PATTERN.get(), help = text::CLI_ARG_PATTERN.get())]
    pattern: Option<String>,
    #[arg(long, value_name = text::CLI_VALUE_SIZE.get(), value_parser = parse_size_arg, help = text::CLI_ARG_MIN_SIZE.get())]
    min_size: Option<u64>,
    #[arg(long, value_name = text::CLI_VALUE_DAYS.get(), help = text::CLI_ARG_OLDER.get(), conflicts_with = "newer_than")]
    older_than: Option<u32>,
    #[arg(long, value_name = text::CLI_VALUE_DAYS.get(), help = text::CLI_ARG_NEWER.get())]
    newer_than: Option<u32>,
    #[arg(long, help = text::CLI_ARG_NO_MFT.get())]
    no_mft: bool,
    #[arg(long, short, help = text::CLI_ARG_QUIET.get())]
    quiet: bool,
    #[arg(long, value_name = "fr|en", value_parser = ["fr", "en"], ignore_case = true, help = text::CLI_ARG_LANG.get())]
    lang: Option<String>,
}

/// Langue demandée par `--lang fr|en` (ou `--lang=en`), lue avant clap pour que l'aide
/// et les erreurs d'arguments soient déjà dans cette langue. Mêmes valeurs que clap,
/// casse indifférente (« EN ») : une valeur absente ou refusée (« de », « -- ») ou une option
/// répétée donnent `None`, puis clap signale l'erreur.
fn language_arg(args: &[OsString]) -> Option<Lang> {
    let mut args = args.iter().skip(1).map(|arg| arg.to_str().unwrap_or(""));
    let mut found = None;
    while let Some(arg) = args.next() {
        if arg == "--" {
            break;
        }
        let value = match arg.strip_prefix("--lang") {
            Some("") => args.next(),
            Some(rest) if rest.starts_with('=') => Some(&rest[1..]),
            _ => continue,
        };
        // Option répétée : clap la refuse.
        if found.is_some() {
            return None;
        }
        let value = value?;
        found = Some(
            Lang::ALL
                .into_iter()
                .find(|lang| lang.code().eq_ignore_ascii_case(value))?,
        );
    }
    found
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

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("{} {}", text::CLI_ERROR.get(), error_message(&error));
            ExitCode::FAILURE
        }
    }
}

/// Message d'une erreur : chaque cause une seule fois (une cause souvent déjà citée par
/// le message qui l'enveloppe), et les erreurs système courantes en français.
fn error_message(error: &anyhow::Error) -> String {
    let mut message = String::new();
    for cause in error.chain() {
        let text = cause.to_string();
        if message.contains(&text) {
            continue;
        }
        if !message.is_empty() {
            message.push_str(COLON.get());
        }
        message.push_str(&text);
    }
    for cause in error.chain() {
        if let Some(io) = cause.downcast_ref::<io::Error>() {
            if let Some(french) = io_error_text(io.kind()) {
                message = message.replace(&io.to_string(), french);
            }
        }
    }
    message
}

fn io_error_text(kind: io::ErrorKind) -> Option<&'static str> {
    match kind {
        io::ErrorKind::NotFound => Some(text::CLI_IO_NOT_FOUND.get()),
        io::ErrorKind::PermissionDenied => Some(text::CLI_IO_DENIED.get()),
        io::ErrorKind::AlreadyExists => Some(text::CLI_IO_EXISTS.get()),
        io::ErrorKind::ReadOnlyFilesystem => Some(text::CLI_IO_READ_ONLY.get()),
        io::ErrorKind::StorageFull => Some(text::CLI_IO_FULL.get()),
        _ => None,
    }
}

/// Code de sortie quand `--verify-copy` trouve la copie incomplète (1 : erreur).
const EXIT_COPY_INCOMPLETE: u8 = 2;
/// Aucun écart, mais des fichiers en ligne dont le contenu demandé n'a pas été comparé.
const EXIT_CONTENT_NOT_COMPARED: u8 = 3;

fn run() -> Result<ExitCode> {
    let raw = platform::command_line(std::env::args_os());
    lang::set(language_arg(&raw).unwrap_or_else(lang::system));
    let args = Args::parse_from(raw);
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
        fast_ntfs: !args.no_mft,
        ..ScanOptions::default()
    };

    let path = platform::resolve_arg(&args.path)?;
    let handle = spawn_scan(&path, options.clone(), PROGRESS_INTERVAL)?;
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
    let machine = Machine::current();

    let stdout_export = is_stdout(args.json.as_deref()) || is_stdout(args.csv.as_deref());
    let duplicates = if stdout_export {
        None
    } else {
        print_report(&tree, &machine, &progress, cancelled, &args, &view)?
    };
    let scanned_at = chrono::Utc::now().timestamp();
    let meta = ExportMeta {
        errors: progress.errors,
        cancelled,
        scanned_at,
        machine: machine.clone(),
    };
    if let Some(old) = &args.compare {
        print_comparison(&tree, &machine, old, &view)?;
    }
    let mut code = ExitCode::SUCCESS;
    if let Some(copy) = &args.verify_copy {
        let content = args.verify_content.then_some(args.download_online);
        code = match print_copy_check(&tree, copy, &options, content, &view)? {
            Verdict::Complete => ExitCode::SUCCESS,
            Verdict::Partial => ExitCode::from(EXIT_CONTENT_NOT_COMPARED),
            Verdict::Incomplete => ExitCode::from(EXIT_COPY_INCOMPLETE),
        };
    }
    if let Some(path) = &args.save {
        let snap = SnapshotMeta {
            scanned_at,
            errors: progress.errors,
            machine: machine.clone(),
        };
        export_to(path, |w| {
            snapshot::save(&tree, &snap, w).map_err(Into::into)
        })?;
    }
    if args.html.is_some() || args.pdf.is_some() {
        let input = ReportInput {
            tree: &tree,
            scanned_at,
            machine: machine.clone(),
            client: None,
            errors: progress.errors,
            units: view.units,
            kind: view.sort,
            volume: platform::space_of_path(tree.root_path()),
            duplicates: duplicates.as_ref(),
            listing: Listing {
                full: args.full_tree,
                files: args.with_files,
                levels: args.tree_depth,
            },
        };
        if let Some(path) = &args.html {
            export_to(path, |w| write_html(&input, w).map_err(Into::into))?;
        }
        if let Some(path) = &args.pdf {
            export_to(path, |w| write_pdf(&input, w).map_err(Into::into))?;
        }
    }
    if let Some(path) = &args.json {
        export_to(path, |w| {
            export::write_json(&tree, meta, args.depth, w).map_err(Into::into)
        })?;
    }
    if let Some(path) = &args.csv {
        export_to(path, |w| {
            export::write_csv(&tree, &machine, args.depth, w).map_err(Into::into)
        })?;
    }
    Ok(code)
}

fn is_stdout(path: Option<&Path>) -> bool {
    path.is_some_and(|p| p.as_os_str() == "-")
}

/// Écrit un export dans un fichier ou sur la sortie standard (« - »).
fn export_to(path: &Path, write: impl FnOnce(&mut dyn Write) -> Result<()>) -> Result<()> {
    let failed = || format!("{} {}", text::CLI_EXPORT_FAILED.get(), path.display());
    if path.as_os_str() == "-" {
        let mut out = io::stdout().lock();
        write(&mut out).with_context(failed)?;
        out.flush().with_context(failed)?;
        return Ok(());
    }
    let mut out = BufWriter::new(File::create(path).with_context(failed)?);
    write(&mut out).with_context(failed)?;
    out.flush().with_context(failed)?;
    eprintln!("{} {}", text::CLI_EXPORT_DONE.get(), path.display());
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
        text::plural(p.files + p.dirs, &text::ITEM_ONE, &text::CLI_PROGRESS_ITEMS),
        view.size(p.bytes),
        p.items_per_sec(),
        text::CLI_ITEMS_PER_SEC.get(),
        shown
    );
    let _ = io::stderr().flush();
}

/// Résumé, arborescence, plus gros fichiers et erreurs sur la sortie standard.
/// Affiche le rapport texte ; renvoie le résultat de la recherche de doublons si elle
/// a été demandée (pour le rapport HTML).
fn print_report(
    tree: &Tree,
    machine: &Machine,
    progress: &ProgressSnapshot,
    cancelled: bool,
    args: &Args,
    view: &View,
) -> Result<Option<DuplicateReport>> {
    let mut out = BufWriter::new(io::stdout().lock());
    let root = tree.root();
    let secs = progress.elapsed.as_secs_f64();
    if cancelled {
        writeln!(out, "{}", text::CLI_CANCELLED.get())?;
    }
    writeln!(
        out,
        "{:<16}{}",
        text::CLI_SUMMARY_ROOT.get(),
        tree.root_path().display()
    )?;
    writeln!(
        out,
        "{:<16}{}",
        text::MACHINE_COMPUTER.get(),
        machine.computer_label()
    )?;
    writeln!(
        out,
        "{:<16}{}",
        text::MACHINE_SESSION.get(),
        machine.session_label()
    )?;
    writeln!(
        out,
        "{:<16}{} ({} {})",
        text::CLI_SUMMARY_SIZE.get(),
        view.size(root.logical),
        root.logical,
        text::UNITS_BINARY.get()[0]
    )?;
    writeln!(
        out,
        "{:<16}{} ({} {})",
        text::CLI_SUMMARY_ALLOCATED.get(),
        view.size(root.allocated),
        root.allocated,
        text::UNITS_BINARY.get()[0]
    )?;
    if let Some(&online) = online_sizes(tree).first().filter(|&&bytes| bytes > 0) {
        writeln!(
            out,
            "{:<16}{} ({} {}) {}",
            text::CLI_SUMMARY_ONLINE.get(),
            view.size(online),
            online,
            text::UNITS_BINARY.get()[0],
            text::CLI_ONLINE_HINT.get()
        )?;
    }
    writeln!(
        out,
        "{:<16}{} {}, {} {}",
        text::CLI_SUMMARY_CONTENT.get(),
        root.files,
        text::plural(u64::from(root.files), &text::FILE_ONE, &text::CLI_FILES),
        root.dirs,
        text::plural(u64::from(root.dirs), &text::DIR_ONE, &text::CLI_DIRS)
    )?;
    if args.health {
        let health = match platform::disk_health(tree.root_path()) {
            Ok(health) if health.model.is_empty() => health.summary(),
            Ok(health) => format!("{} ({})", health.summary(), health.model),
            Err(unavailable) => format!(
                "{}{COLON}{}",
                text::HEALTH_UNAVAILABLE.get(),
                unavailable.reason()
            ),
        };
        writeln!(out, "{:<16}{health}", text::HEALTH_TITLE.get())?;
    }
    let method = if progress.fast_ntfs {
        format!(", {}", text::CLI_FAST_NTFS.get())
    } else {
        String::new()
    };
    writeln!(
        out,
        "{:<16}{} s ({:.0} {}{method})",
        text::CLI_SUMMARY_DURATION.get(),
        decimal_point(format!("{secs:.2}")),
        progress.items_per_sec(),
        text::CLI_ITEMS_PER_SEC.get()
    )?;
    write!(
        out,
        "{:<16}{}",
        text::CLI_SUMMARY_ERRORS.get(),
        progress.errors
    )?;
    if progress.errors > 0 && !args.show_errors {
        write!(out, " {}", text::CLI_ERRORS_HINT.get())?;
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
    if args.copy_issues {
        print_copy_issues(&mut out, tree, view)?;
    }
    if args.copy_time {
        print_copy_time(&mut out, tree, view)?;
    }
    if args.cleanup {
        print_cleanup(&mut out, tree, view)?;
    }
    if args.top > 0 {
        print_top(&mut out, tree, args.top, &file_filter(args), view)?;
    }
    let mut duplicates = None;
    if args.duplicates {
        out.flush()?;
        duplicates = Some(print_duplicates(&mut out, tree, args, view)?);
    }
    if args.show_errors && progress.errors > 0 {
        writeln!(out, "\n{}", text::CLI_ERRORS_TITLE.get())?;
        for id in error_nodes(tree) {
            writeln!(out, "  {}", tree.path(id).display())?;
        }
    }
    out.flush()?;
    Ok(duplicates)
}

/// Profondeur et largeur de l'évolution affichée par `--compare`.
const COMPARE_DEPTH: usize = 3;
const COMPARE_CHILDREN: usize = 10;

/// Compare l'analyse courante avec une analyse enregistrée et affiche les écarts, avec le
/// poste et la session de chacune.
/// Vérification de la copie `copy_arg` contre la source analysée (`tree`) : la copie est
/// analysée avec les mêmes options, puis confrontée ; son contenu est relu si `content`, avec
/// téléchargement des fichiers en ligne uniquement ou non.
fn print_copy_check(
    tree: &Tree,
    copy_arg: &Path,
    options: &ScanOptions,
    content: Option<bool>,
    view: &View,
) -> Result<Verdict> {
    let copy_root = platform::resolve_arg(copy_arg)?;
    let cancel = CancelToken::new();
    let outcome = scandisk_core::scan(
        &copy_root,
        options,
        &cancel,
        &scandisk_core::Progress::new(),
    )
    .with_context(|| format!("{} {}", text::CLI_VERIFY_FAILED.get(), copy_root.display()))?;
    let (mut check, same) = copy_check::check(tree, &outcome.tree);
    if let Some(download) = content {
        let online = copy_check::online_candidates(&check, &same);
        let too_little = online
            .too_little_space(tree.root_path(), Some(&copy_root))
            .filter(|_| download);
        if let Some(free) = too_little {
            let free = view.size(free);
            eprintln!(
                "{}",
                text::GUI_CHECK_DOWNLOAD_SPACE.get().replace("{}", &free)
            );
        }
        let done = std::sync::atomic::AtomicU64::new(0);
        copy_check::compare_contents(
            &mut check,
            &same,
            tree.root_path(),
            &copy_root,
            (download && too_little.is_none()).then_some(u64::MAX),
            &cancel,
            &done,
        );
    }
    let mut out = BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        "\n{} {}",
        text::CLI_VERIFY_TITLE.get(),
        copy_root.display()
    )?;
    let verdict = check.verdict();
    writeln!(out, "  {}", check.title())?;
    if let Some(note) = check.online_note() {
        let size = view.size(Online::among(&check.online).bytes());
        let more = match content {
            Some(true) => String::new(),
            _ => text::CLI_VERIFY_DOWNLOAD.get().replace("{}", &size),
        };
        writeln!(out, "  {}", format!("{note} {more}").trim_end())?;
    }
    for kind in check.kinds() {
        let items = check.items(kind);
        if items.is_empty() {
            continue;
        }
        writeln!(out, "  {} ({})", kind.label(), items.len())?;
        for entry in items.iter().take(COPY_ISSUES_SHOWN) {
            let size = |side: Option<copy_check::Side>| {
                side.map_or("—".to_string(), |s| view.size(s.size))
            };
            let mut path = entry.path.display().to_string();
            if entry.is_dir {
                path.push(std::path::MAIN_SEPARATOR);
            }
            if let Some(copy) = &entry.copy_path {
                path = format!("{path} → {}", copy.display());
            }
            writeln!(
                out,
                "    {:>11} → {:<11} {path}",
                size(entry.source),
                size(entry.copy)
            )?;
        }
        if items.len() > COPY_ISSUES_SHOWN {
            writeln!(
                out,
                "    … {} {}",
                items.len() - COPY_ISSUES_SHOWN,
                text::plural(
                    (items.len() - COPY_ISSUES_SHOWN) as u64,
                    &text::CLI_COPY_MORE_ONE,
                    &text::CLI_COPY_MORE
                )
            )?;
        }
    }
    out.flush()?;
    Ok(verdict)
}

fn print_comparison(tree: &Tree, machine: &Machine, old_path: &Path, view: &View) -> Result<()> {
    let file = File::open(old_path)
        .with_context(|| format!("{} {}", text::CLI_COMPARE_FAILED.get(), old_path.display()))?;
    let (old, meta) = snapshot::load(io::BufReader::new(file))
        .with_context(|| format!("{} {}", text::CLI_COMPARE_FAILED.get(), old_path.display()))?;
    let diff = compare(&old, tree, view.sort, CompareOptions::default());
    let mut out = BufWriter::new(io::stdout().lock());
    let date = chrono::DateTime::from_timestamp(meta.scanned_at, 0)
        .map(|d| {
            d.with_timezone(&chrono::Local)
                .format(text::DATE_TIME_FORMAT.get())
                .to_string()
        })
        .unwrap_or_default();
    writeln!(
        out,
        "\n{} {date}{COLON}{} ({} → {})",
        text::CLI_COMPARE_TITLE.get(),
        format_delta(diff.delta(), view.units),
        view.size(diff.old),
        view.size(diff.new)
    )?;
    for (label, origin) in [
        (text::GUI_COL_BEFORE.get(), &meta.machine),
        (text::GUI_COL_AFTER.get(), machine),
    ] {
        writeln!(out, "  {label:<12}{}", origin.summary())?;
    }
    let mut stack: Vec<(&DiffNode, usize)> = diff
        .children
        .iter()
        .take(COMPARE_CHILDREN)
        .rev()
        .map(|c| (c, 1))
        .collect();
    while let Some((node, depth)) = stack.pop() {
        let status = match node.kind {
            ChangeKind::Added => format!("  [{}]", text::DIFF_ADDED.get()),
            ChangeKind::Removed => format!("  [{}]", text::DIFF_REMOVED.get()),
            ChangeKind::Changed => String::new(),
        };
        let mut name = node.name.to_string_lossy().into_owned();
        if node.is_dir {
            name.push(std::path::MAIN_SEPARATOR);
        }
        writeln!(
            out,
            "{:>12} {:>11} → {:>11}  {}{name}{status}",
            format_delta(node.delta(), view.units),
            view.size(node.old),
            view.size(node.new),
            "  ".repeat(depth - 1)
        )?;
        if depth < COMPARE_DEPTH {
            stack.extend(
                node.children
                    .iter()
                    .take(COMPARE_CHILDREN)
                    .rev()
                    .map(|c| (c, depth + 1)),
            );
        }
    }
    out.flush()?;
    Ok(())
}

/// Arborescence en tableau. La colonne « En ligne » n'apparaît que si l'analyse contient des
/// fichiers en ligne uniquement.
fn print_tree(out: &mut impl Write, tree: &Tree, max_depth: usize, view: &View) -> io::Result<()> {
    let online = online_sizes(tree);
    let online_header = if online.is_empty() {
        String::new()
    } else {
        format!("{:>11} ", text::CLI_HEADER_ONLINE.get())
    };
    writeln!(
        out,
        "{:>11} {:>11} {online_header}{:>8} {:>10} {:>9}  {}",
        text::CLI_HEADER_SIZE.get(),
        text::CLI_HEADER_ALLOCATED.get(),
        text::CLI_HEADER_PERCENT.get(),
        text::CLI_HEADER_FILES.get(),
        text::CLI_HEADER_DIRS.get(),
        text::CLI_HEADER_NAME.get()
    )?;
    let mut stack = vec![(NodeId::ROOT, 0usize)];
    while let Some((id, depth)) = stack.pop() {
        print_tree_row(out, tree, id, depth, view, &online)?;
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
    online: &[u64],
) -> io::Result<()> {
    let node = tree.get(id);
    let online = match online.get(id.index()) {
        Some(&bytes) => format!("{:>11} ", view.size(bytes)),
        None => String::new(),
    };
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
        "{:>11} {:>11} {online}{:>8} {:>10} {:>9}  {}{}{}",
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
    writeln!(out, "\n{}", text::CLI_TYPES_TITLE.get())?;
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
                .map_or_else(|| text::NO_EXTENSION.get().to_string(), |e| format!(".{e}"));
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
fn print_duplicates(
    out: &mut impl Write,
    tree: &Tree,
    args: &Args,
    view: &View,
) -> io::Result<DuplicateReport> {
    let options = DuplicateOptions {
        min_size: args.min_size.unwrap_or(DUP_DEFAULT_MIN),
    };
    let candidates = collect_candidates(tree, NodeId::ROOT, options);
    let progress = DuplicateProgress::default();
    let show = !args.quiet && io::stderr().is_terminal();
    let start = std::time::Instant::now();
    let mut report = std::thread::scope(|scope| {
        let worker = scope.spawn(|| find_duplicates(candidates, &CancelToken::new(), &progress));
        while show && !worker.is_finished() {
            let p = progress.snapshot();
            eprint!(
                "\r\x1b[2K{}{COLON}{}/{} · {}",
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
    report.arrange(tree, &Places::read());
    if show {
        eprint!("\r\x1b[2K");
    }
    write_duplicates(out, tree, &report, args.top, view, start.elapsed())?;
    Ok(report)
}

/// Fichiers personnels d'abord, puis les copies des programmes, avec les mêmes totaux que
/// l'écran Doublons et les rapports.
fn write_duplicates(
    out: &mut impl Write,
    tree: &Tree,
    report: &DuplicateReport,
    top: usize,
    view: &View,
    elapsed: Duration,
) -> io::Result<()> {
    writeln!(
        out,
        "\n{}{COLON}{} {} ({} {}, {} {}{SEMICOLON}{} s)",
        text::CLI_DUP_TITLE.get(),
        report.groups.len(),
        text::plural(
            report.groups.len() as u64,
            &text::CLI_DUP_GROUP,
            &text::CLI_DUP_GROUPS
        ),
        report.read_partial,
        text::plural(
            report.read_partial,
            &text::CLI_DUP_READ_ONE,
            &text::CLI_DUP_READ
        ),
        report.read_full,
        text::CLI_DUP_READ_FULL.get(),
        decimal_point(format!("{:.1}", elapsed.as_secs_f64()))
    )?;
    if !report.groups.is_empty() {
        for side in Side::ALL {
            writeln!(out, "  {}", report.summary(side, view.units))?;
        }
    }
    if report.errors > 0 {
        writeln!(
            out,
            "  {} {}",
            report.errors,
            text::plural(
                report.errors,
                &text::CLI_DUP_SKIPPED_ONE,
                &text::CLI_DUP_SKIPPED
            )
        )?;
    }
    let shown = top.max(1);
    let groups = Side::ALL.into_iter().flat_map(|side| report.on(side));
    for group in groups.take(shown) {
        writeln!(
            out,
            "\n{:>11}  {} {} {} · {}",
            view.size(report.extra(group)),
            report.copies(group),
            text::CLI_DUP_COPIES.get(),
            view.size(group.size),
            report.side(group).label()
        )?;
        for id in report.present(tree, group) {
            let why = report.why(id).map(|why| format!(" ({})", why.label()));
            let why = why.unwrap_or_default();
            writeln!(out, "             {}{why}", tree.path(id).display())?;
        }
    }
    if report.groups.len() > shown {
        writeln!(
            out,
            "\n… {} {}",
            report.groups.len() - shown,
            text::plural(
                (report.groups.len() - shown) as u64,
                &text::CLI_DUP_MORE_ONE,
                &text::CLI_DUP_MORE
            )
        )?;
    }
    Ok(())
}

/// Lecture d'une taille en argument (« 100M », « 2 Go »…).
fn parse_size_arg(input: &str) -> Result<u64, String> {
    parse_size(input).ok_or_else(|| text::CLI_ERR_SIZE.get().to_string())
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
    writeln!(out, "\n{}", text::CLI_AGES_TITLE.get())?;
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

/// Éléments listés par type de problème de copie ; les autres sont seulement comptés.
const COPY_ISSUES_SHOWN: usize = 20;

fn print_copy_issues(out: &mut impl Write, tree: &Tree, view: &View) -> io::Result<()> {
    let issues = copy_issues::find(tree, NodeId::ROOT);
    write!(out, "\n{}", text::CLI_COPY_TITLE.get())?;
    if issues.is_empty() {
        writeln!(out, "{COLON}{}", text::CLI_COPY_NONE.get())?;
        return Ok(());
    }
    writeln!(out)?;
    for (label, items, by_length) in [
        (text::COPY_LONG_PATHS.get(), &issues.long_paths, true),
        (text::COPY_LARGE_FILES.get(), &issues.large_files, false),
        (text::COPY_BAD_NAMES.get(), &issues.bad_names, false),
        (text::COPY_UNREADABLE.get(), &issues.unreadable, false),
    ] {
        if items.is_empty() {
            continue;
        }
        writeln!(out, "  {label} ({})", items.len())?;
        for &id in items.iter().take(COPY_ISSUES_SHOWN) {
            let detail = if by_length {
                format!(
                    "{} {}",
                    copy_issues::path_chars(tree, id),
                    text::CLI_PATH_CHARS.get()
                )
            } else {
                view.size(tree.get(id).logical)
            };
            writeln!(out, "    {detail:>11}  {}", tree.path(id).display())?;
        }
        if items.len() > COPY_ISSUES_SHOWN {
            writeln!(
                out,
                "    … {} {}",
                items.len() - COPY_ISSUES_SHOWN,
                text::plural(
                    (items.len() - COPY_ISSUES_SHOWN) as u64,
                    &text::CLI_COPY_MORE_ONE,
                    &text::CLI_COPY_MORE
                )
            )?;
        }
    }
    Ok(())
}

/// Ce qui peut libérer de la place, par catégorie, avec ses plus gros dossiers.
fn print_cleanup(out: &mut impl Write, tree: &Tree, view: &View) -> io::Result<()> {
    let found = cleanup::find(tree);
    write!(out, "\n{}", text::CLI_CLEANUP_TITLE.get())?;
    if found.is_empty() {
        writeln!(out, "{COLON}{}", text::CLI_COPY_NONE.get())?;
        return Ok(());
    }
    writeln!(
        out,
        "{COLON}{} {}",
        view.size(cleanup::total(&found)),
        text::GUI_CLEAN_TOTAL.get()
    )?;
    if let Some(caveat) = cleanup::caveat(&found) {
        writeln!(out, "  {caveat}")?;
    }
    for entry in &found {
        writeln!(
            out,
            "  {:>11}  {}",
            view.size(entry.allocated),
            entry.category.label()
        )?;
        for &id in entry.items.iter().take(CLEANUP_SHOWN) {
            writeln!(
                out,
                "  {:>11}    {}",
                view.size(tree.get(id).allocated),
                tree.path(id).display()
            )?;
        }
        if entry.items.len() > CLEANUP_SHOWN {
            writeln!(
                out,
                "               … {} {}",
                entry.items.len() - CLEANUP_SHOWN,
                text::plural(
                    (entry.items.len() - CLEANUP_SHOWN) as u64,
                    &text::CLI_COPY_MORE_ONE,
                    &text::CLI_COPY_MORE
                )
            )?;
        }
    }
    Ok(())
}

/// Dossiers listés par catégorie de nettoyage.
const CLEANUP_SHOWN: usize = 5;

/// Durée estimée de la copie de tout le dossier analysé, aux débits par défaut.
fn print_copy_time(out: &mut impl Write, tree: &Tree, view: &View) -> io::Result<()> {
    let volume = copy_estimate::volume(tree, [NodeId::ROOT]);
    writeln!(
        out,
        "\n{} ({}, {} {})",
        text::CLI_COPY_TIME_TITLE.get(),
        view.size(volume.bytes),
        scandisk_core::units::format_count(volume.files),
        text::plural(volume.files, &text::FILE_ONE, &text::GUI_ESTIMATE_FILES)
    )?;
    for (label, rate) in [
        (text::GUI_ESTIMATE_USB.get(), CopyRate::USB3),
        (text::GUI_ESTIMATE_NETWORK.get(), CopyRate::NETWORK_1G),
    ] {
        writeln!(
            out,
            "  {label} ({} {}, {} {}){COLON}{}",
            copy_estimate::format_number(rate.mb_per_s),
            text::GUI_ESTIMATE_MB_S.get(),
            copy_estimate::format_number(rate.ms_per_file),
            text::GUI_ESTIMATE_MS_FILE.get(),
            copy_estimate::format_copy_time(rate.duration(volume))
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
            text::plural(
                result.total.files,
                &text::CLI_FILTER_MATCHES_ONE,
                &text::CLI_FILTER_MATCHES
            ),
            view.size(result.total.size(view.sort))
        )?;
    }
    if top.is_empty() {
        return Ok(());
    }
    writeln!(out, "\n{} ({})", text::CLI_TOP_TITLE.get(), top.len())?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_option() {
        let args = |list: &[&str]| -> Vec<OsString> { list.iter().map(OsString::from).collect() };
        assert_eq!(
            language_arg(&args(&["scandisk-cli", "--lang", "en", "."])),
            Some(Lang::En)
        );
        assert_eq!(
            language_arg(&args(&["scandisk-cli", ".", "--lang=fr"])),
            Some(Lang::Fr)
        );
        assert_eq!(
            language_arg(&args(&["scandisk-cli", "--lang", "de", "."])),
            None
        );
        assert_eq!(
            language_arg(&args(&["scandisk-cli", "--", "--lang", "en"])),
            None
        );
        assert_eq!(
            language_arg(&args(&["scandisk-cli", "--language", "en"])),
            None
        );
        assert_eq!(
            language_arg(&args(&["--lang", "en"])),
            None,
            "nom du programme ignoré"
        );
        let parsed = Args::try_parse_from(args(&["scandisk-cli", "--lang", "en", "."])).unwrap();
        assert_eq!(parsed.lang.as_deref(), Some("en"));
        assert!(Args::try_parse_from(args(&["scandisk-cli", "--lang", "de", "."])).is_err());
        // La prélecture ne choisit une langue que si clap accepte la même valeur.
        let cases: [&[&str]; 10] = [
            &[".", "--lang=FR"],
            &["--lang", "EN", "."],
            &["--lang", " en ", "."],
            &["--lang", "--", "--lang=en", "."],
            &["--lang"],
            &["--lang=", "."],
            &[".", "--lang", "en"],
            &["--lang=en", "."],
            &["--langue", "en", "."],
            &["--lang", "fr", "--lang", "en", "."],
        ];
        for case in cases {
            let full: Vec<&str> = std::iter::once("scandisk-cli")
                .chain(case.iter().copied())
                .collect();
            let expected = match Args::try_parse_from(args(&full)) {
                Ok(parsed) => parsed.lang.as_deref().and_then(Lang::from_code),
                Err(_) => None,
            };
            assert_eq!(language_arg(&args(&full)), expected, "{case:?}");
        }
    }

    /// Avant : « Error: Impossible de lire /x : No such file or directory (os error 2) »,
    /// puis « Caused by: » et la même cause répétée.
    #[test]
    fn errors_are_in_french_without_repeated_causes() {
        let missing = anyhow::Error::new(scandisk_core::ScanError::Root {
            path: PathBuf::from("/nexistepas"),
            source: io::Error::from(io::ErrorKind::NotFound),
        });
        assert_eq!(
            error_message(&missing),
            "Impossible de lire /nexistepas : introuvable"
        );
        let denied: Result<()> = Err(io::Error::from(io::ErrorKind::PermissionDenied).into());
        let denied = denied
            .context("Échec de l'export rapport.csv")
            .err()
            .map(|e| error_message(&e));
        assert_eq!(
            denied.as_deref(),
            Some("Échec de l'export rapport.csv : accès refusé")
        );
        let other = anyhow::anyhow!("autre");
        assert_eq!(error_message(&other), "autre");
    }

    /// Mêmes totaux que l'écran Doublons : une copie de programme n'est jamais comptée comme
    /// une copie en trop de l'utilisateur.
    #[test]
    fn duplicates_are_counted_like_the_reports() {
        let _fr = lang::scoped(Lang::Fr);
        let dir =
            std::env::temp_dir().join(format!("scandisk-cli-doublons-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (path, byte, size) in [
            ("a/photo.jpg", 1u8, 4096),
            ("b/photo.jpg", 1, 4096),
            ("steamapps/photo.jpg", 1, 4096),
            ("a/moteur.dll", 2, 8192),
            ("b/moteur.dll", 2, 8192),
        ] {
            let path = dir.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, vec![byte; size]).unwrap();
        }
        let scanned = scandisk_core::scan(
            &dir,
            &ScanOptions::default(),
            &CancelToken::new(),
            &scandisk_core::Progress::new(),
        )
        .unwrap();
        let tree = &scanned.tree;
        let options = DuplicateOptions { min_size: 1024 };
        let mut report = find_duplicates(
            collect_candidates(tree, NodeId::ROOT, options),
            &CancelToken::new(),
            &DuplicateProgress::default(),
        );
        let root = || vec![tree.root_path().to_path_buf()];
        report.arrange(tree, &Places::new(root(), Vec::new(), root(), Vec::new()));
        let view = View {
            units: UnitSystem::Binary,
            sort: SizeKind::Logical,
        };
        let mut out = Vec::new();
        write_duplicates(&mut out, tree, &report, 10, &view, Duration::ZERO).unwrap();
        let shown = String::from_utf8(out).unwrap().replace('\u{a0}', " ");
        let lines: Vec<&str> = shown.lines().map(str::trim).collect();
        assert!(
            lines.contains(
                &"Fichiers personnels · 1 groupe de doublons · 4,0 Kio de copies en trop"
            ),
            "{shown}"
        );
        assert!(
            lines.contains(&"Programmes et autres · 1 groupe de doublons · 8,0 Kio de copies"),
            "{shown}"
        );
        // Les fichiers personnels d'abord, même moins gros ; la copie du programme est dite.
        let first = lines
            .iter()
            .position(|line| line.contains("2 exemplaires de 4,0 Kio"));
        let second = lines
            .iter()
            .position(|line| line.contains("2 exemplaires de 8,0 Kio"));
        assert!(first.is_some() && first < second, "{shown}");
        assert!(shown.contains("photo.jpg (Dossier Steam)"), "{shown}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
