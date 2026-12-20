//! disk-engine — accès **en lecture seule** aux disques, périphériques et images disque.
//!
//! Le moteur n'ouvre jamais une source en écriture : tous les accès passent par
//! [`std::fs::File::open`], qui ne demande que le droit de lecture. Les images
//! disque et les périphériques bruts sont lus secteur par secteur via
//! [`DeviceImage`].

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// Taille de secteur logique par défaut (octets).
pub const DEFAULT_SECTOR_SIZE: usize = 512;

/// Taille d'un bloc de lecture séquentielle (octets), multiple de la taille de secteur.
pub const DEFAULT_BLOCK_SIZE: usize = 1024 * 1024;

/// Erreurs du moteur disque.
#[derive(Debug, thiserror::Error)]
pub enum DiskError {
    /// Ouverture impossible (droits insuffisants, périphérique absent…).
    #[error("impossible d'ouvrir « {path} » en lecture : {source}")]
    Open {
        /// Chemin concerné.
        path: String,
        /// Cause sous-jacente.
        #[source]
        source: std::io::Error,
    },
    /// Lecture impossible.
    #[error("erreur de lecture à l'offset {offset} : {source}")]
    Read {
        /// Offset en octets concerné.
        offset: u64,
        /// Cause sous-jacente.
        #[source]
        source: std::io::Error,
    },
    /// Offset non aligné sur la taille de secteur d'un périphérique brut.
    #[error("offset {offset} non aligné sur la taille de secteur {sector_size}")]
    Unaligned {
        /// Offset demandé.
        offset: u64,
        /// Taille de secteur attendue.
        sector_size: usize,
    },
    /// Périphérique introuvable.
    #[error("source introuvable : {0}")]
    NotFound(String),
}

/// Résultat du moteur disque.
pub type Result<T> = std::result::Result<T, DiskError>;

/// Type de source lisible.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SourceKind {
    /// Disque physique brut (`\\.\PhysicalDriveN`).
    PhysicalDisk,
    /// Volume monté (lettre de lecteur, point de montage).
    Volume,
    /// Image disque (fichier).
    ImageFile,
}

impl SourceKind {
    /// Libellé français destiné à l'interface.
    pub fn label(self) -> &'static str {
        match self {
            SourceKind::PhysicalDisk => "Disque physique",
            SourceKind::Volume => "Volume",
            SourceKind::ImageFile => "Image disque",
        }
    }
}

/// Source de récupération proposée à l'utilisateur.
#[derive(Clone, Debug)]
pub struct Source {
    /// Chemin technique ouvrable par [`DeviceImage::open`].
    pub path: String,
    /// Nom du périphérique ou du volume (peut être vide).
    pub label: String,
    /// Taille en octets (0 si inconnue).
    pub size: u64,
    /// Nature de la source.
    pub kind: SourceKind,
    /// Source amovible (clé USB, carte SD…).
    pub removable: bool,
    /// Système de fichiers du volume (ex. « NTFS »), si connu.
    pub file_system: Option<String>,
    /// Nature du support en clair (« SSD », « Disque dur », « Lecteur USB »…).
    pub media: Option<String>,
    /// Modèle / référence du périphérique (ex. « Samsung SSD 870 EVO »), si lisible.
    pub model: Option<String>,
}

/// Types de bus de stockage (valeurs `STORAGE_BUS_TYPE` de Windows).
const BUS_USB: u32 = 7;
const BUS_SATA: u32 = 11;
const BUS_SD: u32 = 12;
const BUS_MMC: u32 = 13;
const BUS_NVME: u32 = 17;

/// Informations matérielles issues du descripteur du périphérique.
#[derive(Default)]
struct DeviceDetails {
    /// Modèle lisible (« Samsung SSD 870 EVO »).
    model: Option<String>,
    /// Bus de raccordement (valeur `STORAGE_BUS_TYPE`).
    bus: Option<u32>,
    /// Support amovible.
    removable: bool,
    /// `Some(true)` pour un SSD, `Some(false)` pour un disque mécanique.
    solid_state: Option<bool>,
}

/// Décrit le type de support en clair, à partir du bus et de la nature du stockage.
fn describe_media(bus: Option<u32>, removable: bool, solid_state: Option<bool>) -> Option<String> {
    match bus {
        Some(BUS_USB) => return Some("Lecteur USB".to_string()),
        Some(BUS_SD) => return Some("Carte SD".to_string()),
        Some(BUS_MMC) => return Some("Carte mémoire".to_string()),
        _ => {}
    }
    if removable {
        return Some("Support amovible".to_string());
    }
    match (bus, solid_state) {
        (_, Some(true)) => Some("SSD".to_string()),
        (_, Some(false)) => Some("Disque dur".to_string()),
        (Some(BUS_NVME), None) => Some("SSD (NVMe)".to_string()),
        (Some(BUS_SATA), None) => Some("Disque (SATA)".to_string()),
        _ => None,
    }
}

