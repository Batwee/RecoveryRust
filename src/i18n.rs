//! i18n — internationalisation de l'interface.
//!
//! Dix langues à alphabet latin sont prises en charge : français, anglais,
//! espagnol, allemand, portugais, italien, néerlandais, polonais, suédois et
//! tchèque. Aucune police n'est embarquée : l'interface s'appuie sur les
//! polices système, ce qui maintient l'exécutable compact.
//!
//! Tous les libellés destinés à l'utilisateur vivent ici, dans la couche UI :
//! les moteurs (`recovery-engine`, `disk-engine`) n'exposent que des données
//! techniques et aucun texte d'interface codé en dur.

use disk_engine::SourceKind;
use recovery_engine::{CarveFormat, FormatCategory, IntegrityStatus};

/// Langue prise en charge par l'interface.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    /// Français.
    Fr,
    /// Anglais.
    En,
    /// Espagnol.
    Es,
    /// Allemand.
    De,
    /// Portugais.
    Pt,
    /// Italien.
    It,
    /// Néerlandais.
    Nl,
    /// Polonais.
    Pl,
    /// Suédois.
    Sv,
    /// Tchèque.
    Cs,
}

impl Lang {
    /// Toutes les langues, dans l'ordre proposé par le sélecteur.
    pub const ALL: [Lang; 10] = [
        Lang::Fr,
        Lang::En,
        Lang::Es,
        Lang::De,
        Lang::Pt,
        Lang::It,
        Lang::Nl,
        Lang::Pl,
        Lang::Sv,
        Lang::Cs,
    ];

    /// Reconnaît une langue à partir d'un code (« fr », « fr-FR », « ES »…).
    ///
    /// Seule la sous-étiquette principale est considérée ; les variantes
    /// régionales (« fr-CA », « en-GB ») se rattachent donc à leur langue.
    pub fn from_code(code: &str) -> Option<Lang> {
        let primary = code
            .trim()
            .split(['-', '_'])
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        match primary.as_str() {
            "fr" => Some(Lang::Fr),
            "en" => Some(Lang::En),
            "es" => Some(Lang::Es),
            "de" => Some(Lang::De),
            "pt" => Some(Lang::Pt),
            "it" => Some(Lang::It),
            "nl" => Some(Lang::Nl),
            "pl" => Some(Lang::Pl),
            "sv" => Some(Lang::Sv),
            "cs" => Some(Lang::Cs),
            _ => None,
        }
    }

    /// Code canonique enregistré dans la configuration (« fr », « en »…).
    pub const fn code(self) -> &'static str {
        match self {
            Lang::Fr => "fr",
            Lang::En => "en",
            Lang::Es => "es",
            Lang::De => "de",
            Lang::Pt => "pt",
            Lang::It => "it",
            Lang::Nl => "nl",
            Lang::Pl => "pl",
            Lang::Sv => "sv",
            Lang::Cs => "cs",
        }
    }

    /// Nom de la langue, affiché tel quel dans le sélecteur.
    pub const fn label(self) -> &'static str {
        match self {
            Lang::Fr => "Français",
            Lang::En => "English",
            Lang::Es => "Español",
            Lang::De => "Deutsch",
            Lang::Pt => "Português",
            Lang::It => "Italiano",
            Lang::Nl => "Nederlands",
            Lang::Pl => "Polski",
            Lang::Sv => "Svenska",
            Lang::Cs => "Čeština",
        }
    }

    /// Libellés de l'interface pour cette langue.
    pub const fn strings(self) -> &'static Strings {
        match self {
            Lang::Fr => &FR,
            Lang::En => &EN,
            Lang::Es => &ES,
            Lang::De => &DE,
            Lang::Pt => &PT,
            Lang::It => &IT,
            Lang::Nl => &NL,
            Lang::Pl => &PL,
            Lang::Sv => &SV,
            Lang::Cs => &CS,
        }
    }

    /// Langue du système d'exploitation, repli sur l'anglais si indéterminée.
    pub fn detect() -> Lang {
        detect_from(system_locale().as_deref())
    }
}

/// Choisit la langue à partir du paramètre de locale du système.
fn detect_from(locale: Option<&str>) -> Lang {
    locale.and_then(Lang::from_code).unwrap_or(Lang::En)
}

/// Paramètre de locale du système d'exploitation.
#[cfg(windows)]
fn system_locale() -> Option<String> {
    #[link(name = "kernel32")]
    extern "system" {
        /// `int GetUserDefaultLocaleName(LPWSTR lpLocaleName, int cchLocaleName)`
        /// renvoie la longueur écrite (zéro terminal compris), ou 0 en échec.
        fn GetUserDefaultLocaleName(name: *mut u16, size: i32) -> i32;
    }

    // LOCALE_NAME_MAX_LENGTH vaut 85 sous Windows.
    let mut buffer = [0u16; 85];
    let length = unsafe { GetUserDefaultLocaleName(buffer.as_mut_ptr(), buffer.len() as i32) };
    if length <= 0 {
        return None;
    }
    let length = (length as usize).saturating_sub(1).min(buffer.len());
    Some(String::from_utf16_lossy(&buffer[..length]))
}

/// Paramètre de locale du système d'exploitation (Unix / macOS).
#[cfg(not(windows))]
fn system_locale() -> Option<String> {
    for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(value) = std::env::var(key) {
            if !value.is_empty() {
                return Some(value);
            }
        }
    }
    None
}

/// Remplace les marqueurs `{0}`, `{1}`… d'un modèle par les valeurs fournies.
///
/// Utilisé pour les rares libellés paramétrés : il évite de figer l'ordre des
/// mots propre à chaque langue dans le code appelant.
pub fn fill(template: &str, args: &[&str]) -> String {
    let mut text = template.to_string();
    for (index, value) in args.iter().enumerate() {
        text = text.replace(&format!("{{{index}}}"), value);
    }
    text
}

/// Libellés de l'interface pour une langue donnée.
pub struct Strings {
    // Marque et fenêtre.
    pub window_title: &'static str,
    pub powered_by: &'static str,

    // Onglets.
    pub tab_home: &'static str,
    pub tab_recovery: &'static str,
    pub tab_settings: &'static str,
    pub tab_about: &'static str,

    // Barre d'état.
    pub status_scanning: &'static str,
    pub status_failed: &'static str,
    pub status_done: &'static str,
    pub status_ready_step: &'static str,
    pub status_ready_idle: &'static str,
    pub action_next: &'static str,
    pub action_previous: &'static str,
    pub action_cancel: &'static str,

    // Contrôle du scan.
    pub action_stop: &'static str,
    pub action_open_dest: &'static str,
    pub action_new_recovery: &'static str,
    pub action_start: &'static str,

    // Confirmation d'arrêt.
    pub confirm_stop_title: &'static str,
    pub confirm_stop_body: &'static str,
    pub confirm_stop_yes: &'static str,
    pub confirm_stop_no: &'static str,

    // Messages d'analyse.
    pub scan_interrupted: &'static str,
    pub scan_done: &'static str,
    pub scan_summary: &'static str,
    pub scan_failed: &'static str,

    // Notifications de validation.
    pub notice_no_source: &'static str,
    pub notice_no_destination: &'static str,
    pub notice_no_format: &'static str,
    pub notice_create_dir: &'static str,

    // Accueil.
    pub home_tagline: &'static str,
    pub home_start: &'static str,
    pub feat1_title: &'static str,
    pub feat1_text: &'static str,
    pub feat2_title: &'static str,
    pub feat2_text: &'static str,
    pub feat3_title: &'static str,
    pub feat3_text: &'static str,

    // Étapes du parcours.
    pub step_device: &'static str,
    pub step_formats: &'static str,
    pub step_destination: &'static str,
    pub step_progress: &'static str,

    // Étape 1.
    pub step1_title: &'static str,
    pub step1_subtitle: &'static str,
    pub no_device: &'static str,
    pub refresh_disks: &'static str,
    pub step1_banner: &'static str,

    // Étape 2.
    pub step2_title: &'static str,
    pub step2_subtitle: &'static str,
    pub soon: &'static str,
    pub step2_banner: &'static str,

    // Étape 3.
    pub step3_title: &'static str,
    pub step3_subtitle: &'static str,
    pub save_in: &'static str,
    pub choose_folder: &'static str,
    pub dest_hint: &'static str,
    pub step3_banner: &'static str,

    // Étape 4.
    pub step4_title: &'static str,
    pub step4_subtitle: &'static str,
    pub scanned: &'static str,
    pub files_recovered: &'static str,
    pub stat_aside: &'static str,
    pub stat_partial: &'static str,
    pub stat_duplicates: &'static str,
    pub stat_discarded: &'static str,
    pub stat_duration: &'static str,
    pub open_results: &'static str,
    pub last_files: &'static str,

    // Actions post-scan.
    pub postscan_title: &'static str,
    pub doc_rename_action: &'static str,
    pub doc_rename_hint: &'static str,
    pub doc_rename_result: &'static str,
    pub exif_rename_action: &'static str,
    pub exif_rename_hint: &'static str,
    pub postscan_result: &'static str,
    pub postscan_error: &'static str,

    // Sélection de formats.
    pub select_all: &'static str,
    pub deselect_all: &'static str,

    // Paramètres.
    pub settings_title: &'static str,
    pub settings_subtitle: &'static str,
    pub stat_dest_default: &'static str,
    pub no_dest: &'static str,
    pub stat_formats_default: &'static str,
    pub value_none: &'static str,
    pub stat_config_file: &'static str,
    pub settings_banner: &'static str,
    pub reset_button: &'static str,
    pub language_label: &'static str,

    // À propos.
    pub about_text: &'static str,
    pub about_credit: &'static str,
    /// Lien « CV » de l'auteur : renseigné pour le français, vide ailleurs.
    pub about_cv: &'static str,
    pub about_author: &'static str,
    pub about_language: &'static str,
    pub about_ui: &'static str,
    pub about_license: &'static str,
    pub about_analysis: &'static str,
    pub about_analysis_value: &'static str,
    pub support_title: &'static str,
    pub support_text: &'static str,
    pub support_github: &'static str,
    pub support_donate: &'static str,
    pub support_soon: &'static str,

    // Sources et types.
    pub volume_name: &'static str,
    pub source_physical: &'static str,
    pub source_volume: &'static str,
    pub source_image: &'static str,

    // Catégories de formats.
    pub cat_images: &'static str,
    pub cat_documents: &'static str,
    pub cat_videos: &'static str,
    pub cat_musiques: &'static str,

    // Formats.
    pub fmt_jpeg: &'static str,
    pub fmt_png: &'static str,
    pub fmt_gif: &'static str,
    pub fmt_pdf: &'static str,
    pub fmt_zip: &'static str,
    pub fmt_docx: &'static str,
    pub fmt_xlsx: &'static str,
    pub fmt_odt: &'static str,
    pub fmt_ods: &'static str,
    pub fmt_mp4: &'static str,
    pub fmt_avi: &'static str,
    pub fmt_mp3: &'static str,

    // États d'intégrité.
    pub status_verified: &'static str,
    pub status_incomplete: &'static str,
    pub status_suspect: &'static str,
}

impl Strings {
    /// Libellé localisé d'une catégorie de formats.
    pub fn category_label(&self, category: FormatCategory) -> &'static str {
        match category {
            FormatCategory::Images => self.cat_images,
            FormatCategory::Documents => self.cat_documents,
            FormatCategory::Videos => self.cat_videos,
            FormatCategory::Musiques => self.cat_musiques,
        }
    }

    /// Libellé localisé d'un format.
    pub fn format_label(&self, format: CarveFormat) -> &'static str {
        match format {
            CarveFormat::Jpeg => self.fmt_jpeg,
            CarveFormat::Png => self.fmt_png,
            CarveFormat::Gif => self.fmt_gif,
            CarveFormat::Pdf => self.fmt_pdf,
            CarveFormat::Zip => self.fmt_zip,
            CarveFormat::Docx => self.fmt_docx,
            CarveFormat::Xlsx => self.fmt_xlsx,
            CarveFormat::Odt => self.fmt_odt,
            CarveFormat::Ods => self.fmt_ods,
            CarveFormat::Mp4 => self.fmt_mp4,
            CarveFormat::Avi => self.fmt_avi,
            CarveFormat::Mp3 => self.fmt_mp3,
        }
    }

    /// Libellé localisé d'un état d'intégrité.
    pub fn status_label(&self, status: IntegrityStatus) -> &'static str {
        match status {
            IntegrityStatus::Verified => self.status_verified,
            IntegrityStatus::Incomplete => self.status_incomplete,
            IntegrityStatus::Suspect => self.status_suspect,
        }
    }

    /// Libellé localisé d'un type de source (périphérique).
    pub fn source_kind_label(&self, kind: SourceKind) -> &'static str {
        match kind {
            SourceKind::PhysicalDisk => self.source_physical,
            SourceKind::Volume => self.source_volume,
            SourceKind::ImageFile => self.source_image,
        }
    }
}

