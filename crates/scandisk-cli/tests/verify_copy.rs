//! Codes de sortie de `scandisk-cli --verify-copy` : 0 copie complète, 2 copie
//! incomplète, 1 erreur (copie introuvable).
#![allow(clippy::expect_used)]

use std::fs;
use std::path::Path;
use std::process::Command;

fn verify(source: &Path, copy: &Path) -> Option<i32> {
    Command::new(env!("CARGO_BIN_EXE_scandisk-cli"))
        .arg(source)
        .arg("--verify-copy")
        .arg(copy)
        .args(["-q", "--depth", "0", "--top", "0"])
        .output()
        .expect("lancement")
        .status
        .code()
}

#[test]
fn exit_code_tells_whether_the_copy_is_complete() {
    let base = std::env::temp_dir().join(format!("scandisk-cli-verify-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let (src, dst) = (base.join("source"), base.join("copie"));
    for dir in [&src, &dst] {
        fs::create_dir_all(dir).expect("création");
        fs::write(dir.join("a.txt"), b"a").expect("écriture");
    }
    assert_eq!(verify(&src, &dst), Some(0), "copie complète");
    fs::write(src.join("b.txt"), b"b").expect("écriture");
    assert_eq!(verify(&src, &dst), Some(2), "copie incomplète");
    assert_eq!(
        verify(&src, &base.join("absente")),
        Some(1),
        "copie introuvable"
    );
    let _ = fs::remove_dir_all(&base);
}
