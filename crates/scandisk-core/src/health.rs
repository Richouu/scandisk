//! Santé du disque (SMART) : verdict, usure, heures de fonctionnement, secteurs défectueux.
//!
//! La lecture est propre au système (`platform::disk_health`) : SMART des disques SATA
//! sous Windows (en administrateur), UDisks2 puis `smartctl` de smartmontools sous Linux. Ce
//! module interprète ce qu'elles renvoient.

use chrono::{DateTime, Local};
use serde_json::Value;

use crate::text;
use crate::units::format_count;

/// Verdict affiché à côté du lecteur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Good,
    /// Secteurs défectueux, ou SSD usé à 90 % ou plus : sauvegarder et surveiller.
    Watch,
    /// Le disque annonce lui-même une défaillance (seuil SMART dépassé).
    Failing,
}

impl Verdict {
    pub fn label(self) -> &'static str {
        match self {
            Verdict::Good => text::HEALTH_GOOD.get(),
            Verdict::Watch => text::HEALTH_WATCH.get(),
            Verdict::Failing => text::HEALTH_FAILING.get(),
        }
    }
}

/// État SMART d'un disque.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskHealth {
    pub model: String,
    pub verdict: Verdict,
    /// Heures de fonctionnement.
    pub hours: Option<u64>,
    /// Usure d'un SSD, en pour cent de sa durée de vie prévue.
    pub wear: Option<u8>,
    /// Secteurs réalloués, en attente ou irrécupérables (ATA) ; erreurs du support (NVMe).
    pub bad_sectors: Option<u64>,
    /// Température en degrés Celsius.
    pub temperature: Option<u8>,
    /// Heure du relevé (secondes Unix), seulement s'il n'est pas récent.
    pub read_at: Option<i64>,
    /// Disques derrière le volume (RAID, LVM, btrfs) : celui-ci est le moins bon d'entre eux.
    pub disks: usize,
}

impl DiskHealth {
    /// « bonne · usure 12 % · 8 532 h de fonctionnement · 0 secteur défectueux · 35 °C ». Un
    /// nombre et son unité restent sur la même ligne : une espace insécable les sépare.
    pub fn summary(&self) -> String {
        let number = |n| format_count(n).replace(' ', "\u{a0}");
        let mut parts = vec![self.verdict.label().to_owned()];
        if let Some(wear) = self.wear {
            parts.push(format!(
                "{}\u{a0}{wear}{}",
                text::HEALTH_WEAR.get(),
                text::PERCENT_SIGN.get().replace(' ', "\u{a0}")
            ));
        }
        if let Some(hours) = self.hours {
            parts.push(format!(
                "{}\u{a0}{}",
                number(hours),
                text::HEALTH_HOURS.get()
            ));
        }
        if let Some(bad) = self.bad_sectors {
            let label = text::plural(bad, &text::HEALTH_BAD_SECTOR, &text::HEALTH_BAD_SECTORS);
            parts.push(format!("{}\u{a0}{label}", number(bad)));
        }
        if let Some(temperature) = self.temperature {
            parts.push(format!("{temperature}\u{a0}°C"));
        }
        if let Some(time) = self
            .read_at
            .and_then(|seconds| DateTime::from_timestamp(seconds, 0))
        {
            let time = time
                .with_timezone(&Local)
                .format(text::DATE_TIME_FORMAT.get());
            parts.push(text::HEALTH_READ_AT.fill(time));
        }
        if self.disks > 1 {
            parts.push(text::HEALTH_WORST_OF.fill(self.disks));
        }
        parts.join(" · ")
    }

    /// Compteur de secteurs défectueux lu à part : le plus élevé des deux est gardé.
    pub fn with_bad_sectors(mut self, counted: Option<u64>) -> DiskHealth {
        self.bad_sectors = self.bad_sectors.max(counted);
        self.verdict = verdict(
            self.verdict == Verdict::Failing,
            self.bad_sectors,
            self.wear,
        );
        self
    }
}

