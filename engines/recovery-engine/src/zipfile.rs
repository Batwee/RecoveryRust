//! Lecture minimale d'archives ZIP, utilisée pour les conteneurs OOXML
//! (documents Word `.docx` et classeurs Excel `.xlsx`) et OpenDocument
//! (documents `.odt` et classeurs `.ods`).
//!
//! Le moteur n'a jamais besoin de décompresser les archives : pour reconnaître
//! un document Word, Excel, odt ou ods, il suffit de localiser la fin de
//! l'archive (enregistrement « End Of Central Directory ») puis de parcourir le
//! répertoire central, dont les noms d'entrées sont stockés en clair, et — pour
//! les formats OpenDocument — de lire l'entrée `mimetype` placée en tête. Cela
//! reste très rapide et permet surtout de distinguer un vrai document d'une
//! archive ZIP quelconque, sans se fier aux seuls octets de tête.

/// Signature d'une entrée locale ZIP (`PK\x03\x04`).
pub const LOCAL_HEADER: [u8; 4] = [0x50, 0x4B, 0x03, 0x04];

/// Signature de l'enregistrement de fin de répertoire central (`PK\x05\x06`).
pub const END_OF_CENTRAL_DIR: [u8; 4] = [0x50, 0x4B, 0x05, 0x06];

/// Signature d'une entrée du répertoire central (`PK\x01\x02`).
const CENTRAL_HEADER: [u8; 4] = [0x50, 0x4B, 0x01, 0x02];

/// Taille fixe de l'enregistrement de fin de répertoire central, commentaire exclu.
pub const EOCD_MIN_LEN: usize = 22;

/// Taille fixe d'une entrée de répertoire central (champs variables exclus).
const CENTRAL_MIN_LEN: usize = 46;

/// Résultat de la recherche de la fin d'une archive ZIP.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ZipEnd {
    /// Fin d'archive trouvée : index de fin (exclu) dans le tampon analysé.
    Found(usize),
    /// Signature de fin trouvée mais tampon trop court pour la lire en entier.
    NeedMore,
    /// Aucune fin d'archive dans le tampon analysé.
    Missing,
}

/// Cherche la fin d'une archive ZIP dans `buf`.
///
/// La fin correspond à la fin de l'enregistrement « End Of Central Directory »,
/// commentaire d'archive compris.
pub fn find_end(buf: &[u8]) -> ZipEnd {
    let position = match find_bytes(buf, &END_OF_CENTRAL_DIR) {
        Some(position) => position,
        None => return ZipEnd::Missing,
    };
    if position + EOCD_MIN_LEN > buf.len() {
        return ZipEnd::NeedMore;
    }
    let comment_len =
        u16::from_le_bytes([buf[position + 20], buf[position + 21]]) as usize;
    let end = position + EOCD_MIN_LEN + comment_len;
    if end <= buf.len() {
        ZipEnd::Found(end)
    } else {
        ZipEnd::NeedMore
    }
}

/// Description d'une entrée du répertoire central d'une archive ZIP.
struct CentralEntry {
    /// Nom de l'entrée.
    name: String,
    /// Méthode de compression (0 = stockée, 8 = deflate).
    method: u16,
    /// Taille des données compressées.
    compressed_size: usize,
    /// Offset de l'en-tête local correspondant.
    local_offset: usize,
}

