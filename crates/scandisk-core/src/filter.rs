//! Filtres de fichiers (motif, taille minimale, ancienneté, catégorie) et répartition
//! par âge de dernière modification.

use std::ffi::OsStr;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::analysis::{SizeKind, counted_file, largest_files_where};
use crate::categories::{Category, Classifier, TypeTotal};
use crate::model::{NodeId, Tree};
use crate::text;

/// Un jour, en secondes.
const DAY: i64 = 86_400;
/// Un mois et une année « de calendrier moyen » pour les tranches d'âge.
pub const MONTH_DAYS: u32 = 30;
pub const YEAR_DAYS: u32 = 365;

/// Instant présent en secondes Unix.
pub fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

// --- Motifs ---------------------------------------------------------------------------

/// Motif de nom de fichier, sans tenir compte de la casse : `*` (n'importe quelle
/// suite), `?` (un caractère). Plusieurs motifs se séparent par `;` ou `,`. Un motif
/// sans joker cherche le texte n'importe où dans le nom (« rapport » trouve
/// « Rapport_2024.pdf »).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NamePattern {
    alternatives: Vec<Vec<char>>,
}

impl NamePattern {
    /// Analyse la saisie de l'utilisateur ; `None` si elle est vide.
    pub fn parse(input: &str) -> Option<NamePattern> {
        let alternatives: Vec<Vec<char>> = input
            .split([';', ','])
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .map(|p| {
                let lower = p.to_lowercase();
                if lower.contains(['*', '?']) {
                    lower.chars().collect()
                } else {
                    format!("*{lower}*").chars().collect()
                }
            })
            .collect();
        (!alternatives.is_empty()).then_some(NamePattern { alternatives })
    }

    pub fn matches(&self, name: &OsStr) -> bool {
        let name: Vec<char> = name.to_string_lossy().to_lowercase().chars().collect();
        self.alternatives.iter().any(|p| glob_match(p, &name))
    }
}

/// Correspondance `*` / `?` en temps linéaire (retour arrière sur la dernière étoile).
fn glob_match(pattern: &[char], text: &[char]) -> bool {
    let (mut p, mut t) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while t < text.len() {
        if p < pattern.len() && (pattern[p] == '?' || pattern[p] == text[t]) {
            p += 1;
            t += 1;
        } else if p < pattern.len() && pattern[p] == '*' {
            star = Some((p, t));
            p += 1;
        } else if let Some((sp, st)) = star {
            p = sp + 1;
            t = st + 1;
            star = Some((sp, st + 1));
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|&c| c == '*')
}

// --- Ancienneté -----------------------------------------------------------------------

/// Condition sur la date de dernière modification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DateFilter {
    #[default]
    Any,
    /// Modifié il y a moins de N jours.
    NewerThan(u32),
    /// Modifié il y a plus de N jours (les dates inconnues ne sont pas retenues).
    OlderThan(u32),
}

impl DateFilter {
    pub fn matches(self, modified: Option<i64>, now: i64) -> bool {
        let age_days = |m: i64| now.saturating_sub(m) / DAY;
        match self {
            DateFilter::Any => true,
            DateFilter::NewerThan(days) => modified.is_some_and(|m| age_days(m) < i64::from(days)),
            DateFilter::OlderThan(days) => modified.is_some_and(|m| age_days(m) >= i64::from(days)),
        }
    }
}

// --- Filtre complet --------------------------------------------------------------------

/// Filtre combiné : toutes les conditions renseignées doivent être vérifiées.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FileFilter {
    pub pattern: Option<NamePattern>,
    /// Taille minimale (selon la taille de référence choisie).
    pub min_size: u64,
    pub date: DateFilter,
    pub category: Option<Category>,
}

impl FileFilter {
    /// Le fichier `id` vérifie-t-il le filtre ? (`classifier` : catégorie, demandée
    /// seulement si le filtre en impose une.)
    pub fn matches(
        &self,
        tree: &Tree,
        id: NodeId,
        classifier: &mut Classifier,
        kind: SizeKind,
        now: i64,
    ) -> bool {
        let node = tree.get(id);
        kind.of(node) >= self.min_size
            && self.date.matches(node.modified_secs(), now)
            && self.pattern.as_ref().is_none_or(|p| p.matches(node.name()))
            && self
                .category
                .is_none_or(|c| classifier.category(tree, id) == c)
    }
}

/// Résultat d'une recherche : totaux de tous les fichiers retenus et les plus gros.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchResult {
    pub total: TypeTotal,
    pub largest: Vec<NodeId>,
}

/// Applique `filter` aux fichiers comptés sous `root`.
pub fn search(
    tree: &Tree,
    root: NodeId,
    filter: &FileFilter,
    n: usize,
    kind: SizeKind,
    now: i64,
) -> SearchResult {
    let mut total = TypeTotal::default();
    let mut classifier = Classifier::new(root);
    let largest = largest_files_where(tree, root, n, kind, |id, node| {
        let keep = filter.matches(tree, id, &mut classifier, kind, now);
        if keep {
            total.logical += node.logical;
            total.allocated += node.allocated;
            total.files += 1;
        }
        keep
    });
    SearchResult { total, largest }
}