/// Pourquoi la santé du disque n'est pas lisible.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unavailable {
    /// Lecture réservée à l'administrateur (Windows) ou à root (Linux).
    NeedsAdmin,
    /// UDisks2 ne suit pas ce disque, et smartctl (smartmontools) n'est pas installé.
    ToolMissing,
    /// UDisks2 absent, et smartctl absent ou refusé sans les droits root (Linux).
    UdisksMissing,
    /// SMART désactivé sur le disque.
    SmartOff,
    /// UDisks2 n'a encore fait aucun relevé (disque en veille ou tout juste branché).
    NotReadYet,
    /// Disque en veille : on ne le réveille pas pour si peu.
    Asleep,
    /// Le disque ou son raccordement ne la donne pas (USB, disque virtuel…).
    Unsupported,
    /// smartctl n'a pas répondu dans le délai (disque ou pont USB qui ne répond plus).
    NoAnswer,
    /// Volume sur plusieurs disques dont un est absent ou n'a pas pu être identifié.
    MissingDisk,
    /// Pas de disque derrière le dossier : partage réseau, système de fichiers virtuel
    /// (tmpfs, FUSE). La barre latérale n'affiche alors rien.
    NotADisk,
}

impl Unavailable {
    pub fn reason(self) -> &'static str {
        match self {
            Unavailable::NeedsAdmin if cfg!(windows) => text::HEALTH_NEEDS_ADMIN_WINDOWS.get(),
            Unavailable::NeedsAdmin => text::HEALTH_NEEDS_ROOT.get(),
            Unavailable::ToolMissing => text::HEALTH_TOOL_MISSING.get(),
            Unavailable::UdisksMissing => text::HEALTH_UDISKS_MISSING.get(),
            Unavailable::SmartOff => text::HEALTH_SMART_OFF.get(),
            Unavailable::NotReadYet => text::HEALTH_NOT_READ_YET.get(),
            Unavailable::Asleep => text::HEALTH_ASLEEP.get(),
            Unavailable::Unsupported => text::HEALTH_UNSUPPORTED.get(),
            Unavailable::NoAnswer => text::HEALTH_NO_ANSWER.get(),
            Unavailable::MissingDisk => text::HEALTH_MISSING_DISK.get(),
            Unavailable::NotADisk => text::HEALTH_NOT_A_DISK.get(),
        }
    }
}

pub type Health = Result<DiskHealth, Unavailable>;

/// Santé d'un volume réparti sur plusieurs disques : celle du moins bon. Un disque illisible
/// passe avant un disque en bon état, pour ne jamais dire « bonne » sans preuve.
pub fn worst(all: impl IntoIterator<Item = Health>) -> Health {
    let rank = |health: &Health| match health {
        Ok(h) if h.verdict == Verdict::Failing => (3, 0, 0),
        Ok(h) if h.verdict == Verdict::Watch => {
            (2, h.bad_sectors.unwrap_or(0), h.wear.unwrap_or(0))
        }
        Err(_) => (1, 0, 0),
        Ok(h) => (0, 0, h.wear.unwrap_or(0)),
    };
    let mut disks = 0;
    let mut worst: Option<Health> = None;
    for health in all {
        disks += 1;
        if worst.as_ref().is_none_or(|w| rank(&health) > rank(w)) {
            worst = Some(health);
        }
    }
    let mut health = worst.unwrap_or(Err(Unavailable::NotADisk))?;
    health.disks = disks;
    Ok(health)
}

/// Usure à partir de laquelle un SSD est « à surveiller ».
const WEAR_WATCH: u8 = 90;
/// Secteurs réalloués, en attente de réallocation, irrécupérables.
const ATA_BAD_SECTORS: [u8; 3] = [5, 197, 198];
const ATA_POWER_ON_HOURS: u8 = 9;
/// Durée de vie restante, valeur normalisée en pour cent : SSD_Life_Left,
/// Media_Wearout_Indicator (Intel), Wear_Leveling_Count (Samsung), Percent_Lifetime_Remain
/// (Crucial, Micron).
const ATA_LIFE_LEFT: [u8; 4] = [231, 233, 177, 202];
const ATA_TEMPERATURE: [u8; 2] = [194, 190];

/// Attribut SMART d'un disque ATA.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AtaAttribute {
    pub id: u8,
    /// Valeur normalisée (le plus souvent sur 100 ou 200, 253 si non utilisée).
    pub value: u8,
    pub raw: u64,
}

