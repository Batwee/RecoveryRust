//! Analyse structurelle du format JPEG.
//!
//! Un JPEG se parcourt par segments : après le marqueur de début (`SOI`), chaque
//! marqueur est suivi d'un champ de longueur (sauf les marqueurs autonomes), et
//! le flux entropique qui suit un `SOS` utilise un échappement des `0xFF`.
//!
//! Chercher naïvement la première séquence `FF D9` est incorrect : beaucoup de
//! photos embarquent une **vignette EXIF** dans le segment `APP1`, et cette
//! vignette est elle-même un JPEG terminé par son propre `FF D9`. Une recherche
//! naïve coupe alors le fichier au milieu de ses métadonnées, produisant une
//! image tronquée et illisible.
//!
//! [`JpegScanner`] analyse donc la syntaxe réelle pour localiser le marqueur de
//! fin d'image (EOI) véritable.
//!
//! L'analyse est **stricte**, à l'image de PhotoRec : un octet inattendu entre
//! deux segments, ou un marqueur non échappé dans le flux entropique (autre que
//! `FF 00`, un marqueur de redémarrage, `SOS`, `DHT` ou `EOI`), signale un flux
//! corrompu. Ces fragments produisent des images « bizarres » (noir/blanc, gris)
//! que l'outil ne doit pas présenter comme de vraies photos.
//!
//! [`validate_structure`] complète l'analyse en contrôlant la **séquence de
//! marqueurs d'en-tête** (marqueurs reconnus, tables `DHT` et trame `SOF0`
//! cohérentes, présence d'un `SOS`), comme le fait `header_check_jpg`.

/// Signature de début d'image (SOI).
const SOI: [u8; 2] = [0xFF, 0xD8];

/// État interne de l'analyseur.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    /// Attente de la signature `SOI`.
    Soi,
    /// Attente d'un marqueur de segment.
    Marker,
    /// Octets d'un segment à ignorer.
    Skip,
    /// Flux entropique (après un `SOS`).
    Entropy,
    /// Structure invalide : aucune fin fiable ne peut être déterminée.
    Failed,
}

/// Analyseur incrémental de JPEG.
///
/// Il est alimenté avec un préfixe croissant de la source et ne revoit jamais
/// les octets déjà analysés : [`JpegScanner::scan`] peut être rappelé au fil de
/// la croissance des données.
#[derive(Debug)]
pub struct JpegScanner {
    pos: usize,
    state: State,
    remaining: usize,
    resume: State,
    saw_sof: bool,
    saw_sos: bool,
}

impl JpegScanner {
    /// Crée un analyseur au repos (début de fichier).
    pub fn new() -> Self {
        Self {
            pos: 0,
            state: State::Soi,
            remaining: 0,
            resume: State::Marker,
            saw_sof: false,
            saw_sos: false,
        }
    }

    /// Vrai si la structure rencontrée est invalide.
    pub fn is_failed(&self) -> bool {
        self.state == State::Failed
    }

    /// Vrai si un marqueur de début de trame (`SOF`) a été lu.
    pub fn saw_sof(&self) -> bool {
        self.saw_sof
    }

    /// Vrai si un marqueur de début de flux (`SOS`) a été lu.
    pub fn saw_sos(&self) -> bool {
        self.saw_sos
    }

