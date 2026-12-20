//! Analyse de la qualité des photos récupérées.
//!
//! L'outil étant destiné à des débutants, seules les photos réellement
//! exploitables doivent être conservées. Ce module écarte les fichiers
//! inutilisables :
//!
//! - images **quasi blanches** (surexposées ou vides) ;
//! - **voiles uniformes** gris/blancs sans aucun détail ;
//! - **miniatures** (dimensions trop réduites pour être utiles) ;
//! - images **sans couleur** (chrominance neutre) : mises de côté à part.
//!
//! Aucun décodeur JPEG n'étant disponible hors ligne, ce module embarque un
//! décodeur **baseline** minimal : il lit les tables de quantification et de
//! Huffman, puis décode les coefficients de luminance (`Y`) et de chrominance
//! (`Cb`/`Cr`). Il en déduit des statistiques de contraste (moyenne, écart-type,
//! énergie des détails) et une mesure de **présence de couleur**. Le verdict
//! repose donc sur les données réellement décodées, et non sur les seuls octets
//! d'en-tête ou la taille du fichier, qui ne sont pas fiables à 100 %.
//!
//! Principe de prudence : dès qu'une image ne peut pas être analysée de façon
//! fiable (mode progressif, tables absentes, flux non décodable…), elle est
//! considérée comme **exploitable** et n'est jamais rejetée à tort.

use crate::jpeg::JpegScanner;

/// Dimensions en dessous desquelles une image est considérée comme une
/// miniature (le plus grand côté, en pixels).
const THUMBNAIL_LONG_SIDE: usize = 128;

/// Luminance moyenne au-delà de laquelle une image est étudiée comme quasi blanche.
const BLANK_MEAN: f32 = 240.0;
/// Écart-type en dessous duquel une image claire est jugée quasi blanche.
const BLANK_STD: f32 = 24.0;
/// Écart-type en dessous duquel une image est jugée uniforme (voile sans détail).
const FLAT_STD: f32 = 8.0;
/// Énergie des détails en dessous de laquelle un voile est jugé sans texture.
const FLAT_AC_RMS: f32 = 8.0;

/// Écart-type minimal de chrominance au-delà duquel une image porte des couleurs.
const COLOR_STD_THRESHOLD: f32 = 6.0;
/// Énergie minimale des détails de chrominance (variations colorées).
const COLOR_AC_RMS_THRESHOLD: f32 = 4.0;
/// Décalage moyen minimal par rapport au neutre (128) pour une chrominance colorée.
const COLOR_OFFSET_THRESHOLD: f32 = 6.0;

/// Verdict de qualité d'une photo.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PhotoQuality {
    /// Photo exploitable : détails suffisants.
    Good,
    /// Image quasi blanche : surexposée ou vide.
    NearBlank,
    /// Voile uniforme sans détail.
    Flat,
    /// Miniature : dimensions trop réduites.
    Thumbnail,
}

/// Résultat de l'analyse qualité d'une photo.
pub struct PhotoAssessment {
    /// Verdict de qualité.
    pub quality: PhotoQuality,
    /// Vrai si l'image décodée porte réellement des couleurs.
    pub has_color: bool,
}

impl PhotoAssessment {
    /// Analyse non concluante : l'image est conservée telle quelle, comme une
    /// photo couleur (on ne met jamais de côté une image par erreur).
    fn keep() -> Self {
        Self {
            quality: PhotoQuality::Good,
            has_color: true,
        }
    }
}

/// Analyse une photo JPEG et en déduit un verdict de qualité et de couleur.
///
/// Ne rejette jamais une image qui n'a pas pu être analysée de façon fiable.
pub fn assess_jpeg(data: &[u8]) -> PhotoAssessment {
    match decode_photo(data) {
        Some(decoded) => PhotoAssessment {
            quality: classify(
                decoded.width,
                decoded.height,
                decoded.mean,
                decoded.std_dev,
                decoded.detail_rms,
            ),
            has_color: decoded.has_color,
        },
        None => PhotoAssessment::keep(),
    }
}

