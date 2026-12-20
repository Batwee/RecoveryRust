//! Signatures de fichiers (magic bytes) utilisées pour la détection par carving.

/// Formats de fichiers pris en charge par le moteur.
///
/// Les images **JPEG/PNG**, les documents **PDF**, les documents **Word/Excel**
/// (conteneurs OOXML au format ZIP), les documents **LibreOffice/OpenOffice**
/// (`.odt`/`.ods`, conteneurs OpenDocument au format ZIP), les vidéos
/// **MP4/AVI** ainsi que l'audio **MP3** sont implémentés ; les autres formats
/// sont déclarés pour préparer l'ajout progressif.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum CarveFormat {
    /// JPEG (JFIF/EXIF).
    Jpeg,
    /// PNG.
    Png,
    /// GIF.
    Gif,
    /// PDF.
    Pdf,
    /// Archive ZIP.
    Zip,
    /// Document Word (DOCX, conteneur ZIP).
    Docx,
    /// Classeur Excel (XLSX, conteneur ZIP).
    Xlsx,
    /// Document texte LibreOffice/OpenOffice (ODT, conteneur ZIP OpenDocument).
    Odt,
    /// Classeur LibreOffice/OpenOffice (ODS, conteneur ZIP OpenDocument).
    Ods,
    /// Vidéo MP4 / QuickTime.
    Mp4,
    /// Vidéo AVI.
    Avi,
    /// Audio MP3.
    Mp3,
}

/// Tous les formats connus, dans l'ordre d'affichage.
pub const ALL_FORMATS: [CarveFormat; 12] = [
    CarveFormat::Jpeg,
    CarveFormat::Png,
    CarveFormat::Gif,
    CarveFormat::Pdf,
    CarveFormat::Zip,
    CarveFormat::Docx,
    CarveFormat::Xlsx,
    CarveFormat::Odt,
    CarveFormat::Ods,
    CarveFormat::Mp4,
    CarveFormat::Avi,
    CarveFormat::Mp3,
];

/// Grand type de fichiers, utilisé pour ranger les résultats dans des dossiers
/// distincts au moment de la récupération.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FormatCategory {
    /// Images (JPEG, PNG, GIF…).
    Images,
    /// Documents (Word, Excel, PDF…).
    Documents,
    /// Vidéos (MP4, AVI…).
    Videos,
    /// Fichiers audio (MP3…).
    Musiques,
}

impl FormatCategory {
    /// Nom du dossier de premier niveau associé à la catégorie.
    pub const fn directory(self) -> &'static str {
        match self {
            FormatCategory::Images => "Image",
            FormatCategory::Documents => "Documents",
            FormatCategory::Videos => "Videos",
            FormatCategory::Musiques => "Musiques",
        }
    }

    /// Toutes les catégories, dans l'ordre d'affichage.
    pub const ALL: [FormatCategory; 4] = [
        FormatCategory::Images,
        FormatCategory::Documents,
        FormatCategory::Videos,
        FormatCategory::Musiques,
    ];

    /// Libellé français destiné à l'interface.
    pub const fn label(self) -> &'static str {
        match self {
            FormatCategory::Images => "Image",
            FormatCategory::Documents => "Documents",
            FormatCategory::Videos => "Vidéos",
            FormatCategory::Musiques => "Musiques",
        }
    }
}

