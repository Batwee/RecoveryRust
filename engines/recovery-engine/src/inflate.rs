//! Décodeur DEFLATE (RFC 1951) minimal, écrit en pur Rust.
//!
//! Il sert uniquement à lire de petites entrées compressées à l'intérieur des
//! conteneurs ZIP des documents (`.docx`, `.odt` : `docProps/core.xml`,
//! `meta.xml`, `word/document.xml`…). Le décodeur est volontairement restreint :
//! il ne décompresse jamais plus que `max_output` octets et n'alloue rien
//! d'autre, ce qui le rend léger et sans risque sur des données corrompues.
//! Toute anomalie retourne simplement `None` (l'appelant se rabat alors sur le
//! nom générique).

/// Longueur maximale d'un code de Huffman DEFLATE.
const MAX_BITS: usize = 15;

/// Longueurs de base associées aux symboles 257 à 285 (longueurs de copie).
const LENGTH_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];

/// Bits supplémentaires associés à chaque longueur de copie.
const LENGTH_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];

/// Distances de base associées aux symboles de distance.
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];

/// Bits supplémentaires associés à chaque distance.
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

/// Ordre de transmission des longueurs du code de longueurs (en-tête dynamique).
const CL_ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

/// Lecture de bits dans un flux DEFLATE.
///
/// Les bits sont lus du poids faible vers le poids fort, octet après octet,
/// conformément à la spécification DEFLATE.
struct BitReader<'a> {
    data: &'a [u8],
    position: usize,
    bits: u32,
    count: u32,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            position: 0,
            bits: 0,
            count: 0,
        }
    }

    /// Lit un bit. Retourne `None` en fin de flux.
    fn bit(&mut self) -> Option<u32> {
        if self.count == 0 {
            let byte = *self.data.get(self.position)?;
            self.bits = byte as u32;
            self.position += 1;
            self.count = 8;
        }
        let value = self.bits & 1;
        self.bits >>= 1;
        self.count -= 1;
        Some(value)
    }

    /// Lit `n` bits (0 à 16) et retourne leur valeur (premier bit lu = poids faible).
    fn bits(&mut self, n: u32) -> Option<u32> {
        let mut value = 0u32;
        for shift in 0..n {
            value |= self.bit()? << shift;
        }
        Some(value)
    }

    /// Aligne le lecteur sur la frontière d'octet suivante.
    fn align(&mut self) {
        self.count = 0;
    }

    /// Lit un octet aligné.
    fn byte(&mut self) -> Option<u8> {
        self.bits(8).map(|value| value as u8)
    }
}

/// Table de décodage de Huffman canonique.
struct Huffman {
    counts: [u16; MAX_BITS + 1],
    symbols: Vec<u16>,
}

impl Huffman {
    /// Construit la table à partir des longueurs de code (0 = symbole absent).
    fn build(lengths: &[u8]) -> Option<Huffman> {
        let mut counts = [0u16; MAX_BITS + 1];
        for &length in lengths {
            if length as usize > MAX_BITS {
                return None;
            }
            counts[length as usize] += 1;
        }
        // Vérifie qu'aucun code n'est sur-souscrit (plus de codes qu'il n'en tient).
        let mut left = 1i32;
        for length in 1..=MAX_BITS {
            left <<= 1;
            left -= counts[length] as i32;
            if left < 0 {
                return None;
            }
        }
        let mut offsets = [0u16; MAX_BITS + 2];
        for length in 1..=MAX_BITS {
            offsets[length + 1] = offsets[length] + counts[length];
        }
        let mut symbols = vec![0u16; lengths.len()];
        for (symbol, &length) in lengths.iter().enumerate() {
            if length != 0 {
                symbols[offsets[length as usize] as usize] = symbol as u16;
                offsets[length as usize] += 1;
            }
        }
        Some(Huffman { counts, symbols })
    }

    /// Décode un symbole depuis le flux.
    fn decode(&self, reader: &mut BitReader<'_>) -> Option<u16> {
        let mut code = 0i32;
        let mut first = 0i32;
        let mut index = 0i32;
        for length in 1..=MAX_BITS {
            code |= reader.bit()? as i32;
            let count = self.counts[length] as i32;
            if code - count < first {
                return self.symbols.get((index + code - first) as usize).copied();
            }
            index += count;
            first += count;
            first <<= 1;
            code <<= 1;
        }
        None
    }
}