    /// Analyse `data` et retourne la position de fin (exclue) dès que le
    /// marqueur EOI est atteint.
    ///
    /// Retourne `None` tant que la fin n'a pas été trouvée (données
    /// incomplètes, structure invalide…). `data` doit être un préfixe
    /// uniquement croissant : il ne faut jamais le tronquer entre deux appels.
    pub fn scan(&mut self, data: &[u8]) -> Option<usize> {
        loop {
            match self.state {
                State::Failed => return None,

                State::Soi => {
                    if self.pos + 2 > data.len() {
                        return None;
                    }
                    if data[self.pos] != SOI[0] || data[self.pos + 1] != SOI[1] {
                        self.state = State::Failed;
                        return None;
                    }
                    self.pos += 2;
                    self.state = State::Marker;
                }

                State::Marker => {
                    if self.pos >= data.len() {
                        return None;
                    }
                    if data[self.pos] != 0xFF {
                        // Un segment doit être précédé d'un marqueur (`FF xx`) :
                        // tout autre octet signale une structure corrompue
                        // (fragment, données aléatoires), comme PhotoRec le
                        // refuse.
                        self.state = State::Failed;
                        return None;
                    }
                    // Sauter les éventuels octets de remplissage `FF FF …`.
                    let mut marker_index = self.pos + 1;
                    while marker_index < data.len() && data[marker_index] == 0xFF {
                        marker_index += 1;
                    }
                    if marker_index >= data.len() {
                        // Remplissage en cours : attendre l'octet de marqueur.
                        return None;
                    }
                    let marker = data[marker_index];
                    match marker {
                        // Marqueurs autonomes (TEM, RSTn), sans longueur.
                        0x01 | 0xD0..=0xD7 => {
                            self.pos = marker_index + 1;
                        }
                        // Fin d'image.
                        0xD9 => {
                            self.pos = marker_index + 1;
                            return Some(marker_index + 1);
                        }
                        _ => {
                            // Segment préfixé par une longueur sur deux octets.
                            if marker_index + 3 > data.len() {
                                return None;
                            }
                            let length =
                                u16::from_be_bytes([data[marker_index + 1], data[marker_index + 2]])
                                    as usize;
                            if length < 2 {
                                self.state = State::Failed;
                                return None;
                            }
                            let is_sof = (0xC0..=0xCF).contains(&marker)
                                && !matches!(marker, 0xC4 | 0xC8 | 0xCC);
                            if is_sof {
                                self.saw_sof = true;
                            }
                            if marker == 0xDA {
                                self.saw_sos = true;
                            }
                            self.pos = marker_index + 3;
                            self.remaining = length - 2;
                            self.resume = if marker == 0xDA {
                                State::Entropy
                            } else {
                                State::Marker
                            };
                            self.state = State::Skip;
                        }
                    }
                }

                State::Skip => {
                    let available = data.len() - self.pos;
                    if available < self.remaining {
                        self.remaining -= available;
                        self.pos = data.len();
                        return None;
                    }
                    self.pos += self.remaining;
                    self.remaining = 0;
                    self.state = self.resume;
                }

                State::Entropy => {
                    let mut resumed = false;
                    while self.pos < data.len() {
                        if data[self.pos] != 0xFF {
                            self.pos += 1;
                            continue;
                        }
                        if self.pos + 1 >= data.len() {
                            // `0xFF` en attente de l'octet suivant.
                            return None;
                        }
                        let next = data[self.pos + 1];
                        match next {
                            // Octet échappé ou marqueur de redémarrage.
                            0x00 | 0xD0..=0xD7 => self.pos += 2,
                            // Fin d'image.
                            0xD9 => {
                                self.pos += 2;
                                return Some(self.pos);
                            }
                            // Nouveau balayage (JPEG progressif) : on reprend
                            // l'analyse des segments.
                            0xDA | 0xC4 => {
                                self.state = State::Marker;
                                resumed = true;
                                break;
                            }
                            // Tout autre marqueur non échappé trahit un flux
                            // corrompu : c'est exactement ce que PhotoRec
                            // refuse, et ce qui écarte les fragments donnant
                            // des images « bizarres » (noir/blanc, gris).
                            _ => {
                                self.state = State::Failed;
                                return None;
                            }
                        }
                    }
                    if !resumed {
                        return None;
                    }
                }
            }
        }
    }
}

impl Default for JpegScanner {
    fn default() -> Self {
        Self::new()
    }
}

/// Vrai si `marker` fait partie des marqueurs reconnus dans un en-tête JPEG.
///
/// Reprend la liste de PhotoRec (`is_marker_valid`) : les marqueurs inconnus
/// signalent un en-tête corrompu (fragment, données aléatoires) et font échouer
/// la validation.
fn is_marker_valid(marker: u8) -> bool {
    matches!(
        marker,
        0xC0..=0xCF   // SOF0..SOF15 (contient DHT 0xC4 et DAC 0xCC)
            | 0xDB    // DQT : table de quantification
            | 0xDD    // DRI : intervalle de redémarrage
            | 0xE0..=0xEF // APP0..APP15
            | 0xFE    // COM
            | 0xFF // octet de remplissage
    )
}

/// Vrai si `marker` débute une trame (`SOF`).
fn is_sof(marker: u8) -> bool {
    matches!(marker, 0xC0..=0xCF) && !matches!(marker, 0xC4 | 0xC8 | 0xCC)
}

/// Contrôle la cohérence d'une table de Huffman (`DHT`), à l'image de
/// `jpg_check_dht` : classe et identifiant valides, taille suffisante et somme
/// des compteurs bornée. `i` pointe sur le marqueur `FF C4`.
fn check_dht(data: &[u8], i: usize) -> bool {
    if i + 4 > data.len() {
        return false;
    }
    let length = ((data[i + 2] as usize) << 8) | data[i + 3] as usize;
    // PhotoRec : la taille transmise (2 + longueur) doit atteindre 18 octets.
    if length + 2 < 18 {
        return false;
    }
    let end = i + 2 + length;
    let mut j = i + 4;
    while j < data.len() && j < end {
        let class = data[j] >> 4;
        let id = data[j] & 0x0F;
        if class > 1 || id > 3 {
            return false;
        }
        j += 1;
        let mut sum = 0usize;
        for offset in 0..16 {
            if j + offset < data.len() {
                sum += data[j + offset] as usize;
            }
        }
        if sum > 255 {
            return false;
        }
        j += 16 + sum;
    }
    j <= end
}