impl CarveFormat {
    /// Extension de fichier sans point.
    pub const fn extension(self) -> &'static str {
        match self {
            CarveFormat::Jpeg => "jpg",
            CarveFormat::Png => "png",
            CarveFormat::Gif => "gif",
            CarveFormat::Pdf => "pdf",
            CarveFormat::Zip => "zip",
            CarveFormat::Docx => "docx",
            CarveFormat::Xlsx => "xlsx",
            CarveFormat::Odt => "odt",
            CarveFormat::Ods => "ods",
            CarveFormat::Mp4 => "mp4",
            CarveFormat::Avi => "avi",
            CarveFormat::Mp3 => "mp3",
        }
    }

    /// Libellé français destiné à l'interface.
    pub const fn label(self) -> &'static str {
        match self {
            CarveFormat::Jpeg => "JPEG (.jpg)",
            CarveFormat::Png => "PNG (.png)",
            CarveFormat::Gif => "GIF (.gif)",
            CarveFormat::Pdf => "PDF (.pdf)",
            CarveFormat::Zip => "ZIP (.zip)",
            CarveFormat::Docx => "Word (.docx)",
            CarveFormat::Xlsx => "Excel (.xlsx)",
            CarveFormat::Odt => "OpenDocument Texte (.odt)",
            CarveFormat::Ods => "OpenDocument Classeur (.ods)",
            CarveFormat::Mp4 => "Vidéo MP4 (.mp4)",
            CarveFormat::Avi => "Vidéo AVI (.avi)",
            CarveFormat::Mp3 => "Audio MP3 (.mp3)",
        }
    }

    /// Vrai si le format est réellement pris en charge par le moteur.
    pub const fn implemented(self) -> bool {
        matches!(
            self,
            CarveFormat::Jpeg
                | CarveFormat::Png
                | CarveFormat::Pdf
                | CarveFormat::Docx
                | CarveFormat::Xlsx
                | CarveFormat::Odt
                | CarveFormat::Ods
                | CarveFormat::Mp4
                | CarveFormat::Avi
                | CarveFormat::Mp3
        )
    }

    /// Vrai si le format est un conteneur OOXML (ZIP : Word, Excel).
    pub const fn is_ooxml(self) -> bool {
        matches!(self, CarveFormat::Docx | CarveFormat::Xlsx)
    }

    /// Vrai si le format est un conteneur OpenDocument (ZIP : ODT, ODS).
    pub const fn is_opendocument(self) -> bool {
        matches!(self, CarveFormat::Odt | CarveFormat::Ods)
    }

    /// Vrai si le format est un document rangé dans une archive ZIP (OOXML ou
    /// OpenDocument) : sa fin se déduit du répertoire central de l'archive et
    /// son type réel est confirmé après lecture du contenu.
    pub const fn is_zip_container(self) -> bool {
        self.is_ooxml() || self.is_opendocument()
    }

    /// Vrai si le format est un conteneur vidéo dont la fin se déduit de la
    /// structure (boîtes MP4, taille RIFF AVI) et non d'un marqueur littéral.
    pub const fn is_video(self) -> bool {
        matches!(self, CarveFormat::Mp4 | CarveFormat::Avi)
    }

    /// Vrai si le format est un flux audio dont la fin se déduit de la
    /// structure (suite de trames MP3) et non d'un marqueur littéral.
    pub const fn is_audio(self) -> bool {
        matches!(self, CarveFormat::Mp3)
    }

    /// Grand type auquel appartient le format (Image, Documents, Vidéos…).
    pub const fn category(self) -> FormatCategory {
        match self {
            CarveFormat::Jpeg | CarveFormat::Png | CarveFormat::Gif => FormatCategory::Images,
            CarveFormat::Pdf | CarveFormat::Zip | CarveFormat::Docx | CarveFormat::Xlsx => {
                FormatCategory::Documents
            }
            CarveFormat::Odt | CarveFormat::Ods => FormatCategory::Documents,
            CarveFormat::Mp4 | CarveFormat::Avi => FormatCategory::Videos,
            CarveFormat::Mp3 => FormatCategory::Musiques,
        }
    }
}

/// Description d'une signature détectable.
pub struct Signature {
    /// Format associé.
    pub format: CarveFormat,
    /// Octets de tête (magic bytes).
    pub magic: &'static [u8],
    /// Masque associé à `magic` (même longueur) : un octet à `0xFF` impose
    /// l'égalité, un octet à `0x00` rend la position indifférente. Permet de
    /// décrire les en-têtes dont certains champs sont variables (taille de la
    /// première boîte MP4, taille RIFF d'un AVI).
    pub mask: &'static [u8],
    /// Taille maximale de fichier acceptée lors du carving (octets).
    pub max_size: u64,
}

/// Taille maximale par défaut d'un fichier récupéré (64 Mio).
pub const DEFAULT_MAX_FILE_SIZE: u64 = 64 * 1024 * 1024;

/// Masque « tout à fait identique » d'une signature littérale.
const FULL: u8 = 0xFF;

/// Octet indifférent dans un en-tête dont un champ est variable.
const ANY: u8 = 0x00;

