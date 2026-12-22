//! Lancement d'un désinstalleur sous Windows, pour [`crate::uninstall`].
#![allow(unsafe_code)]

use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::ptr;

use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_CANCELLED, ERROR_MORE_DATA, ERROR_SUCCESS, ERROR_UNKNOWN_PRODUCT,
    GENERIC_READ, GetLastError, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
};
use windows_sys::Win32::Security::{TOKEN_DUPLICATE, TOKEN_QUERY};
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
use windows_sys::Win32::System::Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock};
use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows_sys::Win32::System::Threading::{
    CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DeleteProcThreadAttributeList,
    EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess, INFINITE, InitializeProcThreadAttributeList,
    LPPROC_THREAD_ATTRIBUTE_LIST, OpenProcessToken, PROC_THREAD_ATTRIBUTE_PARENT_PROCESS,
    PROCESS_CREATE_PROCESS, PROCESS_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, ResumeThread,
    STARTUPINFOEXW, STARTUPINFOW, TerminateProcess, UpdateProcThreadAttribute, WaitForSingleObject,
};
use windows_sys::Win32::UI::Shell::{
    SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
    ShellExecuteExW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, SW_SHOWNORMAL};
use windows_sys::core::PCWSTR;

use super::windows::{
    OwnedHandle, SessionShell, account_of, elevation, resolve_local, session_shell, shell_process,
};
use super::{FileId, final_local_path, to_wide, uninstall_entry};
use crate::programs::{EntryId, EntryState};
use crate::uninstall::{Guarded, MsiContext, MsiState, Outcome, Refusal, Rights, System};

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
        (handle != INVALID_HANDLE_VALUE && !handle.is_null()).then(|| Held(handle))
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

/// Chemin complet d'un programme de Windows. Lancé par son seul nom, il serait d'abord cherché à
/// côté de ScanDisk, où une copie portable peut voisiner avec un homonyme.
pub fn windows_program(name: &str) -> Option<PathBuf> {
    let system = system_directory()?;
    let path = if name.eq_ignore_ascii_case("explorer.exe") {
        system.parent()?.join(name)
    } else {
        system.join(name)
    };
    path.is_file().then_some(path)
}

