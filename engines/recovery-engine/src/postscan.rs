//! Passe post-scan : tris et renommages appliqués après la récupération.
//!
//! Ces opérations sont volontairement séparées de la phase de carving. Elles
//! s'exécutent une fois le scan terminé (ou interrompu), à la demande, sans
//! ralentir la lecture du support :
//!
//! - le **tri des photos sans couleur** ne relit jamais les fichiers : les
//!   chemins sont fournis par le moteur, qui les a identifiés pendant le scan ;
//! - le **renommage par date EXIF** ne lit qu'un en-tête borné de chaque photo
//!   (les métadonnées précèdent les données d'image).
//!
//! Aucune opération ne supprime de fichier : un déplacement ou un renommage
//! impossible laisse simplement le fichier en place.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::exif;
use crate::{CarveFormat, EngineError, FormatCategory, Result};

/// Nom du sous-dossier de catégorie « Image » accueillant les photos sans
/// couleur (chrominance neutre) mises de côté.
pub const SET_ASIDE_DIR: &str = "sans_couleur";

/// Nombre minimal de photos JPEG récupérées au-delà duquel le renommage par
/// date EXIF est proposé à l'utilisateur (proposé dès qu'il y en a plus).
pub const EXIF_RENAME_MIN_JPEG: u64 = 5;

/// Nombre minimal de documents récupérés au-delà duquel le renommage
/// intelligent est proposé à l'utilisateur (proposé dès qu'il y en a plus).
pub const RENAME_DOCUMENTS_MIN: u64 = 5;

/// Nombre maximal d'octets lus en tête d'une photo pour y trouver son bloc
/// EXIF. Une lecture bornée suffit et évite de charger toute l'image.
const EXIF_READ_LIMIT: u64 = 64 * 1024;

/// Bilan d'un renommage par date EXIF.
#[derive(Clone, Debug, Default)]
pub struct ExifRename {
    /// Nombre de photos JPEG examinées.
    pub examined: u64,
    /// Nombre de photos effectivement renommées.
    pub renamed: u64,
}

/// Bilan d'un renommage intelligent des documents.
#[derive(Clone, Debug, Default)]
pub struct DocRename {
    /// Nombre de documents examinés.
    pub examined: u64,
    /// Nombre de documents effectivement renommés.
    pub renamed: u64,
}

/// Vrai si le format est un document pris en charge par le renommage
/// intelligent (`.docx`, `.odt`, `.ods`, `.pdf`).
pub const fn is_document(format: CarveFormat) -> bool {
    matches!(
        format,
        CarveFormat::Docx | CarveFormat::Odt | CarveFormat::Ods | CarveFormat::Pdf
    )
}

/// Convertit une extension de fichier en format documentaire pris en charge.
fn document_format(extension: &str) -> Option<CarveFormat> {
    match extension.to_ascii_lowercase().as_str() {
        "docx" => Some(CarveFormat::Docx),
        "odt" => Some(CarveFormat::Odt),
        "ods" => Some(CarveFormat::Ods),
        "pdf" => Some(CarveFormat::Pdf),
        _ => None,
    }
}

/// Déplace les photos sans couleur vers « Image/sans_couleur ».
///
/// Les chemins proviennent du moteur, qui les a relevés pendant le scan :
/// aucun fichier n'est relu ni réanalysé, l'opération reste donc instantanée
/// même après une longue récupération. Un déplacement impossible (fichier
/// disparu, verrou) est ignoré et le fichier reste en place : aucune photo
/// n'est perdue.
///
/// Retourne le nombre de photos effectivement déplacées.
pub fn move_colorless(paths: &[PathBuf], destination: &Path) -> Result<u64> {
    if paths.is_empty() {
        return Ok(0);
    }
    let directory = destination
        .join(CarveFormat::Jpeg.category().directory())
        .join(SET_ASIDE_DIR);
    std::fs::create_dir_all(&directory).map_err(|source| EngineError::Output {
        path: directory.display().to_string(),
        source,
    })?;

    let mut moved = 0u64;
    for path in paths {
        let Some(name) = path.file_name() else {
            continue;
        };
        if !path.is_file() {
            continue;
        }
        let target = unique_target(&directory, Path::new(name));
        if move_file(path, &target).is_ok() {
            moved += 1;
        }
    }
    Ok(moved)
}

