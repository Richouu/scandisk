//! Lecture des entrées de désinstallation du registre de Windows. Aucune écriture.
#![allow(unsafe_code)]

use std::ptr;

use windows_sys::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS,
    ERROR_UNSUPPORTED_TYPE,
};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY,
    RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW,
};

use crate::programs::{EntryId, EntryState, RawEntry, RawList, Source};

const UNINSTALL: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";

/// Longueur maximale d'une valeur lue, en unités UTF-16.
const MAX_VALUE: usize = 32 * 1024;

/// Clé ouverte, fermée à la fin.
struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: poignée ouverte par `Key::open`, fermée une seule fois.
        unsafe { RegCloseKey(self.0) };
    }
}

/// Lecture impossible, pour une autre raison que l'absence.
struct Unreadable;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

impl Key {
    /// Ouvre une clé en lecture, dans la vue `view`. `Ok(None)` si elle n'existe pas.
    fn open(parent: HKEY, path: &str, view: u32) -> Result<Option<Key>, Unreadable> {
        let path = wide(path);
        let mut key: HKEY = ptr::null_mut();
        // SAFETY: `path` est terminé par NUL ; `key` reçoit la poignée en cas de succès.
        match unsafe { RegOpenKeyExW(parent, path.as_ptr(), 0, KEY_READ | view, &mut key) } {
            ERROR_SUCCESS => Ok(Some(Key(key))),
            ERROR_FILE_NOT_FOUND => Ok(None),
            _ => Err(Unreadable),
        }
    }

    /// Nom de la sous-clé `index`, `None` après la dernière.
    fn subkey(&self, index: u32) -> Result<Option<String>, Unreadable> {
        // Un nom de clé compte au plus 255 caractères.
        let mut name = [0u16; 256];
        let mut len = 256u32;
        // SAFETY: `name` est un tampon de `len` unités ; `len` reçoit la longueur écrite.
        let status = unsafe {
            RegEnumKeyExW(
                self.0,
                index,
                name.as_mut_ptr(),
                &mut len,
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
            )
        };
        match status {
            ERROR_SUCCESS => name
                .get(..len as usize)
                .and_then(|name| String::from_utf16(name).ok())
                .map(Some)
                .ok_or(Unreadable),
            ERROR_NO_MORE_ITEMS => Ok(None),
            _ => Err(Unreadable),
        }
    }

    /// Texte de la valeur `name`, variables d'environnement développées (`REG_EXPAND_SZ`).
    /// `Ok(None)` si elle est absente ou d'un autre type.
    fn text(&self, name: &str) -> Result<Option<String>, Unreadable> {
        let name = wide(name);
        let mut data = vec![0u16; 512];
        loop {
            let mut bytes = u32::try_from(data.len() * 2).map_err(|_| Unreadable)?;
            // SAFETY: `name` est terminé par NUL ; `data` est un tampon de `bytes` octets.
            // RRF_RT_REG_SZ accepte aussi REG_EXPAND_SZ, dont le texte est développé.
            let status = unsafe {
                RegGetValueW(
                    self.0,
                    ptr::null(),
                    name.as_ptr(),
                    RRF_RT_REG_SZ,
                    ptr::null_mut(),
                    data.as_mut_ptr().cast(),
                    &mut bytes,
                )
            };
            match status {
                ERROR_SUCCESS => {
                    let end = data.iter().position(|&c| c == 0).unwrap_or(data.len());
                    return Ok(Some(String::from_utf16_lossy(&data[..end])));
                }
                ERROR_FILE_NOT_FOUND | ERROR_UNSUPPORTED_TYPE => return Ok(None),
                ERROR_MORE_DATA if data.len() < MAX_VALUE => data = vec![0; data.len() * 2],
                _ => return Err(Unreadable),
            }
        }
    }

    /// Nombre de la valeur `name`. `Ok(None)` si elle est absente ou d'un autre type.
    fn number(&self, name: &str) -> Result<Option<u32>, Unreadable> {
        let name = wide(name);
        let mut data = 0u32;
        let mut bytes = 4u32;
        // SAFETY: `name` est terminé par NUL ; `data` reçoit au plus 4 octets, type imposé.
        let status = unsafe {
            RegGetValueW(
                self.0,
                ptr::null(),
                name.as_ptr(),
                RRF_RT_REG_DWORD,
                ptr::null_mut(),
                (&raw mut data).cast(),
                &mut bytes,
            )
        };
        match status {
            ERROR_SUCCESS => Ok(Some(data)),
            ERROR_FILE_NOT_FOUND | ERROR_UNSUPPORTED_TYPE => Ok(None),
            _ => Err(Unreadable),
        }
    }

    fn entry(&self) -> Result<RawEntry, Unreadable> {
        Ok(RawEntry {
            display_name: self.text("DisplayName")?,
            display_version: self.text("DisplayVersion")?,
            publisher: self.text("Publisher")?,
            install_date: self.text("InstallDate")?,
            install_location: self.text("InstallLocation")?,
            estimated_size: self.number("EstimatedSize")?,
            uninstall_string: self.text("UninstallString")?,
            parent_key_name: self.text("ParentKeyName")?,
            release_type: self.text("ReleaseType")?,
            windows_installer: self.number("WindowsInstaller")?,
            system_component: self.number("SystemComponent")?,
            no_remove: self.number("NoRemove")?,
        })
    }
}

