//! Script de compilation : embarque l'icône de l'application dans l'exécutable
//! Windows (ressource PE), afin qu'elle apparaisse dans l'Explorateur et la
//! barre des tâches.
//!
//! Aucune dépendance externe n'est utilisée : l'icône est dessinée en mémoire
//! (mêmes formes que le logo), encodée en `.ico`, puis compilée par `rc.exe`
//! du SDK Windows. Si `rc.exe` est absent, la compilation se poursuit sans
//! icône embarquée (simple avertissement).

use std::path::{Path, PathBuf};
use std::process::Command;

/// Tailles générées dans le fichier `.ico`.
///
/// Windows choisit la taille native la plus proche de celle demandée : fournir
/// un large éventail (jusqu'à 256 px, utile aux écrans haute densité) évite tout
/// agrandissement d'une petite image, source d'un rendu pixelisé sur le bureau.
const SIZES: &[u32] = &[256, 128, 96, 64, 48, 40, 32, 24, 20, 16];

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    // L'icône embarquée ne concerne que la cible Windows.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out_dir = match std::env::var("OUT_DIR") {
        Ok(value) => PathBuf::from(value),
        Err(_) => return,
    };

    // 1) Dessine et encode l'icône.
    let images: Vec<(u32, Vec<u8>)> = SIZES.iter().map(|size| (*size, render_icon(*size))).collect();
    let ico = encode_ico(&images);
    let ico_path = out_dir.join("app-icon.ico");
    if std::fs::write(&ico_path, &ico).is_err() {
        println!("cargo:warning=écriture de l'icône impossible");
        return;
    }

    // 2) Écrit le script de ressources : icône + métadonnées de version.
    //
    // Le bloc VERSIONINFO donne à l'exécutable une identité d'application
    // (éditeur, produit, version, copyright). Les moteurs heuristiques des
    // antivirus pèsent lourdement l'absence de ces métadonnées : un binaire
    // anonyme, non signé et lié statiquement ressemble à un programme malveillant.
    // Les valeurs proviennent de `Cargo.toml` pour rester synchronisées.
    let rc_path = out_dir.join("app.rc");
    let icon_for_rc = ico_path.display().to_string().replace('\\', "\\\\");
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.1.0".to_string());
    let description =
        std::env::var("CARGO_PKG_DESCRIPTION").unwrap_or_else(|_| "RecoveryRust".to_string());
    let license =
        std::env::var("CARGO_PKG_LICENSE").unwrap_or_else(|_| "GPL-2.0-or-later".to_string());
    let (a, b, c, d) = version_quad(&version);
    let script = format!(
        r#"#pragma code_page(65001)

1 ICON "{icon}"

1 VERSIONINFO
FILEVERSION {a},{b},{c},{d}
PRODUCTVERSION {a},{b},{c},{d}
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040C04b0"
        BEGIN
            VALUE "CompanyName", "RecoveryRust"
            VALUE "FileDescription", "{description}"
            VALUE "FileVersion", "{a}.{b}.{c}.{d}"
            VALUE "InternalName", "RecoveryRust"
            VALUE "LegalCopyright", "{license}"
            VALUE "OriginalFilename", "RecoveryRust.exe"
            VALUE "ProductName", "RecoveryRust"
            VALUE "ProductVersion", "{a}.{b}.{c}.{d}"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x40c, 1200
    END
END
"#,
        icon = icon_for_rc,
        a = a,
        b = b,
        c = c,
        d = d,
        description = description,
        license = license,
    );
    // Écrit en UTF-8 avec BOM : la directive `code_page(65001)` ci-dessus et le
    // BOM indiquent l'encodage à `rc.exe`, ce qui préserve les accents.
    let mut rc_bytes = vec![0xEF_u8, 0xBB, 0xBF];
    rc_bytes.extend_from_slice(script.as_bytes());
    if std::fs::write(&rc_path, &rc_bytes).is_err() {
        println!("cargo:warning=écriture du script de ressources impossible");
        return;
    }

    // 3) Compile la ressource avec rc.exe puis la passe à l'éditeur de liens.
    let rc_exe = match find_rc() {
        Some(path) => path,
        None => {
            println!(
                "cargo:warning=rc.exe introuvable : l'icône ne sera pas intégrée à l'exécutable"
            );
            return;
        }
    };

    let res_path = out_dir.join("app.res");
    let status = Command::new(&rc_exe)
        .arg("/nologo")
        .arg("/fo")
        .arg(&res_path)
        .arg(&rc_path)
        .status();

    match status {
        Ok(code) if code.success() && res_path.is_file() => {
            println!("cargo:rustc-link-arg-bins={}", res_path.display());
        }
        _ => println!("cargo:warning=rc.exe a échoué : l'icône n'a pas été intégrée"),
    }
}