/// Signatures actuellement prises en charge.
///
/// Word (`.docx`) et Excel (`.xlsx`) sont des conteneurs OOXML, et
/// LibreOffice/OpenOffice (`.odt`/`.ods`) des conteneurs OpenDocument : tous
/// partagent les mêmes octets de tête qu'une archive ZIP (`PK\x03\x04`). Le
/// format réel est déterminé après extraction, en inspectant le contenu de
/// l'archive.
///
/// Les vidéos débutent par des octets de tête dont un champ est variable :
/// MP4 par la taille de sa première boîte (4 octets) précédant `ftyp`, AVI par
/// la taille RIFF (4 octets) séparant `RIFF` de `AVI `. Le masque rend ces
/// champs indifférents tout en imposant les octets caractéristiques.
///
/// Le MP3 dispose de deux signatures : le tag ID3v2 (`ID3`) qui ouvre souvent
/// le fichier, et l'en-tête de trame MPEG Layer III dont la synchronisation et
/// la couche sont imposées par le masque.
pub const SIGNATURES: &[Signature] = &[
    Signature {
        format: CarveFormat::Jpeg,
        magic: &[0xFF, 0xD8, 0xFF],
        mask: &[FULL, FULL, FULL],
        max_size: DEFAULT_MAX_FILE_SIZE,
    },
    Signature {
        format: CarveFormat::Png,
        magic: &[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A],
        mask: &[FULL; 8],
        max_size: DEFAULT_MAX_FILE_SIZE,
    },
    Signature {
        // `%PDF-` (l'en-tête d'un document PDF).
        format: CarveFormat::Pdf,
        magic: &[0x25, 0x50, 0x44, 0x46, 0x2D],
        mask: &[FULL; 5],
        max_size: DEFAULT_MAX_FILE_SIZE,
    },
    Signature {
        format: CarveFormat::Docx,
        magic: &[0x50, 0x4B, 0x03, 0x04],
        mask: &[FULL; 4],
        max_size: DEFAULT_MAX_FILE_SIZE,
    },
    Signature {
        format: CarveFormat::Xlsx,
        magic: &[0x50, 0x4B, 0x03, 0x04],
        mask: &[FULL; 4],
        max_size: DEFAULT_MAX_FILE_SIZE,
    },
    Signature {
        // OpenDocument Texte (`.odt`) : archive ZIP dont le type réel est
        // confirmé en lisant l'entrée `mimetype` (première entrée, stockée).
        format: CarveFormat::Odt,
        magic: &[0x50, 0x4B, 0x03, 0x04],
        mask: &[FULL; 4],
        max_size: DEFAULT_MAX_FILE_SIZE,
    },
    Signature {
        // OpenDocument Classeur (`.ods`) : archive ZIP dont le type réel est
        // confirmé en lisant l'entrée `mimetype` (première entrée, stockée).
        format: CarveFormat::Ods,
        magic: &[0x50, 0x4B, 0x03, 0x04],
        mask: &[FULL; 4],
        max_size: DEFAULT_MAX_FILE_SIZE,
    },
    Signature {
        // Taille de la première boîte (variable) puis `ftyp` : l'index trouvé
        // correspond exactement au début du fichier MP4.
        format: CarveFormat::Mp4,
        magic: &[0x00, 0x00, 0x00, 0x00, b'f', b't', b'y', b'p'],
        mask: &[ANY, ANY, ANY, ANY, FULL, FULL, FULL, FULL],
        max_size: DEFAULT_MAX_FILE_SIZE,
    },
    Signature {
        // `RIFF`, taille RIFF (variable), puis `AVI ` : l'index trouvé
        // correspond exactement au début du fichier AVI.
        format: CarveFormat::Avi,
        magic: &[b'R', b'I', b'F', b'F', 0x00, 0x00, 0x00, 0x00, b'A', b'V', b'I', b' '],
        mask: &[FULL, FULL, FULL, FULL, ANY, ANY, ANY, ANY, FULL, FULL, FULL, FULL],
        max_size: DEFAULT_MAX_FILE_SIZE,
    },
    Signature {
        // Tag ID3v2 placé en tête de nombreux fichiers MP3. La suite du fichier
        // (trames audio) est délimitée en marchant de trame en trame.
        format: CarveFormat::Mp3,
        magic: &[0x49, 0x44, 0x33], // « ID3 »
        mask: &[FULL; 3],
        max_size: DEFAULT_MAX_FILE_SIZE,
    },
    Signature {
        // En-tête de trame MPEG Audio Layer III : onze bits de synchronisation
        // (`0xFF E…`), puis la version MPEG (variable) et la couche III
        // (imposée par le masque). Les bits de version et de protection sont
        // laissés indifférents ; la couche I/II est écartée.
        format: CarveFormat::Mp3,
        magic: &[0xFF, 0xE2],
        mask: &[FULL, 0xE6],
        max_size: DEFAULT_MAX_FILE_SIZE,
    },
];

