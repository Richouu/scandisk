//! Santé du disque (SMART) : verdict, usure, heures de fonctionnement, secteurs défectueux.
//!
//! La lecture est propre au système (`platform::disk_health`) : SMART des disques SATA
//! sous Windows (en administrateur), `smartctl` de smartmontools sous Linux. Ce module
//! interprète ce qu'elles renvoient.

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
            Verdict::Good => text::HEALTH_GOOD,
            Verdict::Watch => text::HEALTH_WATCH,
            Verdict::Failing => text::HEALTH_FAILING,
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
}

impl DiskHealth {
    /// « bonne · usure 12 % · 8 532 h de fonctionnement · 0 secteur défectueux · 35 °C ».
    pub fn summary(&self) -> String {
        let mut parts = vec![self.verdict.label().to_owned()];
        if let Some(wear) = self.wear {
            parts.push(format!("{} {wear} %", text::HEALTH_WEAR));
        }
        if let Some(hours) = self.hours {
            parts.push(format!("{} {}", format_count(hours), text::HEALTH_HOURS));
        }
        if let Some(bad) = self.bad_sectors {
            let label = if bad > 1 {
                text::HEALTH_BAD_SECTORS
            } else {
                text::HEALTH_BAD_SECTOR
            };
            parts.push(format!("{} {label}", format_count(bad)));
        }
        if let Some(temperature) = self.temperature {
            parts.push(format!("{temperature} °C"));
        }
        parts.join(" · ")
    }
}

/// Pourquoi la santé du disque n'est pas lisible.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unavailable {
    /// Lecture réservée à l'administrateur (Windows) ou à root (Linux).
    NeedsAdmin,
    /// smartctl (smartmontools) n'est pas installé.
    ToolMissing,
    /// Disque en veille : on ne le réveille pas pour si peu.
    Asleep,
    /// Le disque ou son raccordement ne la donne pas (NVMe sous Windows, USB…).
    Unsupported,
    /// Pas de disque derrière le dossier : partage réseau, système de fichiers virtuel
    /// (tmpfs, FUSE). La barre latérale n'affiche alors rien.
    NotADisk,
}

impl Unavailable {
    pub fn reason(self) -> &'static str {
        match self {
            Unavailable::NeedsAdmin if cfg!(windows) => text::HEALTH_NEEDS_ADMIN_WINDOWS,
            Unavailable::NeedsAdmin => text::HEALTH_NEEDS_ROOT,
            Unavailable::ToolMissing => text::HEALTH_TOOL_MISSING,
            Unavailable::Asleep => text::HEALTH_ASLEEP,
            Unavailable::Unsupported => text::HEALTH_UNSUPPORTED,
            Unavailable::NotADisk => text::HEALTH_NOT_A_DISK,
        }
    }
}

pub type Health = Result<DiskHealth, Unavailable>;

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

/// Sortie de `smartctl -j -a -n standby` (disque ATA ou NVMe).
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
    let failing = v["smart_status"]["passed"].as_bool() == Some(false);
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
        let warning = nvme["critical_warning"].as_u64().unwrap_or(0) != 0;
        return Ok(DiskHealth {
            model: model.trim().to_owned(),
            verdict: verdict(failing || warning, bad_sectors, wear),
            hours: hours.or(nvme["power_on_hours"].as_u64()),
            wear,
            bad_sectors,
            temperature: temperature.or(nvme["temperature"]
                .as_u64()
                .and_then(|t| u8::try_from(t).ok())),
        });
    }
    let Some(table) = v["ata_smart_attributes"]["table"].as_array() else {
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
    let mut health = from_ata(model, &attributes, failing);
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
            }
        );
        assert_eq!(
            health.summary(),
            format!(
                "bonne · usure 12 % · {} h de fonctionnement · 0 secteur défectueux · 35 °C",
                format_count(8532)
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
        let nvme = r#"{"smartctl":{"exit_status":0},"model_name":"NVMe SSD 1TB",
            "smart_status":{"passed":true},"power_on_time":{"hours":4321},
            "temperature":{"current":41},
            "nvme_smart_health_information_log":{"critical_warning":0,"percentage_used":3,
            "media_errors":0,"power_on_hours":4321,"temperature":41}}"#;
        let health = from_smartctl_json(nvme).unwrap();
        assert_eq!(health.model, "NVMe SSD 1TB");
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

        let ata = r#"{"smartctl":{"exit_status":0},"model_name":"SATA SSD 1TB",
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
}