/// Indique si un chemin désigne un périphérique brut (lectures devant être alignées).
pub fn is_raw_device(path: &str) -> bool {
    #[cfg(windows)]
    {
        path.starts_with(r"\\.\") || path.starts_with(r"\\?\")
    }
    #[cfg(not(windows))]
    {
        path.starts_with("/dev/")
    }
}

/// Convertit un chemin de volume (lettre de lecteur) en chemin de périphérique
/// brut ouvrable en lecture.
///
/// `D:`, `D:\` et `D:/` deviennent `\\.\D:`. Les autres chemins (images disque,
/// périphériques bruts déjà qualifiés) sont renvoyés inchangés.
///
/// Ouvrir directement `D:\` échoue (« chemin introuvable ») : Windows n'expose
/// un volume en lecture brute que via son nom de périphérique `\\.\D:`.
fn normalize_source_path(path: &str) -> String {
    #[cfg(windows)]
    {
        let trimmed = path.trim();
        let bytes = trimmed.as_bytes();
        let is_drive_root = (bytes.len() == 2 || bytes.len() == 3)
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && (bytes.len() == 2 || bytes[2] == b'\\' || bytes[2] == b'/');
        if is_drive_root {
            let letter = (bytes[0] as char).to_ascii_uppercase();
            return format!(r"\\.\{letter}:");
        }
        trimmed.to_string()
    }
    #[cfg(not(windows))]
    {
        path.to_string()
    }
}

/// Énumère les sources détectables : disques physiques (Windows), volumes montés.
///
/// Une source inaccessibile (droits insuffisants) est simplement ignorée.
///
/// **Attention** : cette fonction ouvre les handles `\\.\PhysicalDriveN` (accès
/// direct au disque brut). Elle doit donc être appelée suite à une action
/// explicite de l'utilisateur, jamais au démarrage de l'application, afin de ne
/// pas ressembler à une sonde d'évasion de défense. Utilisez
/// [`enumerate_volumes`] pour une détection sûre au lancement.
pub fn enumerate_sources() -> Vec<Source> {
    let mut sources = Vec::new();
    sources.extend(enumerate_physical_disks());
    sources.extend(mounted_volumes());
    sources
}

/// Énumère uniquement les **volumes montés** (lettres de lecteur, points de
/// montage).
///
/// N'ouvre **aucun** périphérique brut : sûr à appeler au démarrage, car aucun
/// accès direct au disque n'a lieu.
pub fn enumerate_volumes() -> Vec<Source> {
    mounted_volumes()
}

/// Énumère uniquement les **disques physiques** bruts (`\\.\PhysicalDriveN`).
///
/// Ouvre des handles sur le disque brut : à réserver aux appels déclenchés par
/// une action explicite de l'utilisateur (jamais au lancement).
pub fn enumerate_physical_disks() -> Vec<Source> {
    #[cfg(windows)]
    {
        windows_physical_disks()
    }
    #[cfg(target_os = "linux")]
    {
        linux_physical_disks()
    }
    #[cfg(target_os = "macos")]
    {
        macos_physical_disks()
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        Vec::new()
    }
}

/// Indice de la source à présélectionner dans l'interface.
///
/// L'outil sert avant tout à récupérer un **disque externe** (ou corrompu) : on
/// présélectionne donc une source autre que le disque système. L'ordre de
/// préférence est le suivant :
///
/// 1. un volume qui n'est pas le disque système (`C:`) — par ex. `D:`, `F:`… ;
/// 2. un disque physique autre que le premier (souvent celui qui porte Windows) ;
/// 3. à défaut, la première source : le disque système reste accessible.
pub fn default_source_index(sources: &[Source]) -> usize {
    if let Some(index) = sources
        .iter()
        .position(|source| source.kind == SourceKind::Volume && !is_system_volume(&source.path))
    {
        return index;
    }
    if let Some(index) = sources.iter().position(|source| {
        source.kind == SourceKind::PhysicalDisk && !is_system_physical_disk(&source.path)
    }) {
        return index;
    }
    0
}

/// Vrai si le chemin correspond au volume système (`C:`).
fn is_system_volume(path: &str) -> bool {
    let mut chars = path.trim().chars();
    matches!(
        (chars.next(), chars.next()),
        (Some(letter), Some(':')) if letter.eq_ignore_ascii_case(&'c')
    )
}

/// Vrai si le chemin correspond au premier disque physique (`\\.\PhysicalDrive0`),
/// qui héberge presque toujours le disque système.
fn is_system_physical_disk(path: &str) -> bool {
    path.trim().eq_ignore_ascii_case(r"\\.\PhysicalDrive0")
}

fn mounted_volumes() -> Vec<Source> {
    use sysinfo::Disks;

    let disks = Disks::new_with_refreshed_list();
    disks
        .list()
        .iter()
        .map(|disk| {
            let mount = disk.mount_point().to_string_lossy().into_owned();
            let name = disk.name().to_string_lossy().trim().to_string();
            let file_system = {
                let fs = disk.file_system().to_string_lossy().trim().to_string();
                (!fs.is_empty()).then_some(fs)
            };

            // Chemin réellement ouvrable : lettre de lecteur (Windows), nœud de
            // périphérique `/dev/…` (Linux/macOS), ou point de montage à défaut.
            let path = volume_open_path(&name, &mount);

            // Descripteur matériel : modèle, bus et nature du stockage.
            let details = device_details(&path);
            let bus = details.as_ref().and_then(|details| details.bus);
            let solid_state = details
                .as_ref()
                .and_then(|details| details.solid_state)
                .or_else(|| match disk.kind() {
                    sysinfo::DiskKind::SSD => Some(true),
                    sysinfo::DiskKind::HDD => Some(false),
                    sysinfo::DiskKind::Unknown(_) => None,
                });
            let removable =
                disk.is_removable() || details.as_ref().is_some_and(|details| details.removable);
            let model = details.and_then(|details| details.model);

            Source {
                label: name,
                path,
                size: disk.total_space(),
                kind: SourceKind::Volume,
                removable,
                file_system,
                media: describe_media(bus, removable, solid_state),
                model,
            }
        })
        .collect()
}

#[cfg(windows)]
fn windows_physical_disks() -> Vec<Source> {
    let mut result = Vec::new();
    for index in 0..16 {
        let path = format!(r"\\.\PhysicalDrive{index}");
        if let Ok(file) = File::open(&path) {
            if let Some(size) = raw_device_size(&file) {
                let details = device_details(&path);
                let bus = details.as_ref().and_then(|details| details.bus);
                let removable = details.as_ref().is_some_and(|details| details.removable);
                let solid_state = details.as_ref().and_then(|details| details.solid_state);
                let model = details.and_then(|details| details.model);

                result.push(Source {
                    label: format!("Disque physique {index}"),
                    path,
                    size,
                    kind: SourceKind::PhysicalDisk,
                    removable,
                    file_system: None,
                    media: describe_media(bus, removable, solid_state),
                    model,
                });
            }
        }
    }
    result
}

/// Lit le descripteur matériel d'un périphérique ou d'un volume : modèle
/// (marque + référence), bus de raccordement et nature du stockage (SSD/HDD).
///
/// Le périphérique est ouvert **sans aucun droit d'accès** (`desired_access = 0`)
/// et en lecture seule, ce qui ne demande aucune élévation de privilèges et ne
/// modifie jamais la source. En cas d'échec, l'appel renvoie `None`.
#[cfg(windows)]
fn device_details(path: &str) -> Option<DeviceDetails> {
    use std::os::windows::ffi::OsStrExt;

    const GENERIC_NO_ACCESS: u32 = 0;
    const SHARE_READ_WRITE: u32 = 0x0000_0001 | 0x0000_0002;
    const OPEN_EXISTING: u32 = 3;
    const INVALID_HANDLE_VALUE: isize = -1;
    // IOCTL_STORAGE_QUERY_PROPERTY avec STORAGE_PROPERTY_QUERY standard.
    const IOCTL_STORAGE_QUERY_PROPERTY: u32 = 0x002D_1400;
    const STORAGE_DEVICE_PROPERTY: u32 = 0;
    const STORAGE_DEVICE_SEEK_PENALTY_PROPERTY: u32 = 7;
    const PROPERTY_STANDARD_QUERY: u32 = 0;
    // Taille minimale du STORAGE_DEVICE_DESCRIPTOR exploitable.
    const DEVICE_DESCRIPTOR_HEADER: usize = 36;

    #[repr(C)]
    struct StoragePropertyQuery {
        property_id: u32,
        query_type: u32,
        additional: [u8; 1],
    }

    #[repr(C)]
    #[derive(Default)]
    struct SeekPenalty {
        version: u32,
        size: u32,
        incurs_seek_penalty: u8,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateFileW(
            file_name: *const u16,
            desired_access: u32,
            share_mode: u32,
            security: *mut core::ffi::c_void,
            creation: u32,
            flags: u32,
            template: *mut core::ffi::c_void,
        ) -> *mut core::ffi::c_void;
        fn DeviceIoControl(
            device: *mut core::ffi::c_void,
            code: u32,
            in_buffer: *mut core::ffi::c_void,
            in_size: u32,
            out_buffer: *mut core::ffi::c_void,
            out_size: u32,
            returned: *mut u32,
            overlapped: *mut core::ffi::c_void,
        ) -> i32;
        fn CloseHandle(object: *mut core::ffi::c_void) -> i32;
    }

    let wide: Vec<u16> = std::ffi::OsStr::new(path)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            GENERIC_NO_ACCESS,
            SHARE_READ_WRITE,
            std::ptr::null_mut(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        )
    };
    if handle.is_null() || handle as isize == INVALID_HANDLE_VALUE {
        return None;
    }

    let mut details = DeviceDetails::default();

    // 1. Descripteur du périphérique : modèle, bus, support amovible.
    let query = StoragePropertyQuery {
        property_id: STORAGE_DEVICE_PROPERTY,
        query_type: PROPERTY_STANDARD_QUERY,
        additional: [0],
    };
    let mut buffer = [0u8; 1024];
    let mut returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_STORAGE_QUERY_PROPERTY,
            &query as *const _ as *mut _,
            std::mem::size_of::<StoragePropertyQuery>() as u32,
            buffer.as_mut_ptr() as *mut _,
            buffer.len() as u32,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    if ok != 0 && returned as usize >= DEVICE_DESCRIPTOR_HEADER {
        // Bornes effectives de lecture, d'après les en-têtes du descripteur.
        let declared = u32::from_ne_bytes(buffer[4..8].try_into().unwrap()) as usize;
        let limit = declared.min(returned as usize).min(buffer.len());

        details.removable = buffer[10] != 0;
        details.bus = match u32::from_ne_bytes(buffer[28..32].try_into().unwrap()) {
            0 => None,
            value => Some(value),
        };

        let vendor = ansi_at(&buffer, u32::from_ne_bytes(buffer[12..16].try_into().unwrap()), limit);
        let product = ansi_at(&buffer, u32::from_ne_bytes(buffer[16..20].try_into().unwrap()), limit);
        details.model = match (vendor, product) {
            (Some(vendor), Some(product)) => Some(format!("{vendor} {product}")),
            (Some(only), None) | (None, Some(only)) => Some(only),
            (None, None) => None,
        };
    }

    // 2. Pénalité de recherche : un support sans délai de recherche est un SSD.
    let seek_query = StoragePropertyQuery {
        property_id: STORAGE_DEVICE_SEEK_PENALTY_PROPERTY,
        query_type: PROPERTY_STANDARD_QUERY,
        additional: [0],
    };
    let mut penalty = SeekPenalty::default();
    let mut seek_returned = 0u32;
    let seek_ok = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_STORAGE_QUERY_PROPERTY,
            &seek_query as *const _ as *mut _,
            std::mem::size_of::<StoragePropertyQuery>() as u32,
            &mut penalty as *mut _ as *mut _,
            std::mem::size_of::<SeekPenalty>() as u32,
            &mut seek_returned,
            std::ptr::null_mut(),
        )
    };
    if seek_ok != 0 && seek_returned >= 9 {
        details.solid_state = Some(penalty.incurs_seek_penalty == 0);
    }

    unsafe {
        CloseHandle(handle);
    }
    Some(details)
}