/// Renomme les photos JPEG récupérées d'après leur date de prise de vue EXIF.
///
/// Chaque photo est lue en tête (bornée) pour y trouver sa date (`AAAAMMJJ`),
/// puis renommée en `AAAAMMJJ_001.jpg`, `AAAAMMJJ_002.jpg`… avec un compteur
/// propre à chaque date et à chaque dossier : le tri chronologique est ainsi
/// uniforme pour toutes les photos. Une photo sans EXIF exploitable (ou dont la
/// lecture échoue) est laissée **inchangée** — elle conserve donc son nom
/// générique de scan (`f00012345.jpg`), et aucune photo n'est perdue.
pub fn rename_by_exif(destination: &Path) -> Result<ExifRename> {
    let root = destination.join(CarveFormat::Jpeg.category().directory());
    let mut outcome = ExifRename::default();
    // Compteur incrémental par (dossier, date) : évite d'écraser une photo déjà
    // renommée et garde un ordre stable.
    let mut counters: HashMap<(PathBuf, String), u32> = HashMap::new();

    for directory in subdirectories(&root) {
        let mut files = files_matching(&directory, is_jpeg);
        // Ordre stable (par nom) pour une numérotation reproductible.
        files.sort();
        for path in files {
            outcome.examined += 1;
            let date = match read_head(&path, EXIF_READ_LIMIT)
                .and_then(|data| exif::capture_date(&data))
            {
                Some(date) => date,
                None => continue, // pas d'EXIF ou erreur : fichier inchangé
            };
            if rename_one(&path, &date, &directory, &mut counters)? {
                outcome.renamed += 1;
            }
        }
    }
    Ok(outcome)
}

/// Renomme les documents récupérés d'après leur titre interne ou leurs premiers
/// mots lisibles (voir [`crate::naming`]).
///
/// Chaque document (`.docx`, `.odt`, `.ods`, `.pdf`) est relu **à la demande**
/// — cette passe s'exécute après le scan, uniquement si l'utilisateur la
/// déclenche — puis renommé avec un nom « parlant ». Un document sans titre
/// exploitable (ou corrompu) est laissé **inchangé** avec son nom générique.
/// Aucun fichier n'est supprimé.
pub fn rename_documents(destination: &Path) -> Result<DocRename> {
    let root = destination.join(FormatCategory::Documents.directory());
    let mut outcome = DocRename::default();

    for directory in subdirectories(&root) {
        let mut files = files_matching(&directory, is_document_file);
        // Ordre stable (par nom) pour un résultat reproductible.
        files.sort();
        for path in files {
            outcome.examined += 1;
            let Some(format) = document_format_of(&path) else {
                continue;
            };
            let Ok(data) = std::fs::read(&path) else {
                continue; // lecture impossible : fichier inchangé
            };
            let Some(base) = crate::naming::smart_base_name(&data, format) else {
                continue; // pas de titre exploitable : nom générique conservé
            };
            let name = format!("{base}.{}", format.extension());
            let target = unique_target(&directory, Path::new(&name));
            if target.as_path() == path {
                continue; // déjà correctement nommé
            }
            move_file(&path, &target).map_err(|source| EngineError::Output {
                path: target.display().to_string(),
                source,
            })?;
            outcome.renamed += 1;
        }
    }
    Ok(outcome)
}

/// Renomme une photo et retourne `true` si son nom a changé.
fn rename_one(
    path: &Path,
    date: &str,
    directory: &Path,
    counters: &mut HashMap<(PathBuf, String), u32>,
) -> Result<bool> {
    let counter = counters
        .entry((directory.to_path_buf(), date.to_string()))
        .or_insert(0);
    loop {
        *counter += 1;
        let candidate = directory.join(format!("{date}_{:03}.jpg", *counter));
        if candidate.as_path() == path {
            return Ok(false); // déjà correctement nommée
        }
        if candidate.exists() {
            continue;
        }
        move_file(path, &candidate).map_err(|source| EngineError::Output {
            path: candidate.display().to_string(),
            source,
        })?;
        return Ok(true);
    }
}