/// Ouvre une page web dans le navigateur quand ScanDisk a plus de droits que la session : le
/// navigateur reçoit ceux de l'Explorateur, contrôlés, jamais ceux d'administrateur. Rend la
/// réussite, ou `None` si les droits sont les mêmes : l'appelant ouvre alors la page lui-même.
pub fn open_page_without_elevation(url: &str) -> Option<bool> {
    if elevation() == Some(false)
        || session_shell() == (SessionShell::SameAccount { elevated: true })
    {
        return None;
    }
    let access = PROCESS_CREATE_PROCESS | PROCESS_QUERY_LIMITED_INFORMATION;
    let shell = shell_process(access)
        .ok()
        .filter(|shell| account_of(shell.0) == UNPRIVILEGED_SHELL);
    let (Some(shell), Some(explorer)) = (shell, windows_program("explorer.exe")) else {
        return Some(false);
    };
    if url.contains(|c: char| c == '"' || c.is_whitespace()) {
        return Some(false);
    }
    // explorer.exe rend un code non nul même en cas de succès : seul le lancement compte.
    let opened = run_as_child_of(&shell, &explorer, &format!("\"{url}\""), false);
    Some(matches!(opened, Ok(Some(_))))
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

/// Explorateur dont un relais peut recevoir les droits.
const UNPRIVILEGED_SHELL: SessionShell = SessionShell::SameAccount { elevated: false };

/// COM initialisé sur ce thread, le temps d'un appel.
struct Com(bool);

impl Com {
    fn new() -> Com {
        // SAFETY: appel sans adresse, équilibré par `drop` s'il réussit.
        Com(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: équilibre `CoInitializeEx`, sur le même thread.
            unsafe { CoUninitialize() };
        }
    }
}

/// Variables d'environnement du compte et des droits d'un processus, telles qu'à l'ouverture de
/// session : celles de ScanDisk administrateur ne passent pas à un processus qui ne l'est pas.
struct Environment(*mut core::ffi::c_void);

impl Environment {
    fn of(process: &OwnedHandle) -> std::io::Result<Environment> {
        let mut token: HANDLE = ptr::null_mut();
        let access = TOKEN_QUERY | TOKEN_DUPLICATE;
        // SAFETY: poignée de processus valide ; `token` est une sortie locale, fermée par `Held`.
        if unsafe { OpenProcessToken(process.0, access, &mut token) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
        let token = Held(token);
        let mut block = ptr::null_mut();
        // SAFETY: jeton valide ; `block` est une sortie locale, libérée par `drop`.
        if unsafe { CreateEnvironmentBlock(&mut block, token.0, 0) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(Environment(block))
    }
}

impl Drop for Environment {
    fn drop(&mut self) {
        // SAFETY: bloc rendu par `CreateEnvironmentBlock`, libéré une seule fois.
        unsafe { DestroyEnvironmentBlock(self.0) };
    }
}

/// L'exécutable de ScanDisk, tenu : c'est lui, à son chemin final, que lance le relais. `None`
/// s'il ne peut pas l'être (clé USB, partage) : il n'y a alors pas de relais.
fn relay_exe() -> Option<Guarded> {
    guard(&std::env::current_exe().ok()?).ok()
}

/// `parent` et `child` sont tous deux, de façon certaine, du compte de ScanDisk et avec
/// l'élévation voulue. Un compte illisible n'est égal à rien, pas même à un autre illisible.
fn both_are(parent: SessionShell, child: SessionShell, elevated: bool) -> bool {
    let wanted = SessionShell::SameAccount { elevated };
    parent == wanted && child == wanted
}

/// Exécute `exe` avec les droits du processus `parent` et attend sa fin : son code de sortie, ou
/// `None` si l'un des deux n'est pas du compte de ScanDisk avec l'élévation `elevated` (`exe` est
/// alors arrêté avant d'avoir démarré).
fn run_as_child_of(
    parent: &OwnedHandle,
    exe: &Path,
    arguments: &str,
    elevated: bool,
) -> std::io::Result<Option<u32>> {
    let failed = std::io::Error::last_os_error;
    let environment = Environment::of(parent)?;
    let directory = system_directory().ok_or(std::io::ErrorKind::NotFound)?;
    let exe = exe.to_str().ok_or(std::io::ErrorKind::InvalidInput)?;
    let (application, directory) = (wide(exe), wide(&directory.to_string_lossy()));
    let mut command = wide(&format!("\"{exe}\" {arguments}"));
    let mut size = 0usize;
    // SAFETY: premier appel sans tampon : seule la taille nécessaire est rendue.
    unsafe { InitializeProcThreadAttributeList(ptr::null_mut(), 1, 0, &mut size) };
    // Mots de la taille d'un pointeur : aligné pour la liste d'attributs.
    let mut buffer = vec![0usize; size.div_ceil(std::mem::size_of::<usize>())];
    let attributes: LPPROC_THREAD_ATTRIBUTE_LIST = buffer.as_mut_ptr().cast();
    // SAFETY: tampon local d'au moins `size` octets.
    if unsafe { InitializeProcThreadAttributeList(attributes, 1, 0, &mut size) } == 0 {
        return Err(failed());
    }
    let startup = STARTUPINFOEXW {
        StartupInfo: STARTUPINFOW {
            cb: u32::try_from(std::mem::size_of::<STARTUPINFOEXW>()).unwrap_or(0),
            ..STARTUPINFOW::default()
        },
        lpAttributeList: attributes,
    };
    let mut process = PROCESS_INFORMATION::default();
    // SAFETY: liste initialisée ci-dessus ; l'adresse et la taille sont celles de la poignée
    // `parent.0`, qui vit jusqu'à la libération de la liste. Textes terminés par NUL, vivants
    // pendant l'appel ; aucune poignée héritée ; `process` est une sortie locale.
    let started = unsafe {
        let updated = UpdateProcThreadAttribute(
            attributes,
            0,
            PROC_THREAD_ATTRIBUTE_PARENT_PROCESS as usize,
            (&raw const parent.0).cast(),
            std::mem::size_of::<HANDLE>(),
            ptr::null_mut(),
            ptr::null(),
        ) != 0;
        let created = updated
            && CreateProcessW(
                application.as_ptr(),
                command.as_mut_ptr(),
                ptr::null(),
                ptr::null(),
                0,
                CREATE_SUSPENDED | CREATE_UNICODE_ENVIRONMENT | EXTENDED_STARTUPINFO_PRESENT,
                environment.0,
                directory.as_ptr(),
                &startup.StartupInfo,
                &mut process,
            ) != 0;
        let result = if created { Ok(()) } else { Err(failed()) };
        DeleteProcThreadAttributeList(attributes);
        result
    };
    started?;
    let (thread, child) = (Held(process.hThread), Held(process.hProcess));
    let expected = both_are(account_of(parent.0), account_of(child.0), elevated);
    let mut code = 0u32;
    // SAFETY: poignées valides du processus créé, encore suspendu ; `code` est une sortie locale.
    unsafe {
        if !expected {
            TerminateProcess(child.0, 1);
            return Ok(None);
        }
        // Le désinstalleur, ou la demande de Windows, doit pouvoir passer au premier plan.
        AllowSetForegroundWindow(process.dwProcessId);
        if ResumeThread(thread.0) == u32::MAX {
            let error = failed();
            TerminateProcess(child.0, 1);
            return Err(error);
        }
        if WaitForSingleObject(child.0, INFINITE) != WAIT_OBJECT_0
            || GetExitCodeProcess(child.0, &mut code) == 0
        {
            return Err(failed());
        }
    }
    Ok(Some(code))
}

impl System for NativeSystem {
    fn rights(&self) -> Rights {
        match elevation() {
            Some(false) => Rights::Normal,
            Some(true) if session_shell() == UNPRIVILEGED_SHELL && relay_exe().is_some() => {
                Rights::ElevatedWithShell
            }
            _ => Rights::Elevated,
        }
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
        let com = Com::new();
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
        drop(com);
        match (started, process) {
            (true, Some(_)) => Outcome::Started,
            (true, None) => Outcome::Unconfirmed,
            (false, _) if error == ERROR_CANCELLED => Outcome::Cancelled,
            (false, _) => {
                Outcome::Failed(std::io::Error::from_raw_os_error(error as i32).to_string())
            }
        }
    }

    fn run_relay(&self, arguments: &str) -> Outcome {
        let access = PROCESS_CREATE_PROCESS | PROCESS_QUERY_LIMITED_INFORMATION;
        // La même poignée est contrôlée puis donnée comme parent : l'Explorateur ne peut pas
        // être échangé entre les deux.
        let shell = shell_process(access)
            .ok()
            .filter(|shell| account_of(shell.0) == UNPRIVILEGED_SHELL);
        let (Some(shell), Some(exe)) = (shell, relay_exe()) else {
            return Outcome::Changed;
        };
        // `exe` reste tenu jusqu'à la fin du relais.
        match run_as_child_of(&shell, &exe.path, arguments, false) {
            Ok(Some(code)) => Outcome::from_code(code),
            Ok(None) => Outcome::Changed,
            Err(error) => Outcome::Failed(error.to_string()),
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
    fn a_child_runs_with_the_rights_of_its_parent_and_reports_its_code() {
        use windows_sys::Win32::System::Threading::{GetCurrentProcessId, OpenProcess};
        let access = PROCESS_CREATE_PROCESS | PROCESS_QUERY_LIMITED_INFORMATION;
        // SAFETY: processus courant ; poignée fermée par `OwnedHandle`.
        let own = OwnedHandle(unsafe { OpenProcess(access, 0, GetCurrentProcessId()) });
        assert!(!own.0.is_null());
        let cmd = system_directory().unwrap().join("cmd.exe");
        let elevated = elevation().unwrap();
        let code = run_as_child_of(&own, &cmd, "/d /c exit 42", elevated).unwrap();
        assert_eq!(code, Some(42));
        // Une variable propre à ce processus (posée par cargo) ne passe pas au nouveau.
        let witness = "/d /c if defined CARGO_PKG_NAME (exit 7) else if defined SystemRoot exit 9";
        let code = run_as_child_of(&own, &cmd, witness, elevated).unwrap();
        assert_eq!(code, Some(9));
        // Pas l'élévation voulue : arrêté sans avoir démarré.
        let code = run_as_child_of(&own, &cmd, "/d /c exit 42", !elevated).unwrap();
        assert_eq!(code, None);
        let absent = cmd.with_file_name("absent-scandisk.exe");
        assert!(run_as_child_of(&own, &absent, "", elevated).is_err());
    }

    #[test]
    fn an_environment_that_cannot_be_built_is_an_error() {
        let error = Environment::of(&OwnedHandle(ptr::null_mut()))
            .err()
            .unwrap();
        assert_ne!(error.raw_os_error(), Some(0), "cause de Windows gardée");
    }

    #[test]
    fn an_unreadable_account_matches_nothing() {
        let unreadable = account_of(ptr::null_mut());
        assert_eq!(unreadable, SessionShell::OtherAccount);
        let normal = SessionShell::SameAccount { elevated: false };
        let administrator = SessionShell::SameAccount { elevated: true };
        assert!(both_are(normal, normal, false));
        for (parent, child) in [
            (unreadable, unreadable),
            (normal, unreadable),
            (unreadable, normal),
            (SessionShell::Absent, SessionShell::Absent),
            (normal, administrator),
            (administrator, normal),
            (administrator, administrator),
        ] {
            assert!(!both_are(parent, child, false), "{parent:?} {child:?}");
        }
    }

    #[test]
    fn the_relay_runs_the_held_executable_or_nothing() {
        let own = std::env::current_exe().unwrap();
        // Sur un lecteur amovible ou derrière un point de montage, il n'y a pas de relais.
        let Some(exe) = relay_exe() else {
            assert!(guard(&own).is_err());
            return;
        };
        assert_eq!(final_local_path(&own), Some(exe.path.clone()));
        assert!(fs::File::options().write(true).open(&exe.path).is_err());
    }

    #[test]
    fn windows_programs_never_come_from_the_folder_of_scandisk() {
        let own = std::env::current_exe().unwrap();
        let decoy = own.with_file_name("explorer.exe");
        fs::write(&decoy, b"homonyme").unwrap();
        let found = ["explorer.exe", "cleanmgr.exe", "control.exe", "cmd.exe"]
            .map(|name| (name, windows_program(name)));
        let absent = windows_program("absent-scandisk.exe");
        fs::remove_file(&decoy).unwrap();
        for (name, path) in found {
            // Le Nettoyage de disque manque sur certaines éditions.
            let Some(path) = path else {
                assert_eq!(name, "cleanmgr.exe");
                continue;
            };
            assert!(path.is_absolute(), "{path:?}");
            assert_ne!(path.parent(), own.parent());
        }
        assert_eq!(absent, None);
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