/// Libellés français.
static FR: Strings = Strings {
    window_title: "RecoveryRust - Récupération 100 % Rust",
    powered_by: "Propulsé par Rust",
    tab_home: "Accueil",
    tab_recovery: "Récupération",
    tab_settings: "Paramètres",
    tab_about: "À propos",
    status_scanning: "Analyse en cours…",
    status_failed: "Échec de l'analyse",
    status_done: "Analyse terminée",
    status_ready_step: "Prêt — Étape {0} sur {1}",
    status_ready_idle: "Prêt — Aucun traitement en cours",
    action_next: "Suivant",
    action_previous: "Précédent",
    action_cancel: "Annuler",
    action_stop: "Arrêter",
    action_open_dest: "Ouvrir le dossier de destination",
    action_new_recovery: "Nouvelle récupération",
    action_start: "Lancer la récupération",
    confirm_stop_title: "Confirmer l'arrêt",
    confirm_stop_body: "Voulez-vous vraiment interrompre l'analyse en cours ?",
    confirm_stop_yes: "Oui, arrêter",
    confirm_stop_no: "Continuer l'analyse",
    scan_interrupted: "Analyse interrompue",
    scan_done: "Analyse terminée",
    scan_summary: "{0} fichier(s) récupéré(s), {1} photo(s) sans couleur mise(s) de côté, \
                   {2} photo(s) partielle(s) conservée(s) à part, {3} doublon(s) supprimé(s), \
                   {4} fichier(s) illisible(s) supprimé(s).",
    scan_failed: "Échec de l'analyse : {0}",
    notice_no_source: "Sélectionnez une source à analyser.",
    notice_no_destination: "Choisissez un dossier de destination.",
    notice_no_format: "Activez au moins un format.",
    notice_create_dir: "Impossible de créer « {0} » : {1}",
    home_tagline: "Récupérez vos photos, documents et vidéos perdus — simplement et en toute sécurité",
    home_start: "Commencer la récupération",
    feat1_title: "Simple et guidé",
    feat1_text: "Choisissez le support à analyser, les types de fichiers puis le dossier : la \
                 récupération se lance en quelques clics.",
    feat2_title: "Sans aucun risque",
    feat2_text: "Votre disque est seulement lu : rien n'est écrit ni modifié sur le support analysé.",
    feat3_title: "Photos, documents et vidéos",
    feat3_text: "Images JPEG et PNG, documents PDF, Word et Excel, vidéos MP4 et AVI.",
    step_device: "Périphérique",
    step_formats: "Formats",
    step_destination: "Destination",
    step_progress: "Progression",
    step1_title: "Étape 1 : Choisir le périphérique à analyser",
    step1_subtitle: "Sélectionnez le disque, la clé USB ou la carte mémoire où se trouvaient vos \
                     fichiers perdus.",
    no_device: "Aucun périphérique détecté. Branchez un support puis actualisez la liste.",
    refresh_disks: "Actualiser les disques",
    step1_banner: "L'analyse parcourt l'intégralité du périphérique sélectionné, secteur après \
                   secteur. Ne récupérez jamais de fichiers directement sur le disque que vous \
                   analysez, pour éviter d'écraser vos données : la source est toujours ouverte en \
                   lecture seule.",
    step2_title: "Étape 2 : Formats de fichiers à rechercher",
    step2_subtitle: "Les fichiers sont rangés par type puis par format. Seules les images \
                     exploitables sont conservées dans les résultats finaux.",
    soon: "bientôt disponible",
    step2_banner: "Chaque analyse crée un dossier par type (Image, Documents, Vidéos, Musiques) \
                   contenant un sous-dossier par format.",
    step3_title: "Étape 3 : Dossier de destination",
    step3_subtitle: "Choisissez où enregistrer les fichiers récupérés, sur un disque différent de \
                     la source.",
    save_in: "Enregistrer dans :",
    choose_folder: "Choisir un dossier…",
    dest_hint: "D:\\recuperation",
    step3_banner: "Chaque analyse crée un sous-dossier horodaté (AAAAMMJJ.recovery.h.min.sec) \
                   contenant les dossiers de type (Image, Documents, Vidéos, Musiques) ; le \
                   dossier choisi est mémorisé d'une fois sur l'autre.",
    step4_title: "Étape 4 : Progression & analyse",
    step4_subtitle: "La barre inférieure permet de lancer l'analyse, puis d'en suivre \
                     l'avancement en temps réel.",
    scanned: "Parcouru :",
    files_recovered: "Fichiers récupérés :",
    stat_aside: "Photos sans couleur mises de côté :",
    stat_partial: "Photos partielles conservées à part :",
    stat_duplicates: "Doublons supprimés :",
    stat_discarded: "Fichiers illisibles supprimés :",
    stat_duration: "Durée :",
    open_results: "Ouvrir le dossier de résultats",
    last_files: "Derniers fichiers récupérés",
    postscan_title: "Actions post-scan",
    doc_rename_action: "Renommer les documents d'après leur titre",
    doc_rename_hint: "Donne aux documents récupérés (.docx, .odt, .ods, .pdf) un nom tiré de leur \
                      titre interne ou de leurs premiers mots lisibles. Les documents sans titre \
                      gardent leur nom générique.",
    doc_rename_result: "{0} document(s) renommé(s).",
    exif_rename_action: "Renommer les photos par date EXIF",
    exif_rename_hint: "Renomme les photos JPEG récupérées en AAAAMMJJ_001.jpg d'après leur date de \
                       prise de vue EXIF (tri chronologique). Les photos sans date EXIF restent \
                       inchangées.",
    postscan_result: "{0} photo(s) renommée(s).",
    postscan_error: "Renommage impossible : {0}",
    select_all: "Tout sélectionner",
    deselect_all: "Tout désélectionner",
    settings_title: "Paramètres",
    settings_subtitle: "Valeurs proposées par défaut à l'ouverture de l'application.",
    stat_dest_default: "Dossier de destination par défaut :",
    no_dest: "(aucun — à choisir pendant l'analyse)",
    stat_formats_default: "Formats activés par défaut :",
    value_none: "(aucun)",
    stat_config_file: "Fichier de configuration :",
    settings_banner: "« Réinitialiser » recharge les valeurs par défaut livrées avec \
                      l'application et rétablit le format JPEG comme choix par défaut.",
    reset_button: "Réinitialiser aux valeurs par défaut",
    language_label: "Langue :",
    about_text: "RecoveryRust retrouve vos fichiers perdus — photos (JPEG, PNG), documents (PDF, \
                 Word, Excel) et vidéos (MP4, AVI) — en analysant votre disque octet par octet. Le \
                 support d'origine n'est jamais modifié, les fichiers récupérés sont rangés par \
                 type de fichier et les doublons sont écartés.",
    about_credit: "RecoveryRust — développé par Baptiste Garay, développeur et enseignant en \
                   informatique à Montpellier. Ancien développeur (Python, Angular, PHP, \
                   full-stack web), je pratique aujourd'hui le vibecoding en gardant une vraie \
                   maîtrise de la structure des langages, ce qui me permet de coder efficacement. \
                   Formateur de développeurs et professeur d'informatique auprès de lycéens, j'ai \
                   voulu faire de RecoveryRust un outil simple, rapide et accessible à tous, dans \
                   le prolongement de PhotoRec — merci à son créateur pour son travail de référence \
                   et pour l'inspiration.",
    about_cv: "Mon CV en ligne : https://batwee.github.io/baptiste-garay/",
    about_author: "Auteur :",
    about_language: "Langage :",
    about_ui: "Interface :",
    about_license: "Licence :",
    about_analysis: "Analyse :",
    about_analysis_value: "Lecture seule, validation structurelle (JPEG, PNG, PDF, Word, Excel, \
                           MP4, AVI)",
    support_title: "Soutenir le projet",
    support_text: "RecoveryRust est gratuit et le restera. Si l'application vous a aidé, vous \
                   pouvez laisser une note sur GitHub ou m'offrir un café pour soutenir le \
                   développement.",
    support_github: "Noter le projet sur GitHub",
    support_donate: "Faire un don",
    support_soon: "Ce lien sera activé dès la publication officielle du projet. Merci de votre \
                   intérêt !",
    volume_name: "Volume {0}",
    source_physical: "Disque physique",
    source_volume: "Volume",
    source_image: "Image disque",
    cat_images: "Image",
    cat_documents: "Documents",
    cat_videos: "Vidéos",
    cat_musiques: "Musiques",
    fmt_jpeg: "JPEG (.jpg)",
    fmt_png: "PNG (.png)",
    fmt_gif: "GIF (.gif)",
    fmt_pdf: "PDF (.pdf)",
    fmt_zip: "ZIP (.zip)",
    fmt_docx: "Word (.docx)",
    fmt_xlsx: "Excel (.xlsx)",
    fmt_odt: "OpenDocument Texte (.odt)",
    fmt_ods: "OpenDocument Classeur (.ods)",
    fmt_mp4: "Vidéo MP4 (.mp4)",
    fmt_avi: "Vidéo AVI (.avi)",
    fmt_mp3: "Audio MP3 (.mp3)",
    status_verified: "Vérifié",
    status_incomplete: "Incomplet",
    status_suspect: "Douteux",
};

/// Libellés anglais.
static EN: Strings = Strings {
    window_title: "RecoveryRust - 100% Rust data recovery",
    powered_by: "Powered by Rust",
    tab_home: "Home",
    tab_recovery: "Recovery",
    tab_settings: "Settings",
    tab_about: "About",
    status_scanning: "Scan in progress…",
    status_failed: "Scan failed",
    status_done: "Scan complete",
    status_ready_step: "Ready — Step {0} of {1}",
    status_ready_idle: "Ready — No operation in progress",
    action_next: "Next",
    action_previous: "Previous",
    action_cancel: "Cancel",
    action_stop: "Stop",
    action_open_dest: "Open destination folder",
    action_new_recovery: "New recovery",
    action_start: "Start recovery",
    confirm_stop_title: "Confirm stop",
    confirm_stop_body: "Do you really want to interrupt the running scan?",
    confirm_stop_yes: "Yes, stop",
    confirm_stop_no: "Keep scanning",
    scan_interrupted: "Scan interrupted",
    scan_done: "Scan complete",
    scan_summary: "{0} file(s) recovered, {1} colorless photo(s) set aside, {2} partial photo(s) \
                   kept aside, {3} duplicate(s) removed, {4} unreadable file(s) removed.",
    scan_failed: "Scan failed: {0}",
    notice_no_source: "Select a source to scan.",
    notice_no_destination: "Choose a destination folder.",
    notice_no_format: "Enable at least one format.",
    notice_create_dir: "Cannot create “{0}”: {1}",
    home_tagline: "Recover your lost photos, documents and videos — simply and safely",
    home_start: "Start recovery",
    feat1_title: "Simple and guided",
    feat1_text: "Pick the drive to scan, the file types, then the folder: recovery starts in a \
                 few clicks.",
    feat2_title: "Completely safe",
    feat2_text: "Your drive is only read: nothing is written or changed on the scanned media.",
    feat3_title: "Photos, documents and videos",
    feat3_text: "JPEG and PNG images, PDF, Word and Excel documents, MP4 and AVI videos.",
    step_device: "Device",
    step_formats: "Formats",
    step_destination: "Destination",
    step_progress: "Progress",
    step1_title: "Step 1: Choose the device to scan",
    step1_subtitle: "Select the disk, USB stick or memory card where your lost files were.",
    no_device: "No device detected. Plug in a drive then refresh the list.",
    refresh_disks: "Refresh drives",
    step1_banner: "The scan walks through the entire selected device, sector by sector. Never \
                   recover files directly onto the disk you are scanning, to avoid overwriting \
                   your data: the source is always opened read-only.",
    step2_title: "Step 2: File formats to search for",
    step2_subtitle: "Files are sorted by type then by format. Only usable images are kept in the \
                     final results.",
    soon: "coming soon",
    step2_banner: "Each scan creates one folder per type (Image, Documents, Videos, Musiques), \
                   each holding a subfolder per format.",
    step3_title: "Step 3: Destination folder",
    step3_subtitle: "Choose where to save the recovered files, on a drive different from the \
                     source.",
    save_in: "Save to:",
    choose_folder: "Choose a folder…",
    dest_hint: "D:\\recovery",
    step3_banner: "Each scan creates a timestamped subfolder (YYYYMMDD.recovery.h.min.sec) \
                   holding the type folders (Image, Documents, Videos, Musiques); the chosen \
                   folder is remembered between runs.",
    step4_title: "Step 4: Progress & scan",
    step4_subtitle: "The bottom bar lets you start the scan, then follow its progress in real \
                     time.",
    scanned: "Scanned:",
    files_recovered: "Files recovered:",
    stat_aside: "Colorless photos set aside:",
    stat_partial: "Partial photos kept aside:",
    stat_duplicates: "Duplicates removed:",
    stat_discarded: "Unreadable files removed:",
    stat_duration: "Duration:",
    open_results: "Open results folder",
    last_files: "Latest recovered files",
    postscan_title: "Post-scan actions",
    doc_rename_action: "Rename documents by their title",
    doc_rename_hint: "Gives recovered documents (.docx, .odt, .ods, .pdf) a name taken from their \
                      internal title or their first readable words. Documents without a title keep \
                      their generic name.",
    doc_rename_result: "{0} document(s) renamed.",
    exif_rename_action: "Rename photos by EXIF date",
    exif_rename_hint: "Renames recovered JPEG photos as YYYYMMDD_001.jpg using their EXIF capture \
                       date (chronological order). Photos without an EXIF date are left unchanged.",
    postscan_result: "{0} photo(s) renamed.",
    postscan_error: "Rename failed: {0}",
    select_all: "Select all",
    deselect_all: "Deselect all",
    settings_title: "Settings",
    settings_subtitle: "Default values proposed when the application opens.",
    stat_dest_default: "Default destination folder:",
    no_dest: "(none — choose one during the scan)",
    stat_formats_default: "Default enabled formats:",
    value_none: "(none)",
    stat_config_file: "Configuration file:",
    settings_banner: "“Reset” reloads the default values shipped with the application and \
                      restores JPEG as the default choice.",
    reset_button: "Reset to default values",
    language_label: "Language:",
    about_text: "RecoveryRust finds your lost files — photos (JPEG, PNG), documents (PDF, Word, \
                 Excel) and videos (MP4, AVI) — by scanning your disk byte by byte. The original \
                 media is never modified, recovered files are sorted by file type and duplicates \
                 are discarded.",
    about_credit: "RecoveryRust — developed by Baptiste Garay, from Montpellier (computer science \
                   teacher, developer, IT maintenance). Designed to be simple, fast and usable by \
                   everyone, as a continuation of PhotoRec. Thanks to its creator for his \
                   reference work and for the inspiration.",
    about_cv: "",
    about_author: "Author:",
    about_language: "Language:",
    about_ui: "Interface:",
    about_license: "License:",
    about_analysis: "Scanning:",
    about_analysis_value: "Read-only, structural validation (JPEG, PNG, PDF, Word, Excel, MP4, \
                           AVI)",
    support_title: "Support the project",
    support_text: "RecoveryRust is free and will stay free. If the app helped you, you can rate \
                   it on GitHub or buy me a coffee to support development.",
    support_github: "Rate the project on GitHub",
    support_donate: "Make a donation",
    support_soon: "This link will be enabled once the project is officially released. Thanks for \
                   your interest!",
    volume_name: "Volume {0}",
    source_physical: "Physical disk",
    source_volume: "Volume",
    source_image: "Disk image",
    cat_images: "Image",
    cat_documents: "Documents",
    cat_videos: "Videos",
    cat_musiques: "Music",
    fmt_jpeg: "JPEG (.jpg)",
    fmt_png: "PNG (.png)",
    fmt_gif: "GIF (.gif)",
    fmt_pdf: "PDF (.pdf)",
    fmt_zip: "ZIP (.zip)",
    fmt_docx: "Word (.docx)",
    fmt_xlsx: "Excel (.xlsx)",
    fmt_odt: "OpenDocument Text (.odt)",
    fmt_ods: "OpenDocument Spreadsheet (.ods)",
    fmt_mp4: "MP4 video (.mp4)",
    fmt_avi: "AVI video (.avi)",
    fmt_mp3: "MP3 audio (.mp3)",
    status_verified: "Verified",
    status_incomplete: "Incomplete",
    status_suspect: "Suspicious",
};

