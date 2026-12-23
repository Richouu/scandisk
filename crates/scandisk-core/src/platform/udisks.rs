//! Santé des disques d'après UDisks2 (bus D-Bus système), sans droits root.
//!
//! UDisks2 relève lui-même le SMART des disques et garde le résultat en mémoire. Ce module ne
//! lit que cette mémoire : les propriétés des objets et `SmartGetAttributes`, qui n'envoient
//! rien au disque. Il n'appelle jamais `SmartUpdate` ni un autotest, qui demandent des droits
//! ou réveillent un disque en veille.

use std::collections::HashMap;
use std::time::Duration;

use zbus::blocking::{Connection, connection};
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

use crate::health::{self, AtaAttribute, DiskHealth, Health, Unavailable};

const SERVICE: &str = "org.freedesktop.UDisks2";
const ROOT: &str = "/org/freedesktop/UDisks2";
const BLOCK: &str = "org.freedesktop.UDisks2.Block";
const DRIVE: &str = "org.freedesktop.UDisks2.Drive";
const ATA: &str = "org.freedesktop.UDisks2.Drive.Ata";
const NVME: &str = "org.freedesktop.UDisks2.NVMe.Controller";
const TIMEOUT: Duration = Duration::from_secs(10);
/// UDisks2 refait ses relevés toutes les dix minutes, sauf sur un disque en veille. Au-delà
/// de ce délai, l'heure du relevé est affichée.
const FRESH: i64 = 30 * 60;

type Properties = HashMap<String, OwnedValue>;
type Objects = HashMap<OwnedObjectPath, HashMap<String, Properties>>;
/// Identifiant, nom, indicateurs, valeur, pire valeur, seuil, valeur lisible, unité, extension.
type RawAttribute = (u8, String, u16, i32, i32, i32, i64, i32, Properties);

/// Disque entier tel que le noyau le décrit dans `/sys/class/block`.
pub struct Disk {
    pub name: String,
    pub model: String,
    pub serial: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Answer {
    /// UDisks2 n'est pas installé, ou le bus système est absent.
    Missing,
    /// UDisks2 ne suit pas la santé de ce disque (USB, disque virtuel, version ancienne).
    NoSmart,
    Read(Health),
}

/// Objets de UDisks2, lus une seule fois pour tous les disques d'un même volume.
pub struct Udisks {
    connection: Connection,
    objects: Objects,
}

impl Udisks {
    /// `Err` : ce qu'il faut répondre pour tous les disques.
    pub fn open() -> Result<Udisks, Answer> {
        let connection = connection::Builder::system()
            .and_then(|builder| builder.method_timeout(TIMEOUT).build())
            .map_err(|_| Answer::Missing)?;
        let objects = connection
            .call_method(
                Some(SERVICE),
                ROOT,
                Some("org.freedesktop.DBus.ObjectManager"),
                "GetManagedObjects",
                &(),
            )
            .and_then(|reply| reply.body().deserialize::<Objects>())
            .map_err(|error| match error {
                zbus::Error::MethodError(name, ..) if is_absent(name.as_str()) => Answer::Missing,
                _ => Answer::NoSmart,
            })?;
        Ok(Udisks {
            connection,
            objects,
        })
    }

    pub fn health(&self, disk: &Disk, now: i64) -> Answer {
        let Some((path, drive)) = find_drive(&self.objects, disk) else {
            return Answer::NoSmart;
        };
        // Pour un disque SATA, le noyau coupe le modèle à 16 caractères.
        let model = drive
            .get(DRIVE)
            .and_then(|drive| get::<&str>(drive, "Model"))
            .filter(|model| !model.trim().is_empty())
            .unwrap_or(&disk.model);
        if let Some(ata) = drive.get(ATA) {
            let table = self.attributes::<Vec<RawAttribute>>(path, ATA);
            from_ata(model, ata, &table.unwrap_or_default(), now)
        } else if let Some(nvme) = drive.get(NVME) {
            let log = self.attributes::<Properties>(path, NVME);
            from_nvme(model, nvme, &log.unwrap_or_default(), now)
        } else {
            Answer::NoSmart
        }
    }

