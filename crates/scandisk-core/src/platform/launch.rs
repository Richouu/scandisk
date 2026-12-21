//! Lancement d'un désinstalleur sous Windows, pour [`crate::uninstall`].
#![allow(unsafe_code)]

use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::ptr;

use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_CANCELLED, ERROR_MORE_DATA, ERROR_SUCCESS, ERROR_UNKNOWN_PRODUCT,
    GENERIC_READ, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, CreateFileW, FILE_ATTRIBUTE_DIRECTORY,
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_LIST_DIRECTORY, FILE_SHARE_READ, FILE_SHARE_WRITE, GetFileInformationByHandle,
    GetFinalPathNameByHandleW, OPEN_EXISTING,
};
use windows_sys::Win32::System::ApplicationInstallationAndServicing::{
    INSTALLPROPERTY_INSTALLEDPRODUCTNAME, INSTALLPROPERTY_PRODUCTSTATE, MSIINSTALLCONTEXT,
    MSIINSTALLCONTEXT_MACHINE, MSIINSTALLCONTEXT_USERMANAGED, MSIINSTALLCONTEXT_USERUNMANAGED,
    MsiGetProductInfoExW,
};
use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows_sys::Win32::System::Threading::{CreateProcessW, PROCESS_INFORMATION, STARTUPINFOW};
use windows_sys::Win32::UI::Shell::{
    SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
    ShellExecuteExW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows_sys::core::PCWSTR;

use super::{FileId, elevation, final_local_path, resolve_local, to_wide, uninstall_entry};
use crate::programs::{EntryId, EntryState};
use crate::uninstall::{Guarded, MsiContext, MsiState, Outcome, Refusal, System};

/// État d'un produit installé, et pas seulement annoncé (`INSTALLSTATE_DEFAULT`).
const STATE_INSTALLED: &str = "5";

/// Windows.
pub struct NativeSystem;

/// Poignée de fichier, de dossier ou de processus, fermée à la fin.
struct Held(HANDLE);

// SAFETY: une poignée du noyau peut être utilisée et fermée depuis n'importe quel thread.
unsafe impl Send for Held {}

impl Drop for Held {
    fn drop(&mut self) {
        // SAFETY: poignée valide, fermée une seule fois.
        unsafe { CloseHandle(self.0) };
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

impl Held {
    /// Ouvre `path` lui-même (un lien n'est pas suivi), sans jamais partager la suppression :
    /// il ne peut plus être ni supprimé ni renommé.
    fn open(path: &Path, access: u32, share: u32) -> Option<Held> {
        let path = to_wide(path);
        // SAFETY: `path` est terminé par NUL ; ni attributs de sécurité ni modèle.
        let handle = unsafe {
            CreateFileW(
                path.as_ptr(),
                access,
                share,
                ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
                ptr::null_mut(),
            )
        };
        (handle != INVALID_HANDLE_VALUE && !handle.is_null()).then_some(Held(handle))
    }

    /// Informations sur un vrai dossier (`dir`) ou un vrai fichier, pas un point d'analyse.
    fn plain(&self, dir: bool) -> Option<BY_HANDLE_FILE_INFORMATION> {
        // SAFETY: structure de nombres, valable à zéro.
        let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: poignée valide ; `info` est une sortie locale.
        let read = unsafe { GetFileInformationByHandle(self.0, &mut info) } != 0;
        let plain = info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT == 0
            && (info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0) == dir;
        (read && plain).then_some(info)
    }

    /// Chemin actuel de l'élément ouvert, sans préfixe `\\?\`.
    fn final_path(&self) -> Option<PathBuf> {
        let mut buffer = vec![0u16; 1024];
        loop {
            let size = u32::try_from(buffer.len()).ok()?;
            // SAFETY: poignée valide ; `buffer` est un tampon de `size` unités.
            let len = unsafe { GetFinalPathNameByHandleW(self.0, buffer.as_mut_ptr(), size, 0) };
            let len = usize::try_from(len).ok().filter(|&len| len > 0)?;
            if len < buffer.len() {
                let path = std::ffi::OsString::from_wide(&buffer[..len]);
                let text = path.to_str()?;
                return Some(PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(text)));
            }
            buffer = vec![0; len + 1];
        }
    }
}

/// Ouvre l'exécutable et tous ses dossiers parents, et les garde ouverts : ni réécriture, ni
/// remplacement, ni renommage tant que le résultat existe.
fn guard(path: &Path) -> Result<Guarded, Refusal> {
    let real = resolve_local(path).map_err(|error| match error.kind() {
        std::io::ErrorKind::NotFound => Refusal::Missing,
        _ => Refusal::Unsupported,
    })?;
    let mut parents: Vec<&Path> = real.ancestors().skip(1).collect();
    // La racine du lecteur ne se renomme pas.
    parents.pop();
    let mut hold = Vec::new();
    for dir in parents.into_iter().rev() {
        let held = Held::open(dir, FILE_LIST_DIRECTORY, FILE_SHARE_READ | FILE_SHARE_WRITE)
            .filter(|held| held.plain(true).is_some())
            .ok_or(Refusal::Unsupported)?;
        hold.push(held);
    }
    let file = Held::open(&real, GENERIC_READ, FILE_SHARE_READ).ok_or(Refusal::Unsupported)?;
    let info = file.plain(false).ok_or(Refusal::Unsupported)?;
    // Tout est tenu : le chemin ne peut plus mener ailleurs.
    if file.final_path().as_deref() != Some(real.as_path()) {
        return Err(Refusal::Unsupported);
    }
    hold.push(file);
    Ok(Guarded {
        path: real,
        id: FileId {
            volume: u64::from(info.dwVolumeSerialNumber),
            index: (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
        },
        hold: Box::new(hold),
    })
}

/// Dossier système (`C:\Windows\System32`).
fn system_directory() -> Option<PathBuf> {
    let mut buffer = [0u16; 512];
    // SAFETY: tampon de 512 unités, longueur passée exactement.
    let len = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), 512) };
    let len = usize::try_from(len)
        .ok()
        .filter(|&len| len > 0 && len < buffer.len())?;
    String::from_utf16(&buffer[..len]).ok().map(PathBuf::from)
}

