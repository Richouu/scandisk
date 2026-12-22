//! Dossiers d'AppData et de ProgramData peut-être laissés par un programme désinstallé,
//! reconnus à leur nom seulement : des suggestions à vérifier, jamais une preuve. Lecture
//! seule.
//!
//! Les noms se comparent par égalité, jamais par « contient » : mieux vaut oublier un reste
//! que montrer le dossier d'un autre programme.

use std::fs;
use std::path::{Path, PathBuf};

use crate::platform;
use crate::programs::{EntryState, Program, ProgramList};

/// Longueur minimale d'un nom comparé, une fois simplifié.
const MIN_CHARS: usize = 4;

/// Noms trop courants pour désigner un programme ou un éditeur.
const GENERIC: [&str; 45] = [
    "application",
    "applications",
    "applicationdata",
    "backup",
    "browser",
    "cache",
    "client",
    "common",
    "commonfiles",
    "config",
    "crashdumps",
    "data",
    "default",
    "desktop",
    "documents",
    "driver",
    "drivers",
    "game",
    "games",
    "installer",
    "launcher",
    "local",
    "logs",
    "media",
    "microsoft",
    "packagecache",
    "packages",
    "player",
    "programfiles",
    "programs",
    "publishers",
    "roaming",
    "server",
    "service",
    "services",
    "settings",
    "setup",
    "shared",
    "software",
    "system",
    "temp",
    "tools",
    "update",
    "updater",
    "windows",
];

/// Formes juridiques retirées à la fin du nom d'un éditeur.
const LEGAL_FORMS: [&str; 22] = [
    "ab",
    "ag",
    "bv",
    "co",
    "company",
    "corp",
    "corporation",
    "gmbh",
    "inc",
    "incorporated",
    "kg",
    "limited",
    "llc",
    "ltd",
    "nv",
    "oy",
    "plc",
    "pty",
    "sa",
    "sarl",
    "sas",
    "srl",
];

/// Architectures retirées à la fin du nom d'un programme.
const ARCHITECTURES: [&str; 8] = [
    "x64", "x86", "amd64", "win64", "win32", "64bit", "32bit", "arm64",
];

/// Ce qui rapproche le dossier du programme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    Program,
    Publisher,
}

/// Programmes encore installés qui peuvent se servir du dossier.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum StillInstalled {
    #[default]
    None,
    /// Du même éditeur, par nom.
    SamePublisher(Vec<String>),
    /// Du même nom.
    SameName(Vec<String>),
}

/// Dossier suggéré.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leftover {
    pub path: PathBuf,
    pub reason: Reason,
    pub still_installed: StillInstalled,
}

/// Dossiers au nom proche de `removed` ou de son éditeur, dans AppData (compte courant) et
/// ProgramData. `installed` est la liste relue après la désinstallation. `None` si on ne peut
/// rien en conclure : liste incomplète, autre compte, ou programme toujours présent. À appeler hors du
/// thread de l'interface.
pub fn suggest(removed: &Program, installed: &ProgramList) -> Option<Vec<Leftover>> {
    let roots: Vec<PathBuf> = platform::app_data_dirs()
        .iter()
        .filter_map(|dir| platform::final_local_path(dir))
        .collect();
    // Relue ici : la liste ne montre pas toutes les entrées.
    let state = platform::uninstall_entry(&removed.id);
    suggest_in(&roots, removed, &state, installed)
}

fn suggest_in(
    roots: &[PathBuf],
    removed: &Program,
    state: &EntryState,
    installed: &ProgramList,
) -> Option<Vec<Leftover>> {
    let present = installed.programs.iter().any(|p| p.id == removed.id);
    let gone = *state == EntryState::Absent && !present;
    if installed.incomplete || installed.other_account || !gone {
        return None;
    }
    let mut found = Vec::new();
    for dir in roots.iter().flat_map(|root| real_dirs(root)) {
        if let Some(leftover) = judge(&dir, removed, installed) {
            found.push(leftover);
        }
        if name_of(&dir).is_some_and(|name| is_publisher(&name, removed)) {
            found.extend(
                real_dirs(&dir)
                    .iter()
                    .filter_map(|dir| judge(dir, removed, installed))
                    .filter(|leftover| leftover.reason == Reason::Program),
            );
        }
    }
    Some(found)
}