/// Liste récursivement les dossiers existants à partir de `root`.
fn subdirectories(root: &Path) -> Vec<PathBuf> {
    let mut directories = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(directory) = stack.pop() {
        if !directory.is_dir() {
            continue;
        }
        if let Ok(entries) = std::fs::read_dir(&directory) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                }
            }
        }
        directories.push(directory);
    }
    directories
}

/// Liste les fichiers d'un dossier (sans récursion) retenus par `keep`.
fn files_matching(directory: &Path, keep: impl Fn(&Path) -> bool) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && keep(path))
        .collect()
}

/// Vrai si le chemin porte une extension JPEG (`.jpg` ou `.jpeg`).
fn is_jpeg(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .map_or(false, |extension| {
            extension.eq_ignore_ascii_case("jpg") || extension.eq_ignore_ascii_case("jpeg")
        })
}

/// Vrai si le chemin porte une extension de document prise en charge.
fn is_document_file(path: &Path) -> bool {
    document_format_of(path).is_some()
}

/// Détermine le format documentaire d'un fichier à partir de son extension.
fn document_format_of(path: &Path) -> Option<CarveFormat> {
    path.extension()
        .and_then(|extension| extension.to_str())
        .and_then(document_format)
}

/// Lit au plus `limit` octets en tête d'un fichier.
fn read_head(path: &Path, limit: u64) -> Option<Vec<u8>> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut buffer = vec![0u8; limit as usize];
    let read = file.read(&mut buffer).ok()?;
    buffer.truncate(read);
    Some(buffer)
}

/// Construit un chemin de destination non conflictuel dans `directory`.
fn unique_target(directory: &Path, name: &Path) -> PathBuf {
    let candidate = directory.join(name);
    if !candidate.exists() {
        return candidate;
    }
    let stem = name
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let extension = name
        .extension()
        .map(|e| e.to_string_lossy().into_owned());
    let mut index = 1u32;
    loop {
        let alternative = match &extension {
            Some(extension) => format!("{stem}_{index}.{extension}"),
            None => format!("{stem}_{index}"),
        };
        let path = directory.join(alternative);
        if !path.exists() {
            return path;
        }
        index += 1;
    }
}