/// Libellés espagnols.
static ES: Strings = Strings {
    window_title: "RecoveryRust - Recuperación 100 % Rust",
    powered_by: "Impulsado por Rust",
    tab_home: "Inicio",
    tab_recovery: "Recuperación",
    tab_settings: "Configuración",
    tab_about: "Acerca de",
    status_scanning: "Análisis en curso…",
    status_failed: "Error del análisis",
    status_done: "Análisis completado",
    status_ready_step: "Listo — Paso {0} de {1}",
    status_ready_idle: "Listo — Sin operaciones en curso",
    action_next: "Siguiente",
    action_previous: "Anterior",
    action_cancel: "Cancelar",
    action_stop: "Detener",
    action_open_dest: "Abrir la carpeta de destino",
    action_new_recovery: "Nueva recuperación",
    action_start: "Iniciar la recuperación",
    confirm_stop_title: "Confirmar detención",
    confirm_stop_body: "¿Seguro que desea interrumpir el análisis en curso?",
    confirm_stop_yes: "Sí, detener",
    confirm_stop_no: "Continuar el análisis",
    scan_interrupted: "Análisis interrumpido",
    scan_done: "Análisis completado",
    scan_summary: "{0} archivo(s) recuperado(s), {1} foto(s) sin color apartada(s), {2} foto(s) \
                   parcial(es) conservada(s) aparte, {3} duplicado(s) eliminado(s), {4} archivo(s) \
                   ilegible(s) eliminado(s).",
    scan_failed: "Error del análisis: {0}",
    notice_no_source: "Seleccione una fuente para analizar.",
    notice_no_destination: "Elija una carpeta de destino.",
    notice_no_format: "Active al menos un formato.",
    notice_create_dir: "No se puede crear «{0}»: {1}",
    home_tagline: "Recupere sus fotos, documentos y vídeos perdidos — de forma sencilla y segura",
    home_start: "Comenzar la recuperación",
    feat1_title: "Sencillo y guiado",
    feat1_text: "Elija el soporte que desea analizar, los tipos de archivo y la carpeta: la \
                 recuperación se inicia en unos pocos clics.",
    feat2_title: "Sin ningún riesgo",
    feat2_text: "Su disco solo se lee: no se escribe ni se modifica nada en el soporte analizado.",
    feat3_title: "Fotos, documentos y vídeos",
    feat3_text: "Imágenes JPEG y PNG, documentos PDF, Word y Excel, vídeos MP4 y AVI.",
    step_device: "Dispositivo",
    step_formats: "Formatos",
    step_destination: "Destino",
    step_progress: "Progreso",
    step1_title: "Paso 1: Elegir el dispositivo que se va a analizar",
    step1_subtitle: "Seleccione el disco, la memoria USB o la tarjeta donde estaban sus archivos \
                     perdidos.",
    no_device: "No se ha detectado ningún dispositivo. Conecte un soporte y actualice la lista.",
    refresh_disks: "Actualizar discos",
    step1_banner: "El análisis recorre todo el dispositivo seleccionado, sector a sector. Nunca \
                   recupere archivos directamente en el disco que está analizando, para no \
                   sobrescribir sus datos: la fuente siempre se abre en solo lectura.",
    step2_title: "Paso 2: Formatos de archivo que se van a buscar",
    step2_subtitle: "Los archivos se ordenan por tipo y luego por formato. Solo se conservan las \
                     imágenes utilizables en los resultados finales.",
    soon: "próximamente",
    step2_banner: "Cada análisis crea una carpeta por tipo (Image, Documents, Videos, Musiques), \
                   con una subcarpeta por formato.",
    step3_title: "Paso 3: Carpeta de destino",
    step3_subtitle: "Elija dónde guardar los archivos recuperados, en un disco distinto al de la \
                     fuente.",
    save_in: "Guardar en:",
    choose_folder: "Elegir una carpeta…",
    dest_hint: "D:\\recuperacion",
    step3_banner: "Cada análisis crea una subcarpeta con fecha y hora \
                   (AAAAMMDD.recovery.h.min.sec) que contiene las carpetas de tipo (Image, \
                   Documents, Videos, Musiques); la carpeta elegida se recuerda entre sesiones.",
    step4_title: "Paso 4: Progreso y análisis",
    step4_subtitle: "La barra inferior permite iniciar el análisis y seguir su avance en tiempo \
                     real.",
    scanned: "Recorrido:",
    files_recovered: "Archivos recuperados:",
    stat_aside: "Fotos sin color apartadas:",
    stat_partial: "Fotos parciales conservadas aparte:",
    stat_duplicates: "Duplicados eliminados:",
    stat_discarded: "Archivos ilegibles eliminados:",
    stat_duration: "Duración:",
    open_results: "Abrir la carpeta de resultados",
    last_files: "Últimos archivos recuperados",
    postscan_title: "Acciones posteriores al análisis",
    doc_rename_action: "Renombrar los documentos según su título",
    doc_rename_hint: "Da a los documentos recuperados (.docx, .odt, .ods, .pdf) un nombre tomado de \
                      su título interno o de sus primeras palabras legibles. Los documentos sin \
                      título conservan su nombre genérico.",
    doc_rename_result: "{0} documento(s) renombrado(s).",
    exif_rename_action: "Renombrar las fotos por fecha EXIF",
    exif_rename_hint: "Renombra las fotos JPEG recuperadas como AAAAMMJJ_001.jpg según su fecha de \
                       captura EXIF (orden cronológico). Las fotos sin fecha EXIF no se modifican.",
    postscan_result: "{0} foto(s) renombrada(s).",
    postscan_error: "No se pudo renombrar: {0}",
    select_all: "Seleccionar todo",
    deselect_all: "Deseleccionar todo",
    settings_title: "Configuración",
    settings_subtitle: "Valores propuestos por defecto al abrir la aplicación.",
    stat_dest_default: "Carpeta de destino por defecto:",
    no_dest: "(ninguna — se elige durante el análisis)",
    stat_formats_default: "Formatos activados por defecto:",
    value_none: "(ninguno)",
    stat_config_file: "Archivo de configuración:",
    settings_banner: "«Reiniciar» recarga los valores por defecto incluidos con la aplicación y \
                      restablece JPEG como opción por defecto.",
    reset_button: "Restablecer los valores por defecto",
    language_label: "Idioma:",
    about_text: "RecoveryRust encuentra sus archivos perdidos — fotos (JPEG, PNG), documentos \
                 (PDF, Word, Excel) y vídeos (MP4, AVI) — analizando su disco byte a byte. El \
                 soporte original nunca se modifica, los archivos recuperados se ordenan por tipo \
                 y se descartan los duplicados.",
    about_credit: "RecoveryRust — desarrollado por Baptiste Garay, de Montpellier (profesor de \
                   informática, desarrollador, mantenimiento informático). Pensado para ser \
                   simple, rápido y usable por todos, en la continuación de PhotoRec. Gracias a \
                   su creador por su trabajo de referencia y por la inspiración.",
    about_cv: "",
    about_author: "Autor:",
    about_language: "Lenguaje:",
    about_ui: "Interfaz:",
    about_license: "Licencia:",
    about_analysis: "Análisis:",
    about_analysis_value: "Solo lectura, validación estructural (JPEG, PNG, PDF, Word, Excel, \
                           MP4, AVI)",
    support_title: "Apoyar el proyecto",
    support_text: "RecoveryRust es gratis y lo seguirá siendo. Si la aplicación le ha ayudado, \
                   puede valorarla en GitHub o invitarme a un café para apoyar el desarrollo.",
    support_github: "Valorar el proyecto en GitHub",
    support_donate: "Hacer una donación",
    support_soon: "Este enlace se activará cuando el proyecto se publique oficialmente. ¡Gracias \
                   por su interés!",
    volume_name: "Volumen {0}",
    source_physical: "Disco físico",
    source_volume: "Volumen",
    source_image: "Imagen de disco",
    cat_images: "Imagen",
    cat_documents: "Documentos",
    cat_videos: "Vídeos",
    cat_musiques: "Música",
    fmt_jpeg: "JPEG (.jpg)",
    fmt_png: "PNG (.png)",
    fmt_gif: "GIF (.gif)",
    fmt_pdf: "PDF (.pdf)",
    fmt_zip: "ZIP (.zip)",
    fmt_docx: "Word (.docx)",
    fmt_xlsx: "Excel (.xlsx)",
    fmt_odt: "OpenDocument Texto (.odt)",
    fmt_ods: "OpenDocument Hoja (.ods)",
    fmt_mp4: "Vídeo MP4 (.mp4)",
    fmt_avi: "Vídeo AVI (.avi)",
    fmt_mp3: "Audio MP3 (.mp3)",
    status_verified: "Verificado",
    status_incomplete: "Incompleto",
    status_suspect: "Dudoso",
};