/// Sous-dossiers directs, sans les liens ni les jonctions, par nom.
fn real_dirs(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .collect();
    dirs.sort();
    dirs
}

/// Dernier nom d'un chemin, avec l'un ou l'autre séparateur.
fn name_of(path: &Path) -> Option<String> {
    path.to_str()?
        .rsplit(['\\', '/'])
        .find(|name| !name.is_empty())
        .map(str::to_string)
}

/// `dir` est-il à suggérer ? Jamais s'il touche au dossier d'installation d'un programme
/// encore là.
fn judge(dir: &Path, removed: &Program, installed: &ProgramList) -> Option<Leftover> {
    let name = name_of(dir)?;
    let reason = if is_publisher(&name, removed) {
        Reason::Publisher
    } else if is_program(&name, removed) {
        Reason::Program
    } else {
        return None;
    };
    if !installed.sharing(dir, &removed.id).is_empty() {
        return None;
    }
    let names = |same: fn(&str, &Program) -> bool| -> Vec<String> {
        installed
            .programs
            .iter()
            .filter(|program| same(&name, program))
            .map(|program| program.name.clone())
            .collect()
    };
    let (publisher, program) = (names(is_publisher), names(is_program));
    let still_installed = if !publisher.is_empty() {
        StillInstalled::SamePublisher(publisher)
    } else if !program.is_empty() {
        StillInstalled::SameName(program)
    } else {
        StillInstalled::None
    };
    Some(Leftover {
        path: dir.to_path_buf(),
        reason,
        still_installed,
    })
}

fn is_publisher(folder: &str, program: &Program) -> bool {
    let publisher = program.publisher.as_deref().map(publisher_words);
    publisher.is_some_and(|words| {
        telling(&words.concat()) && words.concat() == name_words(folder).concat()
    })
}

/// Le dossier porte le nom du programme : complet, sans sa version ni son architecture, ou
/// sans le nom de l'éditeur au début. La version du dossier, elle, compte : « Outil 2 » n'est
/// pas un reste d'« Outil 1 ».
fn is_program(folder: &str, program: &Program) -> bool {
    let folder = name_words(folder).concat();
    if !telling(&folder) {
        return false;
    }
    let full = name_words(&program.name);
    let short = without_version(name_words(without_parentheses(&program.name)));
    let publisher = program
        .publisher
        .as_deref()
        .map(publisher_words)
        .unwrap_or_default();
    [full, short].iter().any(|words| {
        let own = words.strip_prefix(publisher.as_slice()).unwrap_or(words);
        words.concat() == folder || own.concat() == folder
    })
}

/// Assez long et assez particulier pour désigner un programme ou un éditeur.
fn telling(name: &str) -> bool {
    name.chars().count() >= MIN_CHARS && !GENERIC.contains(&name)
}

/// Mots d'un nom, en minuscules. `+` et `#` comptent : « Notepad++ » n'est pas « Notepad ».
fn name_words(name: &str) -> Vec<String> {
    name.to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '+' && c != '#')
        .filter(|word| !word.is_empty())
        .map(str::to_string)
        .collect()
}

/// Nom sans les précisions entre parenthèses à la fin : « Outil (x64 fr) ».
fn without_parentheses(name: &str) -> &str {
    let mut name = name.trim();
    while let Some((start, _)) = name
        .strip_suffix(')')
        .and_then(|inside| inside.rsplit_once('('))
    {
        name = start.trim_end();
    }
    name
}