/// Classe une image à partir de ses statistiques de luminance.
fn classify(width: usize, height: usize, mean: f32, std_dev: f32, detail_rms: f32) -> PhotoQuality {
    if width.max(height) < THUMBNAIL_LONG_SIDE {
        return PhotoQuality::Thumbnail;
    }
    if mean >= BLANK_MEAN && std_dev < BLANK_STD {
        return PhotoQuality::NearBlank;
    }
    if std_dev < FLAT_STD && detail_rms < FLAT_AC_RMS {
        return PhotoQuality::Flat;
    }
    PhotoQuality::Good
}

/// Statistiques extraites d'une image JPEG décodée (luminance + couleur).
struct DecodedPhoto {
    width: usize,
    height: usize,
    mean: f32,
    std_dev: f32,
    detail_rms: f32,
    has_color: bool,
}

/// Composante d'une image JPEG.
struct Component {
    id: u8,
    h: u8,
    v: u8,
    tq: u8,
}

/// Composante telle que décrite dans l'en-tête de scan.
struct ScanComponent {
    index: usize,
    dc: usize,
    ac: usize,
}

/// Table de Huffman canonique.
struct HuffTable {
    symbols: Vec<u8>,
    mincode: [i32; 17],
    maxcode: [i32; 17],
    valptr: [i32; 17],
}

impl HuffTable {
    fn new(counts: [u8; 17], symbols: Vec<u8>) -> Option<Self> {
        let mut mincode = [-1i32; 17];
        let mut maxcode = [-1i32; 17];
        let mut valptr = [-1i32; 17];
        let mut code = 0i32;
        let mut index = 0i32;
        for length in 1..=16 {
            let count = counts[length] as i32;
            if count > 0 {
                valptr[length] = index;
                mincode[length] = code;
                code += count;
                maxcode[length] = code - 1;
                index += count;
            }
            code <<= 1;
        }
        if index as usize != symbols.len() {
            return None;
        }
        Some(Self {
            symbols,
            mincode,
            maxcode,
            valptr,
        })
    }
}

/// Lecteur de bits du flux entropique (gère l'octet d'échappement `FF 00`).
struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    buf: u8,
    bits: u32,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            buf: 0,
            bits: 0,
        }
    }

    fn read_bit(&mut self) -> Option<u32> {
        if self.bits == 0 {
            self.buf = self.next_byte()?;
            self.bits = 8;
        }
        self.bits -= 1;
        Some(((self.buf >> self.bits) & 1) as u32)
    }

    fn read_bits(&mut self, count: u32) -> Option<u32> {
        let mut value = 0u32;
        for _ in 0..count {
            value = (value << 1) | self.read_bit()?;
        }
        Some(value)
    }

    fn next_byte(&mut self) -> Option<u8> {
        let byte = *self.data.get(self.pos)?;
        self.pos += 1;
        if byte == 0xFF {
            let next = *self.data.get(self.pos)?;
            if next == 0x00 {
                self.pos += 1;
                return Some(0xFF);
            }
            // Marqueur (fin de flux ou redémarrage) : le flux est interrompu.
            self.pos -= 1;
            return None;
        }
        Some(byte)
    }
}

/// Décode un symbole de Huffman.
fn decode_huff(reader: &mut BitReader<'_>, table: &HuffTable) -> Option<u8> {
    let mut code = reader.read_bit()? as i32;
    let mut length = 1usize;
    while length <= 16 && (table.maxcode[length] < 0 || code > table.maxcode[length]) {
        code = (code << 1) | reader.read_bit()? as i32;
        length += 1;
    }
    if length > 16 || table.valptr[length] < 0 {
        return None;
    }
    let index = table.valptr[length] + (code - table.mincode[length]);
    if index < 0 || index as usize >= table.symbols.len() {
        return None;
    }
    Some(table.symbols[index as usize])
}

