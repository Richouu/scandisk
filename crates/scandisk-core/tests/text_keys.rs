//! Contrôles des textes : chaque texte de `text.rs` existe en français et en anglais, et
//! aucun texte français n'est écrit en dur ailleurs dans les sources.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::{Path, PathBuf};

/// Textes identiques dans les deux langues (noms de formats, mots communs).
const SAME_IN_BOTH: &[&str] = &[
    "MACHINE_SESSION",
    "REPORT_CLIENT",
    "CLI_HEADER_PERCENT",
    "GUI_APP_TITLE",
    "GUI_MENU_OPTIONS",
    "CAT_DOCUMENT",
    "GUI_TYPES_COUNT",
    "TYPE_ONE",
    "GUI_COL_TYPE",
    "GUI_CHART_MODE_TYPES",
    "GUI_CHART_TYPES_WORD",
    "REPORT_PAGE",
    "GUI_EXPORT_FORMAT_PDF",
    "GUI_EXPORT_FORMAT_HTML",
    "GUI_EXPORT_FORMAT_CSV",
    "GUI_EXPORT_FORMAT_JSON",
    "GUI_PORTABLE",
    "GUI_VERSION",
    "GUI_RB_PDF",
    "GUI_RB_HTML",
    "GUI_RB_CSV",
    "GUI_RB_JSON",
    "GUI_NAV_TYPES",
    "GUI_NAV_MIGRATION",
    "CLEAN_JOURNAL_ACTION",
    "GUI_CHECK_COL_SOURCE",
    "GUI_TB_ZOOM",
    "GUI_REPORT_CLIENT",
    "GUI_REPORT_FORMAT",
    "GUI_REPORT_PREVIEW_TYPES",
];

/// Ponctuation et séparateurs : les espaces qui les entourent changent d'une langue à l'autre.
const PUNCTUATION: &[&str] = &[
    "COLON",
    "SEMICOLON",
    "QUESTION_MARK",
    "PERCENT_SIGN",
    "THOUSANDS_SEPARATOR",
];

const FRENCH_ONLY: &[char] = &[
    'à', 'â', 'ç', 'é', 'è', 'ê', 'ë', 'î', 'ï', 'ô', 'û', 'ù', 'ü', 'ÿ', 'œ', 'À', 'Â', 'Ç', 'É',
    'È', 'Ê', 'Ë', 'Î', 'Ï', 'Ô', 'Û', 'Ù', 'Ü', 'Œ', '«', '»',
];

#[derive(Debug, PartialEq)]
enum Token {
    Str(String),
    Punct(char),
    Word(String),
}

fn tokens(src: &str) -> Vec<Token> {
    let chars: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && chars.get(i + 1) == Some(&'*') {
            while !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            i += 2;
        } else if c == '\'' && (chars.get(i + 1) == Some(&'\\') || chars.get(i + 2) == Some(&'\''))
        {
            i += if chars[i + 1] == '\\' { 2 } else { 1 };
            while chars[i] != '\'' {
                i += 1;
            }
            i += 1;
        } else if c == 'r' && matches!(chars.get(i + 1), Some('"') | Some('#')) {
            let mut hashes = 0;
            i += 1;
            while chars[i] == '#' {
                hashes += 1;
                i += 1;
            }
            i += 1;
            let start = i;
            loop {
                if chars[i] == '"'
                    && chars[i + 1..]
                        .iter()
                        .take(hashes)
                        .filter(|&&h| h == '#')
                        .count()
                        == hashes
                {
                    break;
                }
                i += 1;
            }
            out.push(Token::Str(chars[start..i].iter().collect()));
            i += 1 + hashes;
        } else if c == '"' {
            let mut text = String::new();
            i += 1;
            while chars[i] != '"' {
                if chars[i] == '\\' {
                    if chars[i + 1] == '\n' {
                        i += 2;
                        while chars[i].is_whitespace() {
                            i += 1;
                        }
                        continue;
                    }
                    text.push(chars[i]);
                    i += 1;
                }
                text.push(chars[i]);
                i += 1;
            }
            i += 1;
            out.push(Token::Str(text));
        } else if c.is_alphanumeric() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            out.push(Token::Word(chars[start..i].iter().collect()));
        } else {
            if !c.is_whitespace() {
                out.push(Token::Punct(c));
            }
            i += 1;
        }
    }
    out
}

