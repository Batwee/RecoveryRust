//! Lecture légère de la date de prise de vue EXIF d'une photo JPEG.
//!
//! Le module ne lit que l'en-tête du fichier : il parcourt les segments JPEG
//! jusqu'au premier `SOS`, s'arrête au segment `APP1` marqué « Exif », puis
//! interprète le répertoire TIFF (IFD) pour y trouver la date de prise de vue
//! (`DateTimeOriginal`, à défaut `DateTimeDigitized`, puis `DateTime`). Toutes
//! les lectures sont bornées : un en-tête absent, corrompu ou tronqué donne
//! simplement `None`, sans erreur.

/// Nombre maximal de segments JPEG examinés avant d'abandonner.
const MAX_SEGMENTS: usize = 256;

/// Nombre maximal d'entrées lues dans un répertoire TIFF (garde-fou).
const MAX_ENTRIES: usize = 4096;

/// Extrait la date de prise de vue EXIF au format `AAAAMMJJ`.
///
/// Retourne `None` si le fichier n'est pas un JPEG, ne contient pas de bloc
/// EXIF exploitable, ou si la date est absente ou invalide.
pub fn capture_date(data: &[u8]) -> Option<String> {
    read_date(exif_tiff(data)?)
}

/// Repère le bloc TIFF d'un segment `APP1` « Exif » et le renvoie.
///
/// Parcourt les segments JPEG depuis le `SOI` et s'arrête au `SOS` : le bloc
/// EXIF précède toujours le flux entropique. Un nombre borné de segments est
/// examiné pour rester léger même sur un fichier mal formé.
fn exif_tiff(data: &[u8]) -> Option<&[u8]> {
    if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 {
        return None;
    }
    let mut pos = 2usize;
    let mut segments = 0usize;
    while pos + 4 <= data.len() {
        if data[pos] != 0xFF {
            return None;
        }
        let marker = data[pos + 1];
        pos += 2;
        // Marqueurs autonomes (sans longueur) : RST, TEM, SOI.
        if marker == 0x01 || marker == 0xD8 || (0xD0..=0xD7).contains(&marker) {
            continue;
        }
        // Fin du fichier ou début du flux entropique : plus d'EXIF possible.
        if marker == 0xD9 || marker == 0xDA {
            return None;
        }
        let length = u16::from_be_bytes([data[pos], data[pos + 1]]) as usize;
        if length < 2 || pos + length > data.len() {
            return None;
        }
        let payload = &data[pos + 2..pos + length];
        if marker == 0xE1 && payload.len() >= 6 && &payload[..6] == b"Exif\0\0" {
            return Some(&payload[6..]);
        }
        pos += length;
        segments += 1;
        if segments >= MAX_SEGMENTS {
            return None;
        }
    }
    None
}

/// Entrée de répertoire TIFF (12 octets : tag, type, nombre, valeur/offset).
struct Entry {
    count: u32,
    value: u32,
}

/// Interprète le bloc TIFF et en extrait la date de prise de vue.
fn read_date(tiff: &[u8]) -> Option<String> {
    if tiff.len() < 8 {
        return None;
    }
    let big = match &tiff[0..2] {
        b"II" => false,
        b"MM" => true,
        _ => return None,
    };
    if read_u16(tiff, 2, big)? != 42 {
        return None;
    }
    let ifd0 = read_u32(tiff, 4, big)? as usize;

    // Date prioritaire : DateTimeOriginal (0x9003) puis DateTimeDigitized
    // (0x9004), dans le sous-répertoire Exif pointé par 0x8769.
    if let Some(entry) = lookup(tiff, ifd0, big, 0x8769) {
        let exif_ifd = entry.value as usize;
        for tag in [0x9003u16, 0x9004] {
            if let Some(entry) = lookup(tiff, exif_ifd, big, tag) {
                if let Some(date) = ascii_date(tiff, &entry, big) {
                    return Some(date);
                }
            }
        }
    }
    // Repli : DateTime (0x0132) du répertoire principal.
    if let Some(entry) = lookup(tiff, ifd0, big, 0x0132) {
        if let Some(date) = ascii_date(tiff, &entry, big) {
            return Some(date);
        }
    }
    None
}

/// Cherche une entrée par son tag dans un répertoire TIFF.
fn lookup(tiff: &[u8], ifd: usize, big: bool, tag: u16) -> Option<Entry> {
    let count = read_u16(tiff, ifd, big)? as usize;
    if count > MAX_ENTRIES {
        return None;
    }
    for index in 0..count {
        let offset = ifd + 2 + index * 12;
        if read_u16(tiff, offset, big)? == tag {
            return Some(Entry {
                count: read_u32(tiff, offset + 4, big)?,
                value: read_u32(tiff, offset + 8, big)?,
            });
        }
    }
    None
}

