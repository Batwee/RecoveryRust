//! Rapports de progression et interruption propre des analyses.

use crate::RecoveredFile;

/// Canal de remontée d'information vers l'interface.
///
/// Le moteur appelle ces méthodes au fil de l'analyse. L'implémentation peut
/// stocker les valeurs dans des compteurs atomiques partagés, sans bloquer le
/// moteur.
pub trait ProgressReporter {
    /// Signale l'avancement en octets.
    fn on_progress(&self, scanned: u64, total: u64);
    /// Signale un fichier récupéré.
    fn on_recovered(&self, file: &RecoveredFile);
    /// Indique si l'analyse doit s'interrompre.
    fn is_cancelled(&self) -> bool;
}

/// Rapporteur inerte (utile pour les tests).
pub struct NullReporter;

impl ProgressReporter for NullReporter {
    fn on_progress(&self, _scanned: u64, _total: u64) {}
    fn on_recovered(&self, _file: &RecoveredFile) {}
    fn is_cancelled(&self) -> bool {
        false
    }
}