    /// Table d'attributs déjà en mémoire dans UDisks2.
    fn attributes<T>(&self, path: &OwnedObjectPath, interface: &str) -> Option<T>
    where
        T: serde::de::DeserializeOwned + zbus::zvariant::Type,
    {
        let options = HashMap::from([(
            "auth.no_user_interaction",
            zbus::zvariant::Value::from(true),
        )]);
        self.connection
            .call_method(
                Some(SERVICE),
                path,
                Some(interface),
                "SmartGetAttributes",
                &(options,),
            )
            .ok()?
            .body()
            .deserialize()
            .ok()
    }
}

/// Erreurs du bus quand aucun service ne porte le nom demandé.
fn is_absent(error: &str) -> bool {
    matches!(
        error,
        "org.freedesktop.DBus.Error.ServiceUnknown" | "org.freedesktop.DBus.Error.NameHasNoOwner"
    )
}

fn get<'a, T>(properties: &'a Properties, name: &str) -> Option<T>
where
    T: TryFrom<&'a OwnedValue>,
{
    T::try_from(properties.get(name)?).ok()
}

/// Disque physique du périphérique bloc. UDisks2 ne relie pas toujours un NVMe à son disque
/// (`Drive` vaut « / ») : on le retrouve alors par son numéro de série et son modèle, à
/// condition qu'un seul corresponde.
fn find_drive<'a>(
    objects: &'a Objects,
    disk: &Disk,
) -> Option<(&'a OwnedObjectPath, &'a HashMap<String, Properties>)> {
    let device = format!("/dev/{}", disk.name);
    let linked = objects
        .values()
        .filter_map(|interfaces| interfaces.get(BLOCK))
        .find(|block| {
            block
                .get("Device")
                .and_then(|value| value.try_clone().ok())
                .and_then(|value| Vec::<u8>::try_from(value).ok())
                .is_some_and(|name| name.strip_suffix(&[0]).unwrap_or(&name) == device.as_bytes())
        })
        .and_then(|block| get::<&zbus::zvariant::ObjectPath>(block, "Drive"))
        .and_then(|drive| {
            objects
                .iter()
                .find(|(path, _)| path.as_str() == drive.as_str())
        });
    let same = |properties: &Properties, name: &str, expected: &str| {
        get::<&str>(properties, name).is_some_and(|value| words(value).eq(words(expected)))
    };
    let blank = |text: &str| words(text).next().is_none();
    if let Some((_, interfaces)) = linked {
        // Nom de périphérique repris entre-temps par un autre disque. Un boîtier USB peut
        // donner son propre numéro de série au noyau : pas de comparaison dans ce cas.
        let another = interfaces.get(DRIVE).is_some_and(|drive| {
            get::<&str>(drive, "ConnectionBus") != Some("usb")
                && !blank(&disk.serial)
                && get::<&str>(drive, "Serial").is_some_and(|serial| !blank(serial))
                && !same(drive, "Serial", &disk.serial)
        });
        return if another { None } else { linked };
    }
    if blank(&disk.serial) || blank(&disk.model) {
        return None;
    }
    let mut twins = objects.iter().filter(|(_, interfaces)| {
        interfaces.get(DRIVE).is_some_and(|drive| {
            same(drive, "Serial", &disk.serial) && same(drive, "Model", &disk.model)
        })
    });
    let found = twins.next();
    if twins.next().is_some() { None } else { found }
}

/// udev remplace parfois les espaces par « _ », et le noyau complète par des espaces.
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split([' ', '_']).filter(|word| !word.is_empty())
}

/// Heure du relevé s'il n'est pas récent. Une heure future (horloge changée) est montrée aussi.
fn stale(updated: i64, now: i64) -> Option<i64> {
    (!(0..=FRESH).contains(&(now - updated))).then_some(updated)
}

/// Relevé jamais fait : UDisks2 laisse alors toutes les autres valeurs à zéro, y compris
/// « le disque n'annonce pas de défaillance ».
fn updated(properties: &Properties) -> Option<i64> {
    get::<u64>(properties, "SmartUpdated")
        .and_then(|seconds| i64::try_from(seconds).ok())
        .filter(|&seconds| seconds > 0)
}