/// Mots sans la version ni l'architecture à la fin, sauf s'il ne reste rien. « version » ne part
/// qu'avec son numéro : Inno Setup nomme les programmes « Outil version 1.0 ».
fn without_version(mut words: Vec<String>) -> Vec<String> {
    let is_number = |word: &String| {
        let digits = word.strip_prefix('v').unwrap_or(word);
        !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
    };
    let mut numbered = false;
    while words.len() > 1
        && words.last().is_some_and(|word| {
            is_number(word)
                || word == "bit"
                || word == "bits"
                || ARCHITECTURES.contains(&word.as_str())
        })
    {
        numbered = words.pop().is_some_and(|word| is_number(&word));
    }
    if numbered && words.len() > 1 && words.last().is_some_and(|word| word == "version") {
        words.pop();
    }
    words
}

/// Mots du nom d'un éditeur, sans sa forme juridique : « Outils, Inc. », « Outils S.A. ».
fn publisher_words(name: &str) -> Vec<String> {
    let mut words = name_words(name);
    loop {
        let letters = words
            .iter()
            .rev()
            .take_while(|word| word.chars().count() == 1)
            .count();
        let legal = words
            .last()
            .is_some_and(|word| LEGAL_FORMS.contains(&word.as_str()));
        let extra = if letters >= 2 {
            letters
        } else {
            usize::from(legal)
        };
        if extra == 0 || extra >= words.len() {
            return words;
        }
        words.truncate(words.len() - extra);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::programs::{EntryId, RawEntry, RawList, Source};

    fn list(programs: &[(&str, &str, &str)]) -> ProgramList {
        let mut list = ProgramList::new(RawList {
            entries: programs
                .iter()
                .map(|&(name, publisher, location)| {
                    (
                        EntryId {
                            source: Source::Machine64,
                            key: name.to_string(),
                        },
                        RawEntry {
                            display_name: Some(name.to_string()),
                            publisher: Some(publisher.to_string()),
                            install_location: Some(location.to_string()),
                            ..RawEntry::default()
                        },
                    )
                })
                .collect(),
            ..RawList::default()
        });
        list.locate(|path| Some(path.to_path_buf()));
        list
    }

    fn program(name: &str, publisher: &str) -> Program {
        list(&[(name, publisher, "")]).programs.remove(0)
    }

    #[test]
    fn a_folder_with_the_name_of_the_program_is_recognized() {
        for (name, publisher, folder) in [
            ("Outil", "", "outil"),
            ("7-Zip 24.08 (x64)", "Igor Pavlov", "7-Zip"),
            ("Mozilla Firefox (x64 fr)", "Mozilla", "Firefox"),
            ("Mozilla Firefox (x64 fr)", "Mozilla", "Mozilla Firefox"),
            ("Notepad++ (64-bit x64)", "Notepad++ Team", "Notepad++"),
            ("Outil v3.1 64 bits", "", "Outil"),
            ("Outil 2", "", "Outil 2"),
            ("Outil version 1.0", "", "Outil"),
            ("Outil version 1.0.3 (x64)", "", "Outil"),
            ("Outil version 1.0 x64", "", "Outil"),
        ] {
            assert!(is_program(folder, &program(name, publisher)), "{name}");
        }
    }

    #[test]
    fn close_generic_and_short_names_are_left_alone() {
        for (name, publisher, folder) in [
            ("Outil", "", "Outillage"),
            ("Outil Pro", "", "Outil"),
            ("Outil 1", "", "Outil 2"),
            ("Outil version", "", "Outil"),
            ("Outil version x64", "", "Outil"),
            ("Version 1.0", "", "Outil"),
            ("Notepad++", "", "Notepad"),
            ("VLC", "VideoLAN", "vlc"),
            ("Google Update", "Google LLC", "Update"),
            ("Windows", "", "Windows"),
            ("Temp", "", "Temp"),
            ("2024", "", "Temp"),
        ] {
            assert!(!is_program(folder, &program(name, publisher)), "{name}");
        }
        assert!(!is_publisher(
            "Microsoft",
            &program("Outil", "Microsoft Corporation")
        ));
        assert!(!is_publisher("Outil", &program("Outil", "")));
    }

    #[test]
    fn a_folder_with_the_name_of_the_publisher_is_recognized() {
        for publisher in [
            "Éditions Lambda",
            "Éditions Lambda, Inc.",
            "ÉDITIONS LAMBDA S.A.",
            "Éditions Lambda Co., Ltd.",
            "Éditions Lambda GmbH",
        ] {
            let program = program("Outil", publisher);
            assert!(is_publisher("Éditions Lambda", &program), "{publisher}");
            assert!(!is_publisher("Éditions", &program), "{publisher}");
        }
    }

    #[test]
    fn programs_still_installed_are_reported_or_exclude_the_folder() {
        let removed = program("Outil", "Lambda");
        let judge = |folder: &str, installed: &[(&str, &str, &str)]| {
            judge(Path::new(folder), &removed, &list(installed))
        };
        let publisher = r"C:\ProgramData\Lambda";
        assert_eq!(
            judge(publisher, &[("Autre", "Omega", "")]).map(|l| (l.reason, l.still_installed)),
            Some((Reason::Publisher, StillInstalled::None))
        );
        assert_eq!(
            judge(publisher, &[("Autre", "Lambda SAS", "")]).map(|l| l.still_installed),
            Some(StillInstalled::SamePublisher(vec!["Autre".into()]))
        );
        let own = r"C:\Users\Jean\AppData\Local\Outil";
        assert_eq!(
            judge(own, &[("Outil (x86)", "Omega", "")]).map(|l| (l.reason, l.still_installed)),
            Some((
                Reason::Program,
                StillInstalled::SameName(vec!["Outil (x86)".into()])
            ))
        );
        for location in [
            r"C:\ProgramData\Lambda",
            r"C:\ProgramData\Lambda\Autre",
            r"c:\programdata\LAMBDA\Autre\bin",
        ] {
            assert_eq!(judge(publisher, &[("Autre", "", location)]), None);
        }
        assert!(judge(publisher, &[("Autre", "", r"C:\ProgramData\Lambda2")]).is_some());
    }

    #[test]
    fn folders_are_searched_one_level_below_the_publisher_only() {
        let base = std::env::temp_dir().join(format!("scandisk-restes-{}", std::process::id()));
        for dir in [
            "Lambda/Outil/Cache",
            "Lambda/Autre",
            "Omega/Outil",
            "outil",
            "Outillage",
        ] {
            fs::create_dir_all(base.join(dir)).unwrap();
        }
        fs::write(base.join("Lambda.txt"), "x").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(base.join("Omega"), base.join("OUTIL")).unwrap();
        let removed = program("Outil", "Lambda");
        let roots = [base.clone(), base.join("absent")];
        let paths = |installed: &ProgramList| {
            suggest_in(&roots, &removed, &EntryState::Absent, installed).map(|found| {
                found
                    .into_iter()
                    .map(|l| l.path.strip_prefix(&base).unwrap().to_path_buf())
                    .collect::<Vec<_>>()
            })
        };
        let found = paths(&list(&[("Autre", "Omega", "")]));
        let still_there = paths(&list(&[("Outil", "Lambda", "")]));
        let incomplete = paths(&ProgramList {
            incomplete: true,
            ..ProgramList::default()
        });
        let other_account = paths(&ProgramList {
            other_account: true,
            ..ProgramList::default()
        });
        // Une entrée devenue composant du système quitte la liste sans être désinstallée.
        let hidden = EntryState::Present(Box::new(RawEntry {
            system_component: Some(1),
            ..RawEntry::default()
        }));
        for state in [hidden, EntryState::Unreadable] {
            let found = suggest_in(&roots, &removed, &state, &ProgramList::default());
            assert_eq!(found, None, "{state:?}");
        }
        fs::remove_dir_all(&base).unwrap();
        assert_eq!(other_account, None, "AppData d'un autre compte");
        assert_eq!(
            found,
            Some(vec![
                PathBuf::from("Lambda"),
                PathBuf::from("Lambda").join("Outil"),
                PathBuf::from("outil"),
            ])
        );
        assert_eq!(still_there, None, "désinstallation non constatée");
        assert_eq!(incomplete, None, "autres programmes inconnus");
    }
}
