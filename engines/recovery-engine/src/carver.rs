//! Analyse binaire par signatures et extraction des fichiers (file carving).

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

use disk_engine::DeviceImage;

use crate::integrity::{self, IntegrityStatus};
use crate::jpeg::JpegScanner;
use crate::mp3;
use crate::postscan;
use crate::progress::ProgressReporter;
use crate::quality::{self, PhotoQuality};
use crate::sha256::Sha256;
use crate::signature::{self, CarveFormat};
use crate::videofile;
use crate::zipfile;
use crate::{CarveConfig, CarveSummary, EngineError, RecoveredFile, Result};

/// Taille minimale d'un fichier pour être considéré comme récupérable.
const MIN_FILE_SIZE: usize = 8;

/// Sous-dossier (à l'intérieur du dossier « Image ») où sont conservées les
/// photos JPEG partielles : tronquées, fin coupée ou structure incomplète.
/// Elles restent récupérables mais ne sont pas mélangées aux photos intactes.
const PARTIAL_DIR: &str = "partiels";

/// Curseur de lecture séquentielle par blocs, avec recouvrement.
///
/// Le tampon conserve les octets non encore consommés. Les lectures se font
/// toujours à la fin des données déjà lues, ce qui garantit des offsets alignés
/// sur la taille de secteur pour les périphériques bruts.
struct ScanCursor<'a> {
    image: &'a DeviceImage,
    buffer: Vec<u8>,
    head: usize,
    base: u64,
    eof: bool,
    block_size: usize,
    limit: u64,
}

impl<'a> ScanCursor<'a> {
    fn new(image: &'a DeviceImage, start: u64, block_size: usize, end: Option<u64>) -> Self {
        let mut limit = end.unwrap_or(u64::MAX);
        if image.size() > 0 {
            limit = limit.min(image.size());
        }
        Self {
            image,
            buffer: Vec::new(),
            head: 0,
            base: start,
            eof: start >= limit,
            block_size,
            limit,
        }
    }

    /// Octets non encore consommés.
    fn data(&self) -> &[u8] {
        &self.buffer[self.head..]
    }

    /// Offset absolu du premier octet non consommé.
    fn base(&self) -> u64 {
        self.base
    }

    /// Lit un bloc supplémentaire. Retourne `false` en fin de source.
    fn read_more(&mut self) -> Result<bool> {
        if self.eof {
            return Ok(false);
        }
        let read_offset = self.base + (self.buffer.len() - self.head) as u64;
        if read_offset >= self.limit {
            self.eof = true;
            return Ok(false);
        }
        let want = (self.limit - read_offset).min(self.block_size as u64) as usize;
        let mut chunk = vec![0u8; want];
        let read = self.image.read_at(read_offset, &mut chunk)?;
        if read == 0 {
            self.eof = true;
            return Ok(false);
        }
        self.buffer.extend_from_slice(&chunk[..read]);
        Ok(true)
    }

    /// Garantit qu'au moins un octet est disponible (ou fin de source atteinte).
    fn ensure_block(&mut self) -> Result<()> {
        while self.data().is_empty() && !self.eof {
            if !self.read_more()? {
                break;
            }
        }
        Ok(())
    }

    /// Consomme `n` octets du tampon.
    fn advance(&mut self, n: usize) {
        let n = n.min(self.buffer.len() - self.head);
        self.head += n;
        self.base += n as u64;
        if self.head >= 1 << 20 || (self.head > 0 && self.head * 2 >= self.buffer.len()) {
            self.buffer.drain(..self.head);
            self.head = 0;
        }
    }
}