/// Décode une valeur différentielle signée sur `size` bits (annexe F.12).
fn receive_extend(reader: &mut BitReader<'_>, size: u32) -> Option<i32> {
    if size == 0 {
        return Some(0);
    }
    let value = reader.read_bits(size)? as i32;
    if value < (1 << (size - 1)) {
        Some(value - (1 << size) + 1)
    } else {
        Some(value)
    }
}

/// Décode un bloc DCT : renvoie (coefficient DC déquantifié, énergie AC déquantifiée).
fn decode_block(
    reader: &mut BitReader<'_>,
    dc_table: &HuffTable,
    ac_table: &HuffTable,
    quant: &[u16; 64],
    predictor: &mut i32,
) -> Option<(i32, f64)> {
    let size = decode_huff(reader, dc_table)? as u32;
    if size > 15 {
        return None;
    }
    let diff = receive_extend(reader, size)?;
    *predictor += diff;
    let dc = (*predictor) * quant[0] as i32;

    let mut ac_energy = 0f64;
    let mut k = 1usize;
    while k < 64 {
        let rs = decode_huff(reader, ac_table)?;
        let run = (rs >> 4) as usize;
        let size = (rs & 0x0F) as u32;
        if size == 0 {
            if run == 15 {
                k += 16; // ZRL : 16 zéros
                continue;
            }
            break; // EOB
        }
        k += run;
        if k >= 64 {
            return None;
        }
        let value = receive_extend(reader, size)?;
        let coefficient = (value * quant[k] as i32) as f64;
        ac_energy += coefficient * coefficient;
        k += 1;
    }
    Some((dc, ac_energy))
}