/// Séquence marquant la fin d'un fichier pour un format à terminateur littéral.
///
/// Les documents OOXML (ZIP) ne figurent pas ici : leur fin est déterminée par
/// [`crate::zipfile::find_end`], qui lit l'enregistrement de fin d'archive.
/// Les conteneurs vidéo (MP4, AVI) n'en ont pas non plus : leur fin est déduite
/// de leur structure par [`crate::videofile`].
pub fn terminator(format: CarveFormat) -> &'static [u8] {
    match format {
        // Marqueur EOI (End Of Image).
        CarveFormat::Jpeg => &[0xFF, 0xD9],
        // Chunk IEND suivi de son CRC.
        CarveFormat::Png => &[0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82],
        // Marqueur de fin de document PDF (`%%EOF`).
        CarveFormat::Pdf => &[0x25, 0x25, 0x45, 0x4F, 0x46],
        _ => &[],
    }
}

/// Longueur de signature la plus longue (pour gérer les chevauchements de blocs).
pub fn max_magic_len() -> usize {
    SIGNATURES.iter().map(|s| s.magic.len()).max().unwrap_or(1)
}

/// Recherche la première occurrence de `needle` dans `haystack`.
pub fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// Recherche la première occurrence d'un motif masqué dans `haystack`.
///
/// `magic` et `mask` ont la même longueur : un octet de masque à `0xFF` impose
/// l'égalité de l'octet correspondant, un octet à `0x00` le rend indifférent.
pub fn find_pattern(haystack: &[u8], magic: &[u8], mask: &[u8]) -> Option<usize> {
    if magic.is_empty() || mask.len() != magic.len() || haystack.len() < magic.len() {
        return None;
    }
    let last = haystack.len() - magic.len();
    (0..=last).find(|&index| {
        magic
            .iter()
            .zip(mask)
            .enumerate()
            .all(|(offset, (byte, m))| (haystack[index + offset] & m) == (byte & m))
    })
}

