//! Lecture minimale des flux audio **MP3** (MPEG-1/2/2.5 Audio Layer III),
//! utilisée pour la récupération par carving.
//!
//! Contrairement aux formats à marqueur de fin (JPEG, PNG, PDF), un flux MP3
//! n'annonce pas sa fin : c'est une suite de « trames » dont chacune commence
//! par un en-tête de quatre octets qui indique sa taille. Le moteur délimite
//! donc le fichier en marchant de trame en trame, jusqu'à la première trame
//! invalide. Un tag **ID3v2** facultatif peut précéder les trames, et un tag
//! **ID3v1** de 128 octets peut les clore.

/// Longueur de l'en-tête d'une trame MP3 (octets).
pub const FRAME_HEADER_LEN: usize = 4;

/// Longueur d'un tag ID3v1 final (octets).
pub const ID3V1_LEN: usize = 128;

/// Longueur de l'en-tête d'un tag ID3v2 (octets).
pub const ID3V2_HEADER_LEN: usize = 10;

/// Nombre minimal de trames consécutives valides pour reconnaître un flux MP3.
///
/// Une trame isolée (environ 26 ms) relevant d'une simple coïncidence de
/// données, au moins deux trames valides d'affilée sont exigées.
pub const MIN_FRAMES: usize = 2;

/// Résultat de la lecture d'un en-tête de trame MP3.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FrameParse {
    /// Trame valide : longueur totale en octets (en-tête compris).
    Valid(usize),
    /// En-tête incomplet dans le tampon analysé : lire davantage.
    NeedMore,
    /// En-tête présent mais invalide : ce n'est pas une trame MP3.
    Invalid,
}

/// Débits binaires (kbit/s) indexés par le champ « bitrate index », par version
/// et par couche. L'indice 15 (valeur « mauvais ») est laissé à zéro et rejeté
/// par [`parse_frame_header`].
const BITRATES_V1_L1: [u32; 16] = [
    0, 32, 64, 96, 128, 160, 192, 224, 256, 288, 320, 352, 384, 416, 448, 0,
];
const BITRATES_V1_L2: [u32; 16] = [
    0, 32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384, 0,
];
const BITRATES_V1_L3: [u32; 16] = [
    0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 0,
];
const BITRATES_V2_L1: [u32; 16] = [
    0, 32, 48, 56, 64, 80, 96, 112, 128, 144, 160, 176, 192, 224, 256, 0,
];
const BITRATES_V2_L23: [u32; 16] = [
    0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160, 0,
];

/// Fréquences d'échantillonnage (Hz) indexées par le champ « sample rate
/// index », par version MPEG.
const SAMPLE_RATES_V1: [u32; 3] = [44100, 48000, 32000];
const SAMPLE_RATES_V2: [u32; 3] = [22050, 24000, 16000];
const SAMPLE_RATES_V25: [u32; 3] = [11025, 12000, 8000];

