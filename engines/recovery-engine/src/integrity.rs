//! Vérification d'intégrité des fichiers récupérés.
//!
//! Le moteur ne présente jamais un fichier comme correctement récupéré sans
//! vérification structurelle : chaque fichier est analysé (en-tête, pied,
//! cohérence des blocs pour PNG) avant d'être signalé comme vérifié.

use crate::jpeg::{validate_structure, JpegScanner};
use crate::mp3;
use crate::signature::CarveFormat;
use crate::videofile;
use crate::zipfile;

/// État d'intégrité d'un fichier récupéré.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IntegrityStatus {
    /// En-tête et pied valides, structure cohérente.
    Verified,
    /// Fichier tronqué : la fin attendue n'a pas été trouvée.
    Incomplete,
    /// En-tête présent mais structure incohérente.
    Suspect,
}

impl IntegrityStatus {
    /// Libellé français destiné à l'interface.
    pub const fn label(self) -> &'static str {
        match self {
            IntegrityStatus::Verified => "Vérifié",
            IntegrityStatus::Incomplete => "Incomplet",
            IntegrityStatus::Suspect => "Douteux",
        }
    }
}

/// Vérifie un fichier récupéré.
///
/// `complete` indique si la séquence de fin a été détectée pendant le carving.
pub fn verify(format: CarveFormat, data: &[u8], complete: bool) -> IntegrityStatus {
    if !complete {
        return IntegrityStatus::Incomplete;
    }
    match format {
        CarveFormat::Jpeg => verify_jpeg(data),
        CarveFormat::Png => verify_png(data),
        CarveFormat::Pdf => verify_pdf(data),
        CarveFormat::Docx | CarveFormat::Xlsx => verify_ooxml(data, format),
        CarveFormat::Odt | CarveFormat::Ods => verify_opendocument(data, format),
        CarveFormat::Mp4 => verify_mp4(data),
        CarveFormat::Avi => verify_avi(data),
        CarveFormat::Mp3 => verify_mp3(data),
        _ => IntegrityStatus::Suspect,
    }
}

/// Vérifie un JPEG en s'appuyant sur l'analyse syntaxique réelle du format :
/// l'image n'est valide que si son en-tête est exploitable (séquence de
/// marqueurs reconnus, tables `DHT` et trame `SOF0` cohérentes, `SOS` présent)
/// puis qu'un véritable marqueur de fin (EOI) clôt exactement les données.
///
/// S'appuyer sur le même analyseur que le carving garantit que la détection de
/// fin et la validation d'intégrité ne peuvent pas diverger (une vignette EXIF
/// imbriquée ne doit jamais être prise pour la fin de l'image).
fn verify_jpeg(data: &[u8]) -> IntegrityStatus {
    if !validate_structure(data) {
        return IntegrityStatus::Suspect;
    }
    let mut scanner = JpegScanner::new();
    match scanner.scan(data) {
        Some(end) if end == data.len() && scanner.saw_sos() => IntegrityStatus::Verified,
        _ => IntegrityStatus::Suspect,
    }
}

/// Vérifie un PNG : signature, enchaînement de chunks, CRC de chaque chunk,
/// premier chunk IHDR et dernier chunk IEND.
fn verify_png(data: &[u8]) -> IntegrityStatus {
    const SIGNATURE: [u8; 8] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
    if data.len() < 8 || data[..8] != SIGNATURE {
        return IntegrityStatus::Suspect;
    }

    let mut i = 8usize;
    let mut first = true;
    while i + 12 <= data.len() {
        let len = u32::from_be_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]) as usize;
        let chunk_type = &data[i + 4..i + 8];
        let crc_offset = i + 8 + len;
        if crc_offset + 4 > data.len() {
            return IntegrityStatus::Suspect;
        }

        let stored_crc = u32::from_be_bytes([
            data[crc_offset],
            data[crc_offset + 1],
            data[crc_offset + 2],
            data[crc_offset + 3],
        ]);
        let computed_crc = crc32fast::hash(&data[i + 4..crc_offset]);
        if stored_crc != computed_crc {
            return IntegrityStatus::Suspect;
        }

        if first && chunk_type != b"IHDR" {
            return IntegrityStatus::Suspect;
        }
        first = false;

        if chunk_type == b"IEND" {
            return IntegrityStatus::Verified;
        }
        i = crc_offset + 4;
    }

    IntegrityStatus::Suspect
}