/// Lit une chaîne ANSI terminée par un octet nul, à l'offset indiqué.
#[cfg(windows)]
fn ansi_at(buffer: &[u8], offset: u32, limit: usize) -> Option<String> {
    let start = offset as usize;
    if start == 0 || start >= limit {
        return None;
    }
    let end = buffer[start..limit]
        .iter()
        .position(|&byte| byte == 0)
        .map(|position| start + position)
        .unwrap_or(limit);
    let text = String::from_utf8_lossy(&buffer[start..end]).trim().to_string();
    (!text.is_empty()).then_some(text)
}

/// Décrit un périphérique sur **Linux** via `/sys` : modèle (marque + référence),
/// bus de raccordement et nature du stockage (SSD/HDD).
#[cfg(target_os = "linux")]
fn device_details(path: &str) -> Option<DeviceDetails> {
    linux_device_details(path)
}

/// Décrit un périphérique sur **macOS** via `diskutil` (fourni par le système).
#[cfg(target_os = "macos")]
fn device_details(path: &str) -> Option<DeviceDetails> {
    macos_device_details(path)
}

/// Sur les autres systèmes, aucun descripteur matériel n'est disponible.
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn device_details(_path: &str) -> Option<DeviceDetails> {
    None
}

/// Image disque ou périphérique ouvert en lecture seule.
pub struct DeviceImage {
    file: File,
    size: u64,
    sector_size: usize,
    raw: bool,
    path: PathBuf,
}