/// Libellés allemands.
static DE: Strings = Strings {
    window_title: "RecoveryRust - 100 % Rust Datenrettung",
    powered_by: "Angetrieben von Rust",
    tab_home: "Start",
    tab_recovery: "Wiederherstellung",
    tab_settings: "Einstellungen",
    tab_about: "Über",
    status_scanning: "Analyse läuft…",
    status_failed: "Analyse fehlgeschlagen",
    status_done: "Analyse abgeschlossen",
    status_ready_step: "Bereit — Schritt {0} von {1}",
    status_ready_idle: "Bereit — Kein Vorgang läuft",
    action_next: "Weiter",
    action_previous: "Zurück",
    action_cancel: "Abbrechen",
    action_stop: "Stoppen",
    action_open_dest: "Zielordner öffnen",
    action_new_recovery: "Neue Wiederherstellung",
    action_start: "Wiederherstellung starten",
    confirm_stop_title: "Stopp bestätigen",
    confirm_stop_body: "Möchten Sie die laufende Analyse wirklich unterbrechen?",
    confirm_stop_yes: "Ja, stoppen",
    confirm_stop_no: "Analyse fortsetzen",
    scan_interrupted: "Analyse unterbrochen",
    scan_done: "Analyse abgeschlossen",
    scan_summary: "{0} Datei(en) wiederhergestellt, {1} farblose Foto(s) beiseitegelegt, {2} \
                   teilweise Foto(s) separat aufbewahrt, {3} Duplikat(e) entfernt, {4} unlesbare \
                   Datei(en) entfernt.",
    scan_failed: "Analyse fehlgeschlagen: {0}",
    notice_no_source: "Wählen Sie eine Quelle zum Analysieren.",
    notice_no_destination: "Wählen Sie einen Zielordner.",
    notice_no_format: "Aktivieren Sie mindestens ein Format.",
    notice_create_dir: "„{0}“ kann nicht erstellt werden: {1}",
    home_tagline: "Stellen Sie Ihre verlorenen Fotos, Dokumente und Videos wieder her — einfach \
                   und sicher",
    home_start: "Wiederherstellung starten",
    feat1_title: "Einfach und geführt",
    feat1_text: "Wählen Sie das Medium, die Dateitypen und dann den Ordner: Die Wiederherstellung \
                 startet mit wenigen Klicks.",
    feat2_title: "Völlig risikofrei",
    feat2_text: "Ihre Festplatte wird nur gelesen: Auf dem analysierten Medium wird nichts \
                 geschrieben oder geändert.",
    feat3_title: "Fotos, Dokumente und Videos",
    feat3_text: "JPEG- und PNG-Bilder, PDF-, Word- und Excel-Dokumente, MP4- und AVI-Videos.",
    step_device: "Gerät",
    step_formats: "Formate",
    step_destination: "Ziel",
    step_progress: "Fortschritt",
    step1_title: "Schritt 1: Gerät zum Analysieren wählen",
    step1_subtitle: "Wählen Sie die Festplatte, den USB-Stick oder die Speicherkarte, auf der sich \
                     Ihre verlorenen Dateien befanden.",
    no_device: "Kein Gerät erkannt. Schließen Sie ein Medium an und aktualisieren Sie die Liste.",
    refresh_disks: "Datenträger aktualisieren",
    step1_banner: "Die Analyse durchläuft das gesamte ausgewählte Gerät, Sektor für Sektor. \
                   Stellen Sie Dateien niemals direkt auf der analysierten Festplatte wieder her, \
                   um ein Überschreiben Ihrer Daten zu vermeiden: Die Quelle wird immer \
                   schreibgeschützt geöffnet.",
    step2_title: "Schritt 2: Zu suchende Dateiformate",
    step2_subtitle: "Die Dateien werden nach Typ und dann nach Format sortiert. Nur nutzbare \
                     Bilder bleiben in den Endergebnissen erhalten.",
    soon: "bald verfügbar",
    step2_banner: "Jede Analyse erstellt einen Ordner pro Typ (Image, Documents, Videos, Musiques) \
                   mit einem Unterordner pro Format.",
    step3_title: "Schritt 3: Zielordner",
    step3_subtitle: "Wählen Sie, wo die wiederhergestellten Dateien gespeichert werden sollen — \
                     auf einer anderen Festplatte als der Quelle.",
    save_in: "Speichern unter:",
    choose_folder: "Ordner wählen…",
    dest_hint: "D:\\wiederherstellung",
    step3_banner: "Jede Analyse erstellt einen zeitgestempelten Unterordner \
                   (JJJJMMTT.recovery.h.min.sec) mit den Typordnern (Image, Documents, Videos, \
                   Musiques); der gewählte Ordner wird zwischen den Sitzungen gemerkt.",
    step4_title: "Schritt 4: Fortschritt & Analyse",
    step4_subtitle: "Die untere Leiste dient zum Starten der Analyse und zum Verfolgen des \
                     Fortschritts in Echtzeit.",
    scanned: "Geprüft:",
    files_recovered: "Wiederhergestellte Dateien:",
    stat_aside: "Beiseitegelegte farblose Fotos:",
    stat_partial: "Separat aufbewahrte teilweise Fotos:",
    stat_duplicates: "Entfernte Duplikate:",
    stat_discarded: "Entfernte unlesbare Dateien:",
    stat_duration: "Dauer:",
    open_results: "Ergebnisordner öffnen",
    last_files: "Zuletzt wiederhergestellte Dateien",
    postscan_title: "Aktionen nach der Analyse",
    doc_rename_action: "Dokumente nach ihrem Titel umbenennen",
    doc_rename_hint: "Gibt wiederhergestellten Dokumenten (.docx, .odt, .ods, .pdf) einen Namen \
                      aus ihrem internen Titel oder ihren ersten lesbaren Wörtern. Dokumente ohne \
                      Titel behalten ihren generischen Namen.",
    doc_rename_result: "{0} Dokument(e) umbenannt.",
    exif_rename_action: "Fotos nach EXIF-Datum umbenennen",
    exif_rename_hint: "Benennt wiederhergestellte JPEG-Fotos anhand ihres EXIF-Aufnahmedatums in \
                       JJJJMMTT_001.jpg um (chronologische Reihenfolge). Fotos ohne EXIF-Datum \
                       bleiben unverändert.",
    postscan_result: "{0} Foto(s) umbenannt.",
    postscan_error: "Umbenennen nicht möglich: {0}",
    select_all: "Alle auswählen",
    deselect_all: "Auswahl aufheben",
    settings_title: "Einstellungen",
    settings_subtitle: "Standardwerte, die beim Start der Anwendung vorgeschlagen werden.",
    stat_dest_default: "Standard-Zielordner:",
    no_dest: "(keiner — während der Analyse wählen)",
    stat_formats_default: "Standardmäßig aktivierte Formate:",
    value_none: "(keine)",
    stat_config_file: "Konfigurationsdatei:",
    settings_banner: "„Zurücksetzen“ lädt die mit der Anwendung gelieferten Standardwerte neu und \
                      stellt JPEG als Standardauswahl wieder her.",
    reset_button: "Auf Standardwerte zurücksetzen",
    language_label: "Sprache:",
    about_text: "RecoveryRust findet Ihre verlorenen Dateien — Fotos (JPEG, PNG), Dokumente (PDF, \
                 Word, Excel) und Videos (MP4, AVI) — indem es Ihre Festplatte Byte für Byte \
                 analysiert. Das Originalmedium wird nie verändert, wiederhergestellte Dateien \
                 werden nach Dateityp sortiert und Duplikate verworfen.",
    about_credit: "RecoveryRust — entwickelt von Baptiste Garay aus Montpellier (Informatiklehrer, \
                   Entwickler, IT-Wartung). Gedacht als einfach, schnell und für alle nutzbar, in \
                   der Nachfolge von PhotoRec. Dank an seinen Schöpfer für seine Referenzarbeit \
                   und die Inspiration.",
    about_cv: "",
    about_author: "Autor:",
    about_language: "Sprache:",
    about_ui: "Oberfläche:",
    about_license: "Lizenz:",
    about_analysis: "Analyse:",
    about_analysis_value: "Nur Lesen, strukturelle Prüfung (JPEG, PNG, PDF, Word, Excel, MP4, AVI)",
    support_title: "Das Projekt unterstützen",
    support_text: "RecoveryRust ist kostenlos und bleibt es. Wenn Ihnen die Anwendung geholfen \
                   hat, können Sie sie auf GitHub bewerten oder mir einen Kaffee spendieren, um die \
                   Entwicklung zu unterstützen.",
    support_github: "Projekt auf GitHub bewerten",
    support_donate: "Spenden",
    support_soon: "Dieser Link wird aktiviert, sobald das Projekt offiziell veröffentlicht ist. \
                   Danke für Ihr Interesse!",
    volume_name: "Volume {0}",
    source_physical: "Physischer Datenträger",
    source_volume: "Volume",
    source_image: "Datenträgerabbild",
    cat_images: "Bild",
    cat_documents: "Dokumente",
    cat_videos: "Videos",
    cat_musiques: "Musik",
    fmt_jpeg: "JPEG (.jpg)",
    fmt_png: "PNG (.png)",
    fmt_gif: "GIF (.gif)",
    fmt_pdf: "PDF (.pdf)",
    fmt_zip: "ZIP (.zip)",
    fmt_docx: "Word (.docx)",
    fmt_xlsx: "Excel (.xlsx)",
    fmt_odt: "OpenDocument Text (.odt)",
    fmt_ods: "OpenDocument Tabelle (.ods)",
    fmt_mp4: "MP4-Video (.mp4)",
    fmt_avi: "AVI-Video (.avi)",
    fmt_mp3: "MP3-Audio (.mp3)",
    status_verified: "Geprüft",
    status_incomplete: "Unvollständig",
    status_suspect: "Verdächtig",
};