/// Analyse structurelle et décodage (luminance + chrominance) d'un JPEG baseline.
fn decode_photo(data: &[u8]) -> Option<DecodedPhoto> {
    // La fin réelle du fichier doit être un EOI (déjà garanti par l'intégrité).
    let mut scanner = JpegScanner::new();
    if scanner.scan(data)? != data.len() {
        return None;
    }
    if !scanner.saw_sof() || !scanner.saw_sos() {
        return None;
    }
    if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 {
        return None;
    }

    let mut quant = [[0u16; 64]; 4];
    let mut quant_set = [false; 4];
    let mut dc_tables: [Option<HuffTable>; 4] = [None, None, None, None];
    let mut ac_tables: [Option<HuffTable>; 4] = [None, None, None, None];
    let mut width = 0usize;
    let mut height = 0usize;
    let mut components: Vec<Component> = Vec::new();
    let mut scan: Vec<ScanComponent> = Vec::new();
    let mut entropy_start: Option<usize> = None;

    let mut pos = 2usize;
    while pos + 1 < data.len() {
        if data[pos] != 0xFF {
            return None;
        }
        let mut marker_index = pos + 1;
        while marker_index < data.len() && data[marker_index] == 0xFF {
            marker_index += 1;
        }
        if marker_index >= data.len() {
            return None;
        }
        let marker = data[marker_index];
        pos = marker_index + 1;

        match marker {
            // Marqueurs autonomes (TEM, RSTn) : sans longueur.
            0x01 | 0xD0..=0xD7 => {}
            // SOI : ignoré (déjà vérifié).
            0xD8 => {}
            // EOI : fin du fichier.
            0xD9 => break,
            // Début de flux : le flux entropique suit immédiatement l'en-tête.
            0xDA => {
                let length = read_length(data, pos)?;
                if pos + length > data.len() {
                    return None;
                }
                let segment = &data[pos + 2..pos + length];
                if segment.is_empty() {
                    return None;
                }
                let count = segment[0] as usize;
                if count == 0 || segment.len() < 1 + count * 2 + 3 {
                    return None;
                }
                for i in 0..count {
                    let id = segment[1 + i * 2];
                    let tables = segment[2 + i * 2];
                    let dc = (tables >> 4) as usize;
                    let ac = (tables & 0x0F) as usize;
                    if dc >= 4 || ac >= 4 {
                        return None;
                    }
                    let index = components.iter().position(|c| c.id == id)?;
                    scan.push(ScanComponent { index, dc, ac });
                }
                let ss = segment[1 + count * 2];
                let se = segment[2 + count * 2];
                let ahal = segment[3 + count * 2];
                // Baseline uniquement : Ss = 0, Se = 63, Ah = Al = 0.
                if ss != 0 || se != 63 || ahal != 0 {
                    return None;
                }
                entropy_start = Some(pos + length);
                break;
            }
            // Table de quantification.
            0xDB => {
                let length = read_length(data, pos)?;
                if pos + length > data.len() {
                    return None;
                }
                let mut q = pos + 2;
                let end = pos + length;
                while q < end {
                    let pq_tq = data[q];
                    q += 1;
                    let precision = pq_tq >> 4;
                    let tq = (pq_tq & 0x0F) as usize;
                    if tq >= 4 {
                        return None;
                    }
                    let mut table = [0u16; 64];
                    if precision == 0 {
                        if q + 64 > end {
                            return None;
                        }
                        for (k, value) in table.iter_mut().enumerate() {
                            *value = data[q + k] as u16;
                        }
                        q += 64;
                    } else {
                        if q + 128 > end {
                            return None;
                        }
                        for (k, value) in table.iter_mut().enumerate() {
                            *value = u16::from_be_bytes([data[q + k * 2], data[q + k * 2 + 1]]);
                        }
                        q += 128;
                    }
                    if table.contains(&0) {
                        return None; // pas de quantification invalide
                    }
                    quant[tq] = table;
                    quant_set[tq] = true;
                }
                pos = end;
            }
            // Table de Huffman.
            0xC4 => {
                let length = read_length(data, pos)?;
                if pos + length > data.len() {
                    return None;
                }
                let mut q = pos + 2;
                let end = pos + length;
                while q < end {
                    let tc_th = data[q];
                    q += 1;
                    let class = tc_th >> 4;
                    let id = (tc_th & 0x0F) as usize;
                    if id >= 4 || q + 16 > end {
                        return None;
                    }
                    let mut counts = [0u8; 17];
                    let mut total = 0usize;
                    for length in 1..=16 {
                        counts[length] = data[q];
                        total += counts[length] as usize;
                        q += 1;
                    }
                    if q + total > end {
                        return None;
                    }
                    let symbols = data[q..q + total].to_vec();
                    q += total;
                    let table = HuffTable::new(counts, symbols)?;
                    if class == 0 {
                        dc_tables[id] = Some(table);
                    } else {
                        ac_tables[id] = Some(table);
                    }
                }
                pos = end;
            }
            // SOF0 / SOF1 : séquentiel (baseline / étendu), décodable ici.
            0xC0 | 0xC1 => {
                let length = read_length(data, pos)?;
                if pos + length > data.len() {
                    return None;
                }
                let segment = &data[pos + 2..pos + length];
                if segment.len() < 6 || segment[0] != 8 {
                    return None;
                }
                height = u16::from_be_bytes([segment[1], segment[2]]) as usize;
                width = u16::from_be_bytes([segment[3], segment[4]]) as usize;
                let count = segment[5] as usize;
                if count == 0 || segment.len() < 6 + count * 3 {
                    return None;
                }
                components.clear();
                for i in 0..count {
                    let hv = segment[7 + i * 3];
                    components.push(Component {
                        id: segment[6 + i * 3],
                        h: hv >> 4,
                        v: hv & 0x0F,
                        tq: segment[8 + i * 3],
                    });
                }
                pos = pos + length;
            }
            // SOF progressif / sans pertes / arithmétique : non décodable ici.
            0xC2 | 0xC3 | 0xC5 | 0xC6 | 0xC7 | 0xC9 | 0xCA | 0xCB | 0xCD | 0xCE | 0xCF => {
                return None
            }
            // Tout autre marqueur porte une longueur : on le saute.
            _ => {
                let length = read_length(data, pos)?;
                if pos + length > data.len() {
                    return None;
                }
                pos += length;
            }
        }
    }

    let entropy_start = entropy_start?;
    if width == 0 || height == 0 || components.is_empty() || scan.is_empty() {
        return None;
    }
    if entropy_start + 2 > data.len() {
        return None;
    }
    // Le fichier se termine exactement par l'EOI : le flux entropique s'arrête
    // juste avant (les deux derniers octets).
    let entropy = &data[entropy_start..data.len() - 2];

    // Composante de luminance : celle de plus grande surface (H × V).
    let luma = components
        .iter()
        .enumerate()
        .max_by_key(|(_, c)| c.h as u32 * c.v as u32)
        .map(|(index, _)| index)?;
    let hmax = components.iter().map(|c| c.h).max()? as usize;
    let vmax = components.iter().map(|c| c.v).max()? as usize;
    if hmax == 0 || vmax == 0 {
        return None;
    }
    let mcu_w = 8 * hmax;
    let mcu_h = 8 * vmax;
    let mcus_x = (width + mcu_w - 1) / mcu_w;
    let mcus_y = (height + mcu_h - 1) / mcu_h;

    let mut reader = BitReader::new(entropy);
    let mut predictors = vec![0i32; components.len()];
    let mut block_means: Vec<f32> = Vec::new();
    let mut ac_energy_total = 0f64;
    let mut ac_blocks = 0u64;
    // Niveaux de chrominance décodés : servent à mesurer la présence de couleur.
    let mut chroma_levels: Vec<f32> = Vec::new();
    let mut chroma_ac_energy = 0f64;

    for _my in 0..mcus_y {
        for _mx in 0..mcus_x {
            for sc in &scan {
                let component = &components[sc.index];
                if !quant_set[component.tq as usize] {
                    return None;
                }
                let dc_table = dc_tables[sc.dc].as_ref()?;
                let ac_table = ac_tables[sc.ac].as_ref()?;
                let quant_table = &quant[component.tq as usize];
                for _by in 0..component.v as usize {
                    for _bx in 0..component.h as usize {
                        let (dc, energy) = decode_block(
                            &mut reader,
                            dc_table,
                            ac_table,
                            quant_table,
                            &mut predictors[sc.index],
                        )?;
                        // Niveau moyen du bloc (valeur DC) ; 128 est le neutre.
                        let level = dc as f32 / 8.0 + 128.0;
                        if sc.index == luma {
                            block_means.push(level);
                            ac_energy_total += energy;
                            ac_blocks += 1;
                        } else {
                            chroma_levels.push(level);
                            chroma_ac_energy += energy;
                        }
                    }
                }
            }
        }
    }

    if block_means.is_empty() {
        return None;
    }
    let count = block_means.len() as f64;
    let mean = block_means.iter().map(|m| *m as f64).sum::<f64>() / count;
    let variance = block_means
        .iter()
        .map(|m| {
            let delta = *m as f64 - mean;
            delta * delta
        })
        .sum::<f64>()
        / count;
    let detail_rms = if ac_blocks > 0 {
        (ac_energy_total / (ac_blocks as f64 * 63.0)).sqrt() as f32
    } else {
        0.0
    };

    // Présence de couleur : mesurée sur les blocs de chrominance réellement
    // décodés. Une image neutre (noir et blanc) a une chrominance plate et
    // centrée sur la valeur neutre 128 ; une photo couleur s'en écarte, varie
    // d'un bloc à l'autre ou porte des détails colorés.
    let has_color = if chroma_levels.is_empty() {
        false
    } else {
        let chroma_count = chroma_levels.len() as f64;
        let chroma_mean = chroma_levels.iter().map(|l| *l as f64).sum::<f64>() / chroma_count;
        let chroma_variance = chroma_levels
            .iter()
            .map(|l| {
                let delta = *l as f64 - chroma_mean;
                delta * delta
            })
            .sum::<f64>()
            / chroma_count;
        let color_std = chroma_variance.sqrt() as f32;
        let color_offset = (chroma_mean - 128.0).abs() as f32;
        let color_ac_rms = (chroma_ac_energy / (chroma_count * 63.0)).sqrt() as f32;
        color_std >= COLOR_STD_THRESHOLD
            || color_offset >= COLOR_OFFSET_THRESHOLD
            || color_ac_rms >= COLOR_AC_RMS_THRESHOLD
    };

    Some(DecodedPhoto {
        width,
        height,
        mean: mean as f32,
        std_dev: variance.sqrt() as f32,
        detail_rms,
        has_color,
    })
}