/// Recherche `rc.exe` dans le `PATH`, puis dans les SDK Windows installés.
fn find_rc() -> Option<PathBuf> {
    if let Ok(path) = std::env::var("PATH") {
        for directory in std::env::split_paths(&path) {
            let candidate = directory.join("rc.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    let architecture = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let sub = if architecture == "x86" { "x86" } else { "x64" };
    let base = std::env::var("ProgramFiles(x86)")
        .unwrap_or_else(|_| "C:\\Program Files (x86)".to_string());
    let kits = Path::new(&base).join("Windows Kits").join("10").join("bin");

    let mut best: Option<(u64, PathBuf)> = None;
    if let Ok(entries) = std::fs::read_dir(&kits) {
        for entry in entries.flatten() {
            let candidate = entry.path().join(sub).join("rc.exe");
            if candidate.is_file() {
                let key = version_key(&entry.file_name().to_string_lossy());
                let better = match &best {
                    Some((current, _)) => key > *current,
                    None => true,
                };
                if better {
                    best = Some((key, candidate));
                }
            }
        }
    }
    best.map(|(_, path)| path)
}

/// Décompose une version (« 1.2.3 », « 1.2.3-beta ») en quatre nombres ; les
/// composantes absentes valent 0, comme l'exige le bloc VERSIONINFO.
fn version_quad(version: &str) -> (u32, u32, u32, u32) {
    let mut parts = [0_u32; 4];
    for (slot, part) in parts
        .iter_mut()
        .zip(version.split(|c| c == '.' || c == '-' || c == '+'))
    {
        *slot = part.parse().unwrap_or(0);
    }
    (parts[0], parts[1], parts[2], parts[3])
}

/// Transforme un numéro de version (« 10.0.26100.0 ») en clé comparable.
fn version_key(name: &str) -> u64 {
    let mut value = 0_u64;
    for part in name.split('.').take(4) {
        let number: u64 = part.parse().unwrap_or(0);
        value = value * 1000 + number.min(999);
    }
    value
}

/// Nombre d'échantillons par axe pour l'anticrénelage (64 échantillons/pixel).
///
/// Plus ce facteur est élevé, plus les bords des cercles fins (anneau bleu,
/// bord du disque) sont lissés aux petites tailles, où 1 pixel final peut
/// couvrir plusieurs traits — source de l'aspect pixelisé sur le bureau.
const SUPERSAMPLE: u32 = 8;

/// Dessine le logo et retourne les pixels RGBA (haut vers bas).
///
/// Chaque pixel est la moyenne de `SUPERSAMPLE²` échantillons : les bords des
/// cercles et de la flèche sont ainsi lissés, ce qui évite l'effet pixelisé de
/// l'icône dans l'Explorateur, notamment aux petites tailles.
fn render_icon(size: u32) -> Vec<u8> {
    let big = size * SUPERSAMPLE;
    let sf = big as f32;
    let samples = SUPERSAMPLE * SUPERSAMPLE;
    let mut rgba = vec![0_u8; (size * size * 4) as usize];

    for y in 0..size {
        for x in 0..size {
            let mut acc = [0_u32; 4];
            for sy in 0..SUPERSAMPLE {
                for sx in 0..SUPERSAMPLE {
                    let fx = (x * SUPERSAMPLE + sx) as f32 + 0.5;
                    let fy = (y * SUPERSAMPLE + sy) as f32 + 0.5;
                    let color = sample_pixel(fx, fy, sf);
                    acc[0] += color[0] as u32;
                    acc[1] += color[1] as u32;
                    acc[2] += color[2] as u32;
                    acc[3] += color[3] as u32;
                }
            }
            let index = ((y * size + x) * 4) as usize;
            rgba[index] = (acc[0] / samples) as u8;
            rgba[index + 1] = (acc[1] / samples) as u8;
            rgba[index + 2] = (acc[2] / samples) as u8;
            rgba[index + 3] = (acc[3] / samples) as u8;
        }
    }
    rgba
}

/// Couleur RGBA d'un échantillon du logo au point `(fx, fy)` d'un carré de côté
/// `sf`. Les coins arrondis situés hors du fond sont transparents (alpha 0).
fn sample_pixel(fx: f32, fy: f32, sf: f32) -> [u8; 4] {
    let center = sf / 2.0;
    let half = sf / 2.0 - sf * 0.012;
    let corner = sf * 0.205;

    let hx = (fx - center).abs();
    let hy = (fy - center).abs();
    let qx = hx - (half - corner);
    let qy = hy - (half - corner);
    let distance = if qx > 0.0 && qy > 0.0 {
        (qx * qx + qy * qy).sqrt()
    } else {
        qx.max(qy)
    };
    if distance > corner {
        return [0, 0, 0, 0]; // coin transparent
    }

    let navy_top = [0x17_u8, 0x20, 0x35];
    let navy_bottom = [0x0a_u8, 0x11, 0x1e];
    let ring_blue = [0x22_u8, 0x9e, 0xff];
    let arrow_cyan = [0x38_u8, 0xc6, 0xff];
    let disk_edge = [0x93_u8, 0x9f, 0xb0];
    let hub_ring = [0x1a_u8, 0x25, 0x3b];
    let hub_hole = [0x0d_u8, 0x15, 0x26];

    let ring_inner = 0.345_f32;
    let ring_outer = 0.420_f32;
    let ring_r = (ring_inner + ring_outer) * 0.5;
    let gap_center = -0.60_f32;
    let gap_half = 0.46_f32;
    let theta = gap_center - gap_half;
    let radial = (theta.cos(), theta.sin());
    let tangent = (-theta.sin(), theta.cos());
    let base = (
        center + ring_r * sf * radial.0,
        center + ring_r * sf * radial.1,
    );
    let head_len = sf * 0.15;
    let head_half = sf * 0.10;
    let tip = (base.0 + tangent.0 * head_len, base.1 + tangent.1 * head_len);
    let wing_a = (base.0 + radial.0 * head_half, base.1 + radial.1 * head_half);
    let wing_b = (base.0 - radial.0 * head_half, base.1 - radial.1 * head_half);
    let tail = (base.0 - tangent.0 * sf * 0.05, base.1 - tangent.1 * sf * 0.05);

    let t = fy / sf;
    let mut color = [
        lerp(navy_top[0], navy_bottom[0], t),
        lerp(navy_top[1], navy_bottom[1], t),
        lerp(navy_top[2], navy_bottom[2], t),
    ];

    let dx = (fx - center) / sf;
    let dy = (fy - center) / sf;
    let d = (dx * dx + dy * dy).sqrt();

    if d < 0.300 {
        // Dégradé vertical lisse : un détail concentrique à haute fréquence
        // produirait un moiré illisible aux petites tailles (aspect pixelisé).
        let shade = (234.0_f32 - 82.0_f32 * t).clamp(0.0, 255.0) as u8;
        color = [shade, shade, ((shade as f32) * 1.02).min(255.0) as u8];
        if d > 0.280 {
            color = disk_edge;
        }
    }
    if d < 0.150 {
        color = hub_ring;
    }
    if d < 0.080 {
        color = hub_hole;
    }

    let angle = dy.atan2(dx);
    if d >= ring_inner && d <= ring_outer && angle_distance(angle, gap_center) >= gap_half {
        color = ring_blue;
    }
    if in_triangle((fx, fy), wing_a, tip, tail) || in_triangle((fx, fy), tail, tip, wing_b) {
        color = arrow_cyan;
    }

    [color[0], color[1], color[2], 255]
}

fn lerp(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t).clamp(0.0, 255.0) as u8
}

fn angle_distance(a: f32, b: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    let mut d = (a - b) % tau;
    if d > std::f32::consts::PI {
        d -= tau;
    } else if d < -std::f32::consts::PI {
        d += tau;
    }
    d.abs()
}

fn in_triangle(p: (f32, f32), a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> bool {
    let d1 = cross(p, a, b);
    let d2 = cross(p, b, c);
    let d3 = cross(p, c, a);
    let has_negative = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let has_positive = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(has_negative && has_positive)
}

fn cross(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0)
}

/// Encode les images RGBA en fichier `.ico` (BITMAPINFOHEADER 32 bits).
fn encode_ico(images: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut header = Vec::new();
    header.extend_from_slice(&0_u16.to_le_bytes()); // reserved
    header.extend_from_slice(&1_u16.to_le_bytes()); // type = icône
    header.extend_from_slice(&(images.len() as u16).to_le_bytes());

    let mut blobs: Vec<Vec<u8>> = Vec::new();
    let mut entries = Vec::new();
    let mut offset = 6 + 16 * images.len() as u32;
    for (size, rgba) in images {
        let blob = encode_dib(*size, rgba);
        entries.push((*size, blob.len() as u32, offset));
        offset += blob.len() as u32;
        blobs.push(blob);
    }

    for (size, length, start) in &entries {
        let dimension = if *size >= 256 { 0_u8 } else { *size as u8 };
        header.push(dimension); // largeur (0 = 256)
        header.push(dimension); // hauteur (0 = 256)
        header.push(0); // nombre de couleurs
        header.push(0); // réservé
        header.extend_from_slice(&1_u16.to_le_bytes()); // plans
        header.extend_from_slice(&32_u16.to_le_bytes()); // bits par pixel
        header.extend_from_slice(&length.to_le_bytes());
        header.extend_from_slice(&start.to_le_bytes());
    }

    let mut out = header;
    for blob in &blobs {
        out.extend_from_slice(blob);
    }
    out
}

/// Encode une image en BITMAPINFOHEADER + masque AND (format DIB pour `.ico`).
fn encode_dib(size: u32, rgba: &[u8]) -> Vec<u8> {
    let width = size as usize;
    let mut out = Vec::new();
    out.extend_from_slice(&40_u32.to_le_bytes()); // taille de l'en-tête
    out.extend_from_slice(&(size as i32).to_le_bytes()); // largeur
    out.extend_from_slice(&((size * 2) as i32).to_le_bytes()); // hauteur (XOR + AND)
    out.extend_from_slice(&1_u16.to_le_bytes()); // plans
    out.extend_from_slice(&32_u16.to_le_bytes()); // bits par pixel
    out.extend_from_slice(&0_u32.to_le_bytes()); // BI_RGB
    out.extend_from_slice(&((width * width * 4) as u32).to_le_bytes()); // taille image
    out.extend_from_slice(&0_u32.to_le_bytes()); // résolution X
    out.extend_from_slice(&0_u32.to_le_bytes()); // résolution Y
    out.extend_from_slice(&0_u32.to_le_bytes()); // couleurs utilisées
    out.extend_from_slice(&0_u32.to_le_bytes()); // couleurs importantes

    // Données XOR : de bas en haut, ordre B, G, R, A.
    for y in (0..size as usize).rev() {
        for x in 0..width {
            let source = (y * width + x) * 4;
            out.push(rgba[source + 2]);
            out.push(rgba[source + 1]);
            out.push(rgba[source]);
            out.push(rgba[source + 3]);
        }
    }

    // Masque AND : un bit par pixel (1 = transparent). Il complète le canal
    // alpha pour les rendus qui l'exploitent (barre des tâches, aperçus) et
    // garantit des coins réellement transparents. Lignes alignées sur 4 octets,
    // stockées de bas en haut.
    let row_bytes = ((width + 31) / 32) * 4;
    let mask_start = out.len();
    out.resize(mask_start + row_bytes * size as usize, 0);
    for y in 0..size as usize {
        let row = mask_start + (size as usize - 1 - y) * row_bytes;
        for x in 0..width {
            let alpha = rgba[(y * width + x) * 4 + 3];
            if alpha < 128 {
                out[row + x / 8] |= 1 << (7 - (x % 8));
            }
        }
    }
    out
}