/// Liste les entrées du répertoire central d'une archive ZIP complète.
///
/// Retourne `None` si la structure du répertoire central est incohérente.
fn central_entries(data: &[u8]) -> Option<Vec<CentralEntry>> {
    let eocd = find_bytes(data, &END_OF_CENTRAL_DIR)?;
    if eocd + EOCD_MIN_LEN > data.len() {
        return None;
    }
    let total = u16::from_le_bytes([data[eocd + 10], data[eocd + 11]]) as usize;
    let central_offset = u32::from_le_bytes([
        data[eocd + 16],
        data[eocd + 17],
        data[eocd + 18],
        data[eocd + 19],
    ]) as usize;

    let mut entries = Vec::with_capacity(total);
    let mut position = central_offset;
    for _ in 0..total {
        if position + CENTRAL_MIN_LEN > data.len() {
            return None;
        }
        if data[position..position + 4] != CENTRAL_HEADER {
            return None;
        }
        let method = u16::from_le_bytes([data[position + 10], data[position + 11]]);
        let compressed_size = u32::from_le_bytes([
            data[position + 20],
            data[position + 21],
            data[position + 22],
            data[position + 23],
        ]) as usize;
        let name_len = u16::from_le_bytes([data[position + 28], data[position + 29]]) as usize;
        let extra_len = u16::from_le_bytes([data[position + 30], data[position + 31]]) as usize;
        let comment_len =
            u16::from_le_bytes([data[position + 32], data[position + 33]]) as usize;
        let local_offset = u32::from_le_bytes([
            data[position + 42],
            data[position + 43],
            data[position + 44],
            data[position + 45],
        ]) as usize;
        let name_start = position + CENTRAL_MIN_LEN;
        if name_start + name_len > data.len() {
            return None;
        }
        entries.push(CentralEntry {
            name: String::from_utf8_lossy(&data[name_start..name_start + name_len]).into_owned(),
            method,
            compressed_size,
            local_offset,
        });
        position = name_start + name_len + extra_len + comment_len;
    }
    Some(entries)
}

/// Liste les noms des entrées d'une archive ZIP complète.
///
/// Retourne `None` si la structure du répertoire central est incohérente.
pub fn entry_names(data: &[u8]) -> Option<Vec<String>> {
    central_entries(data).map(|entries| entries.into_iter().map(|entry| entry.name).collect())
}

/// Lit le contenu d'une entrée nommée d'une archive ZIP.
///
/// L'entrée est localisée par le répertoire central (seule source fiable des
/// tailles), puis son contenu est extrait : tel quel s'il est stocké, sinon
/// décompressé en DEFLATE. La décompression est bornée à `max_output` octets
/// pour ne jamais allouer de façon disproportionnée. Retourne `None` si
/// l'entrée est absente, utilise une méthode non prise en charge, dépasse la
/// borne ou est corrompue.
pub fn read_entry(data: &[u8], name: &str, max_output: usize) -> Option<Vec<u8>> {
    let entry = central_entries(data)?
        .into_iter()
        .find(|entry| entry.name == name)?;
    if entry.compressed_size > max_output {
        return None;
    }
    if entry.local_offset + 30 > data.len() || data[entry.local_offset..entry.local_offset + 4] != LOCAL_HEADER
    {
        return None;
    }
    let name_len =
        u16::from_le_bytes([data[entry.local_offset + 26], data[entry.local_offset + 27]]) as usize;
    let extra_len =
        u16::from_le_bytes([data[entry.local_offset + 28], data[entry.local_offset + 29]]) as usize;
    let start = entry.local_offset + 30 + name_len + extra_len;
    let end = start.checked_add(entry.compressed_size)?;
    if end > data.len() {
        return None;
    }
    let compressed = &data[start..end];
    match entry.method {
        0 => Some(compressed.to_vec()),
        8 => crate::inflate::inflate(compressed, max_output),
        _ => None,
    }
}

/// Lit le contenu de l'entrée `mimetype` d'une archive OpenDocument.
///
/// La spécification OpenDocument impose que `mimetype` soit la **première**
/// entrée de l'archive, stockée sans compression : son contenu suit alors
/// immédiatement son en-tête local, ce qui permet de le lire sans décompresser
/// l'archive. Retourne `None` si la première entrée n'est pas `mimetype` ou si
/// la structure est incohérente.
pub fn mimetype(data: &[u8]) -> Option<&[u8]> {
    // En-tête local (30 octets fixes) : signature, version, drapeaux, méthode,
    // heure, date, CRC, taille compressée, taille décompressée, longueur du nom,
    // longueur du champ « extra ».
    if data.len() < 30 || data[..4] != LOCAL_HEADER {
        return None;
    }
    let method = u16::from_le_bytes([data[8], data[9]]);
    let compressed_size = u32::from_le_bytes([data[18], data[19], data[20], data[21]]) as usize;
    let name_len = u16::from_le_bytes([data[26], data[27]]) as usize;
    let extra_len = u16::from_le_bytes([data[28], data[29]]) as usize;

    let name_start = 30usize;
    let name_end = name_start.checked_add(name_len)?;
    if name_end + extra_len > data.len() || &data[name_start..name_end] != b"mimetype" {
        return None;
    }
    // Le mimetype doit être stocké (méthode 0) : la taille compressée est alors
    // la taille réelle du contenu.
    if method != 0 {
        return None;
    }
    let content_start = name_end + extra_len;
    let content_end = content_start.checked_add(compressed_size)?;
    if content_end > data.len() {
        return None;
    }
    Some(&data[content_start..content_end])
}