/// Décode un flux DEFLATE brut, en bornant la taille produite à `max_output`.
///
/// Retourne `None` si le flux est corrompu, tronqué ou dépasse la borne.
pub fn inflate(input: &[u8], max_output: usize) -> Option<Vec<u8>> {
    let mut reader = BitReader::new(input);
    let mut output: Vec<u8> = Vec::new();

    loop {
        let final_block = reader.bit()?;
        match reader.bits(2)? {
            0 => inflate_stored(&mut reader, &mut output, max_output)?,
            1 => {
                let literal = fixed_literal_table();
                let distance = fixed_distance_table();
                inflate_block(&mut reader, &mut output, max_output, &literal, &distance)?;
            }
            2 => {
                let (literal, distance) = read_dynamic_tables(&mut reader)?;
                inflate_block(&mut reader, &mut output, max_output, &literal, &distance)?;
            }
            _ => return None,
        }
        if final_block == 1 {
            break;
        }
    }

    Some(output)
}

/// Décode un bloc non compressé (type 0).
fn inflate_stored(
    reader: &mut BitReader<'_>,
    output: &mut Vec<u8>,
    max_output: usize,
) -> Option<()> {
    reader.align();
    let len = reader.byte()? as usize | (reader.byte()? as usize) << 8;
    let nlen = reader.byte()? as usize | (reader.byte()? as usize) << 8;
    if len != ((!nlen) & 0xFFFF) {
        return None;
    }
    if output.len() + len > max_output {
        return None;
    }
    for _ in 0..len {
        output.push(reader.byte()?);
    }
    Some(())
}

/// Décode un bloc compressé (types 1 et 2) jusqu'au symbole de fin de bloc.
fn inflate_block(
    reader: &mut BitReader<'_>,
    output: &mut Vec<u8>,
    max_output: usize,
    literal: &Huffman,
    distance: &Huffman,
) -> Option<()> {
    loop {
        let symbol = literal.decode(reader)?;
        match symbol {
            0..=255 => {
                if output.len() >= max_output {
                    return None;
                }
                output.push(symbol as u8);
            }
            256 => return Some(()),
            257..=285 => {
                let index = (symbol - 257) as usize;
                let length =
                    LENGTH_BASE[index] as usize + reader.bits(LENGTH_EXTRA[index] as u32)? as usize;
                let distance_symbol = distance.decode(reader)? as usize;
                if distance_symbol >= DIST_BASE.len() {
                    return None;
                }
                let copy_distance = DIST_BASE[distance_symbol] as usize
                    + reader.bits(DIST_EXTRA[distance_symbol] as u32)? as usize;
                if copy_distance == 0 || copy_distance > output.len() {
                    return None;
                }
                if output.len() + length > max_output {
                    return None;
                }
                let start = output.len() - copy_distance;
                for offset in 0..length {
                    let byte = output[start + offset];
                    output.push(byte);
                }
            }
            _ => return None,
        }
    }
}

/// Lit l'en-tête d'un bloc dynamique et construit les tables de Huffman.
fn read_dynamic_tables(reader: &mut BitReader<'_>) -> Option<(Huffman, Huffman)> {
    let literal_count = reader.bits(5)? as usize + 257;
    let distance_count = reader.bits(5)? as usize + 1;
    let cl_count = reader.bits(4)? as usize + 4;
    if literal_count > 286 || distance_count > 30 {
        return None;
    }

    let mut cl_lengths = [0u8; 19];
    for index in 0..cl_count {
        cl_lengths[CL_ORDER[index]] = reader.bits(3)? as u8;
    }
    let cl_table = Huffman::build(&cl_lengths)?;

    let total = literal_count + distance_count;
    let mut lengths = vec![0u8; total];
    let mut position = 0usize;
    while position < total {
        let symbol = cl_table.decode(reader)?;
        match symbol {
            0..=15 => {
                lengths[position] = symbol as u8;
                position += 1;
            }
            16 => {
                if position == 0 {
                    return None;
                }
                let previous = lengths[position - 1];
                let repeat = 3 + reader.bits(2)? as usize;
                if position + repeat > total {
                    return None;
                }
                for _ in 0..repeat {
                    lengths[position] = previous;
                    position += 1;
                }
            }
            17 => {
                let repeat = 3 + reader.bits(3)? as usize;
                if position + repeat > total {
                    return None;
                }
                position += repeat; // longueurs restantes à zéro
            }
            18 => {
                let repeat = 11 + reader.bits(7)? as usize;
                if position + repeat > total {
                    return None;
                }
                position += repeat; // longueurs restantes à zéro
            }
            _ => return None,
        }
    }

    let literal = Huffman::build(&lengths[..literal_count])?;
    let distance = Huffman::build(&lengths[literal_count..])?;
    Some((literal, distance))
}