/// Lit une longueur de segment sur deux octets.
fn read_length(data: &[u8], pos: usize) -> Option<usize> {
    if pos + 2 > data.len() {
        return None;
    }
    let length = u16::from_be_bytes([data[pos], data[pos + 1]]) as usize;
    if length < 2 {
        return None;
    }
    Some(length)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Écriture de bits MSB d'abord.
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
            // Comme un vrai encodeur JPEG : un octet 0xFF est suivi d'un octet
            // d'échappement 0x00 dans le flux entropique.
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

    /// Construit un segment JPEG (marqueur + longueur + contenu).
    fn segment(marker: u8, payload: &[u8]) -> Vec<u8> {
        let mut bytes = vec![0xFF, marker];
        bytes.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
        bytes.extend_from_slice(payload);
        bytes
    }

    /// Construit un JPEG baseline en niveaux de gris, uniforme.
    ///
    /// `dc_symbol` est le symbole Huffman du DC ; `dc_bits`/`dc_len` codent la
    /// valeur différentielle sur `dc_len` bits. Chaque bloc vaut exactement le
    /// même niveau, ce qui donne une image parfaitement uniforme.
    fn uniform_gray_jpeg(width: u16, height: u16, dc_symbol: u8, dc_value: u32, dc_len: u32) -> Vec<u8> {
        let mut jpeg = vec![0xFF, 0xD8]; // SOI

        // Table de quantification : toutes les valeurs à 1 (valide).
        let mut dqt = vec![0x00u8];
        dqt.extend_from_slice(&[1u8; 64]);
        jpeg.extend(segment(0xDB, &dqt));

        // Table de Huffman DC (classe 0, id 0) : deux codes de 1 bit.
        // « 0 » correspond à une différence nulle (taille 0), « 1 » à la
        // catégorie `dc_symbol`. Le premier bloc porte la valeur absolue, les
        // suivants une différence nulle : l'image reste uniforme.
        let mut dht_dc = vec![0x00u8];
        let mut dc_counts = [0u8; 16];
        dc_counts[0] = 2;
        dht_dc.extend_from_slice(&dc_counts);
        dht_dc.push(0x00);
        dht_dc.push(dc_symbol);
        jpeg.extend(segment(0xC4, &dht_dc));

        // Table de Huffman AC (classe 1, id 0) : un unique code de 1 bit (EOB).
        let mut dht_ac = vec![0x10u8];
        let mut ac_counts = [0u8; 16];
        ac_counts[0] = 1;
        dht_ac.extend_from_slice(&ac_counts);
        dht_ac.push(0x00);
        jpeg.extend(segment(0xC4, &dht_ac));

        // SOF0 : 1 composante, échantillonnage 1×1, table de quant 0.
        let mut sof = vec![0x08];
        sof.extend_from_slice(&height.to_be_bytes());
        sof.extend_from_slice(&width.to_be_bytes());
        sof.push(1); // nombre de composantes
        sof.extend_from_slice(&[0x01, 0x11, 0x00]);
        jpeg.extend(segment(0xC0, &sof));

        // SOS : 1 composante, tables DC 0 / AC 0, Ss=0, Se=63, Ah=Al=0.
        jpeg.extend(segment(0xDA, &[0x01, 0x01, 0x00, 0x00, 0x3F, 0x00]));

        // Flux entropique : un bloc par MCU (8×8).
        let mcus = ((width as usize + 7) / 8) * ((height as usize + 7) / 8);
        let mut writer = BitWriter::default();
        for block in 0..mcus {
            if block == 0 && dc_len > 0 {
                writer.bit(true); // code DC (catégorie `dc_symbol`)
                writer.bits(dc_value, dc_len);
            } else {
                writer.bit(false); // différence nulle (taille 0)
            }
            writer.bit(false); // code AC = EOB (1 bit)
        }
        jpeg.extend_from_slice(&writer.into_bytes());

        jpeg.extend_from_slice(&[0xFF, 0xD9]); // EOI
        jpeg
    }

    #[test]
    fn detects_uniform_mid_gray_as_flat() {
        // DC = 0 → luminance 128, uniforme : voile sans détail.
        let jpeg = uniform_gray_jpeg(256, 256, 0x00, 0, 0);
        let assessment = assess_jpeg(&jpeg);
        assert_eq!(assessment.quality, PhotoQuality::Flat);
        assert!(!assessment.has_color, "une seule composante : aucune couleur");
    }

    #[test]
    fn detects_near_white_as_blank() {
        // DC = 1016 → luminance 255, uniforme : image quasi blanche.
        let jpeg = uniform_gray_jpeg(256, 256, 0x0A, 1016, 10);
        let assessment = assess_jpeg(&jpeg);
        assert_eq!(assessment.quality, PhotoQuality::NearBlank);
    }

    #[test]
    fn small_image_is_a_thumbnail() {
        let jpeg = uniform_gray_jpeg(64, 64, 0x00, 0, 0);
        let assessment = assess_jpeg(&jpeg);
        assert_eq!(assessment.quality, PhotoQuality::Thumbnail);
    }

    #[test]
    fn undecodable_image_is_kept() {
        // JPEG structurellement valide mais table de quantification nulle :
        // l'analyse doit rester prudente et conserver l'image.
        let mut jpeg = vec![0xFF, 0xD8];
        jpeg.extend(segment(0xDB, &[0x00; 65]));
        jpeg.extend(segment(0xC0, &[0x08, 0x00, 0x10, 0x00, 0x10, 0x01, 0x01, 0x11, 0x00]));
        jpeg.extend(segment(0xDA, &[0x01, 0x01, 0x00, 0x00, 0x3F, 0x00]));
        jpeg.extend_from_slice(&[0x00, 0x00]);
        jpeg.extend_from_slice(&[0xFF, 0xD9]);

        let assessment = assess_jpeg(&jpeg);
        assert_eq!(assessment.quality, PhotoQuality::Good);
        assert!(
            assessment.has_color,
            "analyse non concluante : conservée comme photo couleur"
        );
    }

    #[test]
    fn classifier_recognises_good_photo() {
        assert_eq!(classify(1200, 800, 128.0, 42.0, 60.0), PhotoQuality::Good);
        assert_eq!(classify(1200, 800, 250.0, 3.0, 1.0), PhotoQuality::NearBlank);
        assert_eq!(classify(1200, 800, 130.0, 2.0, 1.0), PhotoQuality::Flat);
        assert_eq!(classify(64, 48, 128.0, 42.0, 60.0), PhotoQuality::Thumbnail);
        assert_eq!(classify(1200, 800, 128.0, 3.0, 60.0), PhotoQuality::Good);
    }
}