impl DeviceImage {
    /// Ouvre une source en lecture seule.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let requested = path.to_string_lossy().into_owned();
        // Un volume (`D:\`) doit être ouvert via son nom de périphérique brut.
        let target = normalize_source_path(&requested);
        let file = File::open(&target).map_err(|source| DiskError::Open {
            path: requested,
            source,
        })?;
        let raw = is_raw_device(&target);
        let size = if raw {
            raw_device_size(&file).unwrap_or(0)
        } else {
            file.metadata()
                .map_err(|source| DiskError::Read { offset: 0, source })?
                .len()
        };
        Ok(Self {
            file,
            size,
            sector_size: DEFAULT_SECTOR_SIZE,
            raw,
            path: PathBuf::from(target),
        })
    }

    /// Chemin de la source.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Taille en octets (0 si inconnue, par exemple périphérique brut sans droits).
    pub fn size(&self) -> u64 {
        self.size
    }

    /// Taille de secteur utilisée.
    pub fn sector_size(&self) -> usize {
        self.sector_size
    }

    /// Vrai si la source est un périphérique brut (lectures alignées requises).
    pub fn is_raw(&self) -> bool {
        self.raw
    }

    /// Lit jusqu'à `buf.len()` octets à l'offset donné.
    ///
    /// Pour un périphérique brut, l'offset et la longueur effective sont alignés
    /// sur la taille de secteur ; la lecture peut donc être plus courte.
    pub fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        if self.raw && !offset.is_multiple_of(self.sector_size as u64) {
            return Err(DiskError::Unaligned {
                offset,
                sector_size: self.sector_size,
            });
        }

        let remaining = if self.size == 0 {
            u64::MAX
        } else {
            self.size.saturating_sub(offset)
        };
        if remaining == 0 {
            return Ok(0);
        }

        let mut want = buf.len().min(remaining as usize);
        if self.raw {
            want -= want % self.sector_size;
        }
        if want == 0 {
            return Ok(0);
        }

        let mut reader = &self.file;
        reader
            .seek(SeekFrom::Start(offset))
            .map_err(|source| DiskError::Read { offset, source })?;
        let read = reader
            .read(&mut buf[..want])
            .map_err(|source| DiskError::Read { offset, source })?;
        Ok(read)
    }
}