/// Lance une analyse de récupération sur la source décrite par `config`.
///
/// La source est lue **en lecture seule** ; les fichiers récupérés sont écrits
/// dans `config.destination`, qui ne doit jamais être la source elle-même.
pub fn carve(config: &CarveConfig, reporter: &dyn ProgressReporter) -> Result<CarveSummary> {
    let formats: Vec<CarveFormat> = if config.formats.is_empty() {
        signature::ALL_FORMATS
            .iter()
            .copied()
            .filter(|f| f.implemented())
            .collect()
    } else {
        config
            .formats
            .iter()
            .copied()
            .filter(|f| f.implemented())
            .collect()
    };
    if formats.is_empty() {
        return Err(EngineError::NoFormat);
    }

    // Garde-fou : ne jamais écrire sur la source.
    let source_canonical = std::fs::canonicalize(&config.source).ok();
    let destination_canonical = std::fs::canonicalize(&config.destination).ok();
    if let (Some(source), Some(destination)) = (&source_canonical, &destination_canonical) {
        if source == destination {
            return Err(EngineError::DestinationIsSource);
        }
    }

    std::fs::create_dir_all(&config.destination).map_err(|source| EngineError::Output {
        path: config.destination.display().to_string(),
        source,
    })?;

    let image = DeviceImage::open(&config.source)?;
    let total = image.size();
    let block_size = config.block_size.max(4096);

    let started = Instant::now();
    let mut cursor = ScanCursor::new(&image, config.start_offset, block_size, config.end_offset);
    let mut summary = CarveSummary {
        output_dir: config.destination.clone(),
        total_bytes: total,
        ..Default::default()
    };
    let overlap = signature::max_magic_len().saturating_sub(1);
    // Empreintes des fichiers déjà conservés : sert à supprimer les doublons.
    let mut seen: HashSet<String> = HashSet::new();
    // MP3 conservés mais non encore signalés : leur remontée est différée pour
    // pouvoir écarter, en fin d'analyse, les fragments d'un autre MP3. Les
    // empreintes de trames, calculées pendant l'extraction, voyagent avec eux.
    let mut pending_mp3: Vec<(RecoveredFile, Option<Vec<u64>>)> = Vec::new();
    // Chemins des photos sans couleur écrites pendant le scan : elles sont
    // déplacées vers « Image/sans_couleur » en passe post-scan, après la
    // lecture du support (aucune relecture de fichier n'est nécessaire).
    let mut colorless: Vec<PathBuf> = Vec::new();

    loop {
        if reporter.is_cancelled() {
            summary.cancelled = true;
            break;
        }
        cursor.ensure_block()?;
        if cursor.data().is_empty() {
            break;
        }

        match signature::find_next_signature(cursor.data(), &formats) {
            None => {
                let len = cursor.data().len();
                if len > overlap {
                    cursor.advance(len - overlap);
                } else if !cursor.read_more()? {
                    break;
                }
            }
            Some((index, format, signature_max)) => {
                if index > 0 {
                    cursor.advance(index);
                }
                let max_size = signature_max.min(config.max_file_size);
                match carve_one(
                    &mut cursor,
                    format,
                    max_size,
                    &config.destination,
                    &formats,
                    &mut seen,
                    reporter,
                )? {
                    CarveOutcome::Kept(file, fingerprints) => {
                        if file.format == CarveFormat::Mp3 {
                            // Filtrage des fragments différé à la fin de
                            // l'analyse : la remontée n'a pas lieu maintenant.
                            pending_mp3.push((file, fingerprints));
                        } else {
                            if file.format == CarveFormat::Jpeg {
                                summary.files_jpeg += 1;
                            }
                            if postscan::is_document(file.format) {
                                summary.files_documents += 1;
                            }
                            summary.files_found += 1;
                            summary.files_verified += 1;
                            reporter.on_recovered(&file);
                        }
                    }
                    CarveOutcome::Colorless(file) => {
                        // Photo écrite dans le dossier principal pendant le
                        // scan : son déplacement vers « Image/sans_couleur » est
                        // différé à la passe post-scan (ci-dessous).
                        summary.files_jpeg += 1;
                        colorless.push(file.path);
                    }
                    CarveOutcome::Partial(file) => {
                        // Photo partielle conservée : signalée à part pour que
                        // l'interface affiche un compteur distinct.
                        summary.files_jpeg += 1;
                        summary.files_found += 1;
                        summary.files_partial += 1;
                        reporter.on_recovered(&file);
                    }
                    CarveOutcome::Duplicate => summary.duplicates_removed += 1,
                    CarveOutcome::Discarded => summary.files_discarded += 1,
                    CarveOutcome::Skipped => {}
                }
                summary.bytes_scanned = cursor.base();
                reporter.on_progress(summary.bytes_scanned, total);
            }
        }
    }

    // Écarter les MP3 qui ne sont qu'un fragment d'un autre flux récupéré
    // (portion contiguë de son contenu), puis signaler les flux conservés.
    for file in drop_mp3_fragments(pending_mp3, &mut summary) {
        summary.files_found += 1;
        summary.files_verified += 1;
        reporter.on_recovered(&file);
    }

    // Passe post-scan : une fois la lecture du support terminée (ou interrompue),
    // les photos sans couleur relevées pendant le scan sont déplacées vers
    // « Image/sans_couleur ». Le déplacement s'appuie sur les chemins déjà
    // connus : aucun fichier n'est relu, l'interface n'est pas ralentie.
    summary.files_set_aside = postscan::move_colorless(&colorless, &config.destination)?;

    summary.bytes_scanned = cursor.base();
    summary.elapsed_ms = started.elapsed().as_millis() as u64;
    reporter.on_progress(summary.bytes_scanned, total);
    Ok(summary)
}