// --- Tranches d'âge ----------------------------------------------------------------------

/// Tranche d'âge de la dernière modification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AgeBucket {
    LessThanMonth,
    OneToSixMonths,
    SixToTwelveMonths,
    OneToThreeYears,
    MoreThanThreeYears,
    Unknown,
}

impl AgeBucket {
    pub const ALL: [AgeBucket; 6] = [
        AgeBucket::LessThanMonth,
        AgeBucket::OneToSixMonths,
        AgeBucket::SixToTwelveMonths,
        AgeBucket::OneToThreeYears,
        AgeBucket::MoreThanThreeYears,
        AgeBucket::Unknown,
    ];

    /// Tranche d'une date (les dates futures comptent comme récentes).
    pub fn of(modified: Option<i64>, now: i64) -> AgeBucket {
        let Some(m) = modified else {
            return AgeBucket::Unknown;
        };
        let days = now.saturating_sub(m) / DAY;
        let month = i64::from(MONTH_DAYS);
        let year = i64::from(YEAR_DAYS);
        if days < month {
            AgeBucket::LessThanMonth
        } else if days < 6 * month {
            AgeBucket::OneToSixMonths
        } else if days < year {
            AgeBucket::SixToTwelveMonths
        } else if days < 3 * year {
            AgeBucket::OneToThreeYears
        } else {
            AgeBucket::MoreThanThreeYears
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            AgeBucket::LessThanMonth => text::AGE_LESS_MONTH.get(),
            AgeBucket::OneToSixMonths => text::AGE_1_6_MONTHS.get(),
            AgeBucket::SixToTwelveMonths => text::AGE_6_12_MONTHS.get(),
            AgeBucket::OneToThreeYears => text::AGE_1_3_YEARS.get(),
            AgeBucket::MoreThanThreeYears => text::AGE_MORE_3_YEARS.get(),
            AgeBucket::Unknown => text::AGE_UNKNOWN.get(),
        }
    }
}

/// Totaux par tranche d'âge des fichiers comptés sous `root`, dans l'ordre des tranches
/// (du plus récent au plus ancien), tranches vides comprises sauf « inconnue ».
pub fn age_stats(tree: &Tree, root: NodeId, now: i64) -> Vec<(AgeBucket, TypeTotal)> {
    let mut totals = [TypeTotal::default(); 6];
    for id in tree.descendants(root) {
        let node = tree.get(id);
        if !counted_file(node) {
            continue;
        }
        let bucket = AgeBucket::of(node.modified_secs(), now);
        let t = &mut totals[bucket as usize];
        t.logical += node.logical;
        t.allocated += node.allocated;
        t.files += 1;
    }
    AgeBucket::ALL
        .into_iter()
        .zip(totals)
        .filter(|(b, t)| *b != AgeBucket::Unknown || t.files > 0)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(pattern: &str, name: &str) -> bool {
        NamePattern::parse(pattern).is_some_and(|p| p.matches(OsStr::new(name)))
    }

    #[test]
    fn name_patterns() {
        assert!(m("*.log", "Erreurs.LOG"));
        assert!(!m("*.log", "journal.log.gz"));
        assert!(m("*.log*", "journal.log.gz"));
        assert!(m("img_????.jpg", "IMG_0042.JPG"));
        assert!(!m("img_????.jpg", "IMG_42.JPG"));
        assert!(m("*.pst; *.ost", "Archive.ost"));
        assert!(
            m("rapport", "Mon Rapport 2024.pdf"),
            "sans joker : contient"
        );
        assert!(m("a*b*c", "aXXbYYc"));
        assert!(!m("a*b*c", "aXXbYY"));
        assert!(NamePattern::parse("  ; ,").is_none());
    }

    #[test]
    fn date_filters_and_buckets() {
        let now = 1_000 * DAY;
        let days_ago = |d: i64| Some(now - d * DAY);
        assert!(DateFilter::NewerThan(30).matches(days_ago(10), now));
        assert!(!DateFilter::NewerThan(30).matches(days_ago(40), now));
        assert!(DateFilter::OlderThan(365).matches(days_ago(400), now));
        assert!(!DateFilter::OlderThan(365).matches(None, now));
        assert!(DateFilter::Any.matches(None, now));

        assert_eq!(
            AgeBucket::of(days_ago(-5), now),
            AgeBucket::LessThanMonth,
            "date future"
        );
        assert_eq!(AgeBucket::of(days_ago(29), now), AgeBucket::LessThanMonth);
        assert_eq!(AgeBucket::of(days_ago(30), now), AgeBucket::OneToSixMonths);
        assert_eq!(
            AgeBucket::of(days_ago(200), now),
            AgeBucket::SixToTwelveMonths
        );
        assert_eq!(
            AgeBucket::of(days_ago(365), now),
            AgeBucket::OneToThreeYears
        );
        assert_eq!(
            AgeBucket::of(days_ago(3 * 365), now),
            AgeBucket::MoreThanThreeYears
        );
        assert_eq!(AgeBucket::of(None, now), AgeBucket::Unknown);
    }
}