#[cfg(windows)]
fn raw_device_size(file: &File) -> Option<u64> {
    use std::os::windows::io::AsRawHandle;

    #[repr(C)]
    struct GetLengthInformation {
        length: i64,
    }

    const IOCTL_DISK_GET_LENGTH_INFO: u32 = 0x0007_405C;

    #[link(name = "kernel32")]
    extern "system" {
        fn DeviceIoControl(
            handle: *mut core::ffi::c_void,
            code: u32,
            in_buffer: *mut core::ffi::c_void,
            in_size: u32,
            out_buffer: *mut core::ffi::c_void,
            out_size: u32,
            returned: *mut u32,
            overlapped: *mut core::ffi::c_void,
        ) -> i32;
    }

    let handle = file.as_raw_handle();
    let mut info = GetLengthInformation { length: 0 };
    let mut returned: u32 = 0;
    let ok = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_DISK_GET_LENGTH_INFO,
            std::ptr::null_mut(),
            0,
            &mut info as *mut _ as *mut core::ffi::c_void,
            std::mem::size_of::<GetLengthInformation>() as u32,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    if ok != 0 && info.length > 0 {
        Some(info.length as u64)
    } else {
        None
    }
}

// --- Support Linux et macOS -------------------------------------------------
//
// Tout ce qui suit est compilé uniquement hors Windows et n'affecte donc jamais
// le comportement (ni le build) de la version Windows.