/// Déplace un fichier ; repli copie + suppression si le renommage échoue
/// (déplacement entre volumes différents).
fn move_file(from: &Path, to: &Path) -> std::io::Result<()> {
    match std::fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(_) => {
            std::fs::copy(from, to)?;
            std::fs::remove_file(from)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// Crée un dossier de travail temporaire et vierge.
    fn workspace(name: &str) -> PathBuf {
        let mut directory = std::env::temp_dir();
        directory.push(format!("recovery_rust_postscan_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).expect("création du dossier de test");
        directory
    }

    /// Construit un JPEG minimal portant la date donnée en `DateTimeOriginal`.
    fn jpeg_with_exif(date: &str) -> Vec<u8> {
        let mut tiff = Vec::new();
        tiff.extend_from_slice(b"II");
        tiff.extend_from_slice(&42u16.to_le_bytes());
        tiff.extend_from_slice(&8u32.to_le_bytes()); // IFD0 à l'offset 8

        tiff.extend_from_slice(&1u16.to_le_bytes()); // IFD0 : pointeur ExifIFD
        tiff.extend_from_slice(&0x8769u16.to_le_bytes());
        tiff.extend_from_slice(&4u16.to_le_bytes());
        tiff.extend_from_slice(&1u32.to_le_bytes());
        tiff.extend_from_slice(&26u32.to_le_bytes());
        tiff.extend_from_slice(&0u32.to_le_bytes());

        tiff.extend_from_slice(&1u16.to_le_bytes()); // ExifIFD : DateTimeOriginal
        tiff.extend_from_slice(&0x9003u16.to_le_bytes());
        tiff.extend_from_slice(&2u16.to_le_bytes());
        tiff.extend_from_slice(&20u32.to_le_bytes());
        tiff.extend_from_slice(&44u32.to_le_bytes());
        tiff.extend_from_slice(&0u32.to_le_bytes());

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
    fn moves_colorless_photos_into_subfolder() {
        let directory = workspace("move");
        let main = directory.join("Image").join("jpg");
        fs::create_dir_all(&main).unwrap();
        let photo = main.join("f00000010.jpg");
        fs::write(&photo, b"contenu").unwrap();

        let moved = move_colorless(&[photo.clone()], &directory).expect("déplacement");
        assert_eq!(moved, 1);
        assert!(!photo.exists(), "la photo ne doit plus être dans le dossier principal");
        assert!(
            directory
                .join("Image")
                .join("sans_couleur")
                .join("f00000010.jpg")
                .exists(),
            "la photo doit être déplacée dans Image/sans_couleur"
        );

        fs::remove_dir_all(&directory).ok();
    }

    #[test]
    fn leaves_photos_without_exif_unchanged() {
        let directory = workspace("no_exif");
        let main = directory.join("Image").join("jpg");
        fs::create_dir_all(&main).unwrap();
        let photo = main.join("f00000020.jpg");
        fs::write(&photo, vec![0xFF, 0xD8, 0xFF, 0xD9]).unwrap();

        let outcome = rename_by_exif(&directory).expect("renommage");
        assert_eq!(outcome.examined, 1);
        assert_eq!(outcome.renamed, 0, "une photo sans EXIF doit rester inchangée");
        assert!(photo.exists(), "la photo doit garder son nom d'origine");

        fs::remove_dir_all(&directory).ok();
    }

    #[test]
    fn renames_photos_with_incremental_counter() {
        let directory = workspace("rename");
        let main = directory.join("Image").join("jpg");
        fs::create_dir_all(&main).unwrap();
        fs::write(main.join("a.jpg"), jpeg_with_exif("2024:03:12 15:04:05")).unwrap();
        fs::write(main.join("b.jpg"), jpeg_with_exif("2024:03:12 09:00:00")).unwrap();
        fs::write(main.join("c.jpg"), jpeg_with_exif("2021:07:01 08:00:00")).unwrap();

        let outcome = rename_by_exif(&directory).expect("renommage");
        assert_eq!(outcome.examined, 3);
        assert_eq!(outcome.renamed, 3);
        assert!(main.join("20240312_001.jpg").exists());
        assert!(main.join("20240312_002.jpg").exists());
        assert!(main.join("20210701_001.jpg").exists());

        fs::remove_dir_all(&directory).ok();
    }

    #[test]
    fn renames_documents_with_internal_title() {
        let directory = workspace("docs");
        let docs = directory.join("Documents").join("docx");
        fs::create_dir_all(&docs).unwrap();
        let docx = crate::zipfile::sample_zip(&[(
            "docProps/core.xml",
            b"<cp:coreProperties><dc:title>Rapport annuel</dc:title></cp:coreProperties>" as &[u8],
        )]);
        fs::write(docs.join("f00000010.docx"), &docx).unwrap();

        let outcome = rename_documents(&directory).expect("renommage");
        assert_eq!(outcome.examined, 1);
        assert_eq!(outcome.renamed, 1);
        assert!(!docs.join("f00000010.docx").exists(), "le nom générique doit disparaître");
        let names: Vec<String> = fs::read_dir(&docs)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        assert!(
            names.iter().any(|name| name.starts_with("Rapport annuel_") && name.ends_with(".docx")),
            "noms inattendus : {names:?}"
        );

        fs::remove_dir_all(&directory).ok();
    }

    #[test]
    fn leaves_documents_without_title_unchanged() {
        let directory = workspace("docs_notitle");
        let docs = directory.join("Documents").join("docx");
        fs::create_dir_all(&docs).unwrap();
        // Document sans titre ni texte exploitable : le nom générique est gardé.
        let docx = crate::zipfile::sample_zip(&[("word/document.xml", b"<w:document/>")]);
        fs::write(docs.join("f00000011.docx"), &docx).unwrap();

        let outcome = rename_documents(&directory).expect("renommage");
        assert_eq!(outcome.examined, 1);
        assert_eq!(outcome.renamed, 0);
        assert!(docs.join("f00000011.docx").exists());

        fs::remove_dir_all(&directory).ok();
    }

    #[test]
    fn recognises_document_formats() {
        assert!(is_document(CarveFormat::Docx));
        assert!(is_document(CarveFormat::Odt));
        assert!(is_document(CarveFormat::Ods));
        assert!(is_document(CarveFormat::Pdf));
        assert!(!is_document(CarveFormat::Jpeg));
        assert_eq!(document_format("PDF"), Some(CarveFormat::Pdf));
        assert_eq!(document_format("txt"), None);
    }
}
