//! Lecture minimale des conteneurs vidéo, utilisée pour la récupération par
//! carving des fichiers **MP4** (ISO-BMFF) et **AVI** (RIFF).
//!
//! Contrairement aux formats à marqueur de fin (JPEG, PNG, PDF), un conteneur
//! vidéo ne contient aucun octet qui signale sa fin : celle-ci se déduit de sa
//! structure. Un fichier MP4 est une suite de « boîtes » dont chacune annonce sa
//! taille ; un fichier AVI est un conteneur RIFF dont l'en-tête annonce la
//! taille totale. Le moteur s'appuie donc sur cette structure pour délimiter
//! chaque fichier.

/// Longueur fixe de l'en-tête d'une boîte ISO-BMFF (taille + type).
pub const BOX_HEADER_LEN: usize = 8;

/// Longueur de l'en-tête RIFF (`RIFF` + taille) suivie du type `AVI `.
pub const RIFF_HEADER_LEN: usize = 12;

/// En-tête d'une boîte ISO-BMFF rencontrée à une position donnée.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BoxHeader {
    /// Boîte de longueur totale annoncée (en-tête compris).
    Size(u64),
    /// Boîte s'étendant jusqu'à la fin du fichier (taille annoncée nulle).
    ToEnd,
    /// En-tête incomplet dans le tampon analysé : lire davantage.
    NeedMore,
    /// Taille annoncée invalide.
    Invalid,
}

/// Lit l'en-tête de la boîte ISO-BMFF située à l'offset `pos` de `buf`.
///
/// Une taille de 1 annonce une taille étendue sur 64 bits, lue juste après le
/// type. Une taille inférieure à l'en-tête lui-même est invalide. Une taille
/// nulle annonce normalement une boîte allant jusqu'à la fin du fichier, mais un
/// type lui aussi entièrement nul trahit un remplissage (bourrage de disque) et
/// non une vraie boîte : on le rejette pour ne pas absorber la suite de la
/// source.
pub fn read_box_header(buf: &[u8], pos: usize) -> BoxHeader {
    if pos + BOX_HEADER_LEN > buf.len() {
        return BoxHeader::NeedMore;
    }
    let size = u32::from_be_bytes([buf[pos], buf[pos + 1], buf[pos + 2], buf[pos + 3]]) as u64;
    match size {
        0 => {
            if buf[pos + 4..pos + 8] == [0, 0, 0, 0] {
                BoxHeader::Invalid
            } else {
                BoxHeader::ToEnd
            }
        }
        1 => {
            if pos + 16 > buf.len() {
                return BoxHeader::NeedMore;
            }
            let large = u64::from_be_bytes([
                buf[pos + 8],
                buf[pos + 9],
                buf[pos + 10],
                buf[pos + 11],
                buf[pos + 12],
                buf[pos + 13],
                buf[pos + 14],
                buf[pos + 15],
            ]);
            if large < 16 {
                BoxHeader::Invalid
            } else {
                BoxHeader::Size(large)
            }
        }
        small if small < BOX_HEADER_LEN as u64 => BoxHeader::Invalid,
        small => BoxHeader::Size(small),
    }
}

/// Résultat de la lecture de l'en-tête RIFF d'un fichier AVI.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RiffHeader {
    /// Taille totale du fichier (octets), en-tête RIFF compris.
    Total(usize),
    /// En-tête incomplet dans le tampon analysé.
    NeedMore,
    /// En-tête présent mais invalide (ce n'est pas un AVI).
    Invalid,
}

/// Lit l'en-tête RIFF d'un fichier AVI.
///
/// La taille stockée dans l'en-tête RIFF compte tous les octets qui suivent ces
/// huit premiers octets ; la taille totale vaut donc `8 + taille`.
pub fn read_riff_header(buf: &[u8]) -> RiffHeader {
    if buf.len() < RIFF_HEADER_LEN {
        return RiffHeader::NeedMore;
    }
    if &buf[0..4] != b"RIFF" || &buf[8..12] != b"AVI " {
        return RiffHeader::Invalid;
    }
    let size = u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]) as usize;
    let total = 8 + size;
    if total < RIFF_HEADER_LEN {
        RiffHeader::Invalid
    } else {
        RiffHeader::Total(total)
    }
}

