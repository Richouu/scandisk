//! Langue de l'interface : français ou anglais. Chaque texte affiché porte ses deux versions
//! côte à côte ([`Tr`], dans [`crate::text`]) ; la langue courante est commune à toute
//! l'application et peut changer à tout moment. Un thread peut la remplacer pour lui seul
//! ([`scoped`]), ce que font les tests.

use std::cell::Cell;
use std::fmt;
use std::ops::Deref;
use std::sync::atomic::{AtomicU8, Ordering};

/// Langue de l'interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lang {
    Fr,
    En,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::Fr, Lang::En];

    /// Code enregistré dans les préférences et accepté par `--lang` : « fr » ou « en ».
    pub fn code(self) -> &'static str {
        match self {
            Lang::Fr => "fr",
            Lang::En => "en",
        }
    }

    /// Nom de la langue dans cette langue, tel qu'on le propose dans un choix de langue.
    pub fn native_name(self) -> &'static str {
        match self {
            Lang::Fr => "Français",
            Lang::En => "English",
        }
    }

    /// Code exact « fr » ou « en » (casse indifférente), sinon `None`.
    pub fn from_code(code: &str) -> Option<Lang> {
        Lang::ALL
            .into_iter()
            .find(|lang| lang.code().eq_ignore_ascii_case(code.trim()))
    }

    /// Langue d'une locale du système (« fr_FR.UTF-8 », « fr-CA », « en_US », « C »…) : le
    /// français pour une locale française, l'anglais pour toutes les autres.
    pub fn from_locale(locale: &str) -> Lang {
        let language = locale.split(['_', '-', '.', '@']).next().unwrap_or("");
        if language.eq_ignore_ascii_case("fr") {
            Lang::Fr
        } else {
            Lang::En
        }
    }

    fn index(self) -> u8 {
        match self {
            Lang::Fr => 0,
            Lang::En => 1,
        }
    }

    fn from_index(index: u8) -> Lang {
        if index == 1 { Lang::En } else { Lang::Fr }
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

thread_local! {
    static OVERRIDE: Cell<Option<Lang>> = const { Cell::new(None) };
}

/// Langue courante : celle de ce thread si [`scoped`] l'a remplacée, sinon celle de
/// l'application (français tant que [`set`] n'a pas été appelé).
pub fn current() -> Lang {
    OVERRIDE
        .with(Cell::get)
        .unwrap_or_else(|| Lang::from_index(CURRENT.load(Ordering::Relaxed)))
}

/// Change la langue de toute l'application ; les textes suivants la suivent aussitôt.
/// Dans un thread dont la langue est remplacée ([`scoped`]), seul ce remplacement change :
/// un test peut ainsi changer de langue sans toucher aux tests qui tournent à côté.
pub fn set(lang: Lang) {
    OVERRIDE.with(|cell| {
        if cell.get().is_some() {
            cell.set(Some(lang));
        } else {
            CURRENT.store(lang.index(), Ordering::Relaxed);
        }
    });
}

/// Remplace la langue pour ce thread seulement, jusqu'à la fin de la garde renvoyée.
pub fn scoped(lang: Lang) -> Scoped {
    Scoped {
        previous: OVERRIDE.with(|cell| cell.replace(Some(lang))),
    }
}

/// Garde de [`scoped`] : rétablit la langue précédente du thread.
pub struct Scoped {
    previous: Option<Lang>,
}

impl Drop for Scoped {
    fn drop(&mut self) {
        OVERRIDE.with(|cell| cell.set(self.previous));
    }
}

/// Langue du système : celle de l'interface de Windows, ou sous Linux la locale des messages
/// (`LC_ALL`, puis `LC_MESSAGES`, puis `LANG`). Français si elle est française, sinon anglais.
pub fn system() -> Lang {
    #[cfg(windows)]
    {
        if crate::platform::ui_language_is_french() {
            Lang::Fr
        } else {
            Lang::En
        }
    }
    #[cfg(not(windows))]
    {
        from_env(|key| std::env::var(key).ok())
    }
}

/// Langue des variables de locale, lues par `get` dans l'ordre de priorité de POSIX.
pub fn from_env(get: impl Fn(&str) -> Option<String>) -> Lang {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .filter_map(get)
        .find(|value| !value.trim().is_empty())
        .map_or(Lang::En, |value| Lang::from_locale(&value))
}

/// Texte affiché, en français et en anglais ; [`Tr::get`] (ou `Deref`, `Display`) donne
/// la version de la langue courante.
#[derive(Debug)]
pub struct Tr {
    fr: &'static str,
    en: &'static str,
}

impl Tr {
    pub const fn new(fr: &'static str, en: &'static str) -> Tr {
        Tr { fr, en }
    }

    /// Texte pas encore traduit : le français sert aussi en anglais.
    pub const fn fr(text: &'static str) -> Tr {
        Tr { fr: text, en: text }
    }

    pub fn get(&self) -> &'static str {
        self.in_lang(current())
    }

    pub fn in_lang(&self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => self.fr,
            Lang::En => self.en,
        }
    }

    /// Texte à trou : `{}` est remplacé par `value`, à la place que lui donne chaque langue.
    pub fn fill(&self, value: impl fmt::Display) -> String {
        self.get().replacen("{}", &value.to_string(), 1)
    }
}