/// Vérifie un PDF : l'en-tête `%PDF-` doit ouvrir le fichier et le marqueur de
/// fin `%%EOF` doit le clôturer (un saut de ligne final éventuel est toléré).
fn verify_pdf(data: &[u8]) -> IntegrityStatus {
    if !data.starts_with(b"%PDF-") {
        return IntegrityStatus::Suspect;
    }
    let mut end = data.len();
    while end > 0 && matches!(data[end - 1], b'\n' | b'\r' | b' ' | b'\t' | 0) {
        end -= 1;
    }
    if data[..end].ends_with(b"%%EOF") {
        IntegrityStatus::Verified
    } else {
        IntegrityStatus::Suspect
    }
}

/// Vérifie une vidéo MP4 : la suite de boîtes ISO-BMFF doit couvrir exactement
/// tous les octets et débuter par une boîte `ftyp`, avec au moins une autre
/// boîte (une boîte `ftyp` isolée est une simple coïncidence de données).
fn verify_mp4(data: &[u8]) -> IntegrityStatus {
    if videofile::mp4_is_complete(data) {
        IntegrityStatus::Verified
    } else {
        IntegrityStatus::Suspect
    }
}

/// Vérifie une vidéo AVI : la taille annoncée par l'en-tête RIFF doit
/// correspondre exactement au nombre d'octets du fichier extrait.
fn verify_avi(data: &[u8]) -> IntegrityStatus {
    if videofile::avi_is_complete(data) {
        IntegrityStatus::Verified
    } else {
        IntegrityStatus::Suspect
    }
}

/// Vérifie un flux MP3 : une suite de trames valides couvrant exactement les
/// octets extraits, un éventuel tag ID3v2 en tête et un éventuel tag ID3v1 en
/// queue étant tolérés.
fn verify_mp3(data: &[u8]) -> IntegrityStatus {
    if mp3::is_complete_stream(data) {
        IntegrityStatus::Verified
    } else {
        IntegrityStatus::Suspect
    }
}

/// Vérifie un document OOXML (Word/Excel) en inspectant le contenu de son
/// conteneur ZIP : les noms des entrées du répertoire central doivent
/// correspondre au format attendu. Un simple ZIP ne passe donc pas pour un
/// document.
fn verify_ooxml(data: &[u8], format: CarveFormat) -> IntegrityStatus {
    match zipfile::entry_names(data) {
        Some(names) if has_content_types(&names) && has_office_part(&names, format) => {
            IntegrityStatus::Verified
        }
        _ => IntegrityStatus::Suspect,
    }
}

/// Vérifie un document OpenDocument (ODT/ODS) en lisant le type déclaré dans
/// l'entrée `mimetype` de l'archive : la première entrée d'un document
/// OpenDocument authentique est `mimetype`, stockée sans compression, et son
/// contenu identifie précisément le format. Une archive ZIP quelconque ne
/// passera donc pas pour un document LibreOffice/OpenOffice.
fn verify_opendocument(data: &[u8], format: CarveFormat) -> IntegrityStatus {
    match classify_opendocument(data) {
        Some(detected) if detected == format => IntegrityStatus::Verified,
        _ => IntegrityStatus::Suspect,
    }
}

/// Détermine le format OOXML réel d'une archive ZIP d'après son contenu.
///
/// Retourne `None` si l'archive n'est ni un document Word ni un classeur Excel
/// (archive ZIP quelconque, PowerPoint, conteneur corrompu…).
pub fn classify_ooxml(data: &[u8]) -> Option<CarveFormat> {
    let names = zipfile::entry_names(data)?;
    if !has_content_types(&names) {
        return None;
    }
    if names.iter().any(|name| name.starts_with("xl/")) {
        return Some(CarveFormat::Xlsx);
    }
    if names.iter().any(|name| name.starts_with("word/")) {
        return Some(CarveFormat::Docx);
    }
    None
}

/// Détermine le format OpenDocument réel d'une archive ZIP d'après le type
/// déclaré dans l'entrée `mimetype` (première entrée, stockée sans compression).
///
/// Retourne `None` si l'archive n'est ni un document texte (ODT) ni un classeur
/// (ODS) OpenDocument (archive ZIP quelconque, autre type ODF, conteneur
/// corrompu…).
pub fn classify_opendocument(data: &[u8]) -> Option<CarveFormat> {
    match zipfile::mimetype(data)? {
        b"application/vnd.oasis.opendocument.text" => Some(CarveFormat::Odt),
        b"application/vnd.oasis.opendocument.spreadsheet" => Some(CarveFormat::Ods),
        _ => None,
    }
}