/// Recherche la signature la plus proche du début de `data`.
///
/// Retourne `(index, format, taille_max)` de la première signature rencontrée,
/// en ne considérant que les formats listés dans `formats`.
pub fn find_next_signature(data: &[u8], formats: &[CarveFormat]) -> Option<(usize, CarveFormat, u64)> {
    let mut best: Option<(usize, CarveFormat, u64)> = None;
    for signature in SIGNATURES {
        if !formats.contains(&signature.format) {
            continue;
        }
        if let Some(index) = find_pattern(data, signature.magic, signature.mask) {
            match best {
                Some((best_index, _, _)) if best_index <= index => {}
                _ => best = Some((index, signature.format, signature.max_size)),
            }
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_earliest_signature() {
        let data = [0u8, 1, 2, 0xFF, 0xD8, 0xFF, 9, 9, 0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
        let formats = [CarveFormat::Jpeg, CarveFormat::Png];
        let found = find_next_signature(&data, &formats).expect("signature");
        assert_eq!(found.0, 3);
        assert_eq!(found.1, CarveFormat::Jpeg);
    }

    #[test]
    fn ignores_unselected_formats() {
        let data = [0xFF, 0xD8, 0xFF, 0x00];
        assert!(find_next_signature(&data, &[CarveFormat::Png]).is_none());
    }

    #[test]
    fn implemented_formats_include_documents_videos_and_audio() {
        assert!(CarveFormat::Jpeg.implemented());
        assert!(CarveFormat::Png.implemented());
        assert!(CarveFormat::Pdf.implemented());
        assert!(CarveFormat::Docx.implemented());
        assert!(CarveFormat::Xlsx.implemented());
        assert!(CarveFormat::Odt.implemented());
        assert!(CarveFormat::Ods.implemented());
        assert!(CarveFormat::Mp4.implemented());
        assert!(CarveFormat::Avi.implemented());
        assert!(CarveFormat::Mp3.implemented());
        assert!(!CarveFormat::Gif.implemented());
    }

    #[test]
    fn detects_mp3_through_id3_tag_and_layer_three_sync() {
        // Tag ID3v2 en tête.
        let id3 = b"ID3\x03\x00\x00\x00\x00\x00\x00";
        let found = find_next_signature(id3, &[CarveFormat::Mp3]).expect("signature ID3");
        assert_eq!(found.0, 0);
        assert_eq!(found.1, CarveFormat::Mp3);

        // En-tête de trame MPEG-1 Layer III (0xFF 0xFB) sans tag.
        let frame = [0xFF, 0xFB, 0x90, 0x00];
        let found = find_next_signature(&frame, &[CarveFormat::Mp3]).expect("trame MP3");
        assert_eq!(found.0, 0);
        assert_eq!(found.1, CarveFormat::Mp3);

        // Une couche II (bits 2-1 = 10) n'est pas retenue comme MP3.
        let layer_two = [0xFF, 0xF5, 0x90, 0x00];
        assert!(find_next_signature(&layer_two, &[CarveFormat::Mp3]).is_none());
    }

    #[test]
    fn video_containers_detected_through_variable_fields() {
        // MP4 : quatre octets de taille variables suivis de `ftyp`.
        let mut mp4 = vec![0x00, 0x00, 0x00, 0x18];
        mp4.extend_from_slice(b"ftypisom");
        let found = find_next_signature(&mp4, &[CarveFormat::Mp4]).expect("signature MP4");
        assert_eq!(found.0, 0);
        assert_eq!(found.1, CarveFormat::Mp4);

        // AVI : `RIFF`, taille variable, puis `AVI `.
        let mut avi = Vec::new();
        avi.extend_from_slice(b"RIFF");
        avi.extend_from_slice(&1234u32.to_le_bytes());
        avi.extend_from_slice(b"AVI LIST");
        let found = find_next_signature(&avi, &[CarveFormat::Avi]).expect("signature AVI");
        assert_eq!(found.0, 0);
        assert_eq!(found.1, CarveFormat::Avi);

        // Un `RIFF` non suivi de `AVI ` n'est pas retenu.
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&1234u32.to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        assert!(find_next_signature(&wav, &[CarveFormat::Avi]).is_none());
    }

    #[test]
    fn formats_are_grouped_by_category() {
        assert_eq!(CarveFormat::Jpeg.category(), FormatCategory::Images);
        assert_eq!(CarveFormat::Png.category(), FormatCategory::Images);
        assert_eq!(CarveFormat::Docx.category(), FormatCategory::Documents);
        assert_eq!(CarveFormat::Xlsx.category(), FormatCategory::Documents);
        assert_eq!(CarveFormat::Odt.category(), FormatCategory::Documents);
        assert_eq!(CarveFormat::Ods.category(), FormatCategory::Documents);
        assert_eq!(CarveFormat::Pdf.category(), FormatCategory::Documents);
        assert_eq!(CarveFormat::Mp4.category(), FormatCategory::Videos);
        assert_eq!(CarveFormat::Mp3.category(), FormatCategory::Musiques);
        assert_eq!(FormatCategory::Images.directory(), "Image");
    }

    #[test]
    fn office_containers_share_the_zip_magic() {
        let magic_of = |format: CarveFormat| {
            SIGNATURES
                .iter()
                .find(|s| s.format == format)
                .map(|s| s.magic)
                .expect("signature de document")
        };
        let zip_magic: &[u8] = &[0x50, 0x4B, 0x03, 0x04];
        // Les conteneurs OOXML (Word/Excel) et OpenDocument (ODT/ODS) partagent
        // l'en-tête ZIP : leur type n'est distingué qu'après lecture du contenu.
        assert_eq!(magic_of(CarveFormat::Docx), zip_magic);
        assert_eq!(magic_of(CarveFormat::Xlsx), zip_magic);
        assert_eq!(magic_of(CarveFormat::Odt), zip_magic);
        assert_eq!(magic_of(CarveFormat::Ods), zip_magic);
    }

    #[test]
    fn pdf_has_header_and_end_markers() {
        let pdf = SIGNATURES
            .iter()
            .find(|s| s.format == CarveFormat::Pdf)
            .expect("signature PDF");
        assert_eq!(pdf.magic, b"%PDF-");
        assert_eq!(terminator(CarveFormat::Pdf), b"%%EOF");
    }
}