impl Deref for Tr {
    type Target = str;

    fn deref(&self) -> &str {
        self.get()
    }
}

impl fmt::Display for Tr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.get())
    }
}

/// Liste de textes (unités, mois, en-têtes) dans les deux langues, de même longueur.
#[derive(Debug)]
pub struct TrList {
    fr: &'static [&'static str],
    en: &'static [&'static str],
}

impl TrList {
    pub const fn new(fr: &'static [&'static str], en: &'static [&'static str]) -> TrList {
        TrList { fr, en }
    }

    /// Liste pas encore traduite : le français sert aussi en anglais.
    pub const fn fr(list: &'static [&'static str]) -> TrList {
        TrList { fr: list, en: list }
    }

    pub fn get(&self) -> &'static [&'static str] {
        self.in_lang(current())
    }

    pub fn in_lang(&self, lang: Lang) -> &'static [&'static str] {
        match lang {
            Lang::Fr => self.fr,
            Lang::En => self.en,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: Tr = Tr::new("Dossier", "Folder");

    #[test]
    fn the_thread_language_picks_the_text() {
        let _fr = scoped(Lang::Fr);
        assert_eq!(SAMPLE.get(), "Dossier");
        assert_eq!(format!("{SAMPLE}"), "Dossier");
        {
            let _en = scoped(Lang::En);
            assert_eq!(current(), Lang::En);
            assert_eq!(&*SAMPLE, "Folder");
            assert_eq!(TrList::new(&["o"], &["B"]).get(), ["B"]);
            assert_eq!(Tr::new("il y a {} j", "{} d ago").fill(3), "3 d ago");
        }
        assert_eq!(current(), Lang::Fr, "langue rétablie à la fin de la garde");
    }

    #[test]
    fn setting_inside_a_scope_changes_only_this_thread() {
        let _fr = scoped(Lang::Fr);
        set(Lang::En);
        assert_eq!(current(), Lang::En);
        let elsewhere = std::thread::spawn(current).join().unwrap();
        assert_eq!(
            elsewhere,
            Lang::Fr,
            "les autres threads gardent la langue commune"
        );
    }

    #[test]
    fn codes_and_locales() {
        assert_eq!(Lang::from_code(" EN "), Some(Lang::En));
        assert_eq!(Lang::from_code("fr"), Some(Lang::Fr));
        assert_eq!(Lang::from_code("de"), None);
        for (locale, lang) in [
            ("fr_FR.UTF-8", Lang::Fr),
            ("fr-CA", Lang::Fr),
            ("fr", Lang::Fr),
            ("fr_BE@euro", Lang::Fr),
            ("en_US.UTF-8", Lang::En),
            ("de_DE.UTF-8", Lang::En),
            ("C", Lang::En),
            ("POSIX", Lang::En),
            ("frisian", Lang::En),
        ] {
            assert_eq!(Lang::from_locale(locale), lang, "{locale}");
        }
    }

    #[test]
    fn system_language_from_the_environment() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |key: &str| {
                pairs
                    .iter()
                    .find(|(k, _)| *k == key)
                    .map(|(_, v)| (*v).to_owned())
            }
        };
        assert_eq!(from_env(env(&[("LANG", "fr_FR.UTF-8")])), Lang::Fr);
        assert_eq!(
            from_env(env(&[
                ("LANG", "fr_FR.UTF-8"),
                ("LC_MESSAGES", "en_GB.UTF-8")
            ])),
            Lang::En
        );
        assert_eq!(
            from_env(env(&[("LANG", "en_US.UTF-8"), ("LC_ALL", "fr_FR.UTF-8")])),
            Lang::Fr
        );
        assert_eq!(
            from_env(env(&[("LC_ALL", ""), ("LANG", "fr_FR.UTF-8")])),
            Lang::Fr
        );
        assert_eq!(from_env(env(&[("LANG", "es_ES.UTF-8")])), Lang::En);
        assert_eq!(from_env(env(&[])), Lang::En);
    }
}