/// Détermine le format réel d'une archive ZIP de document (OOXML ou
/// OpenDocument) d'après son contenu.
///
/// Retourne `None` pour toute archive ZIP qui n'est pas un document reconnu
/// (archive quelconque, autre format bureautique, conteneur corrompu…).
pub fn classify_zip_document(data: &[u8]) -> Option<CarveFormat> {
    classify_ooxml(data).or_else(|| classify_opendocument(data))
}

/// Vrai si le manifeste OOXML `[Content_Types].xml` est présent.
fn has_content_types(names: &[String]) -> bool {
    names.iter().any(|name| name == "[Content_Types].xml")
}

/// Vrai si la partie propre au format (dossier `word/` ou `xl/`) est présente.
fn has_office_part(names: &[String], format: CarveFormat) -> bool {
    match format {
        CarveFormat::Docx => names.iter().any(|name| name.starts_with("word/")),
        CarveFormat::Xlsx => names.iter().any(|name| name.starts_with("xl/")),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zipfile::sample_zip;

    #[test]
    fn truncated_file_is_incomplete() {
        assert_eq!(
            verify(CarveFormat::Jpeg, &[0xFF, 0xD8], false),
            IntegrityStatus::Incomplete
        );
    }

    #[test]
    fn rejects_wrong_header() {
        assert_eq!(
            verify(CarveFormat::Jpeg, &[0x00, 0x00, 0x00, 0x00], true),
            IntegrityStatus::Suspect
        );
    }

    #[test]
    fn classifies_word_and_excel_containers() {
        let docx = sample_zip(&[
            ("[Content_Types].xml", b"<Types/>"),
            ("word/document.xml", b"<w:document/>"),
        ]);
        let xlsx = sample_zip(&[
            ("[Content_Types].xml", b"<Types/>"),
            ("xl/workbook.xml", b"<workbook/>"),
        ]);
        assert_eq!(classify_ooxml(&docx), Some(CarveFormat::Docx));
        assert_eq!(classify_ooxml(&xlsx), Some(CarveFormat::Xlsx));
        assert_eq!(classify_ooxml(b"PK\x03\x04 pas un zip"), None);
    }

    #[test]
    fn plain_zip_is_not_a_document() {
        let zip = sample_zip(&[("notes.txt", b"contenu"), ("image.png", b"x")]);
        assert_eq!(classify_ooxml(&zip), None);
        assert_eq!(
            verify(CarveFormat::Docx, &zip, true),
            IntegrityStatus::Suspect
        );
    }

    #[test]
    fn verifies_valid_containers() {
        let docx = sample_zip(&[
            ("[Content_Types].xml", b"<Types/>"),
            ("word/document.xml", b"<w:document/>"),
        ]);
        assert_eq!(verify(CarveFormat::Docx, &docx, true), IntegrityStatus::Verified);
    }

    #[test]
    fn classifies_opendocument_containers() {
        let odt = sample_zip(&[
            ("mimetype", b"application/vnd.oasis.opendocument.text"),
            ("content.xml", b"<office/>"),
        ]);
        let ods = sample_zip(&[
            ("mimetype", b"application/vnd.oasis.opendocument.spreadsheet"),
            ("content.xml", b"<office/>"),
        ]);
        assert_eq!(classify_opendocument(&odt), Some(CarveFormat::Odt));
        assert_eq!(classify_opendocument(&ods), Some(CarveFormat::Ods));
        // Type ODF non pris en charge (présentation) : pas reconnu.
        let odp = sample_zip(&[
            ("mimetype", b"application/vnd.oasis.opendocument.presentation"),
            ("content.xml", b"<office/>"),
        ]);
        assert_eq!(classify_opendocument(&odp), None);
    }

    #[test]
    fn verifies_valid_opendocument() {
        let odt = sample_zip(&[
            ("mimetype", b"application/vnd.oasis.opendocument.text"),
            ("content.xml", b"<office/>"),
        ]);
        assert_eq!(verify(CarveFormat::Odt, &odt, true), IntegrityStatus::Verified);
        // Le format attendu doit correspondre au type déclaré.
        assert_eq!(verify(CarveFormat::Ods, &odt, true), IntegrityStatus::Suspect);
    }

    #[test]
    fn plain_zip_is_not_an_opendocument() {
        let zip = sample_zip(&[("notes.txt", b"contenu"), ("image.png", b"x")]);
        assert_eq!(classify_opendocument(&zip), None);
        assert_eq!(
            verify(CarveFormat::Odt, &zip, true),
            IntegrityStatus::Suspect
        );
    }

    #[test]
    fn classifies_zip_document_across_ooxml_and_opendocument() {
        let docx = sample_zip(&[
            ("[Content_Types].xml", b"<Types/>"),
            ("word/document.xml", b"<w:document/>"),
        ]);
        let ods = sample_zip(&[
            ("mimetype", b"application/vnd.oasis.opendocument.spreadsheet"),
            ("content.xml", b"<office/>"),
        ]);
        assert_eq!(classify_zip_document(&docx), Some(CarveFormat::Docx));
        assert_eq!(classify_zip_document(&ods), Some(CarveFormat::Ods));
        assert_eq!(
            classify_zip_document(b"PK\x03\x04 pas un zip"),
            None
        );
    }

    #[test]
    fn verifies_valid_pdf() {
        let pdf = b"%PDF-1.7\n1 0 obj\n<<>>\nendobj\ntrailer\n<<>>\n%%EOF\n";
        assert_eq!(verify(CarveFormat::Pdf, pdf, true), IntegrityStatus::Verified);
    }

    #[test]
    fn rejects_pdf_without_header_or_end_marker() {
        assert_eq!(
            verify(CarveFormat::Pdf, b"pas un document pdf", true),
            IntegrityStatus::Suspect
        );
        assert_eq!(
            verify(CarveFormat::Pdf, b"%PDF-1.4 sans marqueur de fin", true),
            IntegrityStatus::Suspect
        );
    }

    /// Construit un segment JPEG (marqueur + longueur + contenu).
    fn segment(marker: u8, payload: &[u8]) -> Vec<u8> {
        let mut bytes = vec![0xFF, marker];
        bytes.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
        bytes.extend_from_slice(payload);
        bytes
    }

    /// JPEG synthétique complet : en-tête exploitable (`DQT`, `SOF0`, `SOS`) et
    /// marqueur de fin (EOI) clôturant exactement les données.
    fn valid_jpeg() -> Vec<u8> {
        let mut jpeg = vec![0xFF, 0xD8]; // SOI
        jpeg.extend(segment(0xDB, &[0x00; 65])); // DQT
        jpeg.extend(segment(
            0xC0,
            &[0x08, 0x00, 0x10, 0x00, 0x10, 0x01, 0x01, 0x11, 0x00],
        )); // SOF0
        jpeg.extend(segment(0xDA, &[0x01, 0x01, 0x00, 0x00, 0x3F, 0x00])); // SOS
        jpeg.extend_from_slice(&[0x11, 0xFF, 0x00, 0x22]); // flux entropique
        jpeg.extend_from_slice(&[0xFF, 0xD9]); // EOI
        jpeg
    }

    #[test]
    fn verifies_valid_jpeg() {
        assert_eq!(
            verify(CarveFormat::Jpeg, &valid_jpeg(), true),
            IntegrityStatus::Verified
        );
    }

    #[test]
    fn truncated_jpeg_without_eoi_is_incomplete() {
        // Fin coupée : le marqueur EOI a disparu, le carving n'a donc pas pu
        // confirmer la fin (`complete = false`).
        let jpeg = valid_jpeg();
        let truncated = &jpeg[..jpeg.len() - 2];
        assert_eq!(
            verify(CarveFormat::Jpeg, truncated, false),
            IntegrityStatus::Incomplete
        );
    }

    #[test]
    fn corrupted_jpeg_with_broken_middle_is_suspect() {
        // Marqueur inconnu inséré en plein milieu de l'en-tête : la structure
        // devient incohérente alors que le marqueur de fin est bien présent.
        let mut jpeg = vec![0xFF, 0xD8]; // SOI
        jpeg.extend(segment(0xDB, &[0x00; 65])); // DQT
        jpeg.extend_from_slice(&[0xFF, 0x02, 0x00, 0x02]); // marqueur inconnu
        jpeg.extend(segment(
            0xC0,
            &[0x08, 0x00, 0x10, 0x00, 0x10, 0x01, 0x01, 0x11, 0x00],
        ));
        jpeg.extend(segment(0xDA, &[0x01, 0x01, 0x00, 0x00, 0x3F, 0x00]));
        jpeg.extend_from_slice(&[0x11, 0xFF, 0xD9]);
        assert_eq!(
            verify(CarveFormat::Jpeg, &jpeg, true),
            IntegrityStatus::Suspect
        );
    }
}