/// Lit l'en-tête de trame MP3 situé au début de `buf`.
///
/// L'en-tête occupe quatre octets : onze bits de synchronisation, la version
/// MPEG, la couche, un indicateur de protection, puis l'indice de débit
/// binaire, l'indice de fréquence d'échantillonnage et le bit de bourrage. La
/// longueur de la trame se déduit de ces champs.
pub fn parse_frame_header(buf: &[u8]) -> FrameParse {
    if buf.len() < FRAME_HEADER_LEN {
        return FrameParse::NeedMore;
    }
    // Onze bits de synchronisation.
    if buf[0] != 0xFF || buf[1] & 0xE0 != 0xE0 {
        return FrameParse::Invalid;
    }
    let version = (buf[1] >> 3) & 0x03; // 00 = 2.5, 01 = réservé, 10 = 2, 11 = 1
    let layer = (buf[1] >> 1) & 0x03; // 00 = réservé, 01 = III, 10 = II, 11 = I
    if version == 0x01 || layer == 0x00 {
        return FrameParse::Invalid;
    }

    let bitrate_index = (buf[2] >> 4) & 0x0F;
    let sample_index = (buf[2] >> 2) & 0x03;
    // Indice de débit « mauvais » (0xF), débit « libre » (0x0, taille inconnue)
    // et indice de fréquence « réservé » (0x3) sont rejetés.
    if bitrate_index == 0x0F || bitrate_index == 0x00 || sample_index == 0x03 {
        return FrameParse::Invalid;
    }
    let padding = ((buf[2] >> 1) & 0x01) as u32;

    let mpeg1 = version == 0x03;
    let bitrate_kbps = match (mpeg1, layer) {
        (true, 0b11) => BITRATES_V1_L1[bitrate_index as usize],
        (true, 0b10) => BITRATES_V1_L2[bitrate_index as usize],
        (true, _) => BITRATES_V1_L3[bitrate_index as usize],
        (false, 0b11) => BITRATES_V2_L1[bitrate_index as usize],
        (false, _) => BITRATES_V2_L23[bitrate_index as usize],
    };
    let sample_rate = match version {
        0b11 => SAMPLE_RATES_V1[sample_index as usize],
        0b10 => SAMPLE_RATES_V2[sample_index as usize],
        _ => SAMPLE_RATES_V25[sample_index as usize],
    };
    let bitrate = bitrate_kbps * 1000;

    let frame_len = if layer == 0b11 {
        // Couche I : 384 échantillons, la bourre se compte en unités de 4 octets.
        ((12 * bitrate / sample_rate + padding) * 4) as usize
    } else {
        // Couches II et III : 144 échantillons (72 pour la couche III MPEG-2/2.5).
        let coefficient = if layer == 0b01 && !mpeg1 { 72 } else { 144 };
        (coefficient * bitrate / sample_rate + padding) as usize
    };
    if frame_len < FRAME_HEADER_LEN {
        return FrameParse::Invalid;
    }
    FrameParse::Valid(frame_len)
}

/// Longueur totale d'un tag ID3v2 à partir de son en-tête (10 octets),
/// en-tête et éventuel pied de page compris.
///
/// Retourne `None` si l'en-tête est incomplet ou ne décrit pas un tag ID3v2
/// valide (version interdite, taille « synchsafe » incohérente).
pub fn id3v2_total_len(header: &[u8]) -> Option<usize> {
    if header.len() < ID3V2_HEADER_LEN || &header[..3] != b"ID3" {
        return None;
    }
    // Version majeure et révision : la valeur 0xFF est interdite.
    if header[3] == 0xFF || header[4] == 0xFF {
        return None;
    }
    // Taille « synchsafe » : quatre octets de sept bits (bit de poids fort nul).
    if (header[6] | header[7] | header[8] | header[9]) > 0x7F {
        return None;
    }
    let size = ((header[6] as usize) << 21)
        | ((header[7] as usize) << 14)
        | ((header[8] as usize) << 7)
        | (header[9] as usize);
    // Pied de page optionnel (indicateur 0x10).
    let footer = if header[5] & 0x10 != 0 {
        ID3V2_HEADER_LEN
    } else {
        0
    };
    Some(ID3V2_HEADER_LEN + size + footer)
}

/// Vrai si `data` forme un flux MP3 cohérent : un éventuel tag ID3v2 en tête,
/// puis une suite de trames valides couvrant tout le contenu, et un éventuel
/// tag ID3v1 en queue.
///
/// Au moins [`MIN_FRAMES`] trames sont exigées : une unique trame valide relève
/// de la coïncidence de données et ne constitue pas un fichier exploitable.
pub fn is_complete_stream(data: &[u8]) -> bool {
    let mut pos = 0usize;

    // Tag ID3v2 facultatif en tête.
    if data.starts_with(b"ID3") {
        match id3v2_total_len(data) {
            Some(total) if total <= data.len() => pos = total,
            _ => return false,
        }
    }

    let mut frames = 0usize;
    while pos < data.len() {
        // Tag ID3v1 final (« TAG », 128 octets) clôturant le flux.
        if data.len() - pos == ID3V1_LEN && &data[pos..pos + 3] == b"TAG" {
            return frames >= MIN_FRAMES;
        }
        match parse_frame_header(&data[pos..]) {
            FrameParse::Valid(len) => {
                if pos + len > data.len() {
                    return false; // trame tronquée
                }
                pos += len;
                frames += 1;
            }
            _ => return false,
        }
    }
    frames >= MIN_FRAMES
}