/// Libellés portugais.
static PT: Strings = Strings {
    window_title: "RecoveryRust - Recuperação 100 % Rust",
    powered_by: "Desenvolvido com Rust",
    tab_home: "Início",
    tab_recovery: "Recuperação",
    tab_settings: "Configurações",
    tab_about: "Sobre",
    status_scanning: "Análise em curso…",
    status_failed: "Falha na análise",
    status_done: "Análise concluída",
    status_ready_step: "Pronto — Passo {0} de {1}",
    status_ready_idle: "Pronto — Nenhuma operação em curso",
    action_next: "Seguinte",
    action_previous: "Anterior",
    action_cancel: "Cancelar",
    action_stop: "Parar",
    action_open_dest: "Abrir a pasta de destino",
    action_new_recovery: "Nova recuperação",
    action_start: "Iniciar a recuperação",
    confirm_stop_title: "Confirmar paragem",
    confirm_stop_body: "Pretende realmente interromper a análise em curso?",
    confirm_stop_yes: "Sim, parar",
    confirm_stop_no: "Continuar a análise",
    scan_interrupted: "Análise interrompida",
    scan_done: "Análise concluída",
    scan_summary: "{0} ficheiro(s) recuperado(s), {1} foto(s) sem cor posta(s) de parte, {2} \
                   foto(s) parcial(ais) guardada(s) à parte, {3} duplicado(s) removido(s), {4} \
                   ficheiro(s) ilegível(is) removido(s).",
    scan_failed: "Falha na análise: {0}",
    notice_no_source: "Selecione uma fonte para analisar.",
    notice_no_destination: "Escolha uma pasta de destino.",
    notice_no_format: "Ative pelo menos um formato.",
    notice_create_dir: "Não é possível criar «{0}»: {1}",
    home_tagline: "Recupere as suas fotos, documentos e vídeos perdidos — de forma simples e \
                   segura",
    home_start: "Começar a recuperação",
    feat1_title: "Simples e guiado",
    feat1_text: "Escolha o suporte a analisar, os tipos de ficheiro e depois a pasta: a \
                 recuperação inicia-se com poucos cliques.",
    feat2_title: "Sem qualquer risco",
    feat2_text: "O seu disco é apenas lido: nada é escrito nem alterado no suporte analisado.",
    feat3_title: "Fotos, documentos e vídeos",
    feat3_text: "Imagens JPEG e PNG, documentos PDF, Word e Excel, vídeos MP4 e AVI.",
    step_device: "Dispositivo",
    step_formats: "Formatos",
    step_destination: "Destino",
    step_progress: "Progresso",
    step1_title: "Passo 1: Escolher o dispositivo a analisar",
    step1_subtitle: "Selecione o disco, a pen USB ou o cartão de memória onde estavam os seus \
                     ficheiros perdidos.",
    no_device: "Nenhum dispositivo detetado. Ligue um suporte e atualize a lista.",
    refresh_disks: "Atualizar discos",
    step1_banner: "A análise percorre todo o dispositivo selecionado, setor a setor. Nunca \
                   recupere ficheiros diretamente no disco que está a analisar, para não \
                   sobrescrever os seus dados: a fonte é sempre aberta em modo de leitura.",
    step2_title: "Passo 2: Formatos de ficheiro a procurar",
    step2_subtitle: "Os ficheiros são organizados por tipo e depois por formato. Apenas as imagens \
                     utilizáveis são mantidas nos resultados finais.",
    soon: "em breve",
    step2_banner: "Cada análise cria uma pasta por tipo (Image, Documents, Videos, Musiques) com \
                   uma subpasta por formato.",
    step3_title: "Passo 3: Pasta de destino",
    step3_subtitle: "Escolha onde guardar os ficheiros recuperados, num disco diferente da fonte.",
    save_in: "Guardar em:",
    choose_folder: "Escolher uma pasta…",
    dest_hint: "D:\\recuperacao",
    step3_banner: "Cada análise cria uma subpasta com data e hora (AAAAMMDD.recovery.h.min.sec) \
                   contendo as pastas de tipo (Image, Documents, Videos, Musiques); a pasta \
                   escolhida é memorizada entre sessões.",
    step4_title: "Passo 4: Progresso e análise",
    step4_subtitle: "A barra inferior permite iniciar a análise e acompanhar o seu avanço em tempo \
                     real.",
    scanned: "Percorrido:",
    files_recovered: "Ficheiros recuperados:",
    stat_aside: "Fotos sem cor postas de parte:",
    stat_partial: "Fotos parciais guardadas à parte:",
    stat_duplicates: "Duplicados removidos:",
    stat_discarded: "Ficheiros ilegíveis removidos:",
    stat_duration: "Duração:",
    open_results: "Abrir a pasta de resultados",
    last_files: "Últimos ficheiros recuperados",
    postscan_title: "Ações após a análise",
    doc_rename_action: "Renomear os documentos pelo seu título",
    doc_rename_hint: "Dá aos documentos recuperados (.docx, .odt, .ods, .pdf) um nome retirado do \
                      seu título interno ou das suas primeiras palavras legíveis. Os documentos \
                      sem título mantêm o nome genérico.",
    doc_rename_result: "{0} documento(s) renomeado(s).",
    exif_rename_action: "Renomear as fotos pela data EXIF",
    exif_rename_hint: "Renomeia as fotos JPEG recuperadas como AAAAMMDD_001.jpg segundo a sua data \
                       de captura EXIF (ordem cronológica). As fotos sem data EXIF permanecem \
                       inalteradas.",
    postscan_result: "{0} foto(s) renomeada(s).",
    postscan_error: "Não foi possível renomear: {0}",
    select_all: "Selecionar tudo",
    deselect_all: "Desmarcar tudo",
    settings_title: "Configurações",
    settings_subtitle: "Valores propostos por defeito ao abrir a aplicação.",
    stat_dest_default: "Pasta de destino por defeito:",
    no_dest: "(nenhuma — a escolher durante a análise)",
    stat_formats_default: "Formatos ativados por defeito:",
    value_none: "(nenhum)",
    stat_config_file: "Ficheiro de configuração:",
    settings_banner: "«Reiniciar» recarrega os valores por defeito incluídos com a aplicação e \
                      repõe o formato JPEG como opção por defeito.",
    reset_button: "Repor os valores por defeito",
    language_label: "Idioma:",
    about_text: "O RecoveryRust encontra os seus ficheiros perdidos — fotos (JPEG, PNG), \
                 documentos (PDF, Word, Excel) e vídeos (MP4, AVI) — analisando o seu disco byte a \
                 byte. O suporte original nunca é alterado, os ficheiros recuperados são \
                 organizados por tipo e os duplicados são descartados.",
    about_credit: "RecoveryRust — desenvolvido por Baptiste Garay, de Montpellier (professor de \
                   informática, programador, manutenção informática). Pensado para ser simples, \
                   rápido e utilizável por todos, na continuidade do PhotoRec. Obrigado ao seu \
                   criador pelo seu trabalho de referência e pela inspiração.",
    about_cv: "",
    about_author: "Autor:",
    about_language: "Linguagem:",
    about_ui: "Interface:",
    about_license: "Licença:",
    about_analysis: "Análise:",
    about_analysis_value: "Só leitura, validação estrutural (JPEG, PNG, PDF, Word, Excel, MP4, AVI)",
    support_title: "Apoiar o projeto",
    support_text: "O RecoveryRust é gratuito e continuará a sê-lo. Se a aplicação o ajudou, pode \
                   avaliá-la no GitHub ou oferecer-me um café para apoiar o desenvolvimento.",
    support_github: "Avaliar o projeto no GitHub",
    support_donate: "Fazer um donativo",
    support_soon: "Esta ligação será ativada quando o projeto for publicado oficialmente. Obrigado \
                   pelo seu interesse!",
    volume_name: "Volume {0}",
    source_physical: "Disco físico",
    source_volume: "Volume",
    source_image: "Imagem de disco",
    cat_images: "Imagem",
    cat_documents: "Documentos",
    cat_videos: "Vídeos",
    cat_musiques: "Música",
    fmt_jpeg: "JPEG (.jpg)",
    fmt_png: "PNG (.png)",
    fmt_gif: "GIF (.gif)",
    fmt_pdf: "PDF (.pdf)",
    fmt_zip: "ZIP (.zip)",
    fmt_docx: "Word (.docx)",
    fmt_xlsx: "Excel (.xlsx)",
    fmt_odt: "OpenDocument Texto (.odt)",
    fmt_ods: "OpenDocument Folha (.ods)",
    fmt_mp4: "Vídeo MP4 (.mp4)",
    fmt_avi: "Vídeo AVI (.avi)",
    fmt_mp3: "Áudio MP3 (.mp3)",
    status_verified: "Verificado",
    status_incomplete: "Incompleto",
    status_suspect: "Suspeito",
};

/// Libellés italiens.
static IT: Strings = Strings {
    window_title: "RecoveryRust - Recupero 100 % Rust",
    powered_by: "Basato su Rust",
    tab_home: "Home",
    tab_recovery: "Recupero",
    tab_settings: "Impostazioni",
    tab_about: "Informazioni",
    status_scanning: "Analisi in corso…",
    status_failed: "Analisi non riuscita",
    status_done: "Analisi completata",
    status_ready_step: "Pronto — Passo {0} di {1}",
    status_ready_idle: "Pronto — Nessuna operazione in corso",
    action_next: "Avanti",
    action_previous: "Indietro",
    action_cancel: "Annulla",
    action_stop: "Interrompi",
    action_open_dest: "Apri la cartella di destinazione",
    action_new_recovery: "Nuovo recupero",
    action_start: "Avvia il recupero",
    confirm_stop_title: "Conferma interruzione",
    confirm_stop_body: "Vuoi davvero interrompere l'analisi in corso?",
    confirm_stop_yes: "Sì, interrompi",
    confirm_stop_no: "Continua l'analisi",
    scan_interrupted: "Analisi interrotta",
    scan_done: "Analisi completata",
    scan_summary: "{0} file recuperato(i), {1} foto senza colore messa(e) da parte, {2} foto \
                   parziale(i) conservata(e) a parte, {3} duplicato(i) rimosso(i), {4} file \
                   illeggibile(i) rimosso(i).",
    scan_failed: "Analisi non riuscita: {0}",
    notice_no_source: "Seleziona una sorgente da analizzare.",
    notice_no_destination: "Scegli una cartella di destinazione.",
    notice_no_format: "Attiva almeno un formato.",
    notice_create_dir: "Impossibile creare «{0}»: {1}",
    home_tagline: "Recupera le tue foto, i documenti e i video perduti — in modo semplice e sicuro",
    home_start: "Inizia il recupero",
    feat1_title: "Semplice e guidato",
    feat1_text: "Scegli il supporto da analizzare, i tipi di file e poi la cartella: il recupero \
                 parte in pochi clic.",
    feat2_title: "Senza alcun rischio",
    feat2_text: "Il disco viene solo letto: nulla viene scritto o modificato sul supporto \
                 analizzato.",
    feat3_title: "Foto, documenti e video",
    feat3_text: "Immagini JPEG e PNG, documenti PDF, Word ed Excel, video MP4 e AVI.",
    step_device: "Dispositivo",
    step_formats: "Formati",
    step_destination: "Destinazione",
    step_progress: "Avanzamento",
    step1_title: "Passo 1: Scegli il dispositivo da analizzare",
    step1_subtitle: "Seleziona il disco, la chiavetta USB o la scheda di memoria dove si trovavano \
                     i tuoi file perduti.",
    no_device: "Nessun dispositivo rilevato. Collega un supporto e aggiorna l'elenco.",
    refresh_disks: "Aggiorna i dischi",
    step1_banner: "L'analisi percorre l'intero dispositivo selezionato, settore per settore. Non \
                   recuperare mai file direttamente sul disco che stai analizzando, per evitare di \
                   sovrascrivere i tuoi dati: la sorgente è sempre aperta in sola lettura.",
    step2_title: "Passo 2: Formati di file da cercare",
    step2_subtitle: "I file sono ordinati per tipo e poi per formato. Solo le immagini utilizzabili \
                     sono mantenute nei risultati finali.",
    soon: "prossimamente",
    step2_banner: "Ogni analisi crea una cartella per tipo (Image, Documents, Videos, Musiques) con \
                   una sottocartella per formato.",
    step3_title: "Passo 3: Cartella di destinazione",
    step3_subtitle: "Scegli dove salvare i file recuperati, su un disco diverso dalla sorgente.",
    save_in: "Salva in:",
    choose_folder: "Scegli una cartella…",
    dest_hint: "D:\\recupero",
    step3_banner: "Ogni analisi crea una sottocartella con data e ora (AAAAMMGG.recovery.h.min.sec) \
                   contenente le cartelle di tipo (Image, Documents, Videos, Musiques); la cartella \
                   scelta viene ricordata tra una sessione e l'altra.",
    step4_title: "Passo 4: Avanzamento e analisi",
    step4_subtitle: "La barra inferiore permette di avviare l'analisi e di seguirne l'avanzamento \
                     in tempo reale.",
    scanned: "Esaminato:",
    files_recovered: "File recuperati:",
    stat_aside: "Foto senza colore messe da parte:",
    stat_partial: "Foto parziali conservate a parte:",
    stat_duplicates: "Duplicati rimossi:",
    stat_discarded: "File illeggibili rimossi:",
    stat_duration: "Durata:",
    open_results: "Apri la cartella dei risultati",
    last_files: "Ultimi file recuperati",
    postscan_title: "Azioni successive all'analisi",
    doc_rename_action: "Rinomina i documenti in base al loro titolo",
    doc_rename_hint: "Assegna ai documenti recuperati (.docx, .odt, .ods, .pdf) un nome tratto dal \
                      loro titolo interno o dalle prime parole leggibili. I documenti senza titolo \
                      mantengono il nome generico.",
    doc_rename_result: "{0} documento(i) rinominato(i).",
    exif_rename_action: "Rinomina le foto in base alla data EXIF",
    exif_rename_hint: "Rinomina le foto JPEG recuperate come AAAAMMGG_001.jpg in base alla loro \
                       data di scatto EXIF (ordine cronologico). Le foto senza data EXIF restano \
                       invariate.",
    postscan_result: "{0} foto rinominata(e).",
    postscan_error: "Impossibile rinominare: {0}",
    select_all: "Seleziona tutto",
    deselect_all: "Deseleziona tutto",
    settings_title: "Impostazioni",
    settings_subtitle: "Valori proposti per impostazione predefinita all'apertura dell'applicazione.",
    stat_dest_default: "Cartella di destinazione predefinita:",
    no_dest: "(nessuna — da scegliere durante l'analisi)",
    stat_formats_default: "Formati attivati per impostazione predefinita:",
    value_none: "(nessuno)",
    stat_config_file: "File di configurazione:",
    settings_banner: "«Ripristina» ricarica i valori predefiniti forniti con l'applicazione e \
                      ripristina il formato JPEG come scelta predefinita.",
    reset_button: "Ripristina i valori predefiniti",
    language_label: "Lingua:",
    about_text: "RecoveryRust ritrova i tuoi file perduti — foto (JPEG, PNG), documenti (PDF, Word, \
                 Excel) e video (MP4, AVI) — analizzando il tuo disco byte per byte. Il supporto \
                 originale non viene mai modificato, i file recuperati sono ordinati per tipo e i \
                 duplicati vengono scartati.",
    about_credit: "RecoveryRust — sviluppato da Baptiste Garay, di Montpellier (insegnante di \
                   informatica, sviluppatore, manutenzione informatica). Pensato per essere \
                   semplice, rapido e utilizzabile da tutti, nel solco di PhotoRec. Grazie al suo \
                   creatore per il suo lavoro di riferimento e per l'ispirazione.",
    about_cv: "",
    about_author: "Autore:",
    about_language: "Linguaggio:",
    about_ui: "Interfaccia:",
    about_license: "Licenza:",
    about_analysis: "Analisi:",
    about_analysis_value: "Sola lettura, validazione strutturale (JPEG, PNG, PDF, Word, Excel, MP4, \
                           AVI)",
    support_title: "Sostieni il progetto",
    support_text: "RecoveryRust è gratuito e lo resterà. Se l'applicazione ti è stata utile, puoi \
                   valutarla su GitHub o offrirmi un caffè per sostenere lo sviluppo.",
    support_github: "Valuta il progetto su GitHub",
    support_donate: "Fai una donazione",
    support_soon: "Questo link sarà attivato alla pubblicazione ufficiale del progetto. Grazie per \
                   il tuo interesse!",
    volume_name: "Volume {0}",
    source_physical: "Disco fisico",
    source_volume: "Volume",
    source_image: "Immagine disco",
    cat_images: "Immagine",
    cat_documents: "Documenti",
    cat_videos: "Video",
    cat_musiques: "Musica",
    fmt_jpeg: "JPEG (.jpg)",
    fmt_png: "PNG (.png)",
    fmt_gif: "GIF (.gif)",
    fmt_pdf: "PDF (.pdf)",
    fmt_zip: "ZIP (.zip)",
    fmt_docx: "Word (.docx)",
    fmt_xlsx: "Excel (.xlsx)",
    fmt_odt: "OpenDocument Testo (.odt)",
    fmt_ods: "OpenDocument Foglio (.ods)",
    fmt_mp4: "Video MP4 (.mp4)",
    fmt_avi: "Video AVI (.avi)",
    fmt_mp3: "Audio MP3 (.mp3)",
    status_verified: "Verificato",
    status_incomplete: "Incompleto",
    status_suspect: "Dubbio",
};

