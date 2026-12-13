//! Changement de la langue de toute l'application : processus de test à part, pour ne pas
//! changer la langue des autres tests pendant qu'ils s'exécutent.

use scandisk_core::lang::{self, Lang, Tr};

static SAMPLE: Tr = Tr::new("Fichier", "File");

#[test]
fn setting_the_language_applies_to_every_thread() {
    assert_eq!(lang::current(), Lang::Fr, "français par défaut");
    lang::set(Lang::En);
    assert_eq!(SAMPLE.get(), "File");
    let other = std::thread::spawn(|| SAMPLE.get()).join().unwrap();
    assert_eq!(other, "File");
    {
        let _fr = lang::scoped(Lang::Fr);
        assert_eq!(SAMPLE.get(), "Fichier", "la langue du thread passe avant");
    }
    lang::set(Lang::Fr);
    assert_eq!(SAMPLE.get(), "Fichier");
}
