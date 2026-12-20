//! Renommage intelligent des documents récupérés.
//!
//! Après le carving, les fichiers portent un nom générique dérivé de leur
//! position (`f00012345.docx`). Ce module tente de leur donner un nom plus
//! parlant, **uniquement** pour les documents (`.docx`, `.odt`, `.ods`, `.pdf`) :
//!
//! 1. il cherche d'abord un **titre interne léger** (`docProps/core.xml` pour
//!    Word, `meta.xml` pour OpenDocument, `/Title` pour un PDF) ;
//! 2. à défaut, il extrait un **court extrait des premiers mots lisibles** du
//!    document ;
//! 3. le texte est nettoyé (caractères interdits par le système retirés,
//!    espaces normalisés, longueur bornée) puis complété d'un **suffixe court**
//!    pour réduire le risque de collision.
//!
//! Tout échec (métadonnée absente, archive corrompue, fichier trop volumineux,
//! format non pris en charge) retourne simplement `None` : l'appelant conserve
//! alors le nom générique, sans erreur. Les lectures sont bornées (`max_output`
//! du lecteur ZIP, préfixe limité pour le texte brut), ce qui garde l'opération
//! légère et sans relecture disque (les données sont déjà en mémoire).

use crate::signature::CarveFormat;
use crate::zipfile;

/// Nombre maximal de caractères conservés dans le nom généré.
const MAX_NAME_CHARS: usize = 60;

/// Taille maximale lue dans une entrée de métadonnées (`core.xml`, `meta.xml`).
const MAX_META_BYTES: usize = 256 * 1024;

/// Taille maximale lue dans une entrée de contenu (`document.xml`, `content.xml`).
const MAX_TEXT_BYTES: usize = 1024 * 1024;

/// Nombre minimal de caractères pour retenir un extrait de texte.
const MIN_EXCERPT_CHARS: usize = 12;

/// Caractères interdits dans un nom de fichier (Windows comme POSIX).
const FORBIDDEN: [char; 9] = ['\\', '/', ':', '*', '?', '"', '<', '>', '|'];

/// Construit un nom de base « parlant » pour un document récupéré, **sans**
/// extension. Retourne `None` si le format n'est pas un document pris en charge
/// ou si aucun texte exploitable n'a pu être extrait : l'appelant se rabat
/// alors sur le nom générique.
pub fn smart_base_name(data: &[u8], format: CarveFormat) -> Option<String> {
    let raw = match internal_title(data, format) {
        Some(title) if !title.trim().is_empty() => title,
        _ => excerpt(data, format)?,
    };
    let cleaned = clean(&raw);
    if cleaned.is_empty() {
        return None;
    }
    // Suffixe court dérivé du contenu : quatre chiffres hexadécimaux. Il évite
    // les collisions entre documents qui partageraient le même titre ; l'unicité
    // finale reste garantie par `unique_path` côté carver.
    let suffix = crc32fast::hash(data) & 0xFFFF;
    Some(format!("{cleaned}_{suffix:04x}"))
}

/// Cherche un titre interne au document, selon son format.
fn internal_title(data: &[u8], format: CarveFormat) -> Option<String> {
    match format {
        CarveFormat::Docx => zip_metadata(data, "docProps/core.xml", "dc:title"),
        CarveFormat::Odt | CarveFormat::Ods => zip_metadata(data, "meta.xml", "dc:title"),
        CarveFormat::Pdf => pdf_title(data),
        _ => None,
    }
}

/// Extrait un court extrait de texte lisible du document, à défaut de titre.
fn excerpt(data: &[u8], format: CarveFormat) -> Option<String> {
    match format {
        CarveFormat::Docx => xml_text(data, "word/document.xml"),
        CarveFormat::Odt | CarveFormat::Ods => xml_text(data, "content.xml"),
        CarveFormat::Pdf => readable_text(data),
        _ => None,
    }
}

/// Lit une métadonnée XML stockée dans une entrée d'archive ZIP.
fn zip_metadata(data: &[u8], entry: &str, tag: &str) -> Option<String> {
    let content = zipfile::read_entry(data, entry, MAX_META_BYTES)?;
    let text = String::from_utf8_lossy(&content);
    extract_element(&text, tag)
}

/// Extrait le **contenu texte** d'une entrée XML (balises retirées), utilisé
/// comme extrait lisible à défaut de titre.
fn xml_text(data: &[u8], entry: &str) -> Option<String> {
    let content = zipfile::read_entry(data, entry, MAX_TEXT_BYTES)?;
    let text = String::from_utf8_lossy(&content);
    Some(strip_tags(&text))
}