/// Contrôle l'en-tête de trame `SOF0`, à l'image de `jpg_check_sof0` : précision
/// à 8 bits, dimensions non nulles et nombre de composantes cohérent avec la
/// longueur du segment. `i` pointe sur le marqueur `FF C0`.
fn check_sof0(data: &[u8], i: usize) -> bool {
    if i + 10 > data.len() {
        return false;
    }
    let length = ((data[i + 2] as usize) << 8) | data[i + 3] as usize;
    if length < 8 {
        return false;
    }
    let precision = data[i + 4];
    let width = ((data[i + 7] as usize) << 8) | data[i + 8] as usize;
    let components = data[i + 9] as usize;
    if precision != 8 || width == 0 || components == 0 {
        return false;
    }
    length >= 8 + components * 3
}

/// Vérifie qu'un JPEG possède une structure d'en-tête exploitable.
///
/// Reproduit le contrôle de PhotoRec (`header_check_jpg` / `data_check_jpg`) :
/// la séquence de marqueurs qui suit le `SOI` doit être composée de marqueurs
/// reconnus, les tables `DHT` et l'en-tête `SOF0` doivent être cohérents, et un
/// `SOS` doit clore l'en-tête. Un fragment corrompu (marqueur inconnu, table
/// incohérente, trame illisible) est rejeté : c'est ce qui distingue une photo
/// normale d'une image « bizarre » (noir/blanc, gris) récupérée par erreur.
pub fn validate_structure(data: &[u8]) -> bool {
    if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 {
        return false;
    }
    let mut i = 2usize;
    let mut saw_sof = false;
    loop {
        // Octets de remplissage éventuels (`FF FF …`).
        while i + 1 < data.len() && data[i] == 0xFF && data[i + 1] == 0xFF {
            i += 1;
        }
        if i + 4 > data.len() || data[i] != 0xFF {
            return false;
        }
        let marker = data[i + 1];
        if marker == 0xDA {
            // Début du flux entropique : l'en-tête est exploitable.
            return saw_sof;
        }
        if !is_marker_valid(marker) {
            return false;
        }
        let size = ((data[i + 2] as usize) << 8) | data[i + 3] as usize;
        if size < 2 {
            return false;
        }
        if marker == 0xC4 {
            if !check_dht(data, i) {
                return false;
            }
        } else if marker == 0xC0 {
            if !check_sof0(data, i) {
                return false;
            }
            saw_sof = true;
        } else if is_sof(marker) {
            saw_sof = true;
        }
        i += 2 + size;
        if i > data.len() {
            return false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Construit un segment JPEG (marqueur + longueur + contenu).
    fn segment(marker: u8, payload: &[u8]) -> Vec<u8> {
        let mut bytes = vec![0xFF, marker];
        bytes.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
        bytes.extend_from_slice(payload);
        bytes
    }

    /// JPEG minimal terminé par son EOI.
    fn simple_jpeg() -> Vec<u8> {
        let mut jpeg = vec![0xFF, 0xD8];
        jpeg.extend(segment(0xDB, &[0x00; 65]));
        jpeg.extend(segment(0xC0, &[0x08, 0x00, 0x10, 0x00, 0x10, 0x03]));
        jpeg.extend(segment(0xDA, &[0x03, 0x01, 0x00]));
        jpeg.extend_from_slice(&[0x11, 0xFF, 0x00, 0x22]);
        jpeg.extend_from_slice(&[0xFF, 0xD9]);
        jpeg
    }

    #[test]
    fn finds_the_real_end_of_image() {
        let jpeg = simple_jpeg();
        let mut scanner = JpegScanner::new();
        assert_eq!(scanner.scan(&jpeg), Some(jpeg.len()));
        assert!(scanner.saw_sof());
        assert!(scanner.saw_sos());
    }

    #[test]
    fn ignores_thumbnail_eoi_inside_app1() {
        let thumbnail = simple_jpeg();
        let mut app1 = b"Exif\0\0".to_vec();
        app1.extend_from_slice(&thumbnail);
        let mut jpeg = vec![0xFF, 0xD8];
        jpeg.extend(segment(0xE1, &app1));
        jpeg.extend_from_slice(&thumbnail[2..]); // corps du vrai JPEG

        let mut scanner = JpegScanner::new();
        assert_eq!(
            scanner.scan(&jpeg),
            Some(jpeg.len()),
            "la fin doit être celle du vrai EOI, pas celui de la vignette"
        );
    }

    #[test]
    fn reports_incomplete_before_end_of_image() {
        let jpeg = simple_jpeg();
        let mut scanner = JpegScanner::new();
        assert_eq!(scanner.scan(&jpeg[..jpeg.len() - 2]), None);
    }

    #[test]
    fn works_across_incremental_feeds() {
        let jpeg = simple_jpeg();
        let mut scanner = JpegScanner::new();
        let mut found = None;
        for end in 1..=jpeg.len() {
            if let Some(position) = scanner.scan(&jpeg[..end]) {
                found = Some(position);
                break;
            }
        }
        assert_eq!(found, Some(jpeg.len()));
    }

    /// En-tête JPEG dont la trame est complète et cohérente (`SOF0` lisible).
    fn valid_header_jpeg() -> Vec<u8> {
        let mut jpeg = vec![0xFF, 0xD8];
        jpeg.extend(segment(0xDB, &[0x00; 65]));
        jpeg.extend(segment(
            0xC0,
            &[0x08, 0x00, 0x10, 0x00, 0x10, 0x01, 0x01, 0x11, 0x00],
        ));
        jpeg.extend(segment(0xDA, &[0x01, 0x01, 0x00, 0x00, 0x3F, 0x00]));
        jpeg.extend_from_slice(&[0x11, 0xFF, 0x00, 0x22]);
        jpeg.extend_from_slice(&[0xFF, 0xD9]);
        jpeg
    }

    #[test]
    fn validates_a_well_formed_header() {
        assert!(validate_structure(&valid_header_jpeg()));
    }

    #[test]
    fn rejects_unknown_marker_in_header() {
        let mut jpeg = vec![0xFF, 0xD8];
        jpeg.extend(segment(0xDB, &[0x00; 65]));
        jpeg.extend_from_slice(&[0xFF, 0x02, 0x00, 0x02]); // marqueur inconnu
        jpeg.extend(segment(
            0xC0,
            &[0x08, 0x00, 0x10, 0x00, 0x10, 0x01, 0x01, 0x11, 0x00],
        ));
        jpeg.extend(segment(0xDA, &[0x01, 0x01, 0x00, 0x00, 0x3F, 0x00]));
        jpeg.extend_from_slice(&[0x11, 0xFF, 0xD9]);
        assert!(!validate_structure(&jpeg));
    }

    #[test]
    fn rejects_incoherent_huffman_table() {
        let mut jpeg = vec![0xFF, 0xD8];
        let mut dht = vec![0x04u8]; // identifiant de table invalide (4)
        dht.extend_from_slice(&[0u8; 16]);
        jpeg.extend(segment(0xC4, &dht));
        jpeg.extend(segment(
            0xC0,
            &[0x08, 0x00, 0x10, 0x00, 0x10, 0x01, 0x01, 0x11, 0x00],
        ));
        jpeg.extend(segment(0xDA, &[0x01, 0x01, 0x00, 0x00, 0x3F, 0x00]));
        jpeg.extend_from_slice(&[0x11, 0xFF, 0xD9]);
        assert!(!validate_structure(&jpeg));
    }

    #[test]
    fn rejects_incoherent_frame_header() {
        let mut jpeg = vec![0xFF, 0xD8];
        jpeg.extend(segment(0xDB, &[0x00; 65]));
        // Largeur nulle : trame invalide.
        jpeg.extend(segment(
            0xC0,
            &[0x08, 0x00, 0x10, 0x00, 0x00, 0x01, 0x01, 0x11, 0x00],
        ));
        jpeg.extend(segment(0xDA, &[0x01, 0x01, 0x00, 0x00, 0x3F, 0x00]));
        jpeg.extend_from_slice(&[0x11, 0xFF, 0xD9]);
        assert!(!validate_structure(&jpeg));
    }

    #[test]
    fn rejects_unknown_marker_in_entropy_stream() {
        let mut jpeg = vec![0xFF, 0xD8];
        jpeg.extend(segment(0xDB, &[0x00; 65]));
        jpeg.extend(segment(
            0xC0,
            &[0x08, 0x00, 0x10, 0x00, 0x10, 0x01, 0x01, 0x11, 0x00],
        ));
        jpeg.extend(segment(0xDA, &[0x01, 0x01, 0x00, 0x00, 0x3F, 0x00]));
        // Marqueur non échappé (`FF EE`) au cœur du flux entropique.
        jpeg.extend_from_slice(&[0x11, 0xFF, 0xEE, 0x22]);
        jpeg.extend_from_slice(&[0xFF, 0xD9]);

        let mut scanner = JpegScanner::new();
        assert_eq!(scanner.scan(&jpeg), None);
        assert!(scanner.is_failed());
    }
}