/// Table de Huffman fixe des symboles littéraux/longueurs (type 1).
fn fixed_literal_table() -> Huffman {
    let mut lengths = [0u8; 288];
    for (symbol, length) in lengths.iter_mut().enumerate() {
        *length = match symbol {
            0..=143 => 8,
            144..=255 => 9,
            256..=279 => 7,
            _ => 8,
        };
    }
    Huffman::build(&lengths).expect("table fixe toujours valide")
}

/// Table de Huffman fixe des distances (type 1).
fn fixed_distance_table() -> Huffman {
    Huffman::build(&[5u8; 30]).expect("table fixe toujours valide")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Compresse « Rapport annuel 2024 » avec un bloc fixe (fourni par .NET).
    const FIXED_BLOCK: &[u8] = &[
        11, 74, 44, 40, 200, 47, 42, 81, 72, 204, 203, 43, 77, 205, 81, 48, 50, 48, 50, 1, 0,
    ];

    /// Compresse un XML répété avec un bloc dynamique (fourni par .NET).
    const DYNAMIC_BLOCK: &[u8] = &[
        237, 143, 177, 10, 194, 48, 16, 134, 95, 37, 100, 183, 49, 78, 82, 210, 20, 21, 116, 21,
        209, 193, 49, 36, 71, 13, 164, 73, 184, 92, 197, 199, 55, 10, 186, 248, 2, 14, 221, 142,
        255, 254, 143, 187, 79, 245, 143, 49, 176, 59, 96, 241, 41, 118, 92, 54, 75, 206, 32, 218,
        228, 124, 28, 58, 126, 57, 239, 23, 107, 222, 107, 101, 115, 107, 19, 194, 17, 83, 6, 36,
        15, 133, 85, 44, 150, 214, 217, 142, 223, 136, 114, 43, 68, 158, 48, 52, 9, 7, 225, 172,
        128, 0, 35, 68, 42, 66, 54, 82, 112, 173, 156, 109, 201, 83, 0, 189, 75, 99, 38, 96, 8,
        209, 77, 204, 1, 11, 166, 206, 83, 172, 183, 89, 13, 228, 138, 141, 6, 139, 18, 223, 254,
        139, 180, 8, 134, 18, 234, 173, 201, 228, 75, 165, 15, 155, 211, 230, 250, 46, 125, 86, 74,
        252, 60, 168, 213, 108, 54, 155, 253, 141, 217, 19,
    ];

    /// Contenu décompressé attendu du bloc dynamique.
    fn dynamic_payload() -> String {
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><cp:coreProperties xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:title>Compte rendu de la reunion du 12 mars</dc:title><dc:creator>Baptiste GARAY</dc:creator></cp:coreProperties>".repeat(4)
    }

    #[test]
    fn decodes_fixed_huffman_block() {
        let output = inflate(FIXED_BLOCK, 1024).expect("bloc fixe");
        assert_eq!(output, b"Rapport annuel 2024");
    }

    #[test]
    fn decodes_dynamic_huffman_block() {
        let output = inflate(DYNAMIC_BLOCK, 4096).expect("bloc dynamique");
        assert_eq!(output, dynamic_payload().as_bytes());
    }

    #[test]
    fn decodes_stored_block() {
        // Bloc non compressé : en-tête BFINAL=1/BTYPE=00 puis LEN/NLEN et les données.
        let payload = b"bonjour le monde";
        let mut stream = vec![0x01];
        let len = payload.len() as u16;
        stream.extend_from_slice(&len.to_le_bytes());
        stream.extend_from_slice(&(!len).to_le_bytes());
        stream.extend_from_slice(payload);
        assert_eq!(inflate(&stream, 1024).expect("bloc stocké"), payload);
    }

    #[test]
    fn rejects_truncated_stream() {
        assert_eq!(inflate(&FIXED_BLOCK[..10], 1024), None);
        assert_eq!(inflate(&[], 1024), None);
    }

    #[test]
    fn rejects_output_beyond_limit() {
        // Le bloc dynamique produit bien plus que 8 octets : borne respectée.
        assert_eq!(inflate(DYNAMIC_BLOCK, 8), None);
    }
}
