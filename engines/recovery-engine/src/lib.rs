//! recovery-engine — moteur de récupération par signatures (file carving) en Rust pur.
//!
//! Le moteur lit une source en lecture seule secteur par secteur, détecte les
//! fichiers par leurs signatures, les extrait, puis vérifie leur intégrité
//! avant de les présenter comme récupérés.
//!
//! Itération actuelle : formats **JPEG**, **PNG**, **PDF**, documents
//! **Word/Excel** (OOXML), documents **LibreOffice/OpenOffice** (`.odt`/`.ods`,
//! OpenDocument), vidéos **MP4/AVI** et audio **MP3**.

use std::path::PathBuf;

pub mod carver;
pub mod exif;
pub mod inflate;
pub mod integrity;
pub mod jpeg;
pub mod mp3;
pub mod naming;
pub mod postscan;
pub mod progress;
pub mod quality;
pub mod sha256;
pub mod signature;
pub mod videofile;
pub mod zipfile;

pub use carver::carve;
pub use integrity::IntegrityStatus;
pub use postscan::{
    DocRename, ExifRename, EXIF_RENAME_MIN_JPEG, RENAME_DOCUMENTS_MIN,
};
pub use progress::{NullReporter, ProgressReporter};
pub use signature::{CarveFormat, FormatCategory, ALL_FORMATS};

/// Configuration d'une analyse de récupération.
#[derive(Clone, Debug)]
pub struct CarveConfig {
    /// Source à analyser (image disque ou périphérique), ouverte en lecture seule.
    pub source: PathBuf,
    /// Dossier où écrire les fichiers récupérés.
    pub destination: PathBuf,
    /// Formats à rechercher.
    pub formats: Vec<CarveFormat>,
    /// Taille maximale d'un fichier récupéré (octets).
    pub max_file_size: u64,
    /// Offset de début d'analyse (octets).
    pub start_offset: u64,
    /// Offset de fin d'analyse en octets (exclu) ; `None` pour la fin de la source.
    pub end_offset: Option<u64>,
    /// Taille d'un bloc de lecture (octets), multiple de la taille de secteur.
    pub block_size: usize,
}

impl Default for CarveConfig {
    fn default() -> Self {
        Self {
            source: PathBuf::new(),
            destination: PathBuf::new(),
            formats: Vec::new(),
            max_file_size: signature::DEFAULT_MAX_FILE_SIZE,
            start_offset: 0,
            end_offset: None,
            block_size: disk_engine::DEFAULT_BLOCK_SIZE,
        }
    }
}

/// Description d'un fichier récupéré.
#[derive(Clone, Debug)]
pub struct RecoveredFile {
    /// Nom du fichier écrit.
    pub name: String,
    /// Chemin complet du fichier écrit.
    pub path: PathBuf,
    /// Format détecté.
    pub format: CarveFormat,
    /// Offset du début du fichier dans la source (octets).
    pub offset: u64,
    /// Taille du fichier extrait (octets).
    pub size: u64,
    /// Empreinte SHA-256 du fichier extrait.
    pub sha256: String,
    /// État d'intégrité.
    pub status: IntegrityStatus,
}

/// Bilan d'une analyse.
#[derive(Clone, Debug, Default)]
pub struct CarveSummary {
    /// Dossier de sortie utilisé.
    pub output_dir: PathBuf,
    /// Nombre de fichiers extraits (conservés sur le disque).
    pub files_found: u64,
    /// Nombre de photos sans couleur mises de côté (sous-dossier dédié).
    pub files_set_aside: u64,
    /// Nombre de photos JPEG partielles conservées à part (sous-dossier dédié).
    /// Elles comptent aussi dans `files_found` mais pas dans `files_verified`.
    pub files_partial: u64,
    /// Nombre de photos JPEG récupérées, toutes catégories confondues (dossier
    /// principal, photos sans couleur mises de côté et photos partielles). Sert
    /// à décider si les actions post-scan (renommage par date EXIF) sont
    /// proposées.
    pub files_jpeg: u64,
    /// Nombre de documents récupérés (`.docx`, `.odt`, `.ods`, `.pdf`). Sert à
    /// décider si le renommage intelligent des documents est proposé.
    pub files_documents: u64,
    /// Nombre de fichiers vérifiés (intègres). Les photos partielles conservées
    /// n'y sont pas comptées.
    pub files_verified: u64,
    /// Nombre de doublons supprimés (même contenu qu'un fichier déjà récupéré).
    pub duplicates_removed: u64,
    /// Nombre de fichiers illisibles supprimés (corrompus à la source).
    pub files_discarded: u64,
    /// Octets parcourus.
    pub bytes_scanned: u64,
    /// Taille totale de la source (0 si inconnue).
    pub total_bytes: u64,
    /// Vrai si l'analyse a été interrompue par l'utilisateur.
    pub cancelled: bool,
    /// Durée de l'analyse (millisecondes).
    pub elapsed_ms: u64,
}

/// Erreurs du moteur de récupération.
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    /// Erreur du moteur disque.
    #[error(transparent)]
    Disk(#[from] disk_engine::DiskError),
    /// Écriture impossible dans le dossier de destination.
    #[error("erreur d'écriture dans « {path} » : {source}")]
    Output {
        /// Dossier concerné.
        path: String,
        /// Cause sous-jacente.
        #[source]
        source: std::io::Error,
    },
    /// La destination ne doit jamais être la source.
    #[error("la destination ne doit pas être la source : choisissez un autre emplacement")]
    DestinationIsSource,
    /// Aucun format activé.
    #[error("aucun format de fichier activé")]
    NoFormat,
}

/// Résultat du moteur de récupération.
pub type Result<T> = std::result::Result<T, EngineError>;