/// Empreintes des trames d'un flux MP3 : un condensat 64 bits par trame, dans
/// l'ordre du flux.
///
/// Un éventuel tag ID3v2 en tête est sauté et un éventuel tag ID3v1 final est
/// ignoré. Deux flux dont l'un n'est qu'une portion contiguë de l'autre
/// produisent des suites d'empreintes qui se recouvrent exactement à un décalage
/// près : c'est ce qui permet de repérer un fragment d'un fichier déjà récupéré.
///
/// Retourne `None` si `data` n'est pas un flux MP3 valide (au moins
/// [`MIN_FRAMES`] trames).
pub fn frame_fingerprints(data: &[u8]) -> Option<Vec<u64>> {
    let mut pos = 0usize;
    if data.starts_with(b"ID3") {
        match id3v2_total_len(data) {
            Some(total) if total <= data.len() => pos = total,
            _ => return None,
        }
    }

    let mut out = Vec::new();
    while pos < data.len() {
        // Tag ID3v1 final (« TAG », 128 octets) : il clôt le flux.
        if data.len() - pos == ID3V1_LEN && &data[pos..pos + 3] == b"TAG" {
            break;
        }
        match parse_frame_header(&data[pos..]) {
            FrameParse::Valid(len) => {
                if pos + len > data.len() {
                    return None; // trame tronquée
                }
                out.push(fnv1a(&data[pos..pos + len]));
                pos += len;
            }
            _ => return None,
        }
    }
    (out.len() >= MIN_FRAMES).then_some(out)
}

/// Vrai si la suite d'empreintes `fragment` forme une portion contiguë de la
/// suite `container` (c.-à-d. qu'un flux est un fragment d'un autre flux).
pub fn is_contiguous_fragment(fragment: &[u64], container: &[u64]) -> bool {
    if fragment.is_empty() || fragment.len() > container.len() {
        return false;
    }
    let last = container.len() - fragment.len();
    (0..=last).any(|start| container[start..start + fragment.len()] == *fragment)
}