/// Vrai si `data` est un conteneur MP4 complet : une suite de boîtes valides
/// couvrant exactement tous les octets, à commencer par une boîte `ftyp`.
///
/// Au moins deux boîtes sont exigées : un fichier réduit à sa seule boîte
/// `ftyp` est une coïncidence de données, pas une vidéo exploitable.
pub fn mp4_is_complete(data: &[u8]) -> bool {
    if data.len() < 16 || &data[4..8] != b"ftyp" {
        return false;
    }
    let mut pos = 0usize;
    let mut boxes = 0usize;
    while pos < data.len() {
        match read_box_header(data, pos) {
            BoxHeader::Size(len) => {
                let next = pos as u64 + len;
                if next > data.len() as u64 {
                    return false;
                }
                pos = next as usize;
                boxes += 1;
            }
            BoxHeader::ToEnd => {
                boxes += 1;
                return boxes >= 2;
            }
            BoxHeader::NeedMore | BoxHeader::Invalid => return false,
        }
    }
    boxes >= 2
}

/// Vrai si `data` est un fichier AVI complet : la taille annoncée par l'en-tête
/// RIFF correspond exactement au nombre d'octets présents.
pub fn avi_is_complete(data: &[u8]) -> bool {
    matches!(read_riff_header(data), RiffHeader::Total(total) if total == data.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Construit une boîte ISO-BMFF : taille (32 bits) + type + contenu.
    fn box_bytes(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&((BOX_HEADER_LEN + payload.len()) as u32).to_be_bytes());
        out.extend_from_slice(kind);
        out.extend_from_slice(payload);
        out
    }

    #[test]
    fn reads_box_sizes() {
        let data = box_bytes(b"ftyp", &[0u8; 8]);
        assert_eq!(read_box_header(&data, 0), BoxHeader::Size(16));
        assert_eq!(read_box_header(&data, data.len()), BoxHeader::NeedMore);
    }

    #[test]
    fn rejects_too_small_box_sizes() {
        // Taille annoncée (4) inférieure à la longueur de l'en-tête.
        let mut data = 4u32.to_be_bytes().to_vec();
        data.extend_from_slice(b"junk");
        assert_eq!(read_box_header(&data, 0), BoxHeader::Invalid);
    }

    #[test]
    fn detects_extended_and_to_end_boxes() {
        let mut extended = 1u32.to_be_bytes().to_vec();
        extended.extend_from_slice(b"mdat");
        extended.extend_from_slice(&24u64.to_be_bytes());
        extended.extend_from_slice(&[0u8; 8]);
        assert_eq!(read_box_header(&extended, 0), BoxHeader::Size(24));

        let mut to_end = 0u32.to_be_bytes().to_vec();
        to_end.extend_from_slice(b"mdat");
        assert_eq!(read_box_header(&to_end, 0), BoxHeader::ToEnd);

        // Une taille nulle avec un type entièrement nul est un bourrage, pas
        // une boîte allant jusqu'à la fin.
        assert_eq!(read_box_header(&[0u8; 16], 0), BoxHeader::Invalid);
    }

    #[test]
    fn validates_complete_mp4() {
        let mut mp4 = box_bytes(b"ftyp", &[0u8; 8]);
        mp4.extend(box_bytes(b"mdat", &[0u8; 16]));
        assert!(mp4_is_complete(&mp4));

        // Une seule boîte `ftyp` ne suffit pas.
        assert!(!mp4_is_complete(&box_bytes(b"ftyp", &[0u8; 8])));

        // En-tête incorrect.
        assert!(!mp4_is_complete(&box_bytes(b"free", &[0u8; 8])));
    }

    #[test]
    fn validates_complete_avi() {
        let body = b"AVI LIST\x10\x00\x00\x00hdrl";
        let mut avi = b"RIFF".to_vec();
        avi.extend_from_slice(&(body.len() as u32).to_le_bytes());
        avi.extend_from_slice(body);
        assert!(avi_is_complete(&avi));

        // Taille annoncée incohérente avec le contenu.
        let mut truncated = avi.clone();
        truncated.push(0);
        assert!(!avi_is_complete(&truncated));
    }
}