/// Supprime les MP3 qui ne sont qu'un fragment d'un autre MP3 récupéré et ne
/// renvoie que les flux conservés.
///
/// Un fragment et le flux qui le contient partagent la même suite d'empreintes
/// de trames, à un décalage près. Comparer ces suites permet d'écarter les
/// fragments **sans seuil de durée arbitraire** : un son réellement court est
/// conservé dès lors qu'il n'est contenu dans aucun autre flux. Les fragments
/// écartés sont effacés du disque et comptés comme doublons.
///
/// Les empreintes de trames ont été calculées pendant l'extraction (données en
/// mémoire) : aucune relecture du disque n'est nécessaire ici. La détection
/// s'appuie sur un index « empreinte de trame → positions » construit au fur et
/// à mesure, plutôt que sur une comparaison deux à deux : le coût reste
/// quasi linéaire même avec beaucoup de fichiers.
fn drop_mp3_fragments(
    files: Vec<(RecoveredFile, Option<Vec<u64>>)>,
    summary: &mut CarveSummary,
) -> Vec<RecoveredFile> {
    if files.len() < 2 {
        return files.into_iter().map(|(file, _)| file).collect();
    }

    // Examiner du plus grand au plus petit : tout flux contenant un autre est
    // vu avant lui. Sort stable pour préserver l'ordre d'affichage à tailles
    // égales.
    let mut order: Vec<usize> = (0..files.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(files[i].1.as_ref().map_or(0, Vec::len)));

    // Index « empreinte de trame → (index du flux conservé, position) ». Il est
    // renseigné au fur et à mesure que des flux sont conservés, ce qui évite de
    // comparer chaque fragment à chacun des flux.
    let mut index: HashMap<u64, Vec<(usize, usize)>> = HashMap::new();
    let mut containers: Vec<Vec<u64>> = Vec::new();

    let mut keep = vec![true; files.len()];
    for &i in &order {
        // Fragment si sa suite de trames se retrouve, contiguë, dans un flux
        // déjà conservé. L'index ne renvoie que les positions dont la première
        // trame correspond, à confirmer par la comparaison effective.
        let is_fragment = match &files[i].1 {
            Some(fragment) if !fragment.is_empty() => match index.get(&fragment[0]) {
                Some(positions) => positions.iter().any(|&(c, start)| {
                    let container = &containers[c];
                    start + fragment.len() <= container.len()
                        && container[start..start + fragment.len()] == fragment[..]
                }),
                None => false,
            },
            // Empreintes indisponibles (flux inexploitable) : on conserve.
            _ => false,
        };

        if is_fragment {
            keep[i] = false;
        } else if let Some(frames) = &files[i].1 {
            // Nouveau flux conservé : l'ajouter à l'index pour les suivants.
            let container = containers.len();
            for (position, &fingerprint) in frames.iter().enumerate() {
                index.entry(fingerprint).or_default().push((container, position));
            }
            containers.push(frames.clone());
        }
    }

    let mut kept_files = Vec::new();
    for (i, (file, _)) in files.into_iter().enumerate() {
        if keep[i] {
            kept_files.push(file);
        } else {
            let _ = std::fs::remove_file(&file.path);
            summary.duplicates_removed += 1;
        }
    }
    kept_files
}

/// Résultat de l'extraction d'un fichier.
enum CarveOutcome {
    /// Fichier lisible, unique et couleur : écrit dans son dossier de type.
    /// Accompagné, pour un MP3, de ses empreintes de trames (calculées tant que
    /// les données étaient en mémoire), afin d'écarter les fragments sans
    /// relire le disque.
    Kept(RecoveredFile, Option<Vec<u64>>),
    /// Photo JPEG partielle (tronquée, fin coupée, structure incomplète) :
    /// conservée, rangée dans un sous-dossier dédié et signalée à part plutôt
    /// que rejetée.
    Partial(RecoveredFile),
    /// Photo lisible et unique mais sans couleur : écrite dans le dossier
    /// principal pendant le scan, puis déplacée en passe post-scan vers un
    /// sous-dossier dédié (ne pollue pas les résultats principaux).
    Colorless(RecoveredFile),
    /// Doublon (même contenu qu'un fichier déjà récupéré) : non écrit.
    Duplicate,
    /// Fichier illisible (corrompu à la source) : non écrit.
    Discarded,
    /// Rien à extraire (annulation ou fichier trop petit).
    Skipped,
}

/// Emplacement cible d'une photo JPEG récupérée.
enum JpegTarget {
    /// Photo intacte : écrite dans le dossier Images habituel.
    Main,
    /// Photo intacte sans couleur : mise de côté (`Image/sans_couleur`).
    SetAside,
    /// Photo partielle : conservée à part (`Image/partiels`).
    Partial,
    /// Photo inutilisable (quasi blanche, voile uniforme, miniature) : écartée.
    Rejected,
}