/// Libellés néerlandais.
static NL: Strings = Strings {
    window_title: "RecoveryRust - 100 % Rust gegevensherstel",
    powered_by: "Aangedreven door Rust",
    tab_home: "Start",
    tab_recovery: "Herstel",
    tab_settings: "Instellingen",
    tab_about: "Over",
    status_scanning: "Analyse bezig…",
    status_failed: "Analyse mislukt",
    status_done: "Analyse voltooid",
    status_ready_step: "Gereed — Stap {0} van {1}",
    status_ready_idle: "Gereed — Geen bewerking actief",
    action_next: "Volgende",
    action_previous: "Vorige",
    action_cancel: "Annuleren",
    action_stop: "Stoppen",
    action_open_dest: "Doelmap openen",
    action_new_recovery: "Nieuw herstel",
    action_start: "Herstel starten",
    confirm_stop_title: "Stoppen bevestigen",
    confirm_stop_body: "Wilt u de lopende analyse echt onderbreken?",
    confirm_stop_yes: "Ja, stoppen",
    confirm_stop_no: "Analyse voortzetten",
    scan_interrupted: "Analyse onderbroken",
    scan_done: "Analyse voltooid",
    scan_summary: "{0} bestand(en) hersteld, {1} kleurloze foto('s) opzijgezet, {2} gedeeltelijke \
                   foto('s) apart bewaard, {3} duplicaat(en) verwijderd, {4} onleesbare \
                   bestand(en) verwijderd.",
    scan_failed: "Analyse mislukt: {0}",
    notice_no_source: "Selecteer een bron om te analyseren.",
    notice_no_destination: "Kies een doelmap.",
    notice_no_format: "Schakel minstens één formaat in.",
    notice_create_dir: "Kan „{0}“ niet aanmaken: {1}",
    home_tagline: "Herstel uw verloren foto's, documenten en video's — eenvoudig en veilig",
    home_start: "Herstel starten",
    feat1_title: "Eenvoudig en begeleid",
    feat1_text: "Kies het medium, de bestandstypen en dan de map: het herstel start met enkele \
                 klikken.",
    feat2_title: "Volkomen risicoloos",
    feat2_text: "Uw schijf wordt alleen gelezen: er wordt niets geschreven of gewijzigd op het \
                 geanalyseerde medium.",
    feat3_title: "Foto's, documenten en video's",
    feat3_text: "JPEG- en PNG-afbeeldingen, PDF-, Word- en Excel-documenten, MP4- en AVI-video's.",
    step_device: "Apparaat",
    step_formats: "Formaten",
    step_destination: "Bestemming",
    step_progress: "Voortgang",
    step1_title: "Stap 1: Kies het apparaat om te analyseren",
    step1_subtitle: "Selecteer de schijf, USB-stick of geheugenkaart waar uw verloren bestanden \
                     stonden.",
    no_device: "Geen apparaat gevonden. Sluit een medium aan en vernieuw de lijst.",
    refresh_disks: "Schijven vernieuwen",
    step1_banner: "De analyse doorloopt het hele geselecteerde apparaat, sector na sector. Herstel \
                   bestanden nooit rechtstreeks op de schijf die u analyseert, om uw gegevens niet \
                   te overschrijven: de bron wordt altijd alleen-lezen geopend.",
    step2_title: "Stap 2: Te zoeken bestandsformaten",
    step2_subtitle: "De bestanden worden per type en daarna per formaat gesorteerd. Alleen \
                     bruikbare afbeeldingen blijven in de eindresultaten bewaard.",
    soon: "binnenkort beschikbaar",
    step2_banner: "Elke analyse maakt één map per type (Image, Documents, Videos, Musiques) met een \
                   submap per formaat.",
    step3_title: "Stap 3: Doelmap",
    step3_subtitle: "Kies waar de herstelde bestanden worden opgeslagen, op een andere schijf dan \
                     de bron.",
    save_in: "Opslaan in:",
    choose_folder: "Kies een map…",
    dest_hint: "D:\\herstel",
    step3_banner: "Elke analyse maakt een submap met tijdstempel (JJJJMMDD.recovery.h.min.sec) met \
                   de typemappen (Image, Documents, Videos, Musiques); de gekozen map wordt tussen \
                   sessies onthouden.",
    step4_title: "Stap 4: Voortgang en analyse",
    step4_subtitle: "Met de onderste balk start u de analyse en volgt u de voortgang in realtime.",
    scanned: "Doorzocht:",
    files_recovered: "Herstelde bestanden:",
    stat_aside: "Kleurloze foto's opzijgezet:",
    stat_partial: "Gedeeltelijke foto's apart bewaard:",
    stat_duplicates: "Duplicaten verwijderd:",
    stat_discarded: "Onleesbare bestanden verwijderd:",
    stat_duration: "Duur:",
    open_results: "Resultatenmap openen",
    last_files: "Laatst herstelde bestanden",
    postscan_title: "Acties na de analyse",
    doc_rename_action: "Documenten hernoemen op basis van hun titel",
    doc_rename_hint: "Geeft herstelde documenten (.docx, .odt, .ods, .pdf) een naam uit hun interne \
                      titel of hun eerste leesbare woorden. Documenten zonder titel behouden hun \
                      generieke naam.",
    doc_rename_result: "{0} document(en) hernoemd.",
    exif_rename_action: "Foto's hernoemen op EXIF-datum",
    exif_rename_hint: "Hernoemt herstelde JPEG-foto's als JJJJMMDD_001.jpg op basis van hun \
                       EXIF-opnamedatum (chronologische volgorde). Foto's zonder EXIF-datum blijven \
                       ongewijzigd.",
    postscan_result: "{0} foto('s) hernoemd.",
    postscan_error: "Hernoemen niet mogelijk: {0}",
    select_all: "Alles selecteren",
    deselect_all: "Alles deselecteren",
    settings_title: "Instellingen",
    settings_subtitle: "Standaardwaarden die bij het openen van de toepassing worden voorgesteld.",
    stat_dest_default: "Standaard doelmap:",
    no_dest: "(geen — te kiezen tijdens de analyse)",
    stat_formats_default: "Standaard ingeschakelde formaten:",
    value_none: "(geen)",
    stat_config_file: "Configuratiebestand:",
    settings_banner: "„Resetten“ herlaadt de standaardwaarden die met de toepassing worden \
                      meegeleverd en herstelt JPEG als standaardkeuze.",
    reset_button: "Terugzetten naar standaardwaarden",
    language_label: "Taal:",
    about_text: "RecoveryRust vindt uw verloren bestanden terug — foto's (JPEG, PNG), documenten \
                 (PDF, Word, Excel) en video's (MP4, AVI) — door uw schijf byte voor byte te \
                 analyseren. Het oorspronkelijke medium wordt nooit gewijzigd, herstelde bestanden \
                 worden op bestandstype gesorteerd en duplicaten worden weggegooid.",
    about_credit: "RecoveryRust — ontwikkeld door Baptiste Garay uit Montpellier (leraar \
                   informatica, ontwikkelaar, IT-onderhoud). Bedoeld om eenvoudig, snel en voor \
                   iedereen bruikbaar te zijn, in het verlengde van PhotoRec. Dank aan de maker \
                   voor zijn referentiewerk en de inspiratie.",
    about_cv: "",
    about_author: "Auteur:",
    about_language: "Taal:",
    about_ui: "Interface:",
    about_license: "Licentie:",
    about_analysis: "Analyse:",
    about_analysis_value: "Alleen-lezen, structurele validatie (JPEG, PNG, PDF, Word, Excel, MP4, \
                           AVI)",
    support_title: "Het project steunen",
    support_text: "RecoveryRust is gratis en blijft dat. Als de toepassing u heeft geholpen, kunt u \
                   een beoordeling achterlaten op GitHub of mij een koffie aanbieden om de \
                   ontwikkeling te steunen.",
    support_github: "Project beoordelen op GitHub",
    support_donate: "Een donatie doen",
    support_soon: "Deze link wordt geactiveerd zodra het project officieel is uitgebracht. Bedankt \
                   voor uw interesse!",
    volume_name: "Volume {0}",
    source_physical: "Fysieke schijf",
    source_volume: "Volume",
    source_image: "Schijfkopie",
    cat_images: "Afbeelding",
    cat_documents: "Documenten",
    cat_videos: "Video's",
    cat_musiques: "Muziek",
    fmt_jpeg: "JPEG (.jpg)",
    fmt_png: "PNG (.png)",
    fmt_gif: "GIF (.gif)",
    fmt_pdf: "PDF (.pdf)",
    fmt_zip: "ZIP (.zip)",
    fmt_docx: "Word (.docx)",
    fmt_xlsx: "Excel (.xlsx)",
    fmt_odt: "OpenDocument Tekst (.odt)",
    fmt_ods: "OpenDocument Werkblad (.ods)",
    fmt_mp4: "MP4-video (.mp4)",
    fmt_avi: "AVI-video (.avi)",
    fmt_mp3: "MP3-audio (.mp3)",
    status_verified: "Gecontroleerd",
    status_incomplete: "Onvolledig",
    status_suspect: "Verdacht",
};