/// Condensat FNV-1a 64 bits : rapide et suffisant pour distinguer deux trames.
fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for &byte in bytes {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Construit un en-tête de trame MPEG-1 Layer III (128 kbit/s, 44,1 kHz).
    fn mpeg1_l3_header() -> [u8; 4] {
        // 0xFF 0xFB, indice de débit 9 (128 kbit/s), fréquence 0 (44100 Hz).
        [0xFF, 0xFB, 0x90, 0x00]
    }

    #[test]
    fn parses_common_frame_header() {
        // 144 * 128000 / 44100 = 417 octets, sans bourrage.
        assert_eq!(parse_frame_header(&mpeg1_l3_header()), FrameParse::Valid(417));
    }

    #[test]
    fn takes_padding_bit_into_account() {
        // Bit de bourrage à 1 : la trame gagne un octet.
        let mut header = mpeg1_l3_header();
        header[2] |= 0x02;
        assert_eq!(parse_frame_header(&header), FrameParse::Valid(418));
    }

    #[test]
    fn rejects_sync_only_and_reserved_fields() {
        // Pas de synchronisation (le premier octet n'est pas 0xFF).
        assert_eq!(parse_frame_header(&[0xFE, 0xFB, 0x90, 0x00]), FrameParse::Invalid);
        // Couche « réservée » (bits 2-1 = 00).
        assert_eq!(parse_frame_header(&[0xFF, 0xF9, 0x90, 0x00]), FrameParse::Invalid);
        // Indice de fréquence « réservé » (bits 3-2 de l'octet 3 = 11).
        assert_eq!(parse_frame_header(&[0xFF, 0xFB, 0x9C, 0x00]), FrameParse::Invalid);
        assert_eq!(parse_frame_header(&[0x00, 0x00, 0x00, 0x00]), FrameParse::Invalid);
    }

    #[test]
    fn reports_need_more_on_partial_header() {
        assert_eq!(parse_frame_header(&[0xFF, 0xFB]), FrameParse::NeedMore);
    }

    #[test]
    fn computes_layer_one_frame_length() {
        // MPEG-1 Layer I, 32 kbit/s, 44100 Hz → (12*32000/44100) * 4 = 32 octets.
        let header = [0xFF, 0xFF, 0x10, 0x00];
        assert_eq!(parse_frame_header(&header), FrameParse::Valid(32));
    }

    #[test]
    fn reads_id3v2_length() {
        let mut header = [0u8; ID3V2_HEADER_LEN];
        header[..3].copy_from_slice(b"ID3");
        header[3] = 0x03; // version 2.3
        // Taille synchsafe = 1000.
        let size: usize = 1000;
        header[6] = 0x00;
        header[7] = 0x00;
        header[8] = (size >> 7) as u8; // 7
        header[9] = (size & 0x7F) as u8;
        assert_eq!(id3v2_total_len(&header), Some(ID3V2_HEADER_LEN + 1000));
    }

    #[test]
    fn validates_stream_with_id3_tags() {
        let header = mpeg1_l3_header();
        let frame_len = 417usize;

        // Trois trames bout à bout, précédées d'un tag ID3v2 vide.
        let mut stream = vec![b'I', b'D', b'3', 0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00];
        for _ in 0..3 {
            stream.extend_from_slice(&header);
            stream.extend(std::iter::repeat(0u8).take(frame_len - FRAME_HEADER_LEN));
        }
        // Tag ID3v1 final.
        stream.extend_from_slice(b"TAG");
        stream.extend(std::iter::repeat(0u8).take(ID3V1_LEN - 3));
        assert!(is_complete_stream(&stream));
    }

    #[test]
    fn rejects_single_frame_and_truncated_stream() {
        let header = mpeg1_l3_header();
        let mut one = header.to_vec();
        one.extend(std::iter::repeat(0u8).take(417 - FRAME_HEADER_LEN));
        // Une seule trame ne suffit pas.
        assert!(!is_complete_stream(&one));

        // Deux trames dont la dernière est tronquée.
        let mut truncated = one.clone();
        truncated.extend_from_slice(&header);
        truncated.extend(std::iter::repeat(0u8).take(50));
        assert!(!is_complete_stream(&truncated));
    }

    #[test]
    fn detects_contiguous_fragment() {
        let container = [1u64, 2, 3, 4, 5, 6];
        assert!(is_contiguous_fragment(&[3, 4, 5], &container));
        assert!(is_contiguous_fragment(&container, &container));
        assert!(!is_contiguous_fragment(&[2, 4, 5], &container));
        assert!(!is_contiguous_fragment(&[5, 6, 7], &container));
        assert!(!is_contiguous_fragment(&[], &container));
        assert!(!is_contiguous_fragment(&[1, 2, 3, 4, 5, 6, 7], &container));
    }

    #[test]
    fn frame_fingerprints_match_between_stream_and_fragment() {
        let header = mpeg1_l3_header();
        let frame_len = 417usize;
        // Cinq trames dont chaque contenu diffère (remplissage indexé).
        let mut stream = Vec::new();
        for tag in 0..5u8 {
            stream.extend_from_slice(&header);
            stream.extend(std::iter::repeat(tag).take(frame_len - FRAME_HEADER_LEN));
        }
        let full = frame_fingerprints(&stream).expect("flux valide");
        assert_eq!(full.len(), 5);

        // Portion contiguë (trames 1 à 3) : reconnue comme fragment.
        let fragment = frame_fingerprints(&stream[frame_len..frame_len * 4]).expect("fragment valide");
        assert_eq!(fragment.len(), 3);
        assert!(is_contiguous_fragment(&fragment, &full));

        // Un flux différent n'est pas un fragment.
        let mut other = Vec::new();
        for tag in 10..15u8 {
            other.extend_from_slice(&header);
            other.extend(std::iter::repeat(tag).take(frame_len - FRAME_HEADER_LEN));
        }
        let other_fp = frame_fingerprints(&other).expect("flux valide");
        assert!(!is_contiguous_fragment(&other_fp, &full));
    }
}