/// Décide du rangement d'une photo JPEG selon son intégrité et sa qualité.
///
/// `verified` indique si l'intégrité a été confirmée (marqueurs cohérents et
/// marqueur de fin présent). Une photo non vérifiée est dite **partielle** :
/// elle est conservée à part plutôt que rejetée, pour que l'utilisateur puisse
/// la vérifier. Une photo intacte mais inutilisable (quasi blanche, voile
/// uniforme, miniature) est écartée ; une photo intacte sans couleur est mise
/// de côté.
fn classify_jpeg(data: &[u8], verified: bool) -> JpegTarget {
    if !verified {
        return JpegTarget::Partial;
    }
    let assessment = quality::assess_jpeg(data);
    match assessment.quality {
        PhotoQuality::NearBlank | PhotoQuality::Flat | PhotoQuality::Thumbnail => {
            JpegTarget::Rejected
        }
        PhotoQuality::Good if assessment.has_color => JpegTarget::Main,
        PhotoQuality::Good => JpegTarget::SetAside,
    }
}

/// Étapes internes de l'extraction d'un fichier (formats à terminateur littéral).
enum CarveStep {
    /// Fin de source atteinte.
    Eof,
    /// Séquence de fin trouvée à la position indiquée (fin incluse).
    Done(usize),
    /// Nombre d'octets intégralement libérés du tampon.
    Flush(usize),
}

/// Étapes internes de l'extraction d'une archive ZIP (conteneurs OOXML).
enum ZipStep {
    /// Fin de source atteinte.
    Eof,
    /// Fin d'archive trouvée : index de fin (exclu).
    Done(usize),
    /// Signature de fin présente mais données insuffisantes : lire encore.
    NeedMore,
    /// Nombre d'octets intégralement libérés du tampon.
    Flush(usize),
}

/// Absorbe la traîne restante du curseur dans `data` (fin de source atteinte).
fn absorb_tail(cursor: &mut ScanCursor<'_>, data: &mut Vec<u8>) {
    let tail_len = cursor.data().len();
    if tail_len > 0 {
        let tail = cursor.data().to_vec();
        data.extend_from_slice(&tail);
        cursor.advance(tail_len);
    }
}

/// Copie `count` octets du curseur vers `data`, par morceaux, sans jamais
/// dépasser `max_size`.
///
/// Retourne `true` si les `count` octets ont été copiés ; `false` si la source
/// s'est achevée avant (fichier tronqué) ou si l'annulation a été demandée.
fn take_into(
    cursor: &mut ScanCursor<'_>,
    data: &mut Vec<u8>,
    count: usize,
    max_size: u64,
    reporter: &dyn ProgressReporter,
) -> Result<bool> {
    let mut remaining = count;
    while remaining > 0 {
        if reporter.is_cancelled() {
            return Ok(false);
        }
        cursor.ensure_block()?;
        let avail = cursor.data().len();
        if avail == 0 {
            return Ok(false); // fin de source
        }
        if data.len() as u64 >= max_size {
            return Ok(false); // limite de taille atteinte
        }
        let take = remaining.min(avail);
        data.extend_from_slice(&cursor.data()[..take]);
        cursor.advance(take);
        remaining -= take;
    }
    Ok(true)
}

/// Confirme le début d'un flux MP3 en vérifiant [`mp3::MIN_FRAMES`] trames
/// consécutives valides à la position courante du curseur, **sans rien
/// consommer**.
///
/// Un éventuel tag ID3v2 en tête est d'abord sauté. Lit davantage de données si
/// nécessaire. Retourne `true` si le flux est confirmé, `false` si ce n'est pas
/// un MP3 (faux positif) ou si la source s'achève avant confirmation.
/// Confirmer avant de consommer évite qu'un octet de synchronisation isolé
/// (fréquent dans les données de forte entropie) ne fasse perdre le début d'un
/// autre fichier situé juste après.
fn confirm_mp3_start(cursor: &mut ScanCursor<'_>) -> Result<bool> {
    // Amener au moins trois octets pour tester un éventuel tag ID3v2.
    while cursor.data().len() < 3 {
        if !cursor.read_more()? {
            return Ok(false);
        }
    }

    let mut pos = 0usize;
    if cursor.data().starts_with(b"ID3") {
        while cursor.data().len() < mp3::ID3V2_HEADER_LEN {
            if !cursor.read_more()? {
                return Ok(false);
            }
        }
        match mp3::id3v2_total_len(cursor.data()) {
            Some(total) => {
                while cursor.data().len() < total {
                    if !cursor.read_more()? {
                        return Ok(false);
                    }
                }
                pos = total;
            }
            None => return Ok(false),
        }
    }

    let mut frames = 0usize;
    loop {
        if frames >= mp3::MIN_FRAMES {
            return Ok(true);
        }
        let avail = cursor.data().len();
        if pos + mp3::FRAME_HEADER_LEN > avail {
            if !cursor.read_more()? {
                return Ok(false); // fin de source avant confirmation
            }
            continue;
        }
        let parsed = mp3::parse_frame_header(&cursor.data()[pos..]);
        match parsed {
            mp3::FrameParse::Valid(len) => {
                pos += len;
                frames += 1;
            }
            mp3::FrameParse::NeedMore => {
                if !cursor.read_more()? {
                    return Ok(false);
                }
            }
            mp3::FrameParse::Invalid => return Ok(false),
        }
    }
}