struct Entry {
    name: String,
    list: bool,
    fr: Vec<String>,
    /// Une version par plateforme quand le texte anglais dépend de `cfg!(windows)`.
    en: Vec<Vec<String>>,
}

/// Les deux arguments de `Tr::new` / `TrList::new`, séparés au premier niveau.
fn entries(src: &str) -> Vec<Entry> {
    let toks = tokens(src);
    let mut out = Vec::new();
    let mut i = 0;
    while i + 3 < toks.len() {
        if toks[i] != Token::Word("pub".into()) || toks[i + 1] != Token::Word("static".into()) {
            i += 1;
            continue;
        }
        let Token::Word(name) = &toks[i + 2] else {
            panic!("nom attendu après pub static")
        };
        let list = toks[i + 4] == Token::Word("TrList".into());
        let mut j = i + 5;
        while toks[j] != Token::Punct('(') {
            j += 1;
        }
        let mut depth = 0;
        let mut args: Vec<Vec<&Token>> = vec![Vec::new()];
        loop {
            match &toks[j] {
                Token::Punct('(') | Token::Punct('[') | Token::Punct('{') => {
                    depth += 1;
                    if depth > 1 {
                        args.last_mut().unwrap().push(&toks[j]);
                    }
                }
                Token::Punct(')') | Token::Punct(']') | Token::Punct('}') => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                    args.last_mut().unwrap().push(&toks[j]);
                }
                Token::Punct(',') if depth == 1 => args.push(Vec::new()),
                other => args.last_mut().unwrap().push(other),
            }
            j += 1;
        }
        args.retain(|arg| !arg.is_empty());
        assert_eq!(
            args.len(),
            2,
            "{name} : deux textes attendus (français, anglais)"
        );
        let strings = |arg: &[&Token]| -> Vec<String> {
            arg.iter()
                .filter_map(|t| match t {
                    Token::Str(s) => Some(s.clone()),
                    _ => None,
                })
                .collect()
        };
        let fr = strings(&args[0]);
        let en = if args[1].contains(&&Token::Word("cfg".into())) {
            let mut variants = Vec::new();
            let mut current = None::<Vec<String>>;
            let mut level = 0;
            for t in &args[1] {
                match t {
                    Token::Punct('{') => {
                        level += 1;
                        if level == 1 {
                            current = Some(Vec::new());
                        }
                    }
                    Token::Punct('}') => {
                        level -= 1;
                        if level == 0 {
                            variants.extend(current.take());
                        }
                    }
                    Token::Str(s) => current
                        .as_mut()
                        .expect("texte hors des branches")
                        .push(s.clone()),
                    _ => {}
                }
            }
            variants
        } else {
            vec![strings(&args[1])]
        };
        out.push(Entry {
            name: name.clone(),
            list,
            fr,
            en,
        });
        i = j;
    }
    out
}

/// Embarqué à la compilation : le test tourne aussi là où les sources sont absentes
/// (machine de test Windows, qui ne reçoit que les exécutables).
fn text_rs() -> String {
    include_str!("../src/text.rs").to_owned()
}

fn count(text: &str, pattern: &str) -> usize {
    text.matches(pattern).count()
}