fn from_ata(model: &str, ata: &Properties, table: &[RawAttribute], now: i64) -> Answer {
    if get(ata, "SmartSupported") != Some(true) {
        return Answer::NoSmart;
    }
    if get(ata, "SmartEnabled") != Some(true) {
        return Answer::Read(Err(Unavailable::SmartOff));
    }
    let Some(updated) = updated(ata) else {
        return Answer::Read(Err(Unavailable::NotReadYet));
    };
    let Some(failing) = get::<bool>(ata, "SmartFailing") else {
        return Answer::NoSmart;
    };
    let counted = get::<i64>(ata, "SmartNumBadSectors").and_then(|n| u64::try_from(n).ok());
    // Heures et température : UDisks2 les donne à part, dans une unité connue.
    let attributes: Vec<AtaAttribute> = table
        .iter()
        .filter(|a| !matches!(a.0, 9 | 190 | 194))
        .filter_map(|a| {
            Some(AtaAttribute {
                id: a.0,
                value: u8::try_from(a.3).unwrap_or(u8::MAX),
                raw: u64::try_from(a.6).ok()?,
            })
        })
        .collect();
    if attributes.is_empty() && counted.is_none() && !failing {
        return Answer::NoSmart;
    }
    let read = health::from_ata(model, &attributes, failing);
    Answer::Read(Ok(DiskHealth {
        hours: get::<u64>(ata, "SmartPowerOnSeconds")
            .filter(|&seconds| seconds > 0)
            .map(|seconds| seconds / 3600),
        temperature: get::<f64>(ata, "SmartTemperature").and_then(celsius),
        read_at: stale(updated, now),
        ..read.with_bad_sectors(counted)
    }))
}

fn from_nvme(model: &str, nvme: &Properties, log: &Properties, now: i64) -> Answer {
    let Some(updated) = updated(nvme) else {
        return Answer::Read(Err(Unavailable::NotReadYet));
    };
    let Some(warnings) = nvme
        .get("SmartCriticalWarning")
        .and_then(|value| value.try_clone().ok())
        .and_then(|value| Vec::<String>::try_from(value).ok())
    else {
        return Answer::NoSmart;
    };
    let health = health::nvme(
        model,
        !warnings.is_empty(),
        get::<u8>(log, "percent_used"),
        get::<u64>(log, "media_errors"),
        get::<u64>(nvme, "SmartPowerOnHours").filter(|&hours| hours > 0),
        get::<u16>(nvme, "SmartTemperature").and_then(|kelvin| celsius(f64::from(kelvin))),
    );
    Answer::Read(Ok(DiskHealth {
        read_at: stale(updated, now),
        ..health
    }))
}