/// Chemin réellement ouvrable pour un volume monté.
///
/// - Windows : la lettre de lecteur (`C:\`).
/// - Linux : le nœud de périphérique (`/dev/sda1`) fourni par `sysinfo`, à
///   défaut le point de montage.
/// - macOS : le nœud de périphérique du volume, résolu via `diskutil`, à défaut
///   le point de montage.
fn volume_open_path(name: &str, mount: &str) -> String {
    let _ = name;
    #[cfg(target_os = "linux")]
    {
        if name.starts_with("/dev/") {
            return name.to_string();
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(node) = macos_device_node(mount) {
            return node;
        }
    }
    mount.to_string()
}

// -- Linux -------------------------------------------------------------------

/// Lit le contenu d'un fichier pseudo-système et le renvoie sans espaces
/// superflus (`None` si vide ou absent).
#[cfg(target_os = "linux")]
fn read_trim(path: &str) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// Ramène un nom de périphérique bloc Linux à son disque complet.
///
/// `sda1` → `sda`, `nvme0n1p2` → `nvme0n1`, `mmcblk0p1` → `mmcblk0`.
#[cfg(target_os = "linux")]
fn linux_whole_disk(name: &str) -> String {
    if name.starts_with("nvme") || name.starts_with("mmcblk") {
        // Partition suffixée par « p<chiffres> » (nvme0n1p2, mmcblk0p1).
        if let Some(position) = name.rfind('p') {
            let suffix = &name[position + 1..];
            if !suffix.is_empty() && suffix.bytes().all(|byte| byte.is_ascii_digit()) {
                return name[..position].to_string();
            }
        }
        name.to_string()
    } else {
        name.trim_end_matches(|c: char| c.is_ascii_digit()).to_string()
    }
}

/// Nom du périphérique bloc correspondant à un chemin : soit `/dev/sda1`
/// directement, soit un point de montage résolu via `/proc/mounts`.
#[cfg(target_os = "linux")]
fn linux_block_name(path: &str) -> Option<String> {
    if let Some(name) = path.strip_prefix("/dev/") {
        return Some(name.to_string());
    }
    let mounts = std::fs::read_to_string("/proc/mounts").ok()?;
    for line in mounts.lines() {
        let mut fields = line.split_whitespace();
        let device = fields.next().unwrap_or("");
        let mount = fields.next().unwrap_or("").replace("\\040", " ");
        if mount == path && device.starts_with("/dev/") {
            return Some(device.trim_start_matches("/dev/").to_string());
        }
    }
    None
}

/// Décrit un périphérique Linux via `/sys` : modèle, bus et nature du stockage.
#[cfg(target_os = "linux")]
fn linux_device_details(path: &str) -> Option<DeviceDetails> {
    let name = linux_block_name(path)?;
    let disk = linux_whole_disk(&name);
    let base = format!("/sys/block/{disk}");
    if !Path::new(&base).exists() {
        return None;
    }

    let mut details = DeviceDetails::default();

    let vendor = read_trim(&format!("{base}/device/vendor"));
    let model = read_trim(&format!("{base}/device/model"));
    details.model = match (vendor, model) {
        (Some(vendor), Some(model)) => Some(format!("{vendor} {model}")),
        (Some(only), None) | (None, Some(only)) => Some(only),
        (None, None) => None,
    };

    details.solid_state = match read_trim(&format!("{base}/queue/rotational")).as_deref() {
        Some("0") => Some(true),
        Some("1") => Some(false),
        _ => None,
    };

    details.removable = read_trim(&format!("{base}/removable")).as_deref() == Some("1");

    // Bus déduit du chemin physique du périphérique dans `/sys`.
    let resolved = std::fs::canonicalize(&base)
        .unwrap_or_else(|_| PathBuf::from(&base))
        .to_string_lossy()
        .to_lowercase();
    details.bus = if resolved.contains("/usb") {
        Some(BUS_USB)
    } else if resolved.contains("/nvme") {
        Some(BUS_NVME)
    } else if resolved.contains("/mmc") {
        Some(BUS_MMC)
    } else if resolved.contains("/ata") {
        Some(BUS_SATA)
    } else {
        None
    };

    Some(details)
}

/// Énumère les disques physiques Linux (`/dev/sdX`, `/dev/nvmeXnY`, …).
#[cfg(target_os = "linux")]
fn linux_physical_disks() -> Vec<Source> {
    let mut names: Vec<String> = Vec::new();
    if let Ok(entries) = std::fs::read_dir("/sys/block") {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            // Ignore les pseudo-périphériques et les lecteurs optiques.
            if name.starts_with("loop")
                || name.starts_with("ram")
                || name.starts_with("zram")
                || name.starts_with("dm-")
                || name.starts_with("sr")
            {
                continue;
            }
            names.push(name);
        }
    }
    names.sort();

    names
        .iter()
        .enumerate()
        .map(|(index, name)| {
            let path = format!("/dev/{name}");
            let details = linux_device_details(&path);
            let bus = details.as_ref().and_then(|details| details.bus);
            let removable = details.as_ref().is_some_and(|details| details.removable);
            let solid_state = details.as_ref().and_then(|details| details.solid_state);
            let model = details.and_then(|details| details.model);
            Source {
                label: format!("Disque physique {index}"),
                path,
                size: read_trim(&format!("/sys/block/{name}/size"))
                    .and_then(|value| value.parse::<u64>().ok())
                    .map(|sectors| sectors * 512)
                    .unwrap_or(0),
                kind: SourceKind::PhysicalDisk,
                removable,
                file_system: None,
                media: describe_media(bus, removable, solid_state),
                model,
            }
        })
        .collect()
}