#[test]
fn every_text_exists_in_both_languages() {
    let entries = entries(&text_rs());
    assert!(entries.len() > 600, "textes lus : {}", entries.len());
    let mut problems = Vec::new();
    for entry in &entries {
        let name = &entry.name;
        let punctuation = PUNCTUATION.contains(&name.as_str());
        if entry.fr.is_empty() || (!punctuation && entry.fr.iter().any(|t| t.trim().is_empty())) {
            problems.push(format!("{name} : texte français vide"));
        }
        if !entry.list && entry.fr.len() != 1 {
            problems.push(format!("{name} : un seul texte français attendu"));
        }
        for en in &entry.en {
            if en.len() != entry.fr.len() {
                problems.push(format!(
                    "{name} : {} textes anglais pour {} français",
                    en.len(),
                    entry.fr.len()
                ));
                continue;
            }
            if *en == entry.fr && !SAME_IN_BOTH.contains(&name.as_str()) {
                problems.push(format!("{name} : pas traduit ({:?})", en));
            }
            for (fr, en) in entry.fr.iter().zip(en) {
                if !punctuation && en.trim().is_empty() {
                    problems.push(format!("{name} : texte anglais vide"));
                }
                if let Some(c) = en.chars().find(|c| FRENCH_ONLY.contains(c)) {
                    problems.push(format!("{name} : caractère français « {c} » dans {en:?}"));
                }
                if !punctuation
                    && (fr.starts_with(' ') != en.starts_with(' ')
                        || fr.ends_with(' ') != en.ends_with(' '))
                {
                    problems.push(format!("{name} : espaces de début ou de fin différents"));
                }
                for pattern in ["{", "%", "\\n"] {
                    if count(fr, pattern) != count(en, pattern) {
                        problems.push(format!("{name} : nombre de {pattern:?} différent"));
                    }
                }
            }
        }
    }
    for name in SAME_IN_BOTH {
        match entries.iter().find(|e| e.name == *name) {
            None => problems.push(format!("{name} : dans SAME_IN_BOTH mais absent de text.rs")),
            Some(e) if e.en.iter().all(|en| *en != e.fr) => {
                problems.push(format!("{name} : traduit, à retirer de SAME_IN_BOTH"))
            }
            Some(_) => {}
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn the_parser_reads_both_versions() {
    let sample = "pub static A: Tr = Tr::new(\"Dossier\", \"Folder\");\n\
        pub static B: TrList = TrList::new(&[\"o\", \"Ko\"], &[\"B\", \"kB\"]);\n\
        pub static C: Tr = Tr::new(\"Corbeille\", if cfg!(windows) { \"Recycle Bin\" } else { \"Trash\" });\n\
        pub static D: Tr = Tr::new(\n    \"un \\\"mot\\\" \\\n     long\",\n    \"a word\",\n);\n";
    let e = entries(sample);
    assert_eq!(e.len(), 4);
    assert_eq!(
        (e[0].fr.clone(), e[0].en.clone()),
        (vec!["Dossier".to_owned()], vec![vec!["Folder".to_owned()]])
    );
    assert!(e[1].list);
    assert_eq!(e[1].en, vec![vec!["B".to_owned(), "kB".to_owned()]]);
    assert_eq!(
        e[2].en,
        vec![vec!["Recycle Bin".to_owned()], vec!["Trash".to_owned()]]
    );
    assert_eq!(e[3].fr, vec!["un \\\"mot\\\" long".to_owned()]);
}

fn rust_sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("lecture du dossier") {
        let path = entry.expect("entrée").path();
        if path.is_dir() {
            rust_sources(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

/// Code hors tests : le fichier s'arrête au premier module de test (`#[cfg(test)]`, `#[cfg(all(test, …))]`).
fn code_without_tests(src: &str) -> &str {
    let mut offset = 0;
    let mut lines = src.split_inclusive('\n').peekable();
    while let Some(line) = lines.next() {
        let head = line.trim();
        if head.starts_with("#[cfg(")
            && head.contains("test")
            && !head.contains("not(test")
            && lines.peek().is_some_and(|next| {
                let next = next.trim_start();
                ["mod ", "pub mod ", "pub(crate) mod "]
                    .iter()
                    .any(|start| next.starts_with(start))
            })
        {
            return &src[..offset];
        }
        offset += line.len();
    }
    src
}

/// Expressions qui ne sont pas du français, retirées avant la recherche (police « Noto
/// Sans » de la feuille de style du rapport HTML).
const NOT_FRENCH: &[&str] = &["Noto Sans"];

/// Mots français courants, sans accent, qui trahissent un texte écrit en dur (comparés
/// sans tenir compte de la casse : « Fichiers », « FICHIER » de l'aide du CLI).
const FRENCH_WORDS: &[&str] = &[
    "de",
    "des",
    "du",
    "le",
    "la",
    "les",
    "un",
    "une",
    "et",
    "est",
    "pas",
    "sur",
    "dans",
    "pour",
    "avec",
    "aux",
    "au",
    "ou",
    "ce",
    "cette",
    "ces",
    "sans",
    "aucun",
    "aucune",
    "fichier",
    "fichiers",
    "dossier",
    "dossiers",
    "taille",
    "analyse",
    "disque",
    "copie",
    "corbeille",
    "erreur",
    "introuvable",
    "octet",
    "octets",
    "lecteur",
    "chemin",
    "motif",
    "jours",
    "car",
    "annuler",
];

/// Premier mot français d'un littéral, ou l'unité « o » après un nombre (« 12 o »,
/// « {} o »). Un mot collé à « - », « _ », « . », « / » ou « \\ » fait partie d'un nom
/// (option, fichier, chemin) et n'est pas retenu.
fn french_word(text: &str) -> Option<String> {
    let text = NOT_FRENCH
        .iter()
        .fold(text.to_owned(), |text, phrase| text.replace(phrase, ""));
    let chars: Vec<char> = text.chars().collect();
    let joined = |c: Option<&char>| c.is_some_and(|c| matches!(c, '-' | '_' | '.' | '/' | '\\'));
    let mut i = 0;
    while i < chars.len() {
        if !chars[i].is_alphabetic() {
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len() && chars[i].is_alphanumeric() {
            i += 1;
        }
        let word: String = chars[start..i].iter().collect();
        let before = start.checked_sub(1).and_then(|j| chars.get(j));
        // Un point suivi d'une lettre continue un nom (« fichier.json ») ; en fin de mot,
        // c'est une abréviation (« car. »).
        let after_joined = match chars.get(i) {
            Some('.') => chars.get(i + 1).is_some_and(|c| c.is_alphanumeric()),
            after => joined(after),
        };
        // Sigles en majuscules de trois lettres au plus : noms réservés (AUX, CON…).
        let acronym = word.chars().count() <= 3 && word.chars().all(char::is_uppercase);
        if joined(before) || after_joined || acronym {
            continue;
        }
        if FRENCH_WORDS.contains(&word.to_lowercase().as_str()) {
            return Some(word);
        }
        let number_before = chars[..start]
            .iter()
            .rev()
            .find(|c| **c != ' ')
            .is_some_and(|c| c.is_ascii_digit() || *c == '}');
        if word == "o" && number_before {
            return Some(word);
        }
    }
    None
}

#[test]
fn french_words_are_found() {
    for (text, word) in [
        ("{:<16}{} ({} o)", Some("o")),
        ("12 o", Some("o")),
        ("Taille du dossier", Some("Taille")),
        ("CON, AUX", None),
        ("\"Noto Sans\", sans-serif", None),
        ("rapport.html", None),
        ("--json <FICHIER>", Some("FICHIER")),
        ("Annuler", Some("Annuler")),
        ("Fichiers : {}", Some("Fichiers")),
        ("{} car.", Some("car")),
        ("{}{COLON}{err}", None),
        ("scandisk-preferences.json", None),
        ("Folder size", None),
        ("--le-flag", None),
        ("trash", None),
    ] {
        assert_eq!(french_word(text).as_deref(), word, "{text}");
    }
}

/// Arguments d'un appel, séparés par les virgules hors parenthèses.
fn call_arguments(src: &str) -> Vec<String> {
    let (mut depth, mut args, mut current) = (0usize, Vec::new(), String::new());
    for c in src.chars() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' if depth == 0 => break,
            ')' | ']' | '}' => depth -= 1,
            ',' if depth == 0 => {
                args.push(current.trim().to_owned());
                current.clear();
                continue;
            }
            _ => {}
        }
        current.push(c);
    }
    if !current.trim().is_empty() {
        args.push(current.trim().to_owned());
    }
    args
}

/// Un texte au pluriel qui suit un nombre passe toujours par `text::plural` : un appel
/// direct à `.get()` écrirait « 1 fichiers » ou « 1 files ».
#[test]
fn plural_texts_always_go_through_plural() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    if !crates.join("scandisk-core/src/text.rs").is_file() {
        eprintln!(
            "SKIP   sources absentes (exécutable copié hors du dépôt) : contrôle fait sur l'hôte"
        );
        return;
    }
    let mut files = Vec::new();
    for krate in fs::read_dir(&crates).expect("crates") {
        let src = krate.expect("crate").path().join("src");
        if src.is_dir() {
            rust_sources(&src, &mut files);
        }
    }
    let sources: Vec<(String, String)> = files
        .iter()
        .map(|path| {
            let src = fs::read_to_string(path).expect("source");
            (
                path.to_string_lossy().into_owned(),
                code_without_tests(&src).to_owned(),
            )
        })
        .collect();
    let mut many = std::collections::BTreeSet::new();
    for (_, src) in &sources {
        for (start, _) in src.match_indices("plural(") {
            let args = call_arguments(&src[start + "plural(".len()..]);
            if let [_, _, word] = args.as_slice() {
                let key = word.trim_start_matches('&').trim_start_matches("text::");
                if !key.contains(':') {
                    many.insert(key.to_owned());
                }
            }
        }
    }
    for key in [
        "CLI_FILTER_MATCHES",
        "GUI_STATUS_ERRORS",
        "GUI_ERRORS_MORE",
        "CLI_COPY_MORE",
        "GUI_SEARCH_SHOWN",
        "CLI_DUP_MORE",
        "CLI_DUP_SKIPPED",
        "GUI_DUP_READ",
    ] {
        assert!(many.contains(key), "{key} doit passer par text::plural");
    }
    let mut found = Vec::new();
    for (path, src) in &sources {
        for key in &many {
            for call in [format!("text::{key}.get()"), format!(" {key}.get()")] {
                if src.contains(&call) {
                    found.push(format!("{path} : {call}"));
                }
            }
        }
    }
    assert!(
        found.is_empty(),
        "nombre suivi d'un texte au pluriel sans text::plural :\n{}",
        found.join("\n")
    );
}

#[test]
fn no_french_text_outside_text_rs() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    if !crates.join("scandisk-core/src/text.rs").is_file() {
        eprintln!(
            "SKIP   sources absentes (exécutable copié hors du dépôt) : contrôle fait sur l'hôte"
        );
        return;
    }
    let mut files = Vec::new();
    for krate in fs::read_dir(&crates).expect("crates") {
        let krate = krate.expect("crate");
        // Module commun à plusieurs logiciels : ses textes ne servent qu'au diagnostic, la fenêtre
        // affiche ceux de text.rs.
        if krate.file_name() == "update-notice" {
            continue;
        }
        let src = krate.path().join("src");
        if src.is_dir() {
            rust_sources(&src, &mut files);
        }
    }
    assert!(files.len() > 20, "sources lues : {}", files.len());
    let mut found = Vec::new();
    for path in files {
        let name = path.file_name().unwrap().to_string_lossy();
        if name == "text.rs" || name == "lang.rs" {
            continue;
        }
        let src = fs::read_to_string(&path).expect("source");
        let rel = path
            .strip_prefix(&crates)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        for token in tokens(code_without_tests(&src)) {
            if let Token::Str(text) = token {
                if text.chars().any(|c| FRENCH_ONLY.contains(&c)) {
                    found.push(format!("{rel} : {text:?}"));
                } else if let Some(word) = french_word(&text) {
                    found.push(format!("{rel} : « {word} » dans {text:?}"));
                }
            }
        }
    }
    assert!(
        found.is_empty(),
        "texte français en dur : le déplacer dans text.rs\n{}",
        found.join("\n")
    );
}