/// Recherche la première occurrence de `needle` dans `haystack`.
fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|window| window == needle)
}

/// Construit une archive ZIP minimale « stored » (sans compression).
#[cfg(test)]
pub(crate) fn sample_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, content) in entries {
        let offset = out.len() as u32;
        let crc = crc32fast::hash(content);
        let size = content.len() as u32;

        out.extend_from_slice(&LOCAL_HEADER);
        out.extend_from_slice(&20u16.to_le_bytes()); // version requise
        out.extend_from_slice(&0u16.to_le_bytes()); // drapeaux
        out.extend_from_slice(&0u16.to_le_bytes()); // méthode (stored)
        out.extend_from_slice(&0u16.to_le_bytes()); // heure
        out.extend_from_slice(&0u16.to_le_bytes()); // date
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(content);

        central.extend_from_slice(&CENTRAL_HEADER);
        central.extend_from_slice(&20u16.to_le_bytes()); // version créatrice
        central.extend_from_slice(&20u16.to_le_bytes()); // version requise
        central.extend_from_slice(&0u16.to_le_bytes()); // drapeaux
        central.extend_from_slice(&0u16.to_le_bytes()); // méthode
        central.extend_from_slice(&0u16.to_le_bytes()); // heure
        central.extend_from_slice(&0u16.to_le_bytes()); // date
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&(name.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes()); // extra
        central.extend_from_slice(&0u16.to_le_bytes()); // commentaire
        central.extend_from_slice(&0u16.to_le_bytes()); // disque de départ
        central.extend_from_slice(&0u16.to_le_bytes()); // attributs internes
        central.extend_from_slice(&0u32.to_le_bytes()); // attributs externes
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name.as_bytes());
    }
    let central_offset = out.len() as u32;
    let central_size = central.len() as u32;
    out.extend_from_slice(&central);

    out.extend_from_slice(&END_OF_CENTRAL_DIR);
    out.extend_from_slice(&0u16.to_le_bytes()); // numéro de disque
    out.extend_from_slice(&0u16.to_le_bytes()); // disque du répertoire central
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&central_size.to_le_bytes());
    out.extend_from_slice(&central_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // longueur du commentaire
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_archive_end() {
        let zip = sample_zip(&[("a.txt", b"bonjour")]);
        assert_eq!(find_end(&zip), ZipEnd::Found(zip.len()));
    }

    #[test]
    fn missing_end_when_not_a_zip() {
        assert_eq!(find_end(b"pas une archive"), ZipEnd::Missing);
    }

    #[test]
    fn lists_entry_names() {
        let zip = sample_zip(&[("[Content_Types].xml", b"<x/>"), ("word/document.xml", b"<w/>")]);
        let names = entry_names(&zip).expect("entrées");
        assert_eq!(names, vec!["[Content_Types].xml", "word/document.xml"]);
    }

    #[test]
    fn truncated_end_needs_more_data() {
        let zip = sample_zip(&[("a.txt", b"bonjour")]);
        let truncated = &zip[..zip.len() - 4];
        assert_eq!(find_end(truncated), ZipEnd::NeedMore);
    }

    #[test]
    fn reads_opendocument_mimetype() {
        let odt = sample_zip(&[
            ("mimetype", b"application/vnd.oasis.opendocument.text"),
            ("content.xml", b"<office/>"),
        ]);
        assert_eq!(
            mimetype(&odt),
            Some(b"application/vnd.oasis.opendocument.text".as_slice())
        );
    }

    #[test]
    fn mimetype_absent_when_first_entry_differs() {
        // `mimetype` doit être la première entrée de l'archive pour être lue.
        let zip = sample_zip(&[("content.xml", b"<office/>"), ("mimetype", b"x")]);
        assert_eq!(mimetype(&zip), None);
    }
}