/// Extrait le contenu d'un élément XML simple (`<tag>contenu</tag>`).
///
/// Gère les attributs (`<tag attr="…">`) et les éléments auto-fermants
/// (`<tag/>`), qui ne contiennent alors aucun texte.
fn extract_element(xml: &str, name: &str) -> Option<String> {
    let open = format!("<{name}");
    let start = xml.find(&open)?;
    let after = &xml[start + open.len()..];
    // Le nom doit être suivi d'un « > », d'un « / » ou d'un espace (attribut) :
    // évite de confondre `<dc:title` avec un élément plus long.
    let first = after.chars().next()?;
    if !(first == '>' || first == '/' || first.is_whitespace()) {
        return None;
    }
    let gt = after.find('>')?;
    if after[..gt].trim_end().ends_with('/') {
        return None;
    }
    let rest = &after[gt + 1..];
    let close = format!("</{name}>");
    let end = rest.find(&close)?;
    Some(rest[..end].to_string())
}

/// Retire les balises XML d'un fragment, en remplaçant chaque balise par une
/// espace pour ne pas coller deux mots.
fn strip_tags(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len().min(4096));
    let mut in_tag = false;
    for ch in xml.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

/// Extrait le titre d'un PDF à partir de la clé `/Title` du dictionnaire Info.
///
/// Le dictionnaire peut se trouver n'importe où dans le fichier : on recherche
/// simplement la clé en clair (aucune décompression n'est tentée). La valeur est
/// lue qu'elle soit une chaîne littérale `(…)` ou hexadécimale `<…>`.
fn pdf_title(data: &[u8]) -> Option<String> {
    let pos = crate::signature::find_bytes(data, b"/Title")?;
    let mut index = pos + b"/Title".len();
    index = skip_pdf_space(data, index);
    if index >= data.len() {
        return None;
    }
    let value = match data[index] {
        b'(' => pdf_literal_string(&data[index..])?,
        b'<' => pdf_hex_string(&data[index..])?,
        _ => return None,
    };
    if value.trim().is_empty() {
        None
    } else {
        Some(value)
    }
}

/// Avance au-delà des blancs d'un flux PDF.
fn skip_pdf_space(data: &[u8], mut index: usize) -> usize {
    while index < data.len() && matches!(data[index], b' ' | b'\t' | b'\r' | b'\n' | b'\0') {
        index += 1;
    }
    index
}

/// Lit une chaîne littérale PDF `(…)`, échappements et parenthèses imbriquées
/// compris.
fn pdf_literal_string(bytes: &[u8]) -> Option<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut index = 0usize;
    while index < bytes.len() {
        match bytes[index] {
            b'\\' => {
                index += 1;
                if index >= bytes.len() {
                    break;
                }
                out.push(bytes[index]);
            }
            b'(' => {
                depth += 1;
                if depth > 1 {
                    out.push(b'(');
                }
            }
            b')' => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
                out.push(b')');
            }
            byte => out.push(byte),
        }
        index += 1;
    }
    Some(decode_pdf_text(&out))
}

/// Lit une chaîne hexadécimale PDF `<…>`.
fn pdf_hex_string(bytes: &[u8]) -> Option<String> {
    let end = bytes.iter().position(|&byte| byte == b'>')?;
    let mut decoded = Vec::new();
    let mut high: Option<u8> = None;
    for &byte in &bytes[1..end] {
        let value = match byte {
            b'0'..=b'9' => byte - b'0',
            b'a'..=b'f' => byte - b'a' + 10,
            b'A'..=b'F' => byte - b'A' + 10,
            b' ' | b'\t' | b'\r' | b'\n' => continue,
            _ => return None,
        };
        match high {
            None => high = Some(value),
            Some(previous) => {
                decoded.push((previous << 4) | value);
                high = None;
            }
        }
    }
    Some(decode_pdf_text(&decoded))
}

