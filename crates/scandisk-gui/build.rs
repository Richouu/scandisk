//! Sous Windows : embarque l'icône et le manifeste dans `scandisk.exe`.
//!
//! L'icône `.ico` est générée à partir de `src/icon.rs` (formats 16 à 256 px en BMP
//! 32 bits), puis compilée avec le manifeste par `windres` (cible GNU, fournie par
//! MinGW) ou `rc.exe` (cible MSVC). Sans compilateur de ressources, l'exécutable est
//! produit quand même, sans icône, avec un avertissement.

#[path = "src/icon.rs"]
mod icon;

use std::env;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::process::Command;

const ICON_SIZES: [u32; 5] = [16, 24, 32, 48, 256];

/// Manifeste Windows. `highestAvailable` : un administrateur reçoit l'invite du contrôle de
/// compte au lancement (lecture directe de la MFT, 10 à 20 fois plus rapide) ; un compte
/// standard lance ScanDisk sans droits particuliers (parcours classique). Rien n'est exigé.
const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" name="ScanDisk" version="@VERSION@.0" processorArchitecture="*"/>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security><requestedPrivileges>
      <requestedExecutionLevel level="highestAvailable" uiAccess="false"/>
    </requestedPrivileges></security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
      <longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
      <activeCodePage xmlns="http://schemas.microsoft.com/SMI/2019/WindowsSettings">UTF-8</activeCodePage>
    </windowsSettings>
  </application>
  <dependency><dependentAssembly>
    <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0"
      processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
  </dependentAssembly></dependency>
</assembly>
"#;

/// Ressource VERSIONINFO (texte ASCII : windres et rc.exe lisent sans souci).
fn version_info(version: &str) -> String {
    let mut numbers: Vec<u16> = version
        .split('.')
        .map(|part| part.parse().unwrap_or(0))
        .collect();
    numbers.resize(4, 0);
    let commas = numbers
        .iter()
        .map(u16::to_string)
        .collect::<Vec<_>>()
        .join(",");
    format!(
        r#"1 VERSIONINFO
FILEVERSION {commas}
PRODUCTVERSION {commas}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040C04B0"
    BEGIN
      VALUE "CompanyName", "ScanDisk"
      VALUE "FileDescription", "ScanDisk - analyse de l'occupation disque"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "scandisk"
      VALUE "LegalCopyright", "GPL-3.0-or-later"
      VALUE "OriginalFilename", "scandisk.exe"
      VALUE "ProductName", "ScanDisk"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x40C, 1200
  END
END
"#
    )
}

fn main() {
    println!("cargo:rerun-if-changed=src/icon.rs");
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    if let Err(err) = embed_resources() {
        println!("cargo:warning=ressources Windows non embarquées (icône, manifeste) : {err}");
    }
}

fn embed_resources() -> io::Result<()> {
    let out = PathBuf::from(env::var("OUT_DIR").map_err(io::Error::other)?);
    fs::write(out.join("scandisk.ico"), ico())?;
    // Version de Cargo.toml : manifeste et informations de version (Propriétés › Détails).
    let version = env::var("CARGO_PKG_VERSION").map_err(io::Error::other)?;
    fs::write(
        out.join("scandisk.manifest"),
        MANIFEST.replace("@VERSION@", &version),
    )?;
    let rc = out.join("scandisk.rc");
    fs::write(
        &rc,
        format!(
            "1 ICON \"scandisk.ico\"\n1 24 \"scandisk.manifest\"\n{}",
            version_info(&version)
        ),
    )?;
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let res = out.join("scandisk.res");
        run(Command::new("rc.exe")
            .current_dir(&out)
            .arg("/nologo")
            .arg("/fo")
            .arg(&res)
            .arg(&rc))?;
        println!("cargo:rustc-link-arg-bins={}", res.display());
    } else {
        let obj = out.join("scandisk-res.o");
        let windres = find_windres().ok_or_else(|| io::Error::other("windres introuvable"))?;
        run(Command::new(windres)
            .current_dir(&out)
            .args(["-O", "coff", "-i"])
            .arg(&rc)
            .arg("-o")
            .arg(&obj))?;
        println!("cargo:rustc-link-arg-bins={}", obj.display());
    }
    Ok(())
}

fn find_windres() -> Option<String> {
    let arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    [format!("{arch}-w64-mingw32-windres"), "windres".to_string()]
        .into_iter()
        .find(|cmd| {
            Command::new(cmd)
                .arg("--version")
                .output()
                .is_ok_and(|o| o.status.success())
        })
}

fn run(cmd: &mut Command) -> io::Result<()> {
    let status = cmd.status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("{cmd:?} : {status}")))
    }
}

/// Fichier ICO contenant chaque taille au format BMP 32 bits (BGRA, de bas en haut,
/// suivi du masque AND), lisible par toutes les versions de Windows.
fn ico() -> Vec<u8> {
    let images: Vec<Vec<u8>> = ICON_SIZES.iter().map(|&s| bmp_entry(s)).collect();
    let mut out = Vec::new();
    out.extend_from_slice(&[0, 0, 1, 0]);
    out.extend_from_slice(&(ICON_SIZES.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * ICON_SIZES.len() as u32;
    for (&size, image) in ICON_SIZES.iter().zip(&images) {
        let dim = if size >= 256 { 0 } else { size as u8 };
        out.extend_from_slice(&[dim, dim, 0, 0]);
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&(image.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += image.len() as u32;
    }
    for image in images {
        out.extend_from_slice(&image);
    }
    out
}

fn bmp_entry(size: u32) -> Vec<u8> {
    let rgba = icon::rgba(size);
    let mask_row = (size.div_ceil(32) * 4) as usize;
    let mut out = Vec::new();
    // BITMAPINFOHEADER : la hauteur compte l'image et son masque.
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(size as i32).to_le_bytes());
    out.extend_from_slice(&((size * 2) as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&[0u8; 24]);
    for y in (0..size).rev() {
        for x in 0..size {
            let i = ((y * size + x) * 4) as usize;
            out.extend_from_slice(&[rgba[i + 2], rgba[i + 1], rgba[i], rgba[i + 3]]);
        }
    }
    out.extend(std::iter::repeat_n(0u8, mask_row * size as usize));
    out
}
