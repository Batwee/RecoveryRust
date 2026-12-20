//! Chargement et sauvegarde de la configuration (valeurs par défaut livrées
//! avec l'application et choix mémorisés par l'utilisateur).

use std::path::PathBuf;

use recovery_engine::CarveFormat;

use crate::i18n::Lang;

/// Configuration par défaut embarquée dans l'exécutable : l'application est
/// ainsi totalement autonome (aucun fichier externe n'est requis).
const EMBEDDED_DEFAULT: &str = include_str!("../../resources/config/default.json");

/// Configuration applicative, éditable par l'utilisateur.
#[derive(Debug, Default, serde::Deserialize, serde::Serialize)]
pub struct AppConfig {
    /// Dossier de destination proposé par défaut.
    #[serde(default)]
    pub destination: String,
    /// Formats activés par défaut (extensions ou noms).
    #[serde(default)]
    pub formats: Vec<String>,
    /// Langue de l'interface (« fr », « en » ou « es »).
    ///
    /// Vide tant que l'utilisateur n'a pas fait de choix explicite : au premier
    /// lancement, la langue est détectée sur le système puis mémorisée.
    #[serde(default)]
    pub language: String,
}

impl AppConfig {
    /// Charge la configuration mémorisée (choix de l'utilisateur) ; à défaut,
    /// retourne la configuration par défaut livrée avec l'application.
    pub fn load() -> Self {
        if let Ok(text) = std::fs::read_to_string(user_config_path()) {
            if let Ok(config) = serde_json::from_str::<AppConfig>(&text) {
                return config;
            }
        }
        Self::load_default()
    }

    /// Charge la configuration par défaut livrée avec l'application, sans tenir
    /// compte des choix mémorisés. Un fichier `resources/config/default.json`
    /// placé à côté de l'exécutable peut la remplacer ; sinon la configuration
    /// embarquée dans le binaire est utilisée.
    pub fn load_default() -> Self {
        for candidate in bundled_paths() {
            if let Ok(text) = std::fs::read_to_string(&candidate) {
                if let Ok(config) = serde_json::from_str::<AppConfig>(&text) {
                    return config;
                }
            }
        }
        if let Ok(config) = serde_json::from_str::<AppConfig>(EMBEDDED_DEFAULT) {
            return config;
        }
        Self::default()
    }

    /// Enregistre la configuration dans le fichier utilisateur, afin de
    /// mémoriser les choix (dossier de destination, formats) entre deux
    /// lancements. Les erreurs d'écriture sont ignorées côté appelant.
    pub fn save(&self) -> std::io::Result<()> {
        let path = user_config_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let text = serde_json::to_string_pretty(self)?;
        std::fs::write(path, text)
    }

    /// Met à jour **uniquement** la clé de langue du fichier de configuration
    /// existant, sans toucher aux autres paramètres déjà enregistrés (dossier
    /// de destination, formats).
    ///
    /// Le fichier est relu sous forme de dictionnaire JSON puis seule la clé
    /// `language` est remplacée ; aucun fichier annexe ni registre Windows n'est
    /// utilisé. En cas d'échec (droits insuffisants, support en lecture seule),
    /// l'erreur est remontée à l'appelant, qui conserve alors la langue choisie
    /// en mémoire pour la session.
    pub fn save_language(language: &str) -> std::io::Result<()> {
        let path = user_config_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        // Relecture du contenu existant : un fichier absent ou illisible repart
        // d'un objet JSON vide, les autres clés restant ainsi préservées quand
        // le fichier existe.
        let mut document: serde_json::Value = std::fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .filter(serde_json::Value::is_object)
            .unwrap_or_else(|| serde_json::Value::Object(serde_json::Map::new()));
        document["language"] = serde_json::Value::String(language.to_string());
        let text = serde_json::to_string_pretty(&document)?;
        std::fs::write(path, text)
    }

    /// Construit l'état initial des cases à cocher de formats.
    ///
    /// Seuls les formats réellement pris en charge peuvent être activés ; à
    /// défaut, seul le format JPEG est coché.
    pub fn format_flags(&self) -> Vec<(CarveFormat, bool)> {
        let enabled: Vec<CarveFormat> = self
            .formats
            .iter()
            .filter_map(|name| format_by_name(name))
            .collect();
        recovery_engine::ALL_FORMATS
            .iter()
            .map(|format| {
                let on = if enabled.is_empty() {
                    *format == CarveFormat::Jpeg
                } else {
                    enabled.contains(format) && format.implemented()
                };
                (*format, on)
            })
            .collect()
    }
}

/// Langue à utiliser au démarrage : celle mémorisée dans la configuration, ou
/// à défaut celle détectée sur le système (« fr » → FR, « es » → ES, sinon EN).
pub fn initial_language() -> Lang {
    let configuration = AppConfig::load();
    Lang::from_code(&configuration.language).unwrap_or_else(Lang::detect)
}

/// Chemin du fichier de configuration de l'utilisateur (écriture autorisée).
pub fn user_config_path() -> PathBuf {
    if let Ok(app_data) = std::env::var("APPDATA") {
        return PathBuf::from(app_data).join("RecoveryRust").join("config.json");
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home)
            .join(".config")
            .join("recoveryrust")
            .join("config.json");
    }
    PathBuf::from("resources/config/default.json")
}

/// Emplacements de la configuration par défaut livrée avec l'application.
fn bundled_paths() -> Vec<PathBuf> {
    let mut paths = vec![PathBuf::from("resources/config/default.json")];
    if let Ok(executable) = std::env::current_exe() {
        if let Some(directory) = executable.parent() {
            paths.push(directory.join("resources/config/default.json"));
        }
    }
    paths
}

/// Convertit un nom de format (extension ou nom usuel) en [`CarveFormat`].
pub fn format_by_name(name: &str) -> Option<CarveFormat> {
    let normalized = name.trim().trim_start_matches('.').to_ascii_lowercase();
    recovery_engine::ALL_FORMATS.iter().copied().find(|format| {
        format.extension() == normalized
            || (*format == CarveFormat::Jpeg && normalized == "jpeg")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_format_names() {
        assert_eq!(format_by_name("jpg"), Some(CarveFormat::Jpeg));
        assert_eq!(format_by_name(".JPEG"), Some(CarveFormat::Jpeg));
        assert_eq!(format_by_name("png"), Some(CarveFormat::Png));
        assert_eq!(format_by_name("inconnu"), None);
    }

    #[test]
    fn default_flags_enable_jpeg() {
        let config = AppConfig::default();
        let flags = config.format_flags();
        let enabled: Vec<CarveFormat> = flags
            .iter()
            .filter(|(_, on)| *on)
            .map(|(format, _)| *format)
            .collect();
        // Par défaut, seul le JPEG est activé (le PNG reste un choix à part).
        assert_eq!(enabled, vec![CarveFormat::Jpeg]);
    }
}
