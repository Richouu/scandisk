//! Poste et session d'où vient une analyse : nom de l'ordinateur, identifiant de
//! l'utilisateur de la session (et son nom complet s'il est renseigné), et compte sous
//! lequel l'analyse a réellement tourné quand il diffère (`sudo`, autre compte
//! administrateur, SYSTEM).
//!
//! Ces informations sont enregistrées avec l'analyse : un rapport produit plus tard, sur
//! un autre poste, montre toujours le poste d'origine.

use std::sync::OnceLock;

use serde::Serialize;

use crate::platform;
use crate::text::{self, COLON};

/// Poste et session d'une analyse. `None` : information inconnue (analyse enregistrée
/// par une ancienne version, ou illisible sur le système).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct Machine {
    /// Nom de l'ordinateur.
    pub computer: Option<String>,
    /// Identifiant de l'utilisateur de la session : celui qui a lancé `sudo` sous Linux,
    /// l'utilisateur connecté sous Windows, et non `root` ni `SYSTEM`.
    pub user: Option<String>,
    /// Nom complet de cet utilisateur, s'il est renseigné.
    pub full_name: Option<String>,
    /// Compte sous lequel l'analyse a tourné, quand il diffère de `user`.
    pub run_as: Option<String>,
}

impl Machine {
    /// Poste et session du processus courant (lus une seule fois).
    pub fn current() -> Machine {
        static CURRENT: OnceLock<Machine> = OnceLock::new();
        CURRENT
            .get_or_init(|| platform::machine().normalized())
            .clone()
    }

    /// Champs vides retirés ; nom complet ou compte effectif identiques à
    /// l'identifiant omis.
    pub fn normalized(self) -> Machine {
        let clean = |value: Option<String>| {
            value
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
        };
        let computer = clean(self.computer);
        let user = clean(self.user);
        let same_as_user = |v: &String| user.as_ref().is_some_and(|u| u.eq_ignore_ascii_case(v));
        let full_name = clean(self.full_name).filter(|v| !same_as_user(v));
        let run_as = clean(self.run_as).filter(|v| !same_as_user(v));
        Machine {
            computer,
            user,
            full_name,
            run_as,
        }
    }

    /// Nom de l'ordinateur, ou « inconnu ».
    pub fn computer_label(&self) -> &str {
        self.computer
            .as_deref()
            .unwrap_or(text::MACHINE_UNKNOWN_COMPUTER.get())
    }

    /// « camille (Camille Martin) », suivi de « , analyse lancée en tant que root » si
    /// le compte effectif diffère ; « inconnue » sans identifiant.
    pub fn session_label(&self) -> String {
        let mut label = match (&self.user, &self.full_name) {
            (Some(user), Some(full)) => format!("{user} ({full})"),
            (Some(user), None) => user.clone(),
            (None, _) => text::MACHINE_UNKNOWN_SESSION.get().to_string(),
        };
        if let Some(run_as) = &self.run_as {
            label.push_str(&format!(", {} {run_as}", text::MACHINE_RUN_AS.get()));
        }
        label
    }

    /// « Ordinateur : PC-COMPTA · Session : camille (Camille Martin) ».
    pub fn summary(&self) -> String {
        format!(
            "{}{COLON}{} · {}{COLON}{}",
            text::MACHINE_COMPUTER.get(),
            self.computer_label(),
            text::MACHINE_SESSION.get(),
            self.session_label()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::Machine;

    fn some(value: &str) -> Option<String> {
        Some(value.to_string())
    }

    #[test]
    fn labels_show_unknown_for_missing_fields() {
        let unknown = Machine::default();
        assert_eq!(unknown.computer_label(), "inconnu");
        assert_eq!(unknown.session_label(), "inconnue");
        assert_eq!(
            unknown.summary(),
            "Ordinateur : inconnu · Session : inconnue"
        );
    }

    #[test]
    fn labels_show_full_name_and_effective_account() {
        let machine = Machine {
            computer: some("PC-COMPTA"),
            user: some("jdupont"),
            full_name: some("Jean Dupont"),
            run_as: some("root"),
        };
        assert_eq!(machine.computer_label(), "PC-COMPTA");
        assert_eq!(
            machine.session_label(),
            "jdupont (Jean Dupont), analyse lancée en tant que root"
        );
    }

    #[test]
    fn normalization_drops_empty_and_redundant_fields() {
        let machine = Machine {
            computer: some("  "),
            user: some(" Camille "),
            full_name: some("camille"),
            run_as: some("CAMILLE"),
        }
        .normalized();
        assert_eq!(
            machine,
            Machine {
                computer: None,
                user: some("Camille"),
                full_name: None,
                run_as: None,
            }
        );
    }

    #[test]
    fn current_machine_names_the_computer_and_the_session() {
        let machine = Machine::current();
        assert!(machine.computer.is_some(), "{machine:?}");
        assert!(machine.user.is_some(), "{machine:?}");
    }
}