/// Libellés polonais.
static PL: Strings = Strings {
    window_title: "RecoveryRust - Odzyskiwanie danych w 100 % Rust",
    powered_by: "Napędzane przez Rust",
    tab_home: "Start",
    tab_recovery: "Odzyskiwanie",
    tab_settings: "Ustawienia",
    tab_about: "O programie",
    status_scanning: "Analiza w toku…",
    status_failed: "Analiza nie powiodła się",
    status_done: "Analiza zakończona",
    status_ready_step: "Gotowe — Krok {0} z {1}",
    status_ready_idle: "Gotowe — Brak trwającej operacji",
    action_next: "Dalej",
    action_previous: "Wstecz",
    action_cancel: "Anuluj",
    action_stop: "Zatrzymaj",
    action_open_dest: "Otwórz folder docelowy",
    action_new_recovery: "Nowe odzyskiwanie",
    action_start: "Rozpocznij odzyskiwanie",
    confirm_stop_title: "Potwierdź zatrzymanie",
    confirm_stop_body: "Czy na pewno chcesz przerwać trwającą analizę?",
    confirm_stop_yes: "Tak, zatrzymaj",
    confirm_stop_no: "Kontynuuj analizę",
    scan_interrupted: "Analiza przerwana",
    scan_done: "Analiza zakończona",
    scan_summary: "Odzyskano {0} plik(ów), odłożono {1} bezbarwnych zdjęć, zachowano osobno {2} \
                   częściowych zdjęć, usunięto {3} duplikat(ów), usunięto {4} nieczytelnych \
                   plik(ów).",
    scan_failed: "Analiza nie powiodła się: {0}",
    notice_no_source: "Wybierz źródło do analizy.",
    notice_no_destination: "Wybierz folder docelowy.",
    notice_no_format: "Włącz co najmniej jeden format.",
    notice_create_dir: "Nie można utworzyć „{0}”: {1}",
    home_tagline: "Odzyskaj utracone zdjęcia, dokumenty i filmy — prosto i bezpiecznie",
    home_start: "Rozpocznij odzyskiwanie",
    feat1_title: "Proste i prowadzone krok po kroku",
    feat1_text: "Wybierz nośnik do analizy, typy plików, a następnie folder: odzyskiwanie startuje \
                 w kilku kliknięciach.",
    feat2_title: "Bez żadnego ryzyka",
    feat2_text: "Twój dysk jest tylko odczytywany: nic nie jest zapisywane ani zmieniane na \
                 analizowanym nośniku.",
    feat3_title: "Zdjęcia, dokumenty i filmy",
    feat3_text: "Obrazy JPEG i PNG, dokumenty PDF, Word i Excel, filmy MP4 i AVI.",
    step_device: "Urządzenie",
    step_formats: "Formaty",
    step_destination: "Miejsce docelowe",
    step_progress: "Postęp",
    step1_title: "Krok 1: Wybierz urządzenie do analizy",
    step1_subtitle: "Wybierz dysk, pendrive lub kartę pamięci, na której znajdowały się utracone \
                     pliki.",
    no_device: "Nie wykryto żadnego urządzenia. Podłącz nośnik i odśwież listę.",
    refresh_disks: "Odśwież dyski",
    step1_banner: "Analiza przechodzi przez całe wybrane urządzenie, sektor po sektorze. Nigdy nie \
                   odzyskuj plików bezpośrednio na dysku, który analizujesz, aby nie nadpisać \
                   danych: źródło jest zawsze otwierane w trybie tylko do odczytu.",
    step2_title: "Krok 2: Formaty plików do wyszukania",
    step2_subtitle: "Pliki są porządkowane według typu, a następnie formatu. W wynikach końcowych \
                     zachowywane są tylko użyteczne obrazy.",
    soon: "wkrótce",
    step2_banner: "Każda analiza tworzy folder dla każdego typu (Image, Documents, Videos, \
                   Musiques) z podfolderem dla każdego formatu.",
    step3_title: "Krok 3: Folder docelowy",
    step3_subtitle: "Wybierz, gdzie zapisać odzyskane pliki — na dysku innym niż źródło.",
    save_in: "Zapisz w:",
    choose_folder: "Wybierz folder…",
    dest_hint: "D:\\odzyskiwanie",
    step3_banner: "Każda analiza tworzy podfolder z datą i godziną (RRRRMMDD.recovery.h.min.sec) \
                   zawierający foldery typów (Image, Documents, Videos, Musiques); wybrany folder \
                   jest zapamiętywany między sesjami.",
    step4_title: "Krok 4: Postęp i analiza",
    step4_subtitle: "Dolny pasek pozwala uruchomić analizę i śledzić jej postęp w czasie \
                     rzeczywistym.",
    scanned: "Przeskanowano:",
    files_recovered: "Odzyskane pliki:",
    stat_aside: "Odłożone bezbarwne zdjęcia:",
    stat_partial: "Częściowe zdjęcia zachowane osobno:",
    stat_duplicates: "Usunięte duplikaty:",
    stat_discarded: "Usunięte nieczytelne pliki:",
    stat_duration: "Czas trwania:",
    open_results: "Otwórz folder wyników",
    last_files: "Ostatnio odzyskane pliki",
    postscan_title: "Działania po analizie",
    doc_rename_action: "Zmień nazwy dokumentów na podstawie ich tytułu",
    doc_rename_hint: "Nadaje odzyskanym dokumentom (.docx, .odt, .ods, .pdf) nazwę pochodzącą z ich \
                      wewnętrznego tytułu lub pierwszych czytelnych słów. Dokumenty bez tytułu \
                      zachowują nazwę ogólną.",
    doc_rename_result: "Zmieniono nazwy {0} dokument(ów).",
    exif_rename_action: "Zmień nazwy zdjęć według daty EXIF",
    exif_rename_hint: "Zmienia nazwy odzyskanych zdjęć JPEG na RRRRMMDD_001.jpg na podstawie daty \
                       wykonania EXIF (porządek chronologiczny). Zdjęcia bez daty EXIF pozostają \
                       bez zmian.",
    postscan_result: "Zmieniono nazwy {0} zdjęć.",
    postscan_error: "Nie można zmienić nazwy: {0}",
    select_all: "Zaznacz wszystko",
    deselect_all: "Odznacz wszystko",
    settings_title: "Ustawienia",
    settings_subtitle: "Wartości domyślne proponowane przy uruchomieniu aplikacji.",
    stat_dest_default: "Domyślny folder docelowy:",
    no_dest: "(brak — do wybrania podczas analizy)",
    stat_formats_default: "Domyślnie włączone formaty:",
    value_none: "(brak)",
    stat_config_file: "Plik konfiguracyjny:",
    settings_banner: "„Resetuj” ponownie wczytuje wartości domyślne dołączone do aplikacji i \
                      przywraca format JPEG jako domyślny wybór.",
    reset_button: "Przywróć wartości domyślne",
    language_label: "Język:",
    about_text: "RecoveryRust odzyskuje utracone pliki — zdjęcia (JPEG, PNG), dokumenty (PDF, Word, \
                 Excel) i filmy (MP4, AVI) — analizując dysk bajt po bajcie. Nośnik źródłowy nigdy \
                 nie jest zmieniany, odzyskane pliki są porządkowane według typu, a duplikaty \
                 odrzucane.",
    about_credit: "RecoveryRust — opracowany przez Baptiste'a Garaya z Montpellier (nauczyciel \
                   informatyki, programista, serwis informatyczny). Pomyślany jako prosty, szybki i \
                   dostępny dla wszystkich, w nawiązaniu do PhotoRec. Podziękowania dla jego \
                   twórcy za pracę wzorcową i inspirację.",
    about_cv: "",
    about_author: "Autor:",
    about_language: "Język:",
    about_ui: "Interfejs:",
    about_license: "Licencja:",
    about_analysis: "Analiza:",
    about_analysis_value: "Tylko odczyt, walidacja strukturalna (JPEG, PNG, PDF, Word, Excel, MP4, \
                           AVI)",
    support_title: "Wesprzyj projekt",
    support_text: "RecoveryRust jest bezpłatny i taki pozostanie. Jeśli aplikacja Ci pomogła, \
                   możesz ocenić ją na GitHubie lub postawić mi kawę, aby wesprzeć rozwój.",
    support_github: "Oceń projekt na GitHubie",
    support_donate: "Przekaż datek",
    support_soon: "Ten link zostanie aktywowany po oficjalnej publikacji projektu. Dziękuję za \
                   zainteresowanie!",
    volume_name: "Wolumin {0}",
    source_physical: "Dysk fizyczny",
    source_volume: "Wolumin",
    source_image: "Obraz dysku",
    cat_images: "Obraz",
    cat_documents: "Dokumenty",
    cat_videos: "Filmy",
    cat_musiques: "Muzyka",
    fmt_jpeg: "JPEG (.jpg)",
    fmt_png: "PNG (.png)",
    fmt_gif: "GIF (.gif)",
    fmt_pdf: "PDF (.pdf)",
    fmt_zip: "ZIP (.zip)",
    fmt_docx: "Word (.docx)",
    fmt_xlsx: "Excel (.xlsx)",
    fmt_odt: "OpenDocument Tekst (.odt)",
    fmt_ods: "OpenDocument Arkusz (.ods)",
    fmt_mp4: "Wideo MP4 (.mp4)",
    fmt_avi: "Wideo AVI (.avi)",
    fmt_mp3: "Audio MP3 (.mp3)",
    status_verified: "Zweryfikowany",
    status_incomplete: "Niekompletny",
    status_suspect: "Podejrzany",
};

/// Libellés suédois.
static SV: Strings = Strings {
    window_title: "RecoveryRust - 100 % Rust dataåterställning",
    powered_by: "Drivs av Rust",
    tab_home: "Start",
    tab_recovery: "Återställning",
    tab_settings: "Inställningar",
    tab_about: "Om",
    status_scanning: "Analys pågår…",
    status_failed: "Analysen misslyckades",
    status_done: "Analysen klar",
    status_ready_step: "Klar — Steg {0} av {1}",
    status_ready_idle: "Klar — Ingen åtgärd pågår",
    action_next: "Nästa",
    action_previous: "Föregående",
    action_cancel: "Avbryt",
    action_stop: "Stoppa",
    action_open_dest: "Öppna målmappen",
    action_new_recovery: "Ny återställning",
    action_start: "Starta återställning",
    confirm_stop_title: "Bekräfta stopp",
    confirm_stop_body: "Vill du verkligen avbryta den pågående analysen?",
    confirm_stop_yes: "Ja, stoppa",
    confirm_stop_no: "Fortsätt analysen",
    scan_interrupted: "Analysen avbröts",
    scan_done: "Analysen klar",
    scan_summary: "{0} fil(er) återställda, {1} färglösa foto(n) lagda åt sidan, {2} partiella \
                   foto(n) sparade separat, {3} dubblett(er) borttagna, {4} oläsbara fil(er) \
                   borttagna.",
    scan_failed: "Analysen misslyckades: {0}",
    notice_no_source: "Välj en källa att analysera.",
    notice_no_destination: "Välj en målmapp.",
    notice_no_format: "Aktivera minst ett format.",
    notice_create_dir: "Kan inte skapa ”{0}”: {1}",
    home_tagline: "Återställ dina förlorade foton, dokument och videor — enkelt och säkert",
    home_start: "Starta återställning",
    feat1_title: "Enkelt och guidad",
    feat1_text: "Välj mediet som ska analyseras, filtyperna och sedan mappen: återställningen \
                 startar med några få klick.",
    feat2_title: "Helt riskfritt",
    feat2_text: "Din disk läses bara: inget skrivs eller ändras på det analyserade mediet.",
    feat3_title: "Foton, dokument och videor",
    feat3_text: "JPEG- och PNG-bilder, PDF-, Word- och Excel-dokument, MP4- och AVI-videor.",
    step_device: "Enhet",
    step_formats: "Format",
    step_destination: "Mål",
    step_progress: "Förlopp",
    step1_title: "Steg 1: Välj enhet att analysera",
    step1_subtitle: "Välj disken, USB-minnet eller minneskortet där dina förlorade filer fanns.",
    no_device: "Ingen enhet hittades. Anslut ett medium och uppdatera listan.",
    refresh_disks: "Uppdatera diskar",
    step1_banner: "Analysen går igenom hela den valda enheten, sektor för sektor. Återställ aldrig \
                   filer direkt på disken du analyserar, för att undvika att skriva över dina \
                   data: källan öppnas alltid skrivskyddat.",
    step2_title: "Steg 2: Filformat att söka efter",
    step2_subtitle: "Filerna sorteras efter typ och sedan format. Endast användbara bilder behålls \
                     i slutresultatet.",
    soon: "kommer snart",
    step2_banner: "Varje analys skapar en mapp per typ (Image, Documents, Videos, Musiques) med en \
                   undermapp per format.",
    step3_title: "Steg 3: Målmapp",
    step3_subtitle: "Välj var de återställda filerna ska sparas, på en annan disk än källan.",
    save_in: "Spara i:",
    choose_folder: "Välj en mapp…",
    dest_hint: "D:\\aterstallning",
    step3_banner: "Varje analys skapar en tidsstämplad undermapp (ÅÅÅÅMMDD.recovery.h.min.sec) med \
                   typmapparna (Image, Documents, Videos, Musiques); den valda mappen kommer ihåg \
                   mellan körningar.",
    step4_title: "Steg 4: Förlopp och analys",
    step4_subtitle: "Den nedre listen låter dig starta analysen och följa dess framsteg i realtid.",
    scanned: "Genomsökt:",
    files_recovered: "Återställda filer:",
    stat_aside: "Färglösa foton åt sidan:",
    stat_partial: "Partiella foton sparade separat:",
    stat_duplicates: "Borttagna dubbletter:",
    stat_discarded: "Borttagna oläsbara filer:",
    stat_duration: "Varaktighet:",
    open_results: "Öppna resultatmappen",
    last_files: "Senast återställda filer",
    postscan_title: "Åtgärder efter analysen",
    doc_rename_action: "Byt namn på dokument efter deras titel",
    doc_rename_hint: "Ger återställda dokument (.docx, .odt, .ods, .pdf) ett namn från deras \
                      interna titel eller deras första läsbara ord. Dokument utan titel behåller \
                      sitt generiska namn.",
    doc_rename_result: "{0} dokument har bytt namn.",
    exif_rename_action: "Byt namn på foton efter EXIF-datum",
    exif_rename_hint: "Byter namn på återställda JPEG-foton till ÅÅÅÅMMDD_001.jpg utifrån deras \
                       EXIF-datum (kronologisk ordning). Foton utan EXIF-datum lämnas oförändrade.",
    postscan_result: "{0} foton har bytt namn.",
    postscan_error: "Kunde inte byta namn: {0}",
    select_all: "Markera alla",
    deselect_all: "Avmarkera alla",
    settings_title: "Inställningar",
    settings_subtitle: "Standardvärden som föreslås när programmet öppnas.",
    stat_dest_default: "Standardmålmapp:",
    no_dest: "(ingen — väljs under analysen)",
    stat_formats_default: "Standardaktiverade format:",
    value_none: "(inga)",
    stat_config_file: "Konfigurationsfil:",
    settings_banner: "”Återställ” läser om standardvärdena som medföljer programmet och återställer \
                      JPEG som standardval.",
    reset_button: "Återställ till standardvärden",
    language_label: "Språk:",
    about_text: "RecoveryRust hittar dina förlorade filer — foton (JPEG, PNG), dokument (PDF, Word, \
                 Excel) och videor (MP4, AVI) — genom att analysera din disk byte för byte. \
                 Originalmediet ändras aldrig, återställda filer sorteras efter filtyp och \
                 dubbletter kasseras.",
    about_credit: "RecoveryRust — utvecklad av Baptiste Garay från Montpellier (lärare i \
                   datavetenskap, utvecklare, IT-underhåll). Tänkt att vara enkel, snabb och \
                   användbar för alla, i förlängningen av PhotoRec. Tack till dess skapare för hans \
                   referensarbete och inspirationen.",
    about_cv: "",
    about_author: "Författare:",
    about_language: "Språk:",
    about_ui: "Gränssnitt:",
    about_license: "Licens:",
    about_analysis: "Analys:",
    about_analysis_value: "Skrivskyddat, strukturell validering (JPEG, PNG, PDF, Word, Excel, MP4, \
                           AVI)",
    support_title: "Stöd projektet",
    support_text: "RecoveryRust är gratis och förblir gratis. Om programmet hjälpte dig kan du \
                   betygsätta det på GitHub eller bjuda mig på en kaffe för att stödja \
                   utvecklingen.",
    support_github: "Betygsätt projektet på GitHub",
    support_donate: "Ge en donation",
    support_soon: "Denna länk aktiveras när projektet ges ut officiellt. Tack för ditt intresse!",
    volume_name: "Volym {0}",
    source_physical: "Fysisk disk",
    source_volume: "Volym",
    source_image: "Diskavbild",
    cat_images: "Bild",
    cat_documents: "Dokument",
    cat_videos: "Videor",
    cat_musiques: "Musik",
    fmt_jpeg: "JPEG (.jpg)",
    fmt_png: "PNG (.png)",
    fmt_gif: "GIF (.gif)",
    fmt_pdf: "PDF (.pdf)",
    fmt_zip: "ZIP (.zip)",
    fmt_docx: "Word (.docx)",
    fmt_xlsx: "Excel (.xlsx)",
    fmt_odt: "OpenDocument Text (.odt)",
    fmt_ods: "OpenDocument Kalkylblad (.ods)",
    fmt_mp4: "MP4-video (.mp4)",
    fmt_avi: "AVI-video (.avi)",
    fmt_mp3: "MP3-ljud (.mp3)",
    status_verified: "Verifierad",
    status_incomplete: "Ofullständig",
    status_suspect: "Misstänkt",
};