/// Kelvins en degrés Celsius ; 0 veut dire « inconnue ».
fn celsius(kelvin: f64) -> Option<u8> {
    let celsius = (kelvin - 273.15).round();
    (kelvin > 0.0 && (0.0..=255.0).contains(&celsius)).then_some(celsius as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::health::Verdict;
    use zbus::zvariant::{ObjectPath, Value};

    const NOW: i64 = 1_800_000_000;

    fn properties(entries: &[(&str, Value<'_>)]) -> Properties {
        entries
            .iter()
            .map(|(name, value)| ((*name).to_owned(), value.try_to_owned().unwrap()))
            .collect()
    }

    fn ata(updated: i64) -> Properties {
        properties(&[
            ("SmartSupported", true.into()),
            ("SmartEnabled", true.into()),
            ("SmartUpdated", (updated as u64).into()),
            ("SmartFailing", false.into()),
            ("SmartNumBadSectors", 0i64.into()),
            ("SmartPowerOnSeconds", 130_039_200u64.into()),
            ("SmartTemperature", 299.0f64.into()),
        ])
    }

    fn nvme(updated: i64, warnings: &[&str]) -> Properties {
        properties(&[
            ("SmartUpdated", (updated as u64).into()),
            ("SmartCriticalWarning", warnings.to_vec().into()),
            ("SmartPowerOnHours", 6532u64.into()),
            ("SmartTemperature", 312u16.into()),
        ])
    }

    fn attribute(id: u8, value: i32, pretty: i64) -> RawAttribute {
        (
            id,
            String::new(),
            50,
            value,
            value,
            -1,
            pretty,
            0,
            HashMap::new(),
        )
    }

    fn read(answer: Answer) -> DiskHealth {
        match answer {
            Answer::Read(Ok(health)) => health,
            other => panic!("santé attendue : {other:?}"),
        }
    }

    #[test]
    fn a_healthy_sata_disk_is_read_with_its_table() {
        let table = [
            attribute(5, 100, 0),
            attribute(9, 100, 130_039_200_000),
            attribute(194, 74, 299_150),
            attribute(231, 88, 0),
            attribute(244, -1, 0),
        ];
        assert_eq!(
            read(from_ata("SSD EXEMPLE", &ata(NOW - 60), &table, NOW)),
            DiskHealth {
                model: "SSD EXEMPLE".into(),
                verdict: Verdict::Good,
                hours: Some(36_122),
                wear: Some(12),
                bad_sectors: Some(0),
                temperature: Some(26),
                read_at: None,
                disks: 1,
            }
        );
    }

    #[test]
    fn a_healthy_nvme_is_read_with_its_log() {
        let log = properties(&[("percent_used", 2u8.into()), ("media_errors", 0u64.into())]);
        let health = read(from_nvme("NVME EXEMPLE", &nvme(NOW, &[]), &log, NOW));
        assert_eq!(health.verdict, Verdict::Good);
        assert_eq!(health.wear, Some(2));
        assert_eq!(health.hours, Some(6532));
        assert_eq!(health.bad_sectors, Some(0));
        assert_eq!(health.temperature, Some(39));
    }

    #[test]
    fn problems_seen_by_udisks_change_the_verdict() {
        let mut failing = ata(NOW);
        failing.insert("SmartFailing".into(), true.into());
        assert_eq!(
            read(from_ata("", &failing, &[], NOW)).verdict,
            Verdict::Failing
        );
        // Compteur global seul, sans la table.
        let mut worn = ata(NOW);
        worn.insert("SmartNumBadSectors".into(), 3i64.into());
        let health = read(from_ata("", &worn, &[], NOW));
        assert_eq!(health.verdict, Verdict::Watch);
        assert_eq!(health.bad_sectors, Some(3));
        let log = Properties::new();
        assert_eq!(
            read(from_nvme("", &nvme(NOW, &["spare"]), &log, NOW)).verdict,
            Verdict::Failing
        );
        let log = properties(&[("media_errors", 1u64.into())]);
        assert_eq!(
            read(from_nvme("", &nvme(NOW, &[]), &log, NOW)).verdict,
            Verdict::Watch
        );
    }

    #[test]
    fn never_good_without_a_reading() {
        let not_read = Answer::Read(Err(Unavailable::NotReadYet));
        assert_eq!(
            from_ata("", &ata(0), &[attribute(5, 100, 0)], NOW),
            not_read
        );
        assert_eq!(
            from_nvme("", &nvme(0, &[]), &Properties::new(), NOW),
            not_read
        );
        let mut off = ata(NOW);
        off.insert("SmartEnabled".into(), false.into());
        assert_eq!(
            from_ata("", &off, &[], NOW),
            Answer::Read(Err(Unavailable::SmartOff))
        );
        let mut unsupported = ata(NOW);
        unsupported.insert("SmartSupported".into(), false.into());
        assert_eq!(from_ata("", &unsupported, &[], NOW), Answer::NoSmart);
        // Ni table, ni nombre de secteurs : rien ne prouve que le disque va bien.
        let mut silent = ata(NOW);
        silent.insert("SmartNumBadSectors".into(), (-1i64).into());
        assert_eq!(from_ata("", &silent, &[], NOW), Answer::NoSmart);
        // Table présente, mais dont aucune valeur n'est lisible.
        assert_eq!(
            from_ata("", &silent, &[attribute(5, 100, -1)], NOW),
            Answer::NoSmart
        );
        silent.insert("SmartFailing".into(), true.into());
        assert_eq!(
            read(from_ata("", &silent, &[attribute(5, 100, -1)], NOW)).verdict,
            Verdict::Failing,
            "une défaillance annoncée n'est jamais cachée"
        );
        for missing in ["SmartFailing", "SmartEnabled", "SmartUpdated"] {
            let mut partial = ata(NOW);
            partial.remove(missing);
            assert!(
                !matches!(from_ata("", &partial, &[], NOW), Answer::Read(Ok(_))),
                "{missing} absent"
            );
        }
        let mut partial = nvme(NOW, &[]);
        partial.remove("SmartCriticalWarning");
        assert_eq!(
            from_nvme("", &partial, &Properties::new(), NOW),
            Answer::NoSmart
        );
    }

    #[test]
    fn an_old_reading_keeps_its_time() {
        assert_eq!(stale(NOW - 600, NOW), None);
        assert_eq!(stale(NOW - 7200, NOW), Some(NOW - 7200));
        assert_eq!(stale(NOW + 7200, NOW), Some(NOW + 7200));
        assert_eq!(
            read(from_ata("", &ata(NOW - 7200), &[], NOW)).read_at,
            Some(NOW - 7200)
        );
    }

    #[test]
    fn unknown_values_are_left_out() {
        let mut bare = ata(NOW);
        bare.insert("SmartPowerOnSeconds".into(), 0u64.into());
        bare.insert("SmartTemperature".into(), 0.0f64.into());
        let health = read(from_ata("", &bare, &[], NOW));
        assert_eq!((health.hours, health.temperature), (None, None));
        assert_eq!(health.wear, None);
    }

    fn path(text: &str) -> OwnedObjectPath {
        ObjectPath::try_from(text).unwrap().into()
    }

    fn block(device: &str, drive: &str) -> HashMap<String, Properties> {
        let mut name = device.as_bytes().to_vec();
        name.push(0);
        let drive = Value::from(ObjectPath::try_from(drive).unwrap());
        HashMap::from([(
            BLOCK.to_owned(),
            properties(&[("Device", name.into()), ("Drive", drive)]),
        )])
    }

    fn drive(model: &str, serial: &str) -> HashMap<String, Properties> {
        HashMap::from([(
            DRIVE.to_owned(),
            properties(&[("Model", model.into()), ("Serial", serial.into())]),
        )])
    }

    fn disk(name: &str, model: &str, serial: &str) -> Disk {
        Disk {
            name: name.into(),
            model: model.into(),
            serial: serial.into(),
        }
    }

    #[test]
    fn the_right_drive_is_found_even_when_udisks_does_not_link_it() {
        let mut objects = Objects::from([
            (path("/b/sda"), block("/dev/sda", "/d/ssd")),
            (path("/b/nvme0n1"), block("/dev/nvme0n1", "/")),
            (path("/b/nvme1n1"), block("/dev/nvme1n1", "/")),
            (path("/d/ssd"), drive("SSD", "S1")),
            (path("/d/un"), drive("NVME EXEMPLE 1T", "N1")),
            (path("/d/deux"), drive("NVME EXEMPLE 1T", "N2")),
        ]);
        let found = |objects: &Objects, disk: &Disk| {
            find_drive(objects, disk).map(|(path, _)| path.as_str().to_owned())
        };
        assert_eq!(
            found(&objects, &disk("sda", "", "")).as_deref(),
            Some("/d/ssd")
        );
        // Le noyau complète le modèle et le numéro de série par des espaces.
        let second = disk("nvme1n1", "NVME EXEMPLE 1T         ", "N2   ");
        assert_eq!(found(&objects, &second).as_deref(), Some("/d/deux"));
        assert_eq!(
            found(&objects, &disk("nvme1n1", "NVME EXEMPLE 1T", "")),
            None
        );
        assert_eq!(found(&objects, &disk("nvme1n1", "AUTRE", "N2")), None);
        // Même nom de périphérique, mais un autre disque depuis.
        assert_eq!(found(&objects, &disk("sda", "SSD", "S2")), None);
        assert_eq!(
            found(&objects, &disk("sda", "SSD", " S1 ")).as_deref(),
            Some("/d/ssd")
        );
        let mut usb = drive("SSD", "S1");
        usb.get_mut(DRIVE).unwrap().insert(
            "ConnectionBus".into(),
            Value::from("usb").try_to_owned().unwrap(),
        );
        objects.insert(path("/d/ssd"), usb);
        assert_eq!(
            found(&objects, &disk("sda", "SSD", "BOITIER")).as_deref(),
            Some("/d/ssd")
        );
        // Identifiants vides une fois normalisés.
        objects.insert(path("/d/vide"), drive("", "___"));
        assert_eq!(found(&objects, &disk("nvme1n1", "", "_ _")), None);
        assert_eq!(found(&objects, &disk("nvme1n1", "", "N2")), None);
        // Deux disques qui se disent identiques : aucun n'est choisi au hasard.
        objects.insert(path("/d/trois"), drive("NVME EXEMPLE 1T", "N2"));
        assert_eq!(found(&objects, &second), None);
    }

    #[test]
    fn an_absent_service_is_told_from_a_refusal() {
        assert!(is_absent("org.freedesktop.DBus.Error.ServiceUnknown"));
        assert!(!is_absent("org.freedesktop.DBus.Error.AccessDenied"));
    }
}