/// Table renvoyée par SMART READ DATA (512 octets) : 30 entrées de 12 octets à partir de
/// l'octet 2 (identifiant, 2 octets d'indicateurs, valeur, pire valeur, 6 octets bruts).
/// Une entrée d'identifiant nul est vide.
pub fn parse_ata_attributes(data: &[u8]) -> Vec<AtaAttribute> {
    let Some(table) = data.get(2..2 + 30 * 12) else {
        return Vec::new();
    };
    table
        .chunks_exact(12)
        .filter(|entry| entry[0] != 0)
        .map(|entry| {
            let mut raw = [0u8; 8];
            raw[..6].copy_from_slice(&entry[5..11]);
            AtaAttribute {
                id: entry[0],
                value: entry[3],
                raw: u64::from_le_bytes(raw),
            }
        })
        .collect()
}

/// Bilan d'un disque ATA. `failing` : le disque annonce un seuil dépassé (SMART RETURN
/// STATUS, ou « passed: false » de smartctl).
pub fn from_ata(model: &str, attributes: &[AtaAttribute], failing: bool) -> DiskHealth {
    let find = |id: u8| attributes.iter().find(|a| a.id == id);
    // Les octets hauts des valeurs brutes portent parfois autre chose (minutes, maximum…).
    let low = |raw: u64| raw & 0xFFFF_FFFF;
    let bad_sectors = ATA_BAD_SECTORS
        .into_iter()
        .filter_map(|id| find(id).map(|a| low(a.raw)))
        .reduce(|a, b| a + b);
    let wear = ATA_LIFE_LEFT
        .into_iter()
        .filter_map(find)
        .find(|a| a.value <= 100)
        .map(|a| 100 - a.value);
    let temperature = ATA_TEMPERATURE
        .into_iter()
        .filter_map(find)
        .map(|a| (a.raw & 0xFF) as u8)
        .find(|&t| t > 0);
    DiskHealth {
        model: model.trim().to_owned(),
        verdict: verdict(failing, bad_sectors, wear),
        hours: find(ATA_POWER_ON_HOURS).map(|a| low(a.raw)),
        wear,
        bad_sectors,
        temperature,
        read_at: None,
        disks: 1,
    }
}

/// Taille du journal de santé NVMe (page 02h, « SMART / Health Information »).
pub const NVME_HEALTH_LOG_SIZE: usize = 512;

/// Bilan d'un disque NVMe à partir de son journal de santé (page 02h) : avertissement
/// critique (octet 0), température composite en kelvins (1-2), pourcentage d'usure (5),
/// heures de fonctionnement (128-143) et erreurs du support (160-175), en petit-boutiste.
/// `None` si le journal est trop court.
pub fn from_nvme_log(model: &str, log: &[u8]) -> Option<DiskHealth> {
    let log = log.get(..NVME_HEALTH_LOG_SIZE)?;
    // Compteurs sur 128 bits : au-delà de 64 bits, la valeur est plafonnée.
    let counter = |at: usize| {
        let mut bytes = [0u8; 16];
        bytes.copy_from_slice(&log[at..at + 16]);
        u64::try_from(u128::from_le_bytes(bytes)).unwrap_or(u64::MAX)
    };
    let kelvin = u16::from_le_bytes([log[1], log[2]]);
    Some(nvme(
        model,
        log[0] != 0,
        Some(log[5]),
        Some(counter(160)),
        Some(counter(128)),
        kelvin.checked_sub(273).and_then(|c| u8::try_from(c).ok()),
    ))
}

pub(crate) fn nvme(
    model: &str,
    failing: bool,
    wear: Option<u8>,
    bad_sectors: Option<u64>,
    hours: Option<u64>,
    temperature: Option<u8>,
) -> DiskHealth {
    DiskHealth {
        model: model.trim().to_owned(),
        verdict: verdict(failing, bad_sectors, wear),
        hours,
        wear,
        bad_sectors,
        temperature,
        read_at: None,
        disks: 1,
    }
}

fn verdict(failing: bool, bad_sectors: Option<u64>, wear: Option<u8>) -> Verdict {
    if failing {
        Verdict::Failing
    } else if bad_sectors.unwrap_or(0) > 0 || wear.unwrap_or(0) >= WEAR_WATCH {
        Verdict::Watch
    } else {
        Verdict::Good
    }
}