/// Taille d'un périphérique brut sur Linux via `ioctl(BLKGETSIZE64)`.
#[cfg(target_os = "linux")]
fn raw_device_size(file: &File) -> Option<u64> {
    use std::os::raw::c_ulong;
    use std::os::unix::io::AsRawFd;

    const BLKGETSIZE64: c_ulong = 0x8008_1272;

    extern "C" {
        fn ioctl(fd: std::os::raw::c_int, request: c_ulong, ...) -> std::os::raw::c_int;
    }

    let mut size: u64 = 0;
    let ok = unsafe { ioctl(file.as_raw_fd(), BLKGETSIZE64, &mut size as *mut u64) };
    (ok == 0 && size > 0).then_some(size)
}

// -- macOS -------------------------------------------------------------------

/// Exécute `diskutil` et renvoie sa sortie standard, en cas de succès.
#[cfg(target_os = "macos")]
fn macos_diskutil(args: &[&str]) -> Option<String> {
    let output = std::process::Command::new("diskutil")
        .args(args)
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Nœud de périphérique (`/dev/diskXsY`) correspondant à un point de montage.
#[cfg(target_os = "macos")]
fn macos_device_node(mount: &str) -> Option<String> {
    let text = macos_diskutil(&["info", mount])?;
    for line in text.lines() {
        if let Some(value) = line.trim().strip_prefix("Device Node:") {
            let value = value.trim();
            if value.starts_with("/dev/") {
                return Some(value.to_string());
            }
        }
    }
    None
}

/// Décrit un périphérique macOS via `diskutil info`.
#[cfg(target_os = "macos")]
fn macos_device_details(path: &str) -> Option<DeviceDetails> {
    let text = macos_diskutil(&["info", path])?;
    let mut details = DeviceDetails::default();
    for line in text.lines() {
        let Some((key, value)) = line.trim().split_once(':') else {
            continue;
        };
        match key.trim() {
            "Device / Media Name" => {
                let value = value.trim();
                if !value.is_empty() && value != "<None>" {
                    details.model = Some(value.to_string());
                }
            }
            "Solid State" => details.solid_state = Some(value.trim().eq_ignore_ascii_case("yes")),
            "Removable Media" => {
                let value = value.trim();
                details.removable =
                    value.eq_ignore_ascii_case("yes") || value.eq_ignore_ascii_case("removable");
            }
            "Protocol" => {
                let value = value.trim().to_lowercase();
                details.bus = if value.contains("usb") {
                    Some(BUS_USB)
                } else if value.contains("nvme") {
                    Some(BUS_NVME)
                } else if value.contains("sata") || value.contains("ata") {
                    Some(BUS_SATA)
                } else if value.contains("secure digital") {
                    Some(BUS_SD)
                } else {
                    None
                };
            }
            _ => {}
        }
    }
    Some(details)
}

/// Énumère les disques physiques macOS (`/dev/diskN`).
#[cfg(target_os = "macos")]
fn macos_physical_disks() -> Vec<Source> {
    let mut result = Vec::new();
    let mut index = 0;
    for number in 0..32 {
        let path = format!("/dev/disk{number}");
        if !Path::new(&path).exists() {
            continue;
        }
        let details = macos_device_details(&path);
        let bus = details.as_ref().and_then(|details| details.bus);
        let removable = details.as_ref().is_some_and(|details| details.removable);
        let solid_state = details.as_ref().and_then(|details| details.solid_state);
        let model = details.as_ref().and_then(|details| details.model.clone());
        result.push(Source {
            label: format!("Disque physique {index}"),
            size: macos_disk_size(&path),
            path,
            kind: SourceKind::PhysicalDisk,
            removable,
            file_system: None,
            media: describe_media(bus, removable, solid_state),
            model,
        });
        index += 1;
    }
    result
}

/// Taille d'un disque macOS (`/dev/diskN`) lue par `ioctl`.
#[cfg(target_os = "macos")]
fn macos_disk_size(path: &str) -> u64 {
    File::open(path)
        .ok()
        .and_then(|file| macos_size_from_file(&file))
        .unwrap_or(0)
}

/// Taille d'un périphérique macOS via `DKIOCGETBLOCKSIZE`/`DKIOCGETBLOCKCOUNT`.
#[cfg(target_os = "macos")]
fn macos_size_from_file(file: &File) -> Option<u64> {
    use std::os::raw::c_ulong;
    use std::os::unix::io::AsRawFd;

    const DKIOCGETBLOCKSIZE: c_ulong = 0x4004_6418;
    const DKIOCGETBLOCKCOUNT: c_ulong = 0x4008_6419;

    extern "C" {
        fn ioctl(fd: std::os::raw::c_int, request: c_ulong, ...) -> std::os::raw::c_int;
    }

    let fd = file.as_raw_fd();
    let mut block_size: u32 = 0;
    let mut block_count: u64 = 0;
    let size_ok = unsafe { ioctl(fd, DKIOCGETBLOCKSIZE, &mut block_size as *mut u32) };
    let count_ok = unsafe { ioctl(fd, DKIOCGETBLOCKCOUNT, &mut block_count as *mut u64) };
    (size_ok == 0 && count_ok == 0 && block_size > 0)
        .then(|| block_count * u64::from(block_size))
}

/// Taille d'un périphérique brut sur macOS.
#[cfg(target_os = "macos")]
fn raw_device_size(file: &File) -> Option<u64> {
    macos_size_from_file(file)
}

// -- Autres systèmes ---------------------------------------------------------

/// Taille d'un périphérique brut ailleurs : repli par déplacement en fin de flux.
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn raw_device_size(file: &File) -> Option<u64> {
    let mut clone = file.try_clone().ok()?;
    clone.seek(SeekFrom::End(0)).ok().filter(|size| *size > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn temp_file(name: &str, contents: &[u8]) -> PathBuf {
        let mut path = std::env::temp_dir();
        path.push(format!("diskenegine_test_{name}_{}.bin", std::process::id()));
        let mut file = File::create(&path).expect("création du fichier temporaire");
        file.write_all(contents).expect("écriture des données");
        path
    }

    #[test]
    fn reads_image_at_arbitrary_offsets() {
        let data: Vec<u8> = (0..1024u32).map(|i| (i % 251) as u8).collect();
        let path = temp_file("read", &data);
        let image = DeviceImage::open(&path).expect("ouverture");

        assert_eq!(image.size(), 1024);
        assert!(!image.is_raw());

        let mut buf = [0u8; 16];
        let read = image.read_at(100, &mut buf).expect("lecture");
        assert_eq!(read, 16);
        assert_eq!(&buf[..], &data[100..116]);

        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn returns_zero_past_end() {
        let path = temp_file("end", &[1, 2, 3, 4]);
        let image = DeviceImage::open(&path).expect("ouverture");
        let mut buf = [0u8; 8];
        assert_eq!(image.read_at(4, &mut buf).expect("lecture"), 0);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn detects_raw_device_paths() {
        #[cfg(windows)]
        assert!(is_raw_device(r"\\.\PhysicalDrive0"));
        assert!(!is_raw_device(r"C:\image.dd"));
    }

    #[test]
    #[cfg(windows)]
    fn normalizes_drive_roots_to_raw_volumes() {
        assert_eq!(normalize_source_path(r"D:\"), r"\\.\D:");
        assert_eq!(normalize_source_path("d:/"), r"\\.\D:");
        assert_eq!(normalize_source_path("D:"), r"\\.\D:");
        assert_eq!(normalize_source_path(r"\\.\PhysicalDrive1"), r"\\.\PhysicalDrive1");
        assert_eq!(normalize_source_path(r"C:\image.dd"), r"C:\image.dd");
    }

    /// Construit une source de test.
    fn source(kind: SourceKind, path: &str, removable: bool) -> Source {
        Source {
            path: path.to_string(),
            label: path.to_string(),
            size: 0,
            kind,
            removable,
            file_system: None,
            media: None,
            model: None,
        }
    }

    #[test]
    fn preselects_non_system_volume() {
        let sources = vec![
            source(SourceKind::PhysicalDisk, r"\\.\PhysicalDrive0", false),
            source(SourceKind::Volume, r"C:\", false),
            source(SourceKind::Volume, r"D:\", false),
        ];
        // « D: » est présélectionné plutôt que le disque système « C: ».
        assert_eq!(default_source_index(&sources), 2);
    }

    #[test]
    fn prefers_volume_over_system_disk() {
        let sources = vec![
            source(SourceKind::PhysicalDisk, r"\\.\PhysicalDrive0", false),
            source(SourceKind::Volume, r"C:\", false),
            source(SourceKind::PhysicalDisk, r"\\.\PhysicalDrive1", false),
            source(SourceKind::Volume, r"F:\", true),
        ];
        assert_eq!(default_source_index(&sources), 3);
    }

    #[test]
    fn selects_secondary_physical_disk_without_other_volume() {
        let sources = vec![
            source(SourceKind::PhysicalDisk, r"\\.\PhysicalDrive0", false),
            source(SourceKind::Volume, r"C:\", false),
            source(SourceKind::PhysicalDisk, r"\\.\PhysicalDrive1", false),
        ];
        assert_eq!(default_source_index(&sources), 2);
    }

    #[test]
    fn falls_back_to_first_source_when_only_system_drive() {
        let sources = vec![
            source(SourceKind::PhysicalDisk, r"\\.\PhysicalDrive0", false),
            source(SourceKind::Volume, r"C:\", false),
        ];
        // Sans autre disque, le disque système reste accessible et sélectionné.
        assert_eq!(default_source_index(&sources), 0);
        assert_eq!(default_source_index(&[]), 0);
    }
}
