//! filesystem-engine — analyse des tables de partitions et systèmes de fichiers.
//!
//! Cette première itération fournit la structure du moteur ainsi que l'analyse
//! de la table de partitions MBR (utile pour proposer des zones de recherche).
//! La reconstruction des systèmes de fichiers (NTFS, FAT, ext…) sera ajoutée
//! progressivement dans les itérations suivantes.

/// Une entrée de la table de partitions MBR.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Partition {
    /// Numéro d'entrée (1 à 4).
    pub index: u8,
    /// Premier secteur (LBA).
    pub start_lba: u64,
    /// Nombre de secteurs.
    pub sectors: u64,
    /// Type de partition (octet MBR).
    pub type_code: u8,
    /// Système de fichiers deviné à partir du code de type, si connu.
    pub filesystem: Option<String>,
}

impl Partition {
    /// Offset en octets du début de la partition (secteurs de 512 octets).
    pub fn start_offset(&self) -> u64 {
        self.start_lba * 512
    }

    /// Taille en octets de la partition (secteurs de 512 octets).
    pub fn size_bytes(&self) -> u64 {
        self.sectors * 512
    }
}

/// Signature MBR attendue aux offsets 510-511.
pub const MBR_SIGNATURE: [u8; 2] = [0x55, 0xAA];

/// Analyse une table de partitions MBR.
///
/// `sector0` doit contenir au moins 512 octets (le premier secteur). Retourne la
/// liste des partitions non vides ; une liste vide signifie « pas de MBR ».
pub fn parse_mbr(sector0: &[u8]) -> Vec<Partition> {
    if sector0.len() < 512 || sector0[510..512] != MBR_SIGNATURE {
        return Vec::new();
    }

    let mut partitions = Vec::new();
    for index in 0..4u8 {
        let base = 446 + index as usize * 16;
        let entry = &sector0[base..base + 16];
        let type_code = entry[4];
        let start_lba = u32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]) as u64;
        let sectors = u32::from_le_bytes([entry[12], entry[13], entry[14], entry[15]]) as u64;
        if type_code == 0 || sectors == 0 {
            continue;
        }
        partitions.push(Partition {
            index: index + 1,
            start_lba,
            sectors,
            type_code,
            filesystem: filesystem_name(type_code).map(str::to_string),
        });
    }
    partitions
}

/// Nom usuel d'un système de fichiers d'après son code de type MBR.
pub fn filesystem_name(type_code: u8) -> Option<&'static str> {
    match type_code {
        0x01 => Some("FAT12"),
        0x04 | 0x06 | 0x0E => Some("FAT16"),
        0x07 => Some("NTFS/exFAT"),
        0x0B | 0x0C => Some("FAT32"),
        0x82 => Some("Linux swap"),
        0x83 => Some("Linux"),
        0x8E => Some("LVM"),
        0xA5 => Some("FreeBSD"),
        0xAF => Some("HFS/HFS+"),
        0xEE => Some("GPT (protecteur)"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_sector_has_no_partition() {
        assert!(parse_mbr(&[0u8; 512]).is_empty());
    }

    #[test]
    fn parses_a_single_partition() {
        let mut sector = vec![0u8; 512];
        sector[510] = 0x55;
        sector[511] = 0xAA;
        // Première entrée : type NTFS, LBA 2048, 4096 secteurs.
        sector[446 + 4] = 0x07;
        sector[446 + 8..446 + 12].copy_from_slice(&2048u32.to_le_bytes());
        sector[446 + 12..446 + 16].copy_from_slice(&4096u32.to_le_bytes());

        let partitions = parse_mbr(&sector);
        assert_eq!(partitions.len(), 1);
        assert_eq!(partitions[0].index, 1);
        assert_eq!(partitions[0].start_lba, 2048);
        assert_eq!(partitions[0].start_offset(), 2048 * 512);
        assert_eq!(partitions[0].filesystem.as_deref(), Some("NTFS/exFAT"));
    }
}