/// Propriété d'un produit MSI pour l'ordinateur ou le compte courant.
fn msi_property(
    product: &str,
    context: MSIINSTALLCONTEXT,
    property: PCWSTR,
) -> Result<String, u32> {
    let product = wide(product);
    let mut value = vec![0u16; 256];
    loop {
        let mut len = u32::try_from(value.len()).unwrap_or(0);
        // SAFETY: `product` et `property` sont terminés par NUL ; SID nul : ordinateur ou
        // compte courant ; `value` est un tampon de `len` unités.
        let status = unsafe {
            MsiGetProductInfoExW(
                product.as_ptr(),
                ptr::null(),
                context,
                property,
                value.as_mut_ptr(),
                &mut len,
            )
        };
        let len = len as usize;
        match status {
            ERROR_SUCCESS => {
                let text = value.get(..len).unwrap_or_default();
                return Ok(String::from_utf16_lossy(text));
            }
            // `len` compte alors le texte sans le NUL.
            ERROR_MORE_DATA if len >= value.len() => value = vec![0; len + 1],
            error => return Err(error),
        }
    }
}

impl System for NativeSystem {
    fn elevated(&self) -> bool {
        elevation().unwrap_or(true)
    }

    fn entry(&self, id: &EntryId) -> EntryState {
        uninstall_entry(id)
    }

    fn msi(&self, product: &str, context: MsiContext) -> MsiState {
        let context = match context {
            MsiContext::Machine => MSIINSTALLCONTEXT_MACHINE,
            MsiContext::UserManaged => MSIINSTALLCONTEXT_USERMANAGED,
            MsiContext::UserUnmanaged => MSIINSTALLCONTEXT_USERUNMANAGED,
        };
        match msi_property(product, context, INSTALLPROPERTY_PRODUCTSTATE) {
            Ok(state) if state == STATE_INSTALLED => {
                msi_property(product, context, INSTALLPROPERTY_INSTALLEDPRODUCTNAME)
                    .map_or(MsiState::Unreadable, MsiState::Installed)
            }
            Ok(_) | Err(ERROR_UNKNOWN_PRODUCT) => MsiState::NotInstalled,
            Err(_) => MsiState::Unreadable,
        }
    }

    fn msiexec(&self) -> Option<PathBuf> {
        let path = system_directory()?.join("msiexec.exe");
        final_local_path(&path).map(|_| path)
    }

    fn guard(&self, path: &Path) -> Result<Guarded, Refusal> {
        guard(path)
    }

    fn run_msi(&self, msiexec: &Path, product: &str) -> Outcome {
        let Some(directory) = system_directory() else {
            return Outcome::Failed(String::new());
        };
        let application = wide(&msiexec.to_string_lossy());
        let mut command = wide(&format!("\"{}\" /x {product}", msiexec.display()));
        let directory = wide(&directory.to_string_lossy());
        let startup = STARTUPINFOW {
            cb: u32::try_from(std::mem::size_of::<STARTUPINFOW>()).unwrap_or(0),
            ..STARTUPINFOW::default()
        };
        let mut process = PROCESS_INFORMATION::default();
        // SAFETY: textes terminés par NUL, vivants pendant l'appel ; `command` est modifiable,
        // comme l'exige l'API ; aucune poignée héritée ; `process` est une sortie locale.
        let started = unsafe {
            CreateProcessW(
                application.as_ptr(),
                command.as_mut_ptr(),
                ptr::null(),
                ptr::null(),
                0,
                0,
                ptr::null(),
                directory.as_ptr(),
                &startup,
                &mut process,
            )
        };
        if started == 0 {
            return Outcome::Failed(std::io::Error::last_os_error().to_string());
        }
        drop((Held(process.hThread), Held(process.hProcess)));
        Outcome::Started
    }