/// Décode une chaîne PDF : UTF-16BE si elle commence par un BOM, sinon UTF-8
/// tolérant (les titres en Latin-1 restent lisibles).
fn decode_pdf_text(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes[0] == 0xFE && bytes[1] == 0xFF {
        let mut units = Vec::with_capacity((bytes.len() - 2) / 2);
        let mut index = 2;
        while index + 1 < bytes.len() {
            units.push(u16::from_be_bytes([bytes[index], bytes[index + 1]]));
            index += 2;
        }
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

/// Cherche le premier passage de texte brut lisible (mots séparés par des
/// espaces), dans une fenêtre bornée pour rester léger.
fn readable_text(data: &[u8]) -> Option<String> {
    let limit = data.len().min(MAX_TEXT_BYTES);
    let mut current = String::new();
    for &byte in &data[..limit] {
        let ch = byte as char;
        if ch.is_ascii_alphanumeric() || matches!(ch, ' ' | '\'' | '-' | '.') {
            current.push(ch);
            continue;
        }
        if let Some(text) = accept_run(&current) {
            return Some(text);
        }
        current.clear();
    }
    accept_run(&current)
}

/// Retient un passage comme extrait s'il est assez long et contient plusieurs
/// mots (au moins une espace).
fn accept_run(run: &str) -> Option<String> {
    let trimmed = run.trim();
    if trimmed.chars().count() >= MIN_EXCERPT_CHARS && trimmed.contains(' ') {
        Some(trimmed.to_string())
    } else {
        None
    }
}

/// Décode les entités XML les plus courantes.
fn decode_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    text.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
}

/// Nettoie un texte pour en faire un nom de fichier sûr : caractères de contrôle
/// et caractères interdits retirés, espaces normalisés, longueur bornée, pas de
/// point ni d'espace final.
fn clean(raw: &str) -> String {
    let decoded = decode_entities(raw);
    let mut out = String::with_capacity(decoded.len().min(MAX_NAME_CHARS * 2));
    let mut pending_space = false;
    for ch in decoded.chars() {
        let ch = if ch.is_control() || FORBIDDEN.contains(&ch) {
            ' '
        } else {
            ch
        };
        if ch.is_whitespace() {
            pending_space = !out.is_empty();
        } else {
            if pending_space {
                out.push(' ');
                pending_space = false;
            }
            out.push(ch);
        }
    }
    let bounded: String = out.trim().chars().take(MAX_NAME_CHARS).collect();
    let mut bounded = bounded;
    while bounded.ends_with(|c| c == '.' || c == ' ') {
        bounded.pop();
    }
    bounded
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zipfile::sample_zip;

    #[test]
    fn uses_word_core_title() {
        let docx = sample_zip(&[(
            "docProps/core.xml",
            b"<?xml version=\"1.0\"?><cp:coreProperties><dc:title>Rapport &amp; notes : 2024</dc:title></cp:coreProperties>" as &[u8],
        )]);
        let name = smart_base_name(&docx, CarveFormat::Docx).expect("nom intelligent");
        assert!(
            name.starts_with("Rapport & notes 2024_"),
            "nom inattendu : {name}"
        );
        // Les caractères interdits par le système ont disparu.
        assert!(!name.contains([':', '/', '\\', '*', '?', '"', '<', '>', '|']));
    }

    #[test]
    fn uses_opendocument_meta_title() {
        let odt = sample_zip(&[(
            "meta.xml",
            b"<office:document-meta><meta><dc:title>Compte rendu de reunion</dc:title></meta></office:document-meta>" as &[u8],
        )]);
        let name = smart_base_name(&odt, CarveFormat::Odt).expect("nom intelligent");
        assert!(name.starts_with("Compte rendu de reunion_"), "nom : {name}");
    }

    #[test]
    fn falls_back_to_document_text() {
        // Pas de titre interne : l'extrait des premiers mots lisibles est utilisé.
        let docx = sample_zip(&[(
            "word/document.xml",
            b"<w:document><w:body><w:p><w:t>Bonjour tout le monde</w:t></w:p></w:body></w:document>" as &[u8],
        )]);
        let name = smart_base_name(&docx, CarveFormat::Docx).expect("nom intelligent");
        assert!(name.starts_with("Bonjour tout le monde_"), "nom : {name}");
    }

    #[test]
    fn reads_pdf_literal_title() {
        let mut pdf = b"%PDF-1.7\n1 0 obj\n<< /Info << /Title (Compte rendu annuel) >> >>\n".to_vec();
        pdf.extend_from_slice(b"\n%%EOF");
        let name = smart_base_name(&pdf, CarveFormat::Pdf).expect("nom intelligent");
        assert!(name.starts_with("Compte rendu annuel_"), "nom : {name}");
    }

    #[test]
    fn reads_pdf_utf16_hex_title() {
        // `<FEFF00480065006C006C006F>` = BOM UTF-16BE puis « Hello ».
        let pdf = b"%PDF-1.7\n<< /Title <FEFF00480065006C006C006F> >>\n%%EOF".to_vec();
        let name = smart_base_name(&pdf, CarveFormat::Pdf).expect("nom intelligent");
        assert!(name.starts_with("Hello_"), "nom : {name}");
    }

    #[test]
    fn keeps_generic_name_for_other_formats() {
        // Un format non documentaire n'est jamais renommé.
        assert_eq!(smart_base_name(b"\xFF\xD8\xFFwhatever", CarveFormat::Jpeg), None);
    }

    #[test]
    fn rejects_empty_or_forbidden_title() {
        // Un titre vide ou entièrement composé de caractères interdits ne donne
        // aucun nom exploitable : l'appelant garde le nom générique.
        let docx = sample_zip(&[(
            "docProps/core.xml",
            b"<cp:coreProperties><dc:title>///</dc:title></cp:coreProperties>" as &[u8],
        )]);
        assert_eq!(smart_base_name(&docx, CarveFormat::Docx), None);
    }

    #[test]
    fn survives_corrupted_container() {
        // Archive tronquée : aucune panique, aucun nom proposé.
        let docx = sample_zip(&[("docProps/core.xml", b"<dc:title>Trop court</dc:title>")]);
        let truncated = &docx[..docx.len() / 2];
        assert_eq!(smart_base_name(truncated, CarveFormat::Docx), None);
    }
}