/// Ajoute à `list` les entrées de `path`. Une clé absente ne compte pas comme illisible.
fn read_source(list: &mut RawList, source: Source, root: HKEY, path: &str, view: u32) {
    let key = match Key::open(root, path, view) {
        Ok(Some(key)) => key,
        Ok(None) => return,
        Err(Unreadable) => {
            list.incomplete = true;
            return;
        }
    };
    for index in 0.. {
        let name = match key.subkey(index) {
            Ok(Some(name)) => name,
            Ok(None) => return,
            Err(Unreadable) => {
                list.incomplete = true;
                return;
            }
        };
        let entry = match Key::open(key.0, &name, view) {
            // Retirée depuis l'énumération.
            Ok(None) => continue,
            Ok(Some(entry)) => entry.entry(),
            Err(Unreadable) => Err(Unreadable),
        };
        match entry {
            Ok(entry) => list.entries.push((EntryId { source, key: name }, entry)),
            Err(Unreadable) => list.incomplete = true,
        }
    }
}

/// Ruche et vue du registre d'une source.
fn place(source: Source) -> (HKEY, u32) {
    match source {
        Source::Machine64 => (HKEY_LOCAL_MACHINE, KEY_WOW64_64KEY),
        Source::Machine32 => (HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY),
        Source::User => (HKEY_CURRENT_USER, 0),
    }
}

/// Entrées de désinstallation de l'ordinateur (vues 64 et 32 bits du registre) et du compte
/// courant, sans tri ni filtre.
pub fn uninstall_entries() -> RawList {
    let mut list = RawList {
        other_account: super::other_account(),
        ..RawList::default()
    };
    for source in [Source::Machine64, Source::Machine32, Source::User] {
        let (root, view) = place(source);
        read_source(&mut list, source, root, UNINSTALL, view);
    }
    list
}

/// Relit une entrée.
pub fn uninstall_entry(id: &EntryId) -> EntryState {
    let (root, view) = place(id.source);
    entry_state(root, &format!(r"{UNINSTALL}\{}", id.key), view)
}

fn entry_state(root: HKEY, path: &str, view: u32) -> EntryState {
    let entry = Key::open(root, path, view).and_then(|key| key.map(|k| k.entry()).transpose());
    match entry {
        Ok(Some(entry)) => EntryState::Present(Box::new(entry)),
        Ok(None) => EntryState::Absent,
        Err(Unreadable) => EntryState::Unreadable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::System::Registry::{
        REG_DWORD, REG_EXPAND_SZ, REG_SZ, RegDeleteTreeW, RegSetKeyValueW,
    };

    /// Clé d'essai du compte, retirée à la fin du test.
    struct TestKey(String);

    impl TestKey {
        fn set(&self, entry: &str, name: &str, kind: u32, data: &[u8]) {
            let (path, name) = (wide(&format!(r"{}\{entry}", self.0)), wide(name));
            // SAFETY: textes terminés par NUL ; `data` et sa longueur exacte.
            let status = unsafe {
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    path.as_ptr(),
                    name.as_ptr(),
                    kind,
                    data.as_ptr().cast(),
                    u32::try_from(data.len()).unwrap(),
                )
            };
            assert_eq!(status, ERROR_SUCCESS, "écriture de la clé d'essai");
        }

        fn text(&self, entry: &str, name: &str, kind: u32, text: &str) {
            let data: Vec<u8> = wide(text).iter().flat_map(|c| c.to_le_bytes()).collect();
            self.set(entry, name, kind, &data);
        }
    }

    impl Drop for TestKey {
        fn drop(&mut self) {
            let path = wide(&self.0);
            // SAFETY: `path` est terminé par NUL et ne désigne que la clé d'essai.
            unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, path.as_ptr()) };
        }
    }

    #[test]
    fn entries_are_read_with_their_types_and_variables() {
        let key = TestKey(format!(r"Software\ScanDisk-essai-{}", std::process::id()));
        let long = "é".repeat(3000);
        key.text("App", "DisplayName", REG_SZ, "Outil d'été");
        key.text("App", "Publisher", REG_SZ, &long);
        key.text(
            "App",
            "InstallLocation",
            REG_EXPAND_SZ,
            r"%SystemRoot%\Outil",
        );
        key.set("App", "EstimatedSize", REG_DWORD, &2048u32.to_le_bytes());
        key.set("App", "DisplayVersion", REG_DWORD, &1u32.to_le_bytes());
        key.text("Vide", "Comments", REG_SZ, "sans nom");

        let mut list = RawList::default();
        read_source(&mut list, Source::User, HKEY_CURRENT_USER, &key.0, 0);
        assert!(!list.incomplete);
        assert_eq!(list.entries.len(), 2);
        let (id, app) = list
            .entries
            .iter()
            .find(|(id, _)| id.key == "App")
            .cloned()
            .unwrap();
        assert_eq!(id.source, Source::User);
        assert_eq!(app.display_name.as_deref(), Some("Outil d'été"));
        assert_eq!(app.publisher.as_deref(), Some(long.as_str()));
        assert_eq!(app.estimated_size, Some(2048));
        assert_eq!(app.display_version, None, "nombre à la place d'un texte");
        assert_eq!(app.uninstall_string, None);
        let location = app.install_location.as_deref().unwrap();
        assert!(
            location.ends_with(r"\Outil") && !location.contains('%'),
            "{location}"
        );

        let missing = format!(r"{}\Absente", key.0);
        read_source(&mut list, Source::User, HKEY_CURRENT_USER, &missing, 0);
        assert!(!list.incomplete, "une clé absente n'est pas illisible");

        let state = |path: &str| entry_state(HKEY_CURRENT_USER, path, 0);
        assert_eq!(
            state(&format!(r"{}\App", key.0)),
            EntryState::Present(Box::new(app))
        );
        assert_eq!(state(&missing), EntryState::Absent);
    }

    #[test]
    fn the_real_list_is_readable() {
        assert!(!uninstall_entries().incomplete);
    }
}