/// Extrait un fichier à partir de la position courante du curseur.
///
/// Retourne le devenir du fichier : conservé dans son dossier de type, mis de
/// côté (photo sans couleur), doublon supprimé, fichier illisible supprimé, ou
/// rien. Seuls les fichiers lisibles et uniques sont écrits sur le disque.
fn carve_one(
    cursor: &mut ScanCursor<'_>,
    format: CarveFormat,
    max_size: u64,
    destination: &Path,
    formats: &[CarveFormat],
    seen: &mut HashSet<String>,
    reporter: &dyn ProgressReporter,
) -> Result<CarveOutcome> {
    let start_offset = cursor.base();
    if !format.is_zip_container()
        && !format.is_video()
        && !format.is_audio()
        && signature::terminator(format).is_empty()
    {
        // Format non implémenté : avancer d'un octet pour ne pas boucler.
        cursor.advance(1);
        return Ok(CarveOutcome::Skipped);
    }

    let mut data: Vec<u8> = Vec::new();
    let mut complete = false;
    let mut cancelled = false;

    if format == CarveFormat::Jpeg {
        // JPEG : la vraie fin exige une analyse syntaxique, car une photo peut
        // embarquer une vignette EXIF terminée par son propre marqueur `FF D9`.
        let mut scanner = JpegScanner::new();
        loop {
            if reporter.is_cancelled() {
                cancelled = true;
                break;
            }
            cursor.ensure_block()?;
            let consumed = cursor.data().len();
            if consumed == 0 {
                break; // fin de source
            }
            let base_len = data.len();
            data.extend_from_slice(cursor.data());
            match scanner.scan(&data) {
                Some(end) => {
                    // Ne consommer que jusqu'à la vraie fin : le reste du
                    // tampon appartient à la suite de la source.
                    debug_assert!(end >= base_len);
                    cursor.advance(end.saturating_sub(base_len));
                    data.truncate(end);
                    complete = true;
                    break;
                }
                None => {
                    cursor.advance(consumed);
                    if scanner.is_failed() || data.len() as u64 >= max_size {
                        break;
                    }
                }
            }
        }
    } else if format.is_zip_container() {
        // Documents rangés dans une archive ZIP (Word/Excel OOXML,
        // LibreOffice/OpenOffice ODT/ODS) : la fin du fichier correspond à la
        // fin du répertoire central de l'archive ZIP qui les contient.
        cursor.ensure_block()?;
        loop {
            if reporter.is_cancelled() {
                cancelled = true;
                break;
            }

            let step = {
                let buf = cursor.data();
                if buf.is_empty() {
                    ZipStep::Eof
                } else {
                    match zipfile::find_end(buf) {
                        zipfile::ZipEnd::Found(end) => ZipStep::Done(end),
                        zipfile::ZipEnd::NeedMore => ZipStep::NeedMore,
                        zipfile::ZipEnd::Missing => {
                            let keep = zipfile::EOCD_MIN_LEN - 1;
                            ZipStep::Flush(buf.len().saturating_sub(keep))
                        }
                    }
                }
            };

            match step {
                ZipStep::Eof => break,
                ZipStep::Done(end) => {
                    let buf = cursor.data();
                    data.extend_from_slice(&buf[..end]);
                    cursor.advance(end);
                    complete = true;
                    break;
                }
                ZipStep::NeedMore => {
                    if !cursor.read_more()? {
                        absorb_tail(cursor, &mut data);
                        break;
                    }
                    if data.len() as u64 >= max_size {
                        break;
                    }
                }
                ZipStep::Flush(flush) => {
                    if flush > 0 {
                        let buf = cursor.data();
                        data.extend_from_slice(&buf[..flush]);
                        cursor.advance(flush);
                    }
                    if data.len() as u64 >= max_size {
                        break;
                    }
                    if !cursor.read_more()? {
                        absorb_tail(cursor, &mut data);
                        break;
                    }
                }
            }
        }
    } else if format.is_video() {
        // Conteneurs vidéo (MP4, AVI) : la fin n'est pas marquée par une
        // séquence d'octets mais se déduit de la structure du conteneur. Un MP4
        // est une suite de boîtes (taille + type) ; un AVI annonce sa taille
        // totale dans son en-tête RIFF. Les données sont extraites au fil de
        // l'eau, sans jamais conserver plus d'un bloc de lecture en mémoire.
        cursor.ensure_block()?;
        if format == CarveFormat::Avi {
            // AVI : la taille annoncée par l'en-tête RIFF donne la fin exacte.
            let total = match videofile::read_riff_header(cursor.data()) {
                videofile::RiffHeader::Total(total) => total,
                videofile::RiffHeader::NeedMore => {
                    // En-tête tronqué : impossible de délimiter le fichier.
                    cursor.advance(1);
                    return Ok(CarveOutcome::Skipped);
                }
                videofile::RiffHeader::Invalid => {
                    cursor.advance(1);
                    return Ok(CarveOutcome::Skipped);
                }
            };
            loop {
                if reporter.is_cancelled() {
                    cancelled = true;
                    break;
                }
                let avail = cursor.data().len();
                if avail == 0 {
                    break; // fin de source : fichier tronqué
                }
                let take = (total - data.len()).min(avail);
                data.extend_from_slice(&cursor.data()[..take]);
                cursor.advance(take);
                if data.len() >= total {
                    complete = true;
                    break;
                }
                if data.len() as u64 >= max_size {
                    break;
                }
                if !cursor.read_more()? {
                    break;
                }
            }
        } else {
            // MP4 : avancer dans la suite de boîtes. `remaining` compte les
            // octets restant à extraire dans la boîte courante ; `absorb` est
            // vrai lorsque la dernière boîte s'étend jusqu'à la fin du fichier.
            let mut remaining: u64 = 0;
            let mut absorb = false;
            loop {
                if reporter.is_cancelled() {
                    cancelled = true;
                    break;
                }
                cursor.ensure_block()?;
                let avail = cursor.data().len();
                if avail == 0 {
                    // Fin de source : fichier complet si l'on se trouve sur une
                    // frontière de boîte (ou si la dernière boîte va jusqu'au
                    // bout).
                    if absorb || remaining == 0 {
                        complete = true;
                    }
                    break;
                }

                if absorb {
                    data.extend_from_slice(cursor.data());
                    cursor.advance(avail);
                } else if remaining > 0 {
                    let take = remaining.min(avail as u64) as usize;
                    data.extend_from_slice(&cursor.data()[..take]);
                    cursor.advance(take);
                    remaining -= take as u64;
                } else if avail < videofile::BOX_HEADER_LEN {
                    // En-tête de boîte incomplet : lire la suite.
                    if !cursor.read_more()? {
                        break; // fin de source : fichier tronqué
                    }
                    continue;
                } else {
                    match videofile::read_box_header(cursor.data(), 0) {
                        videofile::BoxHeader::Size(len) => {
                            data.extend_from_slice(&cursor.data()[..videofile::BOX_HEADER_LEN]);
                            cursor.advance(videofile::BOX_HEADER_LEN);
                            remaining = len - videofile::BOX_HEADER_LEN as u64;
                        }
                        videofile::BoxHeader::ToEnd => {
                            data.extend_from_slice(&cursor.data()[..videofile::BOX_HEADER_LEN]);
                            cursor.advance(videofile::BOX_HEADER_LEN);
                            absorb = true;
                        }
                        videofile::BoxHeader::NeedMore => {
                            if !cursor.read_more()? {
                                break;
                            }
                            continue;
                        }
                        videofile::BoxHeader::Invalid => {
                            if data.is_empty() {
                                // Signature trompeuse : repartir après un octet.
                                cursor.advance(1);
                                return Ok(CarveOutcome::Skipped);
                            }
                            // Les boîtes valides déjà extraites délimitent le
                            // fichier.
                            complete = true;
                            break;
                        }
                    }
                }

                if data.len() as u64 >= max_size {
                    break;
                }
            }
        }
    } else if format == CarveFormat::Mp3 {
        // MP3 : aucun marqueur de fin littéral. Le flux est délimité en marchant
        // de trame en trame : chaque en-tête de quatre octets annonce la taille
        // de sa trame. Un tag ID3v2 en tête et un tag ID3v1 final sont
        // conservés avec le fichier.
        cursor.ensure_block()?;

        // Confirmer le début du flux avant toute consommation : un octet de
        // synchronisation isolé ne doit pas faire perdre le début du fichier
        // situé juste après.
        if !confirm_mp3_start(cursor)? {
            cursor.advance(1);
            return Ok(CarveOutcome::Skipped);
        }

        // En-tête ID3v2 éventuel : dix octets suffisent pour connaître la taille
        // totale du tag.
        while cursor.data().len() < mp3::ID3V2_HEADER_LEN {
            if !cursor.read_more()? {
                break;
            }
        }
        if cursor.data().starts_with(b"ID3") {
            match mp3::id3v2_total_len(cursor.data()) {
                Some(total) => {
                    if !take_into(cursor, &mut data, total, max_size, reporter)? {
                        // Annulation, ou source achevée avant la fin du tag.
                        cancelled = reporter.is_cancelled();
                        if !cancelled {
                            return Ok(CarveOutcome::Skipped);
                        }
                    }
                }
                None => {
                    // En-tête ID3 douteux : faux positif, repartir après un octet.
                    cursor.advance(1);
                    return Ok(CarveOutcome::Skipped);
                }
            }
        }

        let mut frames = 0usize;
        let mut truncated = false;
        while !cancelled {
            cursor.ensure_block()?;
            let avail = cursor.data().len();
            if avail == 0 {
                break; // fin de source sur une frontière de trame
            }
            // Tag ID3v1 final (« TAG », 128 octets) clôturant le flux.
            if avail >= 3 && &cursor.data()[..3] == b"TAG" {
                let take = avail.min(mp3::ID3V1_LEN);
                data.extend_from_slice(&cursor.data()[..take]);
                cursor.advance(take);
                break;
            }
            if avail < mp3::FRAME_HEADER_LEN {
                if !cursor.read_more()? {
                    truncated = frames > 0;
                    break;
                }
                continue;
            }
            let parsed = mp3::parse_frame_header(cursor.data());
            match parsed {
                mp3::FrameParse::Valid(len) => {
                    if !take_into(cursor, &mut data, len, max_size, reporter)? {
                        cancelled = reporter.is_cancelled();
                        truncated = !cancelled;
                        break;
                    }
                    frames += 1;
                    if data.len() as u64 >= max_size {
                        truncated = true;
                        break;
                    }
                }
                mp3::FrameParse::NeedMore => {
                    if !cursor.read_more()? {
                        truncated = frames > 0;
                        break;
                    }
                }
                mp3::FrameParse::Invalid => break,
            }
        }
        // Flux exploitable si au moins deux trames valides ont été lues et que
        // la fin n'est pas une trame tronquée (fichier incomplet).
        complete = frames >= mp3::MIN_FRAMES && !truncated;
    } else {
        // Formats à terminateur littéral (PNG, PDF).
        let terminator = signature::terminator(format);
        cursor.ensure_block()?;
        loop {
            if reporter.is_cancelled() {
                cancelled = true;
                break;
            }

            let step = {
                let buf = cursor.data();
                if buf.is_empty() {
                    CarveStep::Eof
                } else if let Some(position) = signature::find_bytes(buf, terminator) {
                    let end = position + terminator.len();
                    data.extend_from_slice(&buf[..end]);
                    CarveStep::Done(end)
                } else {
                    let keep = terminator.len().saturating_sub(1);
                    let flush = buf.len().saturating_sub(keep);
                    if flush > 0 {
                        data.extend_from_slice(&buf[..flush]);
                    }
                    CarveStep::Flush(flush)
                }
            };

            match step {
                CarveStep::Eof => break,
                CarveStep::Done(end) => {
                    cursor.advance(end);
                    complete = true;
                    break;
                }
                CarveStep::Flush(flush) => {
                    if flush > 0 {
                        cursor.advance(flush);
                    }
                    if data.len() as u64 >= max_size {
                        break;
                    }
                    if !cursor.read_more()? {
                        // Fin de source : absorber la traîne restante.
                        let tail_len = cursor.data().len();
                        if tail_len > 0 {
                            let tail = cursor.data().to_vec();
                            data.extend_from_slice(&tail);
                            cursor.advance(tail_len);
                        }
                        break;
                    }
                }
            }
        }
    }

    if cancelled || data.len() < MIN_FILE_SIZE {
        return Ok(CarveOutcome::Skipped);
    }

    // Documents rangés dans une archive ZIP : le format réel (Word, Excel,
    // ODT, ODS) est déduit du contenu de l'archive, puis contrôlé. Une archive
    // ZIP quelconque est écartée.
    let mut format = format;
    if format.is_zip_container() {
        match integrity::classify_zip_document(&data) {
            Some(detected) if formats.contains(&detected) => format = detected,
            _ => return Ok(CarveOutcome::Discarded),
        }
    }

    let sha256 = Sha256::hex_digest(&data);
    let status = integrity::verify(format, &data, complete);

    // Classement selon l'intégrité. Une photo JPEG partielle (tronquée, fin
    // coupée, structure incomplète) n'est pas rejetée : elle est conservée à
    // part, pour que l'utilisateur puisse la vérifier lui-même. Les autres
    // formats gardent la règle stricte : un fichier non vérifié est écarté.
    let mut partial = false;
    let mut colorless = false;
    if format == CarveFormat::Jpeg {
        match classify_jpeg(&data, status == IntegrityStatus::Verified) {
            JpegTarget::Main => {}
            JpegTarget::SetAside => colorless = true,
            JpegTarget::Partial => partial = true,
            JpegTarget::Rejected => return Ok(CarveOutcome::Discarded),
        }
    } else if status != IntegrityStatus::Verified {
        return Ok(CarveOutcome::Discarded);
    }

    // Doublon : contenu identique à un fichier déjà récupéré, non écrit.
    if !seen.insert(sha256.clone()) {
        return Ok(CarveOutcome::Duplicate);
    }

    // Rangement des résultats : un dossier par type (Image, Documents, Vidéos,
    // Musiques) puis un sous-dossier par format. Les photos partielles sont
    // isolées sous « Image/partiels ». Les photos sans couleur sont écrites
    // dans le dossier principal puis déplacées en passe post-scan vers
    // « Image/sans_couleur » : rien n'est perdu si l'analyse est interrompue.
    let directory = if partial {
        destination
            .join(CarveFormat::Jpeg.category().directory())
            .join(PARTIAL_DIR)
    } else {
        destination
            .join(format.category().directory())
            .join(format.extension())
    };
    std::fs::create_dir_all(&directory).map_err(|source| EngineError::Output {
        path: directory.display().to_string(),
        source,
    })?;
    let file = write_recovered(&data, &directory, format, start_offset, sha256, status)?;
    if partial {
        Ok(CarveOutcome::Partial(file))
    } else if colorless {
        Ok(CarveOutcome::Colorless(file))
    } else {
        // Empreintes de trames calculées ici, tant que les données sont en
        // mémoire : cela évite de relire le fichier juste après l'avoir écrit.
        // Seuls les MP3 en ont besoin (filtrage des fragments en fin d'analyse).
        let fingerprints = if format == CarveFormat::Mp3 {
            mp3::frame_fingerprints(&data)
        } else {
            None
        };
        Ok(CarveOutcome::Kept(file, fingerprints))
    }
}