/// Lit une date ASCII (« AAAA:MM:JJ … ») et la compacte en `AAAAMMJJ`.
fn ascii_date(tiff: &[u8], entry: &Entry, big: bool) -> Option<String> {
    let count = entry.count as usize;
    if count == 0 || count > 32 {
        return None;
    }
    let bytes: Vec<u8> = if count <= 4 {
        // Valeur stockée en ligne dans les quatre octets du champ.
        let raw = if big {
            entry.value.to_be_bytes()
        } else {
            entry.value.to_le_bytes()
        };
        raw[..count].to_vec()
    } else {
        let offset = entry.value as usize;
        tiff.get(offset..offset + count)?.to_vec()
    };
    compact(&String::from_utf8_lossy(&bytes))
}

/// Compacte « AAAA:MM:JJ HH:MM:SS » en « AAAAMMJJ ».
fn compact(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    if bytes.len() < 10 {
        return None;
    }
    let digits = |range: std::ops::Range<usize>| range.into_iter().all(|i| bytes[i].is_ascii_digit());
    if !(digits(0..4) && digits(5..7) && digits(8..10)) {
        return None;
    }
    Some(format!("{}{}{}", &text[0..4], &text[5..7], &text[8..10]))
}

/// Lit un entier 16 bits selon l'ordre des octets du bloc TIFF.
fn read_u16(data: &[u8], offset: usize, big: bool) -> Option<u16> {
    let bytes = data.get(offset..offset + 2)?;
    Some(if big {
        u16::from_be_bytes([bytes[0], bytes[1]])
    } else {
        u16::from_le_bytes([bytes[0], bytes[1]])
    })
}

/// Lit un entier 32 bits selon l'ordre des octets du bloc TIFF.
fn read_u32(data: &[u8], offset: usize, big: bool) -> Option<u32> {
    let bytes = data.get(offset..offset + 4)?;
    Some(if big {
        u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
    } else {
        u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Construit un JPEG minimal (little-endian) portant la date donnée en
    /// `DateTimeOriginal`.
    fn jpeg_with_exif(date: &str) -> Vec<u8> {
        let mut tiff = Vec::new();
        tiff.extend_from_slice(b"II");
        tiff.extend_from_slice(&42u16.to_le_bytes());
        tiff.extend_from_slice(&8u32.to_le_bytes()); // IFD0 à l'offset 8

        // IFD0 : une entrée 0x8769 (pointeur ExifIFD) ; ExifIFD à l'offset 26.
        tiff.extend_from_slice(&1u16.to_le_bytes());
        tiff.extend_from_slice(&0x8769u16.to_le_bytes());
        tiff.extend_from_slice(&4u16.to_le_bytes());
        tiff.extend_from_slice(&1u32.to_le_bytes());
        tiff.extend_from_slice(&26u32.to_le_bytes());
        tiff.extend_from_slice(&0u32.to_le_bytes());

        // ExifIFD : une entrée 0x9003 (DateTimeOriginal) ; chaîne à l'offset 44.
        tiff.extend_from_slice(&1u16.to_le_bytes());
        tiff.extend_from_slice(&0x9003u16.to_le_bytes());
        tiff.extend_from_slice(&2u16.to_le_bytes());
        tiff.extend_from_slice(&20u32.to_le_bytes());
        tiff.extend_from_slice(&44u32.to_le_bytes());
        tiff.extend_from_slice(&0u32.to_le_bytes());

        // Chaîne « AAAA:MM:JJ HH:MM:SS\0 » (20 octets).
        let mut text = date.as_bytes().to_vec();
        text.push(0);
        text.resize(20, 0);
        tiff.extend_from_slice(&text);

        let mut app1 = b"Exif\0\0".to_vec();
        app1.extend_from_slice(&tiff);

        let mut jpeg = vec![0xFF, 0xD8];
        jpeg.extend_from_slice(&[0xFF, 0xE1]);
        jpeg.extend_from_slice(&((app1.len() + 2) as u16).to_be_bytes());
        jpeg.extend_from_slice(&app1);
        jpeg.extend_from_slice(&[0xFF, 0xD9]);
        jpeg
    }

    #[test]
    fn reads_datetime_original() {
        let jpeg = jpeg_with_exif("2024:03:12 15:04:05");
        assert_eq!(capture_date(&jpeg).as_deref(), Some("20240312"));
    }

    #[test]
    fn ignores_files_without_exif() {
        let jpeg = vec![0xFF, 0xD8, 0xFF, 0xD9];
        assert_eq!(capture_date(&jpeg), None);
    }

    #[test]
    fn rejects_non_jpeg() {
        assert_eq!(capture_date(b"pas un jpeg"), None);
    }

    #[test]
    fn survives_truncated_tiff() {
        // Bloc EXIF annoncé mais TIFF tronqué : aucune panique, aucune date.
        let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE1];
        let payload = b"Exif\0\0II";
        jpeg.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
        jpeg.extend_from_slice(payload);
        jpeg.extend_from_slice(&[0xFF, 0xD9]);
        assert_eq!(capture_date(&jpeg), None);
    }
}