/// Sortie de `smartctl -j -a -n standby` (disque ATA ou NVMe). Jamais « bonne » sans preuve :
/// il faut l'état annoncé par le disque (`smart_status`, ou l'avertissement critique du
/// journal NVMe), et pour un disque ATA une table d'attributs non vide.
pub fn from_smartctl_json(json: &str) -> Health {
    let v: Value = serde_json::from_str(json).map_err(|_| Unavailable::Unsupported)?;
    let exit = v["smartctl"]["exit_status"].as_u64().unwrap_or(0);
    // Bit 1 : ouverture impossible (droits, veille) ; bit 0 : commande non comprise.
    if exit & 0b11 != 0 {
        let messages = v["smartctl"]["messages"].to_string();
        return Err(if messages.contains("Permission denied") {
            Unavailable::NeedsAdmin
        } else if messages.contains("STANDBY") || messages.contains("SLEEP") {
            Unavailable::Asleep
        } else {
            Unavailable::Unsupported
        });
    }
    let model = v["model_name"].as_str().unwrap_or_default();
    let passed = v["smart_status"]["passed"].as_bool();
    let hours = v["power_on_time"]["hours"].as_u64();
    let temperature = v["temperature"]["current"]
        .as_u64()
        .and_then(|t| u8::try_from(t).ok());
    let nvme = &v["nvme_smart_health_information_log"];
    if nvme.is_object() {
        let wear = nvme["percentage_used"]
            .as_u64()
            .map(|w| u8::try_from(w).unwrap_or(u8::MAX));
        let bad_sectors = nvme["media_errors"].as_u64();
        let warning = nvme["critical_warning"].as_u64();
        if passed.is_none() && warning.is_none() {
            return Err(Unavailable::Unsupported);
        }
        let log_temperature = nvme["temperature"]
            .as_u64()
            .and_then(|t| u8::try_from(t).ok());
        return Ok(self::nvme(
            model,
            passed == Some(false) || warning.unwrap_or(0) != 0,
            wear,
            bad_sectors,
            hours.or(nvme["power_on_hours"].as_u64()),
            temperature.or(log_temperature),
        ));
    }
    let (Some(passed), Some(table)) = (passed, v["ata_smart_attributes"]["table"].as_array())
    else {
        return Err(Unavailable::Unsupported);
    };
    let attributes: Vec<AtaAttribute> = table
        .iter()
        .filter_map(|a| {
            Some(AtaAttribute {
                id: u8::try_from(a["id"].as_u64()?).ok()?,
                value: u8::try_from(a["value"].as_u64()?).ok()?,
                raw: a["raw"]["value"].as_u64()?,
            })
        })
        .collect();
    if attributes.is_empty() {
        return Err(Unavailable::Unsupported);
    }
    let mut health = from_ata(model, &attributes, !passed);
    health.hours = hours.or(health.hours);
    health.temperature = temperature.or(health.temperature);
    Ok(health)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: u8, value: u8, raw: u64) -> [u8; 12] {
        let mut e = [0u8; 12];
        e[0] = id;
        e[3] = value;
        e[4] = value;
        e[5..11].copy_from_slice(&raw.to_le_bytes()[..6]);
        e
    }

    fn table(entries: &[[u8; 12]]) -> Vec<u8> {
        let mut data = vec![0u8; 512];
        data[0] = 0x10;
        for (i, e) in entries.iter().enumerate() {
            data[2 + i * 12..14 + i * 12].copy_from_slice(e);
        }
        data
    }

    #[test]
    fn ata_table_is_read_and_judged() {
        let data = table(&[
            entry(9, 99, 0x0005_0000_2154),
            entry(5, 100, 0),
            entry(194, 65, 0x0028_0012_0023),
            entry(177, 88, 41),
            entry(197, 100, 0),
        ]);
        let attributes = parse_ata_attributes(&data);
        assert_eq!(attributes.len(), 5);
        let health = from_ata("  Samsung SSD 860 EVO  ", &attributes, false);
        assert_eq!(
            health,
            DiskHealth {
                model: "Samsung SSD 860 EVO".into(),
                verdict: Verdict::Good,
                hours: Some(0x2154),
                wear: Some(12),
                bad_sectors: Some(0),
                temperature: Some(35),
                read_at: None,
                disks: 1,
            }
        );
        assert_eq!(
            health.summary(),
            format!(
                "bonne · usure\u{a0}12\u{a0}% · {}\u{a0}h de fonctionnement · 0\u{a0}secteur défectueux · 35\u{a0}°C",
                format_count(8532).replace(' ', "\u{a0}")
            )
        );
        assert!(
            parse_ata_attributes(&data[..100]).is_empty(),
            "table tronquée"
        );
    }

    #[test]
    fn bad_sectors_wear_and_failure_change_the_verdict() {
        let pending = [AtaAttribute {
            id: 197,
            value: 100,
            raw: 8,
        }];
        assert_eq!(from_ata("", &pending, false).verdict, Verdict::Watch);
        let worn = [AtaAttribute {
            id: 231,
            value: 7,
            raw: 0,
        }];
        assert_eq!(from_ata("", &worn, false).wear, Some(93));
        assert_eq!(from_ata("", &worn, false).verdict, Verdict::Watch);
        let unused = [AtaAttribute {
            id: 233,
            value: 253,
            raw: 0,
        }];
        assert_eq!(
            from_ata("", &unused, false).wear,
            None,
            "valeur 253 : non utilisée"
        );
        assert_eq!(from_ata("", &[], true).verdict, Verdict::Failing);
        assert_eq!(from_ata("", &[], false).verdict, Verdict::Good);
    }

    #[test]
    fn smartctl_nvme_and_ata_outputs() {
        let nvme = r#"{"smartctl":{"exit_status":0},"model_name":"NVME EXEMPLE 1T",
            "smart_status":{"passed":true},"power_on_time":{"hours":4321},
            "temperature":{"current":41},
            "nvme_smart_health_information_log":{"critical_warning":0,"percentage_used":3,
            "media_errors":0,"power_on_hours":4321,"temperature":41}}"#;
        let health = from_smartctl_json(nvme).unwrap();
        assert_eq!(health.model, "NVME EXEMPLE 1T");
        assert_eq!(health.verdict, Verdict::Good);
        assert_eq!(
            (
                health.hours,
                health.wear,
                health.bad_sectors,
                health.temperature
            ),
            (Some(4321), Some(3), Some(0), Some(41))
        );
        let warned = nvme.replace(r#""critical_warning":0"#, r#""critical_warning":4"#);
        assert_eq!(
            from_smartctl_json(&warned).unwrap().verdict,
            Verdict::Failing
        );

        let ata = r#"{"smartctl":{"exit_status":0},"model_name":"SSD EXEMPLE 1T",
            "smart_status":{"passed":true},"power_on_time":{"hours":12000},
            "temperature":{"current":30},"ata_smart_attributes":{"table":[
            {"id":5,"value":100,"raw":{"value":2}},
            {"id":233,"value":71,"raw":{"value":0}}]}}"#;
        let health = from_smartctl_json(ata).unwrap();
        assert_eq!(health.verdict, Verdict::Watch, "2 secteurs réalloués");
        assert_eq!((health.wear, health.hours), (Some(29), Some(12000)));
        let failed = ata.replace(r#""passed":true"#, r#""passed":false"#);
        assert_eq!(
            from_smartctl_json(&failed).unwrap().verdict,
            Verdict::Failing
        );
    }

    #[test]
    fn nvme_health_log_is_read() {
        let mut log = vec![0u8; NVME_HEALTH_LOG_SIZE];
        log[1..3].copy_from_slice(&(273u16 + 38).to_le_bytes());
        log[3] = 100;
        log[4] = 10;
        log[5] = 7;
        log[128..144].copy_from_slice(&5_432u128.to_le_bytes());
        let health = from_nvme_log(" Samsung SSD 980 ", &log).unwrap();
        assert_eq!(
            health,
            DiskHealth {
                model: "Samsung SSD 980".into(),
                verdict: Verdict::Good,
                hours: Some(5_432),
                wear: Some(7),
                bad_sectors: Some(0),
                temperature: Some(38),
                read_at: None,
                disks: 1,
            }
        );
        log[160..176].copy_from_slice(&3u128.to_le_bytes());
        assert_eq!(from_nvme_log("", &log).unwrap().verdict, Verdict::Watch);
        log[5] = 95;
        log[160..176].copy_from_slice(&0u128.to_le_bytes());
        assert_eq!(
            from_nvme_log("", &log).unwrap().verdict,
            Verdict::Watch,
            "usé à 95 %"
        );
        log[0] = 0x01;
        assert_eq!(
            from_nvme_log("", &log).unwrap().verdict,
            Verdict::Failing,
            "réserve épuisée"
        );
        log[128..144].copy_from_slice(&u128::MAX.to_le_bytes());
        assert_eq!(from_nvme_log("", &log).unwrap().hours, Some(u64::MAX));
        assert!(from_nvme_log("", &log[..100]).is_none());
    }

    #[test]
    fn the_worst_disk_speaks_for_the_volume() {
        let good = |wear| Ok(nvme("BON", false, Some(wear), Some(0), None, None));
        let watch = Ok(nvme("USÉ", false, Some(95), Some(0), None, None));
        let failing = Ok(nvme("MORT", true, None, None, None, None));
        let unread: Health = Err(Unavailable::NotReadYet);
        let model = |all: &[&Health]| worst(all.iter().map(|&h| h.clone())).map(|h| h.model);
        assert_eq!(worst([good(1)]), good(1));
        assert_eq!(
            model(&[&good(1), &watch, &unread, &failing, &good(2)]).as_deref(),
            Ok("MORT")
        );
        assert_eq!(model(&[&good(1), &unread, &watch]).as_deref(), Ok("USÉ"));
        assert_eq!(model(&[&good(1), &unread]), Err(Unavailable::NotReadYet));
        let both = worst([good(1), good(4)]).unwrap();
        assert_eq!((both.wear, both.disks), (Some(4), 2));
        assert!(both.summary().ends_with("le moins bon des 2\u{a0}disques"));
        assert_eq!(worst([]), Err(Unavailable::NotADisk));
    }

    #[test]
    fn an_old_reading_shows_its_time() {
        let health = DiskHealth {
            read_at: Some(1_800_000_000),
            ..nvme("", false, None, None, None, None)
        };
        let time = DateTime::from_timestamp(1_800_000_000, 0)
            .unwrap()
            .with_timezone(&Local)
            .format("%d/%m/%Y %H:%M");
        assert_eq!(health.summary(), format!("bonne · relevé du {time}"));
    }

    #[test]
    fn smartctl_failures_say_why() {
        let denied = r#"{"smartctl":{"exit_status":2,"messages":[{"string":"Smartctl open device: /dev/sda failed: Permission denied","severity":"error"}]}}"#;
        assert_eq!(from_smartctl_json(denied), Err(Unavailable::NeedsAdmin));
        let standby = r#"{"smartctl":{"exit_status":2,"messages":[{"string":"Device is in STANDBY mode, exit(2)","severity":"info"}]}}"#;
        assert_eq!(from_smartctl_json(standby), Err(Unavailable::Asleep));
        let bridge = r#"{"smartctl":{"exit_status":1,"messages":[{"string":"/dev/sdb: Unknown USB bridge [0x1235:0x8218 (0x7b6)]","severity":"error"}]}}"#;
        assert_eq!(from_smartctl_json(bridge), Err(Unavailable::Unsupported));
        let no_smart = r#"{"smartctl":{"exit_status":0},"model_name":"QEMU HARDDISK"}"#;
        assert_eq!(from_smartctl_json(no_smart), Err(Unavailable::Unsupported));
        assert_eq!(
            from_smartctl_json("pas du json"),
            Err(Unavailable::Unsupported)
        );
    }

    #[test]
    fn smartctl_never_says_good_without_a_status() {
        let ata = r#"{"smartctl":{"exit_status":0},"model_name":"X","smart_status":{"passed":true},
            "ata_smart_attributes":{"table":[{"id":9,"value":100,"raw":{"value":10}}]}}"#;
        assert_eq!(from_smartctl_json(ata).unwrap().verdict, Verdict::Good);
        let no_status = ata.replace(r#""smart_status":{"passed":true},"#, "");
        assert_eq!(
            from_smartctl_json(&no_status),
            Err(Unavailable::Unsupported)
        );
        let empty_table = ata.replace(r#"{"id":9,"value":100,"raw":{"value":10}}"#, "");
        assert_eq!(
            from_smartctl_json(&empty_table),
            Err(Unavailable::Unsupported)
        );
        let nvme = r#"{"smartctl":{"exit_status":0},"model_name":"Y","smart_status":{"passed":true},
            "nvme_smart_health_information_log":{"critical_warning":0,"percentage_used":1}}"#;
        assert_eq!(from_smartctl_json(nvme).unwrap().verdict, Verdict::Good);
        let log_only = nvme.replace(r#""smart_status":{"passed":true},"#, "");
        assert_eq!(
            from_smartctl_json(&log_only).unwrap().verdict,
            Verdict::Good
        );
        let nothing = log_only.replace(r#""critical_warning":0,"#, "");
        assert_eq!(from_smartctl_json(&nothing), Err(Unavailable::Unsupported));
    }
}
