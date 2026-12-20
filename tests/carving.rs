//! Tests d'intégration : récupération JPEG et PNG depuis une image disque factice.

use std::fs;
use std::path::PathBuf;

use recovery_engine::{
    carve, CarveConfig, CarveFormat, IntegrityStatus, NullReporter, ProgressReporter, RecoveredFile,
};

/// Crée un dossier de travail temporaire et vierge.
fn workspace(name: &str) -> PathBuf {
    let mut directory = std::env::temp_dir();
    directory.push(format!("recovery_rust_test_{name}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).expect("création du dossier de test");
    directory
}

/// Construit un segment JPEG (marqueur + longueur + contenu).
fn jpeg_segment(marker: u8, payload: &[u8]) -> Vec<u8> {
    let mut segment = vec![0xFF, marker];
    let length = (payload.len() + 2) as u16;
    segment.extend_from_slice(&length.to_be_bytes());
    segment.extend_from_slice(payload);
    segment
}

/// Construit un JPEG minimal mais structurellement valide.
fn sample_jpeg() -> Vec<u8> {
    let mut jpeg = vec![0xFF, 0xD8]; // SOI
    jpeg.extend(jpeg_segment(0xE0, &[0x4A, 0x46, 0x49, 0x46, 0x00, 0x01, 0x01, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00])); // APP0
    jpeg.extend(jpeg_segment(0xDB, &[0x00; 65])); // DQT
    jpeg.extend(jpeg_segment(0xC0, &[0x08, 0x00, 0x10, 0x00, 0x10, 0x03, 0x01, 0x11, 0x00, 0x02, 0x11, 0x01, 0x03, 0x11, 0x01])); // SOF0
    jpeg.extend(jpeg_segment(0xDA, &[0x03, 0x01, 0x00, 0x02, 0x11, 0x03, 0x11, 0x00, 0x3F, 0x00])); // SOS
    jpeg.extend_from_slice(&[0x00, 0x11, 0x22, 0xFF, 0x00, 0x33, 0x44]); // flux entropique
    jpeg.extend_from_slice(&[0xFF, 0xD9]); // EOI
    jpeg
}

/// Construit un JPEG contenant une vignette EXIF (un mini-JPEG imbriqué dans le
/// segment APP1, avec son propre marqueur de fin `FF D9`).
fn sample_jpeg_with_thumbnail() -> Vec<u8> {
    let thumbnail = sample_jpeg();
    let mut app1 = Vec::new();
    app1.extend_from_slice(b"Exif\0\0");
    app1.extend_from_slice(&[0x00, 0x00]); // en-tête TIFF factice
    app1.extend_from_slice(&thumbnail);

    let mut jpeg = vec![0xFF, 0xD8]; // SOI
    jpeg.extend(jpeg_segment(0xE1, &app1)); // APP1 (métadonnées EXIF + vignette)
    jpeg.extend(jpeg_segment(0xDB, &[0x00; 65])); // DQT
    jpeg.extend(jpeg_segment(
        0xC0,
        &[0x08, 0x00, 0x40, 0x00, 0x40, 0x03, 0x01, 0x11, 0x00, 0x02, 0x11, 0x01, 0x03, 0x11, 0x01],
    )); // SOF0
    jpeg.extend(jpeg_segment(
        0xDA,
        &[0x03, 0x01, 0x00, 0x02, 0x11, 0x03, 0x11, 0x00, 0x3F, 0x00],
    )); // SOS
    jpeg.extend_from_slice(&[0x12, 0x34, 0xFF, 0x00, 0x56, 0x78]); // flux entropique
    jpeg.extend_from_slice(&[0xFF, 0xD9]); // EOI réel
    jpeg
}

/// Construit un chunk PNG avec son CRC.
fn png_chunk(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut chunk = Vec::new();
    chunk.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    chunk.extend_from_slice(kind);
    chunk.extend_from_slice(payload);
    let mut crc_input = Vec::new();
    crc_input.extend_from_slice(kind);
    crc_input.extend_from_slice(payload);
    chunk.extend_from_slice(&crc32fast::hash(&crc_input).to_be_bytes());
    chunk
}

/// Construit un PNG minimal mais structurellement valide.
fn sample_png() -> Vec<u8> {
    let mut png = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
    png.extend(png_chunk(b"IHDR", &[0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0]));
    png.extend(png_chunk(b"IDAT", &[0x78, 0x9C, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01]));
    png.extend(png_chunk(b"IEND", &[]));
    png
}

/// Construit un JPEG baseline parfaitement uniforme (voile gris), valide mais
/// sans aucun détail : sert à vérifier le filtrage qualité du carving.
fn uniform_gray_jpeg(width: u16, height: u16) -> Vec<u8> {
    let mut jpeg = vec![0xFF, 0xD8]; // SOI

    let mut dqt = vec![0x00u8];
    dqt.extend_from_slice(&[1u8; 64]); // quantifications valides
    jpeg.extend(jpeg_segment(0xDB, &dqt));

    // Table de Huffman DC : un unique code d'un bit (catégorie 0).
    let mut dht_dc = vec![0x00u8];
    let mut dc_counts = [0u8; 16];
    dc_counts[0] = 1;
    dht_dc.extend_from_slice(&dc_counts);
    dht_dc.push(0x00);
    jpeg.extend(jpeg_segment(0xC4, &dht_dc));

    // Table de Huffman AC : un unique code d'un bit (EOB).
    let mut dht_ac = vec![0x10u8];
    let mut ac_counts = [0u8; 16];
    ac_counts[0] = 1;
    dht_ac.extend_from_slice(&ac_counts);
    dht_ac.push(0x00);
    jpeg.extend(jpeg_segment(0xC4, &dht_ac));

    // SOF0 : 1 composante, échantillonnage 1×1, table de quantification 0.
    let mut sof = vec![0x08];
    sof.extend_from_slice(&height.to_be_bytes());
    sof.extend_from_slice(&width.to_be_bytes());
    sof.push(1);
    sof.extend_from_slice(&[0x01, 0x11, 0x00]);
    jpeg.extend(jpeg_segment(0xC0, &sof));

    // SOS : composante 1, tables 0/0, Ss=0, Se=63, Ah=Al=0.
    jpeg.extend(jpeg_segment(0xDA, &[0x01, 0x01, 0x00, 0x00, 0x3F, 0x00]));

    // Flux entropique : deux bits nuls par bloc, tous identiques (uniforme).
    let blocks = ((width as usize + 7) / 8) * ((height as usize + 7) / 8);
    let entropy_len = (blocks * 2 + 7) / 8;
    jpeg.extend_from_slice(&vec![0u8; entropy_len]);

    jpeg.extend_from_slice(&[0xFF, 0xD9]); // EOI
    jpeg
}

/// Écriture de bits MSB d'abord, avec échappement des octets `0xFF` comme un
/// vrai encodeur JPEG.
#[derive(Default)]
struct BitWriter {
    bits: Vec<bool>,
}

impl BitWriter {
    fn bit(&mut self, value: bool) {
        self.bits.push(value);
    }

    fn bits(&mut self, value: u32, count: u32) {
        for i in (0..count).rev() {
            self.bits.push((value >> i) & 1 == 1);
        }
    }

    fn into_bytes(self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut current = 0u8;
        for (i, bit) in self.bits.iter().enumerate() {
            if *bit {
                current |= 1 << (7 - (i % 8));
            }
            if i % 8 == 7 {
                out.push(current);
                if current == 0xFF {
                    out.push(0x00);
                }
                current = 0;
            }
        }
        if self.bits.len() % 8 != 0 {
            out.push(current);
            if current == 0xFF {
                out.push(0x00);
            }
        }
        out
    }
}

/// Construit un JPEG baseline en niveaux de gris avec des niveaux qui varient :
/// image nette et exploitable, mais **sans aucune couleur**.
fn varying_gray_jpeg(width: u16, height: u16) -> Vec<u8> {
    let mut jpeg = vec![0xFF, 0xD8]; // SOI

    let mut dqt = vec![0x00u8];
    dqt.extend_from_slice(&[1u8; 64]); // quantifications valides
    jpeg.extend(jpeg_segment(0xDB, &dqt));

    // Table Huffman DC : « 0 » = différence nulle, « 1 » = catégorie 10.
    let mut dht_dc = vec![0x00u8];
    let mut dc_counts = [0u8; 16];
    dc_counts[0] = 2;
    dht_dc.extend_from_slice(&dc_counts);
    dht_dc.push(0x00);
    dht_dc.push(0x0A);
    jpeg.extend(jpeg_segment(0xC4, &dht_dc));

    // Table Huffman AC : un unique code d'un bit (EOB).
    let mut dht_ac = vec![0x10u8];
    let mut ac_counts = [0u8; 16];
    ac_counts[0] = 1;
    dht_ac.extend_from_slice(&ac_counts);
    dht_ac.push(0x00);
    jpeg.extend(jpeg_segment(0xC4, &dht_ac));

    // SOF0 : 1 composante, échantillonnage 1×1, table de quantification 0.
    let mut sof = vec![0x08];
    sof.extend_from_slice(&height.to_be_bytes());
    sof.extend_from_slice(&width.to_be_bytes());
    sof.push(1);
    sof.extend_from_slice(&[0x01, 0x11, 0x00]);
    jpeg.extend(jpeg_segment(0xC0, &sof));

    // SOS : composante 1, tables 0/0, Ss=0, Se=63, Ah=Al=0.
    jpeg.extend(jpeg_segment(0xDA, &[0x01, 0x01, 0x00, 0x00, 0x3F, 0x00]));

    // Flux entropique : niveaux alternés 128 (blocs pairs) / 200 (blocs impairs).
    let blocks = ((width as usize + 7) / 8) * ((height as usize + 7) / 8);
    let mut writer = BitWriter::default();
    for block in 0..blocks {
        if block == 0 {
            writer.bit(false); // différence nulle → niveau 128
        } else if block % 2 == 1 {
            writer.bit(true); // catégorie 10
            writer.bits(576, 10); // +576 → niveau 200
        } else {
            writer.bit(true); // catégorie 10
            writer.bits(447, 10); // −576 → niveau 128
        }
        writer.bit(false); // AC = EOB
    }
    jpeg.extend_from_slice(&writer.into_bytes());

    jpeg.extend_from_slice(&[0xFF, 0xD9]); // EOI
    jpeg
}

/// Rapporteur qui interrompt immédiatement l'analyse.
struct AlwaysCancel;

impl ProgressReporter for AlwaysCancel {
    fn on_progress(&self, _scanned: u64, _total: u64) {}
    fn on_recovered(&self, _file: &RecoveredFile) {}
    fn is_cancelled(&self) -> bool {
        true
    }
}

#[test]
fn recovers_jpeg_and_png_from_disk_image() {
    let directory = workspace("carve");
    let image_path = directory.join("image.dd");
    let output_dir = directory.join("recovered");

    let jpeg = sample_jpeg();
    let png = sample_png();

    let mut image = vec![0u8; 4096];
    let jpeg_offset = image.len() as u64;
    image.extend_from_slice(&jpeg);
    image.extend_from_slice(&vec![0u8; 1000]);
    let png_offset = image.len() as u64;
    image.extend_from_slice(&png);
    image.extend_from_slice(&vec![0u8; 2048]);
    fs::write(&image_path, &image).expect("écriture de l'image disque");

    let config = CarveConfig {
        source: image_path,
        destination: output_dir.clone(),
        formats: vec![CarveFormat::Jpeg, CarveFormat::Png],
        block_size: 4096,
        ..Default::default()
    };

    let summary = carve(&config, &NullReporter).expect("analyse");
    assert_eq!(summary.files_found, 2, "deux fichiers attendus");
    assert_eq!(summary.files_verified, 2, "deux fichiers vérifiés attendus");
    assert!(!summary.cancelled);

    let recovered_jpeg = fs::read(output_dir.join("Image").join("jpg").join(format!("f{jpeg_offset:09}.jpg")))
        .expect("JPEG récupéré");
    let recovered_png = fs::read(output_dir.join("Image").join("png").join(format!("f{png_offset:09}.png")))
        .expect("PNG récupéré");

    assert_eq!(recovered_jpeg, jpeg, "contenu JPEG identique à l'original");
    assert_eq!(recovered_png, png, "contenu PNG identique à l'original");

    // Les empreintes SHA-256 des fichiers récupérés sont cohérentes.
    assert_eq!(
        recovery_engine::sha256::Sha256::hex_digest(&recovered_jpeg),
        recovery_engine::sha256::Sha256::hex_digest(&jpeg)
    );

    fs::remove_dir_all(&directory).ok();
}

#[test]
fn conserves_truncated_jpeg_in_partial_folder() {
    let directory = workspace("incomplete");
    let image_path = directory.join("image.dd");
    let output_dir = directory.join("recovered");

    let mut jpeg = sample_jpeg();
    jpeg.truncate(jpeg.len() - 2); // retirer le marqueur EOI

    let mut image = vec![0x11u8; 512];
    image.extend_from_slice(&jpeg);
    image.extend_from_slice(&vec![0x22u8; 4096]);
    fs::write(&image_path, &image).expect("écriture de l'image disque");

    let config = CarveConfig {
        source: image_path,
        destination: output_dir.clone(),
        formats: vec![CarveFormat::Jpeg],
        block_size: 4096,
        ..Default::default()
    };

    let summary = carve(&config, &NullReporter).expect("analyse");
    // Un JPEG tronqué est conservé, mais rangé à part : il n'est ni vérifié ni
    // jeté.
    assert_eq!(summary.files_found, 1, "le JPEG tronqué doit être conservé");
    assert_eq!(summary.files_verified, 0, "le fichier ne doit pas être vérifié");
    assert_eq!(summary.files_partial, 1, "il doit être compté comme partiel");
    assert_eq!(summary.files_discarded, 0, "il ne doit pas être supprimé");
    assert!(
        output_dir
            .join("Image")
            .join("partiels")
            .join(format!("f{:09}.jpg", 512u64))
            .exists(),
        "le JPEG tronqué doit être écrit dans Image/partiels"
    );
    assert!(
        !output_dir
            .join("Image")
            .join("jpg")
            .join(format!("f{:09}.jpg", 512u64))
            .exists(),
        "il ne doit pas être placé dans le dossier Images habituel"
    );

    // La vérification directe classe ce contenu comme incomplet (tronqué).
    let status = recovery_engine::integrity::verify(CarveFormat::Jpeg, &jpeg, false);
    assert_eq!(status, IntegrityStatus::Incomplete);

    fs::remove_dir_all(&directory).ok();
}

#[test]
fn removes_duplicate_files_with_identical_content() {
    let directory = workspace("duplicates");
    let image_path = directory.join("image.dd");
    let output_dir = directory.join("recovered");

    let jpeg = sample_jpeg();
    let mut image = vec![0u8; 4096];
    let first_offset = image.len() as u64;
    image.extend_from_slice(&jpeg);
    image.extend_from_slice(&vec![0u8; 512]);
    let second_offset = image.len() as u64;
    image.extend_from_slice(&jpeg); // copie strictement identique
    image.extend_from_slice(&vec![0u8; 512]);
    fs::write(&image_path, &image).expect("écriture de l'image disque");

    let config = CarveConfig {
        source: image_path,
        destination: output_dir.clone(),
        formats: vec![CarveFormat::Jpeg],
        block_size: 4096,
        ..Default::default()
    };

    let summary = carve(&config, &NullReporter).expect("analyse");
    assert_eq!(summary.files_found, 1, "un seul fichier doit être conservé");
    assert_eq!(summary.duplicates_removed, 1, "un doublon doit être supprimé");
    assert_eq!(summary.files_discarded, 0);

    let photos_jpg = output_dir.join("Image").join("jpg");
    assert!(
        photos_jpg.join(format!("f{first_offset:09}.jpg")).exists(),
        "le premier fichier doit être conservé"
    );
    assert!(
        !photos_jpg.join(format!("f{second_offset:09}.jpg")).exists(),
        "le doublon ne doit pas être écrit sur le disque"
    );

    fs::remove_dir_all(&directory).ok();
}

#[test]
fn cancellation_stops_the_analysis() {
    let directory = workspace("cancel");
    let image_path = directory.join("image.dd");
    let mut image = vec![0u8; 8192];
    image.extend_from_slice(&sample_jpeg());
    fs::write(&image_path, &image).expect("écriture de l'image disque");

    let config = CarveConfig {
        source: image_path,
        destination: directory.join("recovered"),
        formats: vec![CarveFormat::Jpeg],
        block_size: 4096,
        ..Default::default()
    };

    let summary = carve(&config, &AlwaysCancel).expect("analyse");
    assert!(summary.cancelled);
    assert_eq!(summary.files_found, 0);

    fs::remove_dir_all(&directory).ok();
}

#[test]
fn recovers_whole_jpeg_with_embedded_exif_thumbnail() {
    let directory = workspace("thumb");
    let image_path = directory.join("image.dd");
    let output_dir = directory.join("recovered");

    let jpeg = sample_jpeg_with_thumbnail();
    let mut image = vec![0u8; 4096];
    let offset = image.len() as u64;
    image.extend_from_slice(&jpeg);
    image.extend_from_slice(&vec![0u8; 2048]);
    fs::write(&image_path, &image).expect("écriture de l'image disque");

    let config = CarveConfig {
        source: image_path,
        destination: output_dir.clone(),
        formats: vec![CarveFormat::Jpeg],
        block_size: 4096,
        ..Default::default()
    };

    let summary = carve(&config, &NullReporter).expect("analyse");
    assert_eq!(summary.files_found, 1);
    let recovered = fs::read(output_dir.join("Image").join("jpg").join(format!("f{offset:09}.jpg")))
        .expect("JPEG récupéré");
    assert_eq!(
        recovered, jpeg,
        "le JPEG doit être extrait jusqu'à son vrai marqueur de fin, pas celui de la vignette"
    );
    assert_eq!(summary.files_verified, 1);

    fs::remove_dir_all(&directory).ok();
}

#[test]
fn parses_mbr_from_image_sector() {
    let mut sector = vec![0u8; 512];
    sector[510] = 0x55;
    sector[511] = 0xAA;
    // Première entrée : type FAT32, LBA 2048, 1024 secteurs.
    sector[446 + 4] = 0x0B;
    sector[446 + 8..446 + 12].copy_from_slice(&2048u32.to_le_bytes());
    sector[446 + 12..446 + 16].copy_from_slice(&1024u32.to_le_bytes());

    let partitions = filesystem_engine::parse_mbr(&sector);
    assert_eq!(partitions.len(), 1);
    assert_eq!(partitions[0].filesystem.as_deref(), Some("FAT32"));
    assert_eq!(partitions[0].start_offset(), 2048 * 512);
}

#[test]
fn discards_flat_low_quality_photo() {
    let directory = workspace("quality");
    let image_path = directory.join("image.dd");
    let output_dir = directory.join("recovered");

    let jpeg = uniform_gray_jpeg(256, 256);
    let mut image = vec![0u8; 4096];
    let offset = image.len() as u64;
    image.extend_from_slice(&jpeg);
    image.extend_from_slice(&vec![0u8; 2048]);
    fs::write(&image_path, &image).expect("écriture de l'image disque");

    let config = CarveConfig {
        source: image_path,
        destination: output_dir.clone(),
        formats: vec![CarveFormat::Jpeg],
        block_size: 4096,
        ..Default::default()
    };

    let summary = carve(&config, &NullReporter).expect("analyse");
    assert_eq!(summary.files_found, 0, "un voile uniforme ne doit pas être conservé");
    assert_eq!(summary.files_discarded, 1, "le voile uniforme doit être écarté");
    assert!(
        !output_dir
            .join("Image")
            .join("jpg")
            .join(format!("f{offset:09}.jpg"))
            .exists(),
        "le fichier inutilisable ne doit pas être écrit"
    );

    fs::remove_dir_all(&directory).ok();
}

#[test]
fn sets_aside_colorless_photo_in_subfolder() {
    let directory = workspace("colorless");
    let image_path = directory.join("image.dd");
    let output_dir = directory.join("recovered");

    // Image nette (détails suffisants) mais uniquement en niveaux de gris.
    let jpeg = varying_gray_jpeg(256, 256);
    let mut image = vec![0u8; 4096];
    let offset = image.len() as u64;
    image.extend_from_slice(&jpeg);
    image.extend_from_slice(&vec![0u8; 2048]);
    fs::write(&image_path, &image).expect("écriture de l'image disque");

    let config = CarveConfig {
        source: image_path,
        destination: output_dir.clone(),
        formats: vec![CarveFormat::Jpeg],
        block_size: 4096,
        ..Default::default()
    };

    let summary = carve(&config, &NullReporter).expect("analyse");
    assert_eq!(
        summary.files_found, 0,
        "une photo sans couleur ne doit pas apparaître dans les résultats principaux"
    );
    assert_eq!(
        summary.files_set_aside, 1,
        "la photo sans couleur doit être mise de côté"
    );

    let main_path = output_dir.join("Image").join("jpg").join(format!("f{offset:09}.jpg"));
    let aside_path = output_dir
        .join("Image")
        .join("sans_couleur")
        .join(format!("f{offset:09}.jpg"));
    assert!(
        !main_path.exists(),
        "la photo sans couleur ne doit pas être dans le dossier principal"
    );
    assert!(
        aside_path.exists(),
        "la photo sans couleur doit être écrite dans le sous-dossier « Image/sans_couleur »"
    );
    assert_eq!(
        fs::read(&aside_path).expect("lecture de la photo mise de côté"),
        jpeg,
        "la photo mise de côté doit être intacte"
    );

    fs::remove_dir_all(&directory).ok();
}

/// Construit un conteneur OOXML minimal (archive ZIP « stored ») à partir des
/// entrées fournies : suffisant pour que le moteur reconnaisse un document Word
/// ou Excel d'après le contenu de l'archive.
fn zip_container(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, content) in entries {
        let offset = out.len() as u32;
        let crc = crc32fast::hash(content);
        let size = content.len() as u32;

        out.extend_from_slice(&[0x50, 0x4B, 0x03, 0x04]);
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(content);

        central.extend_from_slice(&[0x50, 0x4B, 0x01, 0x02]);
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&(name.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u32.to_le_bytes());
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name.as_bytes());
    }
    let central_offset = out.len() as u32;
    let central_size = central.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&[0x50, 0x4B, 0x05, 0x06]);
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&central_size.to_le_bytes());
    out.extend_from_slice(&central_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

/// Conteneur Word minimal (`.docx`).
fn sample_docx() -> Vec<u8> {
    zip_container(&[
        ("[Content_Types].xml", b"<Types/>"),
        ("_rels/.rels", b"<Relationships/>"),
        ("word/document.xml", b"<w:document>bonjour</w:document>"),
    ])
}

/// Conteneur Excel minimal (`.xlsx`).
fn sample_xlsx() -> Vec<u8> {
    zip_container(&[
        ("[Content_Types].xml", b"<Types/>"),
        ("xl/workbook.xml", b"<workbook/>"),
        ("xl/worksheets/sheet1.xml", b"<worksheet/>"),
    ])
}

/// Document texte OpenDocument minimal (`.odt`).
///
/// La spécification OpenDocument impose que l'entrée `mimetype` soit la
/// première de l'archive : c'est elle qui identifie le type réel.
fn sample_odt() -> Vec<u8> {
    zip_container(&[
        ("mimetype", b"application/vnd.oasis.opendocument.text"),
        ("content.xml", b"<office:document-content/>"),
        ("META-INF/manifest.xml", b"<manifest/>"),
    ])
}

/// Classeur OpenDocument minimal (`.ods`).
fn sample_ods() -> Vec<u8> {
    zip_container(&[
        ("mimetype", b"application/vnd.oasis.opendocument.spreadsheet"),
        ("content.xml", b"<office:document-content/>"),
        ("META-INF/manifest.xml", b"<manifest/>"),
    ])
}

#[test]
fn recovers_documents_in_type_folders() {
    let directory = workspace("documents");
    let image_path = directory.join("image.dd");
    let output_dir = directory.join("recovered");

    let docx = sample_docx();
    let xlsx = sample_xlsx();

    let mut image = vec![0u8; 4096];
    let docx_offset = image.len() as u64;
    image.extend_from_slice(&docx);
    image.extend_from_slice(&vec![0u8; 1024]);
    let xlsx_offset = image.len() as u64;
    image.extend_from_slice(&xlsx);
    image.extend_from_slice(&vec![0u8; 2048]);
    fs::write(&image_path, &image).expect("écriture de l'image disque");

    let config = CarveConfig {
        source: image_path,
        destination: output_dir.clone(),
        formats: vec![CarveFormat::Docx, CarveFormat::Xlsx],
        block_size: 4096,
        ..Default::default()
    };

    let summary = carve(&config, &NullReporter).expect("analyse");
    assert_eq!(summary.files_found, 2, "deux documents attendus");
    assert_eq!(summary.files_verified, 2, "deux documents vérifiés attendus");

    // Chaque type de document est rangé dans son propre sous-dossier.
    let recovered_docx =
        fs::read(output_dir.join("Documents").join("docx").join(format!("f{docx_offset:09}.docx")))
            .expect("Word récupéré");
    let recovered_xlsx =
        fs::read(output_dir.join("Documents").join("xlsx").join(format!("f{xlsx_offset:09}.xlsx")))
            .expect("Excel récupéré");

    assert_eq!(recovered_docx, docx, "contenu Word identique à l'original");
    assert_eq!(recovered_xlsx, xlsx, "contenu Excel identique à l'original");

    fs::remove_dir_all(&directory).ok();
}

#[test]
fn recovers_opendocument_files_in_type_folders() {
    let directory = workspace("opendocument");
    let image_path = directory.join("image.dd");
    let output_dir = directory.join("recovered");

    let odt = sample_odt();
    let ods = sample_ods();

    let mut image = vec![0u8; 4096];
    let odt_offset = image.len() as u64;
    image.extend_from_slice(&odt);
    image.extend_from_slice(&vec![0u8; 1024]);
    let ods_offset = image.len() as u64;
    image.extend_from_slice(&ods);
    image.extend_from_slice(&vec![0u8; 2048]);
    fs::write(&image_path, &image).expect("écriture de l'image disque");

    let config = CarveConfig {
        source: image_path,
        destination: output_dir.clone(),
        formats: vec![CarveFormat::Odt, CarveFormat::Ods],
        block_size: 4096,
        ..Default::default()
    };

    let summary = carve(&config, &NullReporter).expect("analyse");
    assert_eq!(summary.files_found, 2, "deux documents OpenDocument attendus");
    assert_eq!(summary.files_verified, 2, "deux documents vérifiés attendus");

    // Chaque type est rangé sous « Documents » dans son propre sous-dossier.
    let recovered_odt =
        fs::read(output_dir.join("Documents").join("odt").join(format!("f{odt_offset:09}.odt")))
            .expect("ODT récupéré");
    let recovered_ods =
        fs::read(output_dir.join("Documents").join("ods").join(format!("f{ods_offset:09}.ods")))
            .expect("ODS récupéré");

    assert_eq!(recovered_odt, odt, "contenu ODT identique à l'original");
    assert_eq!(recovered_ods, ods, "contenu ODS identique à l'original");

    fs::remove_dir_all(&directory).ok();
}

#[test]
fn removes_duplicate_documents() {
    let directory = workspace("documents_dup");
    let image_path = directory.join("image.dd");
    let output_dir = directory.join("recovered");

    let docx = sample_docx();
    let mut image = vec![0u8; 4096];
    let first_offset = image.len() as u64;
    image.extend_from_slice(&docx);
    image.extend_from_slice(&vec![0u8; 512]);
    let second_offset = image.len() as u64;
    image.extend_from_slice(&docx); // copie strictement identique
    image.extend_from_slice(&vec![0u8; 512]);
    fs::write(&image_path, &image).expect("écriture de l'image disque");

    let config = CarveConfig {
        source: image_path,
        destination: output_dir.clone(),
        formats: vec![CarveFormat::Docx],
        block_size: 4096,
        ..Default::default()
    };

    let summary = carve(&config, &NullReporter).expect("analyse");
    assert_eq!(summary.files_found, 1, "un seul document doit être conservé");
    assert_eq!(summary.duplicates_removed, 1, "un doublon doit être supprimé");

    let documents = output_dir.join("Documents").join("docx");
    assert!(
        documents.join(format!("f{first_offset:09}.docx")).exists(),
        "le premier document doit être conservé"
    );
    assert!(
        !documents.join(format!("f{second_offset:09}.docx")).exists(),
        "le doublon ne doit pas être écrit sur le disque"
    );

    fs::remove_dir_all(&directory).ok();
}

#[test]
fn discards_plain_zip_masquerading_as_document() {
    let directory = workspace("plain_zip");
    let image_path = directory.join("image.dd");
    let output_dir = directory.join("recovered");

    // Archive ZIP ordinaire : mêmes octets de tête qu'un document OOXML, mais
    // sans les parties Word/Excel attendues. Elle ne doit pas être retenue.
    let zip = zip_container(&[("notes.txt", b"contenu"), ("data.bin", b"\x00\x01\x02")]);
    let mut image = vec![0u8; 4096];
    image.extend_from_slice(&zip);
    image.extend_from_slice(&vec![0u8; 2048]);
    fs::write(&image_path, &image).expect("écriture de l'image disque");

    let config = CarveConfig {
        source: image_path,
        destination: output_dir.clone(),
        formats: vec![CarveFormat::Docx, CarveFormat::Xlsx],
        block_size: 4096,
        ..Default::default()
    };

    let summary = carve(&config, &NullReporter).expect("analyse");
    assert_eq!(summary.files_found, 0, "un simple ZIP ne doit pas être retenu");
    assert_eq!(
        summary.files_discarded, 1,
        "l'archive non conforme doit être écartée"
    );
    assert!(
        !output_dir.join("Documents").exists(),
        "aucun dossier Documents ne doit être créé sans document valide"
    );

    fs::remove_dir_all(&directory).ok();
}

#[test]
fn conserves_jpeg_with_broken_header_in_partial_folder() {
    let directory = workspace("broken");
    let image_path = directory.join("image.dd");
    let output_dir = directory.join("recovered");

    // JPEG terminé par un EOI valide, mais dont l'en-tête contient un marqueur
    // inconnu : une image « bizarre ». Elle est conservée, mais rangée à part
    // pour que l'utilisateur puisse la vérifier.
    let mut jpeg = vec![0xFF, 0xD8]; // SOI
    jpeg.extend(jpeg_segment(0xDB, &[0x00; 65])); // DQT
    jpeg.extend_from_slice(&[0xFF, 0x02, 0x00, 0x02]); // marqueur inconnu
    jpeg.extend(jpeg_segment(
        0xC0,
        &[0x08, 0x00, 0x10, 0x00, 0x10, 0x01, 0x01, 0x11, 0x00],
    )); // SOF0
    jpeg.extend(jpeg_segment(0xDA, &[0x01, 0x01, 0x00, 0x00, 0x3F, 0x00])); // SOS
    jpeg.extend_from_slice(&[0x11, 0xFF, 0x00, 0x22]); // flux entropique
    jpeg.extend_from_slice(&[0xFF, 0xD9]); // EOI

    let mut image = vec![0u8; 4096];
    let offset = image.len() as u64;
    image.extend_from_slice(&jpeg);
    image.extend_from_slice(&vec![0u8; 2048]);
    fs::write(&image_path, &image).expect("écriture de l'image disque");

    let config = CarveConfig {
        source: image_path,
        destination: output_dir.clone(),
        formats: vec![CarveFormat::Jpeg],
        block_size: 4096,
        ..Default::default()
    };

    let summary = carve(&config, &NullReporter).expect("analyse");
    assert_eq!(
        summary.files_found, 1,
        "une image à l'en-tête corrompu doit être conservée"
    );
    assert_eq!(
        summary.files_partial, 1,
        "elle doit être comptée comme partielle"
    );
    assert_eq!(
        summary.files_discarded, 0,
        "elle ne doit pas être écartée"
    );
    assert!(
        output_dir
            .join("Image")
            .join("partiels")
            .join(format!("f{offset:09}.jpg"))
            .exists(),
        "l'image « bizarre » doit être écrite dans Image/partiels"
    );
    assert!(
        !output_dir
            .join("Image")
            .join("jpg")
            .join(format!("f{offset:09}.jpg"))
            .exists(),
        "elle ne doit pas être placée dans le dossier Images habituel"
    );

    fs::remove_dir_all(&directory).ok();
}

/// Construit un PDF minimal mais structurellement valide (en-tête `%PDF-` et
/// marqueur de fin `%%EOF`).
fn sample_pdf() -> Vec<u8> {
    b"%PDF-1.4\n\
      1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n\
      2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n\
      3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]>>endobj\n\
      trailer<</Root 1 0 R>>\n%%EOF"
        .to_vec()
}

#[test]
fn recovers_pdfs_in_documents_folder() {
    let directory = workspace("pdf");
    let image_path = directory.join("image.dd");
    let output_dir = directory.join("recovered");

    let pdf = sample_pdf();
    let mut image = vec![0u8; 4096];
    let offset = image.len() as u64;
    image.extend_from_slice(&pdf);
    image.extend_from_slice(&vec![0u8; 2048]);
    fs::write(&image_path, &image).expect("écriture de l'image disque");

    let config = CarveConfig {
        source: image_path,
        destination: output_dir.clone(),
        formats: vec![CarveFormat::Pdf],
        block_size: 4096,
        ..Default::default()
    };

    let summary = carve(&config, &NullReporter).expect("analyse");
    assert_eq!(summary.files_found, 1, "un PDF attendu");
    assert_eq!(summary.files_verified, 1, "un PDF vérifié attendu");

    // Le PDF est rangé dans son dossier de type puis de format.
    let recovered =
        fs::read(output_dir.join("Documents").join("pdf").join(format!("f{offset:09}.pdf")))
            .expect("PDF récupéré");
    assert_eq!(recovered, pdf, "contenu PDF identique à l'original");

    fs::remove_dir_all(&directory).ok();
}

#[test]
fn removes_duplicate_pdfs() {
    let directory = workspace("pdf_dup");
    let image_path = directory.join("image.dd");
    let output_dir = directory.join("recovered");

    let pdf = sample_pdf();
    let mut image = vec![0u8; 4096];
    let first_offset = image.len() as u64;
    image.extend_from_slice(&pdf);
    image.extend_from_slice(&vec![0u8; 512]);
    let second_offset = image.len() as u64;
    image.extend_from_slice(&pdf); // copie strictement identique
    image.extend_from_slice(&vec![0u8; 512]);
    fs::write(&image_path, &image).expect("écriture de l'image disque");

    let config = CarveConfig {
        source: image_path,
        destination: output_dir.clone(),
        formats: vec![CarveFormat::Pdf],
        block_size: 4096,
        ..Default::default()
    };

    let summary = carve(&config, &NullReporter).expect("analyse");
    assert_eq!(summary.files_found, 1, "un seul PDF doit être conservé");
    assert_eq!(summary.duplicates_removed, 1, "un doublon doit être supprimé");

    let pdf_dir = output_dir.join("Documents").join("pdf");
    assert!(
        pdf_dir.join(format!("f{first_offset:09}.pdf")).exists(),
        "le premier PDF doit être conservé"
    );
    assert!(
        !pdf_dir.join(format!("f{second_offset:09}.pdf")).exists(),
        "le doublon ne doit pas être écrit sur le disque"
    );

    fs::remove_dir_all(&directory).ok();
}

#[test]
fn discards_pdf_without_end_marker() {
    let directory = workspace("pdf_incomplete");
    let image_path = directory.join("image.dd");
    let output_dir = directory.join("recovered");

    // En-tête PDF mais aucun marqueur de fin : le fichier est incomplet.
    let mut image = vec![0u8; 4096];
    image.extend_from_slice(b"%PDF-1.4 contenu tronque sans marqueur de fin");
    image.extend_from_slice(&vec![0u8; 2048]);
    fs::write(&image_path, &image).expect("écriture de l'image disque");

    let config = CarveConfig {
        source: image_path,
        destination: output_dir.clone(),
        formats: vec![CarveFormat::Pdf],
        block_size: 4096,
        ..Default::default()
    };

    let summary = carve(&config, &NullReporter).expect("analyse");
    assert_eq!(summary.files_found, 0, "un PDF incomplet ne doit pas être retenu");
    assert_eq!(
        summary.files_discarded, 1,
        "le PDF sans marqueur de fin doit être écarté"
    );
    assert!(
        !output_dir.join("Documents").exists(),
        "aucun dossier Documents ne doit être créé sans document valide"
    );

    fs::remove_dir_all(&directory).ok();
}

/// Construit une boîte ISO-BMFF : taille (32 bits) + type + contenu.
fn mp4_box(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&((8 + payload.len()) as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(payload);
    out
}

/// Construit un MP4 minimal mais structurellement valide : boîte `ftyp` puis
/// boîte `mdat` de taille explicite.
fn sample_mp4() -> Vec<u8> {
    let mut mp4 = mp4_box(b"ftyp", b"isom\x00\x00\x02\x00isomiso2");
    mp4.extend(mp4_box(b"mdat", &[0x11u8; 32]));
    mp4
}

/// Construit un AVI minimal mais structurellement valide : en-tête RIFF dont la
/// taille annonce exactement tout ce qui suit.
fn sample_avi() -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(b"AVI "); // type RIFF
    body.extend_from_slice(b"LIST");
    body.extend_from_slice(&16u32.to_le_bytes()); // taille de la liste
    body.extend_from_slice(b"hdrl");
    body.extend_from_slice(&[0u8; 8]); // contenu factice

    let mut avi = Vec::new();
    avi.extend_from_slice(b"RIFF");
    avi.extend_from_slice(&(body.len() as u32).to_le_bytes());
    avi.extend_from_slice(&body);
    avi
}

#[test]
fn recovers_mp4_and_avi_in_video_folders() {
    let directory = workspace("videos");
    let image_path = directory.join("image.dd");
    let output_dir = directory.join("recovered");

    let mp4 = sample_mp4();
    let avi = sample_avi();

    let mut image = vec![0u8; 4096];
    let mp4_offset = image.len() as u64;
    image.extend_from_slice(&mp4);
    image.extend_from_slice(&vec![0u8; 1024]);
    let avi_offset = image.len() as u64;
    image.extend_from_slice(&avi);
    image.extend_from_slice(&vec![0u8; 2048]);
    fs::write(&image_path, &image).expect("écriture de l'image disque");

    let config = CarveConfig {
        source: image_path,
        destination: output_dir.clone(),
        formats: vec![CarveFormat::Mp4, CarveFormat::Avi],
        block_size: 4096,
        ..Default::default()
    };

    let summary = carve(&config, &NullReporter).expect("analyse");
    assert_eq!(summary.files_found, 2, "deux vidéos attendues");
    assert_eq!(summary.files_verified, 2, "deux vidéos vérifiées attendues");

    // Chaque format de vidéo est rangé dans son propre sous-dossier.
    let recovered_mp4 =
        fs::read(output_dir.join("Videos").join("mp4").join(format!("f{mp4_offset:09}.mp4")))
            .expect("MP4 récupéré");
    let recovered_avi =
        fs::read(output_dir.join("Videos").join("avi").join(format!("f{avi_offset:09}.avi")))
            .expect("AVI récupéré");

    assert_eq!(recovered_mp4, mp4, "contenu MP4 identique à l'original");
    assert_eq!(recovered_avi, avi, "contenu AVI identique à l'original");

    fs::remove_dir_all(&directory).ok();
}

#[test]
fn removes_duplicate_videos() {
    let directory = workspace("video_dup");
    let image_path = directory.join("image.dd");
    let output_dir = directory.join("recovered");

    let avi = sample_avi();
    let mut image = vec![0u8; 4096];
    let first_offset = image.len() as u64;
    image.extend_from_slice(&avi);
    image.extend_from_slice(&vec![0u8; 512]);
    let second_offset = image.len() as u64;
    image.extend_from_slice(&avi); // copie strictement identique
    image.extend_from_slice(&vec![0u8; 512]);
    fs::write(&image_path, &image).expect("écriture de l'image disque");

    let config = CarveConfig {
        source: image_path,
        destination: output_dir.clone(),
        formats: vec![CarveFormat::Avi],
        block_size: 4096,
        ..Default::default()
    };

    let summary = carve(&config, &NullReporter).expect("analyse");
    assert_eq!(summary.files_found, 1, "une seule vidéo doit être conservée");
    assert_eq!(summary.duplicates_removed, 1, "un doublon doit être supprimé");

    let videos = output_dir.join("Videos").join("avi");
    assert!(
        videos.join(format!("f{first_offset:09}.avi")).exists(),
        "la première vidéo doit être conservée"
    );
    assert!(
        !videos.join(format!("f{second_offset:09}.avi")).exists(),
        "le doublon ne doit pas être écrit sur le disque"
    );

    fs::remove_dir_all(&directory).ok();
}

#[test]
fn discards_truncated_avi() {
    let directory = workspace("avi_truncated");
    let image_path = directory.join("image.dd");
    let output_dir = directory.join("recovered");

    // En-tête RIFF annonçant une taille supérieure au contenu réellement
    // présent : la vidéo est incomplète et ne doit pas être conservée.
    let mut avi = sample_avi();
    let claimed = (avi.len() + 500) as u32;
    avi[4..8].copy_from_slice(&claimed.to_le_bytes());

    let mut image = vec![0u8; 512];
    image.extend_from_slice(&avi);
    fs::write(&image_path, &image).expect("écriture de l'image disque");

    let config = CarveConfig {
        source: image_path,
        destination: output_dir.clone(),
        formats: vec![CarveFormat::Avi],
        block_size: 4096,
        ..Default::default()
    };

    let summary = carve(&config, &NullReporter).expect("analyse");
    assert_eq!(summary.files_found, 0, "une vidéo tronquée ne doit pas être retenue");
    assert_eq!(summary.files_discarded, 1, "l'AVI incomplet doit être écarté");
    assert!(
        !output_dir.join("Videos").exists(),
        "aucun dossier Vidéos ne doit être créé sans vidéo valide"
    );

    fs::remove_dir_all(&directory).ok();
}