/// Écrit les données récupérées dans `directory` et décrit le fichier écrit.
///
/// Le nom est **toujours générique** (`f00012345.ext`, dérivé de la position
/// dans la source) : le scan ne fait aucune analyse de contenu et n'est donc
/// pas ralenti. Un éventuel renommage « parlant » est proposé séparément, en
/// passe post-scan optionnelle.
fn write_recovered(
    data: &[u8],
    directory: &Path,
    format: CarveFormat,
    start_offset: u64,
    sha256: String,
    status: IntegrityStatus,
) -> Result<RecoveredFile> {
    let name = format!("f{:09}.{}", start_offset, format.extension());
    let path = unique_path(directory, &name);
    {
        let mut file = std::fs::File::create(&path).map_err(|source| EngineError::Output {
            path: path.display().to_string(),
            source,
        })?;
        file.write_all(data).map_err(|source| EngineError::Output {
            path: path.display().to_string(),
            source,
        })?;
    }

    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or(name);

    Ok(RecoveredFile {
        name: file_name,
        path,
        format,
        offset: start_offset,
        size: data.len() as u64,
        sha256,
        status,
    })
}

/// Construit un chemin de sortie non conflictuel.
fn unique_path(directory: &Path, name: &str) -> PathBuf {
    let candidate = directory.join(name);
    if !candidate.exists() {
        return candidate;
    }
    let stem = Path::new(name)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| name.to_string());
    let extension = Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().into_owned());
    let mut index = 1u32;
    loop {
        let alt = match &extension {
            Some(ext) => format!("{stem}_{index}.{ext}"),
            None => format!("{stem}_{index}"),
        };
        let path = directory.join(alt);
        if !path.exists() {
            return path;
        }
        index += 1;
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

    /// JPEG structurellement valide mais non décodable (table de quantification
    /// nulle) : l'analyse qualité reste prudente et le conserve comme photo
    /// couleur intacte.
    fn valid_undecodable_jpeg() -> Vec<u8> {
        let mut jpeg = vec![0xFF, 0xD8];
        jpeg.extend(segment(0xDB, &[0x00; 65]));
        jpeg.extend(segment(
            0xC0,
            &[0x08, 0x00, 0x10, 0x00, 0x10, 0x01, 0x01, 0x11, 0x00],
        ));
        jpeg.extend(segment(0xDA, &[0x01, 0x01, 0x00, 0x00, 0x3F, 0x00]));
        jpeg.extend_from_slice(&[0x00, 0x00]);
        jpeg.extend_from_slice(&[0xFF, 0xD9]);
        jpeg
    }

    #[test]
    fn unverified_jpeg_is_routed_to_partial() {
        // Une photo dont l'intégrité n'est pas confirmée (tronquée, fin coupée,
        // structure incomplète) est conservée à part, jamais rejetée.
        assert!(matches!(
            classify_jpeg(&[0xFF, 0xD8, 0x00], false),
            JpegTarget::Partial
        ));
        assert!(matches!(
            classify_jpeg(&valid_undecodable_jpeg(), false),
            JpegTarget::Partial
        ));
    }

    #[test]
    fn verified_photo_is_routed_to_main_folder() {
        // Photo intacte : rangée dans le dossier Images habituel (l'analyse non
        // concluante la considère comme photo couleur).
        assert!(matches!(
            classify_jpeg(&valid_undecodable_jpeg(), true),
            JpegTarget::Main
        ));
    }
}
