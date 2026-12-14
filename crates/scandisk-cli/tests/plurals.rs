//! Comptes au singulier dans la sortie du CLI, en français et en anglais.
#![allow(clippy::expect_used)]

use std::fs;
use std::path::Path;
use std::process::Command;

fn summary(dir: &Path, lang: &str) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_scandisk-cli"))
        .arg(dir)
        .args([
            "--lang",
            lang,
            "--pattern",
            "*.log",
            "--depth",
            "0",
            "--top",
            "5",
        ])
        .output()
        .expect("lancement");
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).expect("UTF-8")
}

#[test]
fn a_single_match_of_the_pattern_is_singular() {
    let dir = std::env::temp_dir().join(format!("scandisk-cli-pluriels-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("création");
    fs::write(dir.join("a.log"), b"journal").expect("écriture");
    fs::write(dir.join("b.txt"), b"texte").expect("écriture");
    let fr = summary(&dir, "fr");
    assert!(
        fr.contains("\n1 fichier correspond au filtre, pour "),
        "{fr}"
    );
    let en = summary(&dir, "en");
    assert!(en.contains("\n1 file matches the filter, for "), "{en}");
    fs::write(dir.join("c.log"), b"journal").expect("écriture");
    let fr = summary(&dir, "fr");
    assert!(
        fr.contains("\n2 fichiers correspondent au filtre, pour "),
        "{fr}"
    );
    let en = summary(&dir, "en");
    assert!(en.contains("\n2 files match the filter, for "), "{en}");
    let _ = fs::remove_dir_all(&dir);
}