/// Libellés tchèques.
static CS: Strings = Strings {
    window_title: "RecoveryRust - Obnova dat ve 100 % Rustu",
    powered_by: "Poháněno Rustem",
    tab_home: "Domů",
    tab_recovery: "Obnova",
    tab_settings: "Nastavení",
    tab_about: "O aplikaci",
    status_scanning: "Probíhá analýza…",
    status_failed: "Analýza selhala",
    status_done: "Analýza dokončena",
    status_ready_step: "Připraveno — Krok {0} z {1}",
    status_ready_idle: "Připraveno — Žádná operace neprobíhá",
    action_next: "Další",
    action_previous: "Předchozí",
    action_cancel: "Zrušit",
    action_stop: "Zastavit",
    action_open_dest: "Otevřít cílovou složku",
    action_new_recovery: "Nová obnova",
    action_start: "Spustit obnovu",
    confirm_stop_title: "Potvrdit zastavení",
    confirm_stop_body: "Opravdu chcete přerušit probíhající analýzu?",
    confirm_stop_yes: "Ano, zastavit",
    confirm_stop_no: "Pokračovat v analýze",
    scan_interrupted: "Analýza přerušena",
    scan_done: "Analýza dokončena",
    scan_summary: "Obnoveno {0} souborů, odloženo {1} bezbarvých fotografií, ponecháno stranou {2} \
                   částečných fotografií, odstraněno {3} duplikátů, odstraněno {4} nečitelných \
                   souborů.",
    scan_failed: "Analýza selhala: {0}",
    notice_no_source: "Vyberte zdroj k analýze.",
    notice_no_destination: "Zvolte cílovou složku.",
    notice_no_format: "Aktivujte alespoň jeden formát.",
    notice_create_dir: "Nelze vytvořit „{0}“: {1}",
    home_tagline: "Obnovte své ztracené fotografie, dokumenty a videa — jednoduše a bezpečně",
    home_start: "Zahájit obnovu",
    feat1_title: "Jednoduché a vedené",
    feat1_text: "Zvolte médium k analýze, typy souborů a poté složku: obnova se spustí v několika \
                 klicích.",
    feat2_title: "Zcela bez rizika",
    feat2_text: "Váš disk se pouze čte: na analyzovaném médiu se nic nezapisuje ani nemění.",
    feat3_title: "Fotografie, dokumenty a videa",
    feat3_text: "Obrázky JPEG a PNG, dokumenty PDF, Word a Excel, videa MP4 a AVI.",
    step_device: "Zařízení",
    step_formats: "Formaty",
    step_destination: "Cíl",
    step_progress: "Průběh",
    step1_title: "Krok 1: Zvolte zařízení k analýze",
    step1_subtitle: "Vyberte disk, USB flash nebo paměťovou kartu, na níž byly vaše ztracené \
                     soubory.",
    no_device: "Nebylo nalezeno žádné zařízení. Připojte médium a aktualizujte seznam.",
    refresh_disks: "Aktualizovat disky",
    step1_banner: "Analýza prochází celé zvolené zařízení sektor po sektoru. Nikdy neobnovujte \
                   soubory přímo na disk, který analyzujete, abyste nepřepsali svá data: zdroj se \
                   vždy otevírá pouze pro čtení.",
    step2_title: "Krok 2: Formáty souborů k vyhledání",
    step2_subtitle: "Soubory se řadí podle typu a poté podle formátu. V konečných výsledcích \
                     zůstávají pouze použitelné obrázky.",
    soon: "již brzy",
    step2_banner: "Každá analýza vytvoří složku pro každý typ (Image, Documents, Videos, Musiques) \
                   s podsložkou pro každý formát.",
    step3_title: "Krok 3: Cílová složka",
    step3_subtitle: "Zvolte, kam uložit obnovené soubory — na jiný disk než je zdroj.",
    save_in: "Uložit do:",
    choose_folder: "Zvolit složku…",
    dest_hint: "D:\\obnova",
    step3_banner: "Každá analýza vytvoří podsložku s časovým razítkem \
                   (RRRRMMDD.recovery.h.min.sec) obsahující složky typů (Image, Documents, Videos, \
                   Musiques); zvolená složka se pamatuje mezi spuštěními.",
    step4_title: "Krok 4: Průběh a analýza",
    step4_subtitle: "Spodní lišta umožňuje spustit analýzu a sledovat její průběh v reálném čase.",
    scanned: "Prohledáno:",
    files_recovered: "Obnovené soubory:",
    stat_aside: "Odložené bezbarvé fotografie:",
    stat_partial: "Částečné fotografie ponechané stranou:",
    stat_duplicates: "Odstraněné duplikáty:",
    stat_discarded: "Odstraněné nečitelné soubory:",
    stat_duration: "Trvání:",
    open_results: "Otevřít složku výsledků",
    last_files: "Naposledy obnovené soubory",
    postscan_title: "Akce po analýze",
    doc_rename_action: "Přejmenovat dokumenty podle jejich názvu",
    doc_rename_hint: "Dá obnoveným dokumentům (.docx, .odt, .ods, .pdf) název převzatý z jejich \
                      vnitřního názvu nebo prvních čitelných slov. Dokumenty bez názvu si zachovají \
                      obecný název.",
    doc_rename_result: "Přejmenováno {0} dokumentů.",
    exif_rename_action: "Přejmenovat fotografie podle data EXIF",
    exif_rename_hint: "Přejmenuje obnovené fotografie JPEG na RRRRMMDD_001.jpg podle data pořízení \
                       EXIF (chronologické pořadí). Fotografie bez data EXIF zůstávají beze změny.",
    postscan_result: "Přejmenováno {0} fotografií.",
    postscan_error: "Přejmenování se nezdařilo: {0}",
    select_all: "Vybrat vše",
    deselect_all: "Zrušit výběr",
    settings_title: "Nastavení",
    settings_subtitle: "Výchozí hodnoty nabízené při spuštění aplikace.",
    stat_dest_default: "Výchozí cílová složka:",
    no_dest: "(žádná — zvolí se během analýzy)",
    stat_formats_default: "Výchozí aktivované formáty:",
    value_none: "(žádné)",
    stat_config_file: "Konfigurační soubor:",
    settings_banner: "„Obnovit výchozí“ znovu načte výchozí hodnoty dodané s aplikací a obnoví \
                      formát JPEG jako výchozí volbu.",
    reset_button: "Obnovit výchozí hodnoty",
    language_label: "Jazyk:",
    about_text: "RecoveryRust nachází vaše ztracené soubory — fotografie (JPEG, PNG), dokumenty \
                 (PDF, Word, Excel) a videa (MP4, AVI) — analýzou disku bajt po bajtu. Původní \
                 médium se nikdy nemění, obnovené soubory se řadí podle typu a duplikáty se \
                 vyřazují.",
    about_credit: "RecoveryRust — vyvinul Baptiste Garay z Montpellieru (učitel informatiky, \
                   vývojář, IT údržba). Zamýšlen jako jednoduchý, rychlý a použitelný pro všechny, \
                   v návaznosti na PhotoRec. Díky jeho tvůrci za referenční práci a inspiraci.",
    about_cv: "",
    about_author: "Autor:",
    about_language: "Jazyk:",
    about_ui: "Rozhraní:",
    about_license: "Licence:",
    about_analysis: "Analýza:",
    about_analysis_value: "Pouze pro čtení, strukturální validace (JPEG, PNG, PDF, Word, Excel, \
                           MP4, AVI)",
    support_title: "Podpořte projekt",
    support_text: "RecoveryRust je zdarma a zůstane zdarma. Pokud vám aplikace pomohla, můžete ji \
                   ohodnotit na GitHubu nebo mi koupit kávu na podporu vývoje.",
    support_github: "Ohodnotit projekt na GitHubu",
    support_donate: "Přispět darem",
    support_soon: "Tento odkaz bude aktivován po oficiálním vydání projektu. Děkuji za váš zájem!",
    volume_name: "Svazek {0}",
    source_physical: "Fyzický disk",
    source_volume: "Svazek",
    source_image: "Obraz disku",
    cat_images: "Obrázek",
    cat_documents: "Dokumenty",
    cat_videos: "Videa",
    cat_musiques: "Hudba",
    fmt_jpeg: "JPEG (.jpg)",
    fmt_png: "PNG (.png)",
    fmt_gif: "GIF (.gif)",
    fmt_pdf: "PDF (.pdf)",
    fmt_zip: "ZIP (.zip)",
    fmt_docx: "Word (.docx)",
    fmt_xlsx: "Excel (.xlsx)",
    fmt_odt: "OpenDocument Text (.odt)",
    fmt_ods: "OpenDocument Tabulka (.ods)",
    fmt_mp4: "Video MP4 (.mp4)",
    fmt_avi: "Video AVI (.avi)",
    fmt_mp3: "Zvuk MP3 (.mp3)",
    status_verified: "Ověřeno",
    status_incomplete: "Neúplné",
    status_suspect: "Podezřelé",
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_language_codes() {
        assert_eq!(Lang::from_code("fr"), Some(Lang::Fr));
        assert_eq!(Lang::from_code("FR"), Some(Lang::Fr));
        assert_eq!(Lang::from_code("fr-FR"), Some(Lang::Fr));
        assert_eq!(Lang::from_code("en_GB"), Some(Lang::En));
        assert_eq!(Lang::from_code("es-419"), Some(Lang::Es));
        assert_eq!(Lang::from_code("de-DE"), Some(Lang::De));
        assert_eq!(Lang::from_code("PT_br"), Some(Lang::Pt));
        assert_eq!(Lang::from_code("it"), Some(Lang::It));
        assert_eq!(Lang::from_code("nl-NL"), Some(Lang::Nl));
        assert_eq!(Lang::from_code("pl"), Some(Lang::Pl));
        assert_eq!(Lang::from_code("sv-SE"), Some(Lang::Sv));
        assert_eq!(Lang::from_code("cs-CZ"), Some(Lang::Cs));
        assert_eq!(Lang::from_code("ja-JP"), None);
        assert_eq!(Lang::from_code(""), None);
        assert_eq!(Lang::from_code("   "), None);
    }

    #[test]
    fn maps_system_locale_to_language() {
        assert_eq!(detect_from(Some("fr-FR")), Lang::Fr);
        assert_eq!(detect_from(Some("es_ES")), Lang::Es);
        assert_eq!(detect_from(Some("en-US")), Lang::En);
        assert_eq!(detect_from(Some("de-DE")), Lang::De);
        assert_eq!(detect_from(Some("pl-PL")), Lang::Pl);
        // Toute langue non prise en charge retombe sur l'anglais.
        assert_eq!(detect_from(Some("ja-JP")), Lang::En);
        assert_eq!(detect_from(None), Lang::En);
    }

    #[test]
    fn codes_and_labels_roundtrip() {
        for lang in Lang::ALL {
            assert_eq!(Lang::from_code(lang.code()), Some(lang));
            assert!(!lang.label().is_empty());
        }
    }

    #[test]
    fn fills_positional_placeholders() {
        assert_eq!(fill("Étape {0} sur {1}", &["2", "4"]), "Étape 2 sur 4");
        assert_eq!(fill("aucun {0}", &[]), "aucun {0}");
    }

    #[test]
    fn every_language_provides_enum_labels() {
        for lang in Lang::ALL {
            let s = lang.strings();
            for category in FormatCategory::ALL {
                assert!(!s.category_label(category).is_empty());
            }
            for format in recovery_engine::ALL_FORMATS {
                assert!(!s.format_label(format).is_empty());
            }
            assert!(!s.status_label(IntegrityStatus::Verified).is_empty());
            assert!(!s.source_kind_label(SourceKind::Volume).is_empty());
        }
    }
}