    fn run_exe(&self, file: &Guarded, argument: Option<&str>) -> Outcome {
        let Some(directory) = system_directory() else {
            return Outcome::Failed(String::new());
        };
        let path = wide(&file.path.to_string_lossy());
        let argument = argument.map(wide);
        let directory = wide(&directory.to_string_lossy());
        // SAFETY: appel sans adresse ; équilibré plus bas s'il réussit.
        let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
        let mut info = SHELLEXECUTEINFOW {
            cbSize: u32::try_from(std::mem::size_of::<SHELLEXECUTEINFOW>()).unwrap_or(0),
            fMask: SEE_MASK_NOASYNC | SEE_MASK_NOCLOSEPROCESS | SEE_MASK_FLAG_NO_UI,
            lpFile: path.as_ptr(),
            lpParameters: argument.as_ref().map_or(ptr::null(), |a| a.as_ptr()),
            lpDirectory: directory.as_ptr(),
            nShow: SW_SHOWNORMAL,
            ..SHELLEXECUTEINFOW::default()
        };
        // SAFETY: `info` a la taille annoncée ; ses textes sont terminés par NUL et vivent
        // jusqu'à la fin de l'appel. L'erreur est lue aussitôt, sur le même thread.
        let (started, error) = unsafe { (ShellExecuteExW(&mut info) != 0, GetLastError()) };
        let process = (!info.hProcess.is_null()).then(|| Held(info.hProcess));
        if com {
            // SAFETY: équilibre `CoInitializeEx`, sur le même thread.
            unsafe { CoUninitialize() };
        }
        match (started, process) {
            (true, Some(_)) => Outcome::Started,
            (true, None) => Outcome::Unconfirmed,
            (false, _) if error == ERROR_CANCELLED => Outcome::Cancelled,
            (false, _) => {
                Outcome::Failed(std::io::Error::from_raw_os_error(error as i32).to_string())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// Dossier d'essai `base\App\outil.exe`, sous son chemin final.
    fn sample(name: &str) -> (PathBuf, PathBuf) {
        let base = std::env::temp_dir().join(format!("scandisk-{name}-{}", std::process::id()));
        fs::create_dir_all(base.join("App")).unwrap();
        fs::write(base.join(r"App\outil.exe"), b"MZ essai").unwrap();
        let base = final_local_path(&base).unwrap();
        let exe = base.join(r"App\outil.exe");
        (base, exe)
    }

    #[test]
    fn a_guarded_executable_cannot_be_changed_replaced_or_moved() {
        let (base, exe) = sample("garde");
        let guarded = guard(&exe).ok().unwrap();
        assert_eq!(guarded.path, exe);
        let results = [
            ("réécriture", fs::write(&exe, b"autre").is_err()),
            ("suppression", fs::remove_file(&exe).is_err()),
            (
                "renommage",
                fs::rename(&exe, base.join(r"App\ancien.exe")).is_err(),
            ),
            (
                "dossier renommé",
                fs::rename(base.join("App"), base.join("Autre")).is_err(),
            ),
            (
                "dossier parent renommé",
                fs::rename(&base, base.with_extension("autre")).is_err(),
            ),
        ];
        let again = guard(&exe).map(|again| again.id);
        let readable = fs::read(&exe).is_ok_and(|data| data == b"MZ essai");
        drop(guarded);
        let freed = fs::rename(base.join("App"), base.join("Autre")).is_ok();
        let removed = fs::remove_dir_all(&base).is_ok();
        for (what, refused) in results {
            assert!(refused, "{what}");
        }
        assert!(
            again.is_ok(),
            "la même cible peut être contrôlée de nouveau"
        );
        assert!(readable && freed && removed);
    }

    #[test]
    fn missing_and_unsuitable_targets_are_refused() {
        let (base, exe) = sample("cibles");
        let missing = guard(&base.join(r"App\absent.exe")).err();
        let folder = guard(&base.join("App")).err();
        let writer = fs::File::options().write(true).open(&exe).unwrap();
        let being_written = guard(&exe).err();
        drop(writer);
        fs::remove_dir_all(&base).unwrap();
        assert_eq!(missing, Some(Refusal::Missing));
        assert_eq!(folder, Some(Refusal::Unsupported));
        assert_eq!(being_written, Some(Refusal::Unsupported));
        let share = guard(Path::new(r"\\localhost\C$\Windows\explorer.exe")).err();
        assert_eq!(share, Some(Refusal::Unsupported));
    }

    #[test]
    fn an_unknown_product_is_not_installed() {
        let product = "{00000000-1111-2222-3333-444455556666}";
        for context in [
            MsiContext::Machine,
            MsiContext::UserManaged,
            MsiContext::UserUnmanaged,
        ] {
            assert_eq!(
                NativeSystem.msi(product, context),
                MsiState::NotInstalled,
                "{context:?}"
            );
        }
        assert!(NativeSystem.msiexec().is_some());
    }
}
