//! interface — état de l'application RecoveryRust et intégration `eframe`.

pub mod config;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use eframe::egui;
use recovery_engine::{CarveConfig, CarveFormat, CarveSummary, ProgressReporter, RecoveredFile};

use crate::components::{self, Icon};
use crate::i18n::{self, Lang, Strings};
use crate::theme;

/// Titre de l'application.
pub const APP_TITLE: &str = "RecoveryRust";

/// Version affichée de l'application.
pub const APP_VERSION: &str = "1.2.0";

/// Auteur du projet.
pub const AUTHOR_NAME: &str = "Baptiste GARAY";

/// Adresse du dépôt GitHub public du projet.
pub const GITHUB_URL: &str = "https://github.com/Batwee/RecoveryRust";

/// Adresse de la page de don (vide tant qu'elle n'est pas prête).
pub const DONATE_URL: &str = "";

/// CV / portfolio en ligne de l'auteur (affiché dans « À propos » en français).
pub const CV_URL: &str = "https://batwee.github.io/baptiste-garay/";

/// Nombre d'étapes du parcours guidé de récupération.
pub const STEP_COUNT: usize = 4;

/// État d'une analyse.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ScanState {
    /// Aucune analyse en cours.
    Idle,
    /// Analyse en cours.
    Running,
    /// Analyse terminée.
    Finished,
    /// Analyse en échec.
    Failed,
}

/// Onglet actif dans la barre latérale.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    /// Page d'accueil.
    Home,
    /// Parcours guidé de récupération.
    Recovery,
    /// Paramètres.
    Settings,
    /// À propos.
    About,
}

/// Progression partagée entre le fil d'analyse et l'interface.
pub struct SharedProgress {
    state: Mutex<ScanState>,
    message: Mutex<String>,
    total: AtomicU64,
    scanned: AtomicU64,
    found: AtomicU64,
    files: Mutex<Vec<RecoveredFile>>,
    summary: Mutex<Option<CarveSummary>>,
}

impl SharedProgress {
    fn new() -> Self {
        Self {
            state: Mutex::new(ScanState::Idle),
            message: Mutex::new(String::new()),
            total: AtomicU64::new(0),
            scanned: AtomicU64::new(0),
            found: AtomicU64::new(0),
            files: Mutex::new(Vec::new()),
            summary: Mutex::new(None),
        }
    }

    /// État courant.
    pub fn state(&self) -> ScanState {
        *self.state.lock().unwrap()
    }

    /// Message d'état.
    pub fn message(&self) -> String {
        self.message.lock().unwrap().clone()
    }

    /// Octets parcourus.
    pub fn scanned(&self) -> u64 {
        self.scanned.load(Ordering::Relaxed)
    }

    /// Taille totale de la source.
    pub fn total(&self) -> u64 {
        self.total.load(Ordering::Relaxed)
    }

    /// Nombre de fichiers extraits.
    pub fn found(&self) -> u64 {
        self.found.load(Ordering::Relaxed)
    }

    /// Fraction d'avancement (0.0 à 1.0), ou `None` si inconnue.
    pub fn fraction(&self) -> Option<f32> {
        let total = self.total();
        if total == 0 {
            None
        } else {
            Some((self.scanned() as f32 / total as f32).clamp(0.0, 1.0))
        }
    }

    /// Copie des `limit` derniers fichiers récupérés.
    pub fn recent_files(&self, limit: usize) -> Vec<RecoveredFile> {
        let files = self.files.lock().unwrap();
        let start = files.len().saturating_sub(limit);
        files[start..].to_vec()
    }

    /// Bilan de l'analyse, s'il est disponible.
    pub fn summary(&self) -> Option<CarveSummary> {
        self.summary.lock().unwrap().clone()
    }
}

/// Rapporteur reliant le moteur à la progression partagée.
struct EngineReporter {
    shared: Arc<SharedProgress>,
    cancel: Arc<AtomicBool>,
}

impl ProgressReporter for EngineReporter {
    fn on_progress(&self, scanned: u64, total: u64) {
        self.shared.scanned.store(scanned, Ordering::Relaxed);
        if total > 0 {
            self.shared.total.store(total, Ordering::Relaxed);
        }
    }

    fn on_recovered(&self, file: &RecoveredFile) {
        let mut files = self.shared.files.lock().unwrap();
        files.push(file.clone());
        self.shared.found.store(files.len() as u64, Ordering::Relaxed);
    }

    fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

/// Pilote d'analyse : exécute le moteur dans un fil dédié.
pub struct ScanController {
    shared: Arc<SharedProgress>,
    cancel: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl ScanController {
    /// Crée un pilote inactif.
    pub fn new() -> Self {
        Self {
            shared: Arc::new(SharedProgress::new()),
            cancel: Arc::new(AtomicBool::new(false)),
            handle: None,
        }
    }

    /// Progression partagée.
    pub fn shared(&self) -> &Arc<SharedProgress> {
        &self.shared
    }

    /// Vrai si une analyse est en cours.
    pub fn is_running(&self) -> bool {
        self.shared.state() == ScanState::Running
    }

    /// Démarre une analyse dans un fil dédié.
    pub fn start(&mut self, config: CarveConfig, strings: &'static Strings) {
        self.shared = Arc::new(SharedProgress::new());
        self.cancel = Arc::new(AtomicBool::new(false));
        *self.shared.state.lock().unwrap() = ScanState::Running;
        *self.shared.message.lock().unwrap() = strings.status_scanning.to_string();

        let shared = Arc::clone(&self.shared);
        let cancel = Arc::clone(&self.cancel);
        self.handle = Some(thread::spawn(move || {
            let reporter = EngineReporter {
                shared: Arc::clone(&shared),
                cancel,
            };
            match recovery_engine::carve(&config, &reporter) {
                Ok(summary) => {
                    let prefix = if summary.cancelled {
                        strings.scan_interrupted
                    } else {
                        strings.scan_done
                    };
                    let message = i18n::fill(
                        strings.scan_summary,
                        &[
                            &summary.files_found.to_string(),
                            &summary.files_set_aside.to_string(),
                            &summary.files_partial.to_string(),
                            &summary.duplicates_removed.to_string(),
                            &summary.files_discarded.to_string(),
                        ],
                    );
                    *shared.summary.lock().unwrap() = Some(summary);
                    *shared.message.lock().unwrap() = format!("{prefix} : {message}");
                    *shared.state.lock().unwrap() = ScanState::Finished;
                }
                Err(error) => {
                    *shared.message.lock().unwrap() =
                        i18n::fill(strings.scan_failed, &[&error.to_string()]);
                    *shared.state.lock().unwrap() = ScanState::Failed;
                }
            }
        }));
    }

    /// Demande une interruption propre.
    pub fn stop(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl Default for ScanController {
    fn default() -> Self {
        Self::new()
    }
}

/// Application RecoveryRust.
pub struct RecoveryRustApp {
    pub(crate) tab: Tab,
    pub(crate) step: usize,
    pub(crate) sources: Vec<disk_engine::Source>,
    pub(crate) selected_source: usize,
    pub(crate) destination: String,
    pub(crate) formats: Vec<(CarveFormat, bool)>,
    pub(crate) controller: ScanController,
    pub(crate) notice: String,
    /// Message d'information affiché dans l'encart de soutien (« À propos »).
    pub(crate) support_notice: String,
    /// Vrai lorsqu'une demande d'arrêt attend confirmation de l'utilisateur.
    confirm_stop: bool,
    /// Vrai une fois les disques physiques sondés (sonde différée, à la demande).
    physical_probed: bool,
    /// Langue active de l'interface.
    pub(crate) lang: Lang,
    /// Message du résultat de la dernière action post-scan (renommage).
    pub(crate) postscan_notice: String,
}

impl RecoveryRustApp {
    /// Construit l'application.
    pub fn new(creation_context: &eframe::CreationContext<'_>) -> Self {
        // Colore la barre de titre de la fenêtre aux teintes de l'interface.
        theme::apply_window_frame(creation_context);
        let configuration = config::AppConfig::load();
        // Langue mémorisée si elle existe, sinon détectée sur le système
        // (« fr » → FR, « es » → ES, sinon EN).
        let lang = config::initial_language();
        // Premier lancement : aucune langue n'était enregistrée, on mémorise la
        // langue détectée. Une écriture impossible (droits insuffisants, support
        // en lecture seule) n'empêche pas l'application de démarrer : la langue
        // reste active en mémoire pour la session.
        if Lang::from_code(&configuration.language).is_none() {
            let _ = config::AppConfig::save_language(lang.code());
        }
        // Au démarrage, on ne liste que les volumes montés : aucun handle sur
        // `\\.\PhysicalDrive…` n'est ouvert, donc aucun comportement assimilable
        // à une sonde d'évasion de défense n'a lieu au lancement. Les disques
        // physiques sont détectés plus tard, à la demande (voir
        // `ensure_physical_disks`).
        let sources = disk_engine::enumerate_volumes();
        // On présélectionne un disque autre que le disque système (`C:`) : l'outil
        // cible en priorité un support externe ou corrompu.
        let selected_source = disk_engine::default_source_index(&sources);
        Self {
            tab: Tab::Home,
            step: 0,
            sources,
            selected_source,
            destination: configuration.destination.clone(),
            formats: configuration.format_flags(),
            controller: ScanController::new(),
            notice: String::new(),
            support_notice: String::new(),
            confirm_stop: false,
            physical_probed: false,
            lang,
            postscan_notice: String::new(),
        }
    }

    /// Ajoute les disques physiques à la liste, **une seule fois et à la
    /// demande** (lorsque l'utilisateur ouvre le parcours de récupération).
    ///
    /// Éviter cette sonde au démarrage supprime l'accès direct au disque avant
    /// toute action de l'utilisateur. Les fonctionnalités et la vitesse restent
    /// inchangées : la liste complète est disponible dès l'ouverture de l'étape
    /// de sélection.
    pub(crate) fn ensure_physical_disks(&mut self) {
        if self.physical_probed {
            return;
        }
        self.physical_probed = true;

        let physical = disk_engine::enumerate_physical_disks();
        if physical.is_empty() {
            return;
        }
        // L'ordre habituel est conservé : disques physiques d'abord, volumes ensuite.
        let mut merged = physical;
        merged.append(&mut self.sources);
        self.sources = merged;
        // Recalcule la présélection (priorité à un support non-système).
        self.selected_source = disk_engine::default_source_index(&self.sources);
    }

    /// Rafraîchit la liste des sources détectées (action explicite de l'utilisateur).
    pub(crate) fn refresh_sources(&mut self) {
        self.sources = disk_engine::enumerate_sources();
        self.physical_probed = true;
        // Un support fraîchement branché (souvent externe) devient la sélection.
        self.selected_source = disk_engine::default_source_index(&self.sources);
    }

    /// Chemin de la source sélectionnée.
    pub(crate) fn selected_source_path(&self) -> String {
        self.sources
            .get(self.selected_source)
            .map(|source| source.path.clone())
            .unwrap_or_default()
    }

    /// Formats activés.
    pub(crate) fn selected_formats(&self) -> Vec<CarveFormat> {
        self.formats
            .iter()
            .filter(|(_, enabled)| *enabled)
            .map(|(format, _)| *format)
            .collect()
    }

    /// Libellés de l'interface dans la langue active.
    pub(crate) fn strings(&self) -> &'static Strings {
        self.lang.strings()
    }

    /// Change la langue de l'interface et tente de la mémoriser.
    ///
    /// Si l'écriture échoue (droits insuffisants, support en lecture seule), la
    /// langue choisie reste active en mémoire pour la session : l'application
    /// ne plante pas et continue de fonctionner normalement.
    pub(crate) fn set_language(&mut self, lang: Lang) {
        self.lang = lang;
        let _ = config::AppConfig::save_language(lang.code());
    }

    /// Mémorise la configuration courante (dossier de destination et formats)
    /// pour la retrouver au prochain lancement.
    pub(crate) fn persist_config(&self) {
        let formats: Vec<String> = self
            .formats
            .iter()
            .filter(|(_, enabled)| *enabled)
            .map(|(format, _)| format.extension().to_string())
            .collect();
        let configuration = config::AppConfig {
            destination: self.destination.trim().to_string(),
            formats,
            language: self.lang.code().to_string(),
        };
        let _ = configuration.save();
    }

    /// Démarre une analyse à partir des choix de l'utilisateur.
    pub(crate) fn start_recovery(&mut self) {
        if self.controller.is_running() {
            return;
        }

        let strings = self.strings();
        let source = self.selected_source_path();
        if source.is_empty() {
            self.notice = strings.notice_no_source.to_string();
            return;
        }

        let destination = self.destination.trim();
        if destination.is_empty() {
            self.notice = strings.notice_no_destination.to_string();
            return;
        }

        let formats = self.selected_formats();
        if formats.is_empty() {
            self.notice = strings.notice_no_format.to_string();
            return;
        }

        let session = PathBuf::from(destination).join(session_folder_name());
        if let Err(error) = std::fs::create_dir_all(&session) {
            self.notice = i18n::fill(
                strings.notice_create_dir,
                &[&session.display().to_string(), &error.to_string()],
            );
            return;
        }

        // Mémorise le dossier choisi (à l'intérieur duquel un sous-dossier
        // horodaté vient d'être créé) pour le prochain lancement.
        self.persist_config();

        self.notice.clear();
        self.postscan_notice.clear();
        let config = CarveConfig {
            source: PathBuf::from(source),
            destination: session,
            formats,
            ..Default::default()
        };
        self.controller.start(config, strings);
    }
}

impl RecoveryRustApp {
    /// Barre supérieure : logo, titre et navigation horizontale.
    fn top_bar(&mut self, ui: &mut egui::Ui) {
        let strings = self.strings();
        ui.horizontal(|ui| {
            components::logo(ui, 30.0);
            ui.add_space(10.0);
            ui.label(egui::RichText::new(APP_TITLE).size(18.0).strong().color(theme::TEXT));
            ui.add_space(6.0);
            components::badge(ui, &format!("v{APP_VERSION}"), theme::VIOLET);

            // Navigation alignée à droite ; l'ordre d'ajout est inversé par la
            // mise en page droite-à-gauche.
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let tabs = [
                    (Tab::About, Icon::About, strings.tab_about),
                    (Tab::Settings, Icon::Settings, strings.tab_settings),
                    (Tab::Recovery, Icon::Recovery, strings.tab_recovery),
                    (Tab::Home, Icon::Home, strings.tab_home),
                ];
                for (tab, icon, label) in tabs {
                    if components::nav_tab(ui, self.tab == tab, icon, label).clicked() {
                        self.tab = tab;
                    }
                    ui.add_space(4.0);
                }
            });
        });
    }

    /// Barre d'état inférieure : indicateur et navigation d'étapes.
    fn status_bar(&mut self, ui: &mut egui::Ui) {
        let strings = self.strings();
        ui.horizontal(|ui| {
            let running = self.controller.is_running();
            let has_summary = self.controller.shared().summary().is_some();
            let (color, text) = if running {
                (theme::ACCENT, strings.status_scanning.to_string())
            } else {
                match self.controller.shared().state() {
                    ScanState::Failed => (theme::DANGER, strings.status_failed.to_string()),
                    _ if has_summary => (theme::SUCCESS, strings.status_done.to_string()),
                    _ if self.tab == Tab::Recovery => (
                        theme::SUCCESS,
                        i18n::fill(
                            strings.status_ready_step,
                            &[&(self.step + 1).to_string(), &STEP_COUNT.to_string()],
                        ),
                    ),
                    _ => (theme::SUCCESS, strings.status_ready_idle.to_string()),
                }
            };

            let (dot, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
            ui.painter().circle_filled(dot.center(), 5.0, color);
            ui.label(egui::RichText::new(text).color(theme::TEXT_WEAK).size(13.0));

            if self.tab == Tab::Recovery {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let last = self.step + 1 >= STEP_COUNT;
                    if last {
                        // Dernière étape : le contrôle de lancement / arrêt remplace
                        // le bouton « Suivant ».
                        self.run_control(ui);
                    } else {
                        let next = ui.add(
                            egui::Button::new(
                                egui::RichText::new(strings.action_next)
                                    .strong()
                                    .color(egui::Color32::WHITE),
                            )
                            .fill(theme::ACCENT)
                            .min_size(egui::vec2(130.0, 34.0)),
                        );
                        if next.clicked() {
                            self.step = (self.step + 1).min(STEP_COUNT - 1);
                        }
                    }
                    let previous = ui.add_enabled(
                        self.step > 0,
                        egui::Button::new(
                            egui::RichText::new(strings.action_previous).color(theme::TEXT),
                        )
                        .fill(theme::BG_CARD_HOVER)
                        .min_size(egui::vec2(130.0, 34.0)),
                    );
                    if previous.clicked() {
                        self.step = self.step.saturating_sub(1);
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(strings.action_cancel).color(theme::TEXT_WEAK),
                            )
                            .fill(egui::Color32::TRANSPARENT)
                            .min_size(egui::vec2(90.0, 34.0)),
                        )
                        .clicked()
                    {
                        if running {
                            // Évite d'interrompre par erreur : demande confirmation.
                            self.confirm_stop = true;
                        } else {
                            self.tab = Tab::Home;
                            self.step = 0;
                        }
                    }
                });
            }
        });
    }

    /// Contrôle de lancement / arrêt affiché à la dernière étape, dans la barre
    /// inférieure. Le bouton principal évolue selon l'état de l'analyse :
    /// « Lancer » au repos, « Arrêter » (rouge) pendant le scan, puis
    /// « Ouvrir le dossier de destination » / « Nouvelle récupération » une fois
    /// le traitement terminé.
    fn run_control(&mut self, ui: &mut egui::Ui) {
        let strings = self.strings();
        let running = self.controller.is_running();
        let summary = self.controller.shared().summary();

        if running {
            if ui
                .add(
                    egui::Button::new(
                        egui::RichText::new(strings.action_stop)
                            .strong()
                            .color(egui::Color32::WHITE),
                    )
                    .fill(theme::DANGER)
                    .min_size(egui::vec2(180.0, 34.0)),
                )
                .clicked()
            {
                self.confirm_stop = true;
            }
        } else if let Some(summary) = summary {
            // Analyse terminée : ouvrir les résultats ou repartir de zéro.
            if ui
                .add(
                    egui::Button::new(
                        egui::RichText::new(strings.action_open_dest)
                            .strong()
                            .color(egui::Color32::WHITE),
                    )
                    .fill(theme::ACCENT)
                    .min_size(egui::vec2(240.0, 34.0)),
                )
                .clicked()
            {
                components::open_in_file_manager(&summary.output_dir);
            }
            if ui
                .add(
                    egui::Button::new(
                        egui::RichText::new(strings.action_new_recovery).color(theme::TEXT),
                    )
                    .fill(theme::BG_CARD_HOVER)
                    .min_size(egui::vec2(180.0, 34.0)),
                )
                .clicked()
            {
                self.controller = ScanController::new();
                self.notice.clear();
                self.postscan_notice.clear();
                self.step = 0;
            }
        } else if ui
            .add(
                egui::Button::new(
                    egui::RichText::new(strings.action_start)
                        .strong()
                        .color(egui::Color32::WHITE),
                )
                .fill(theme::ACCENT)
                .min_size(egui::vec2(200.0, 34.0)),
            )
            .clicked()
        {
            self.start_recovery();
        }
    }

    /// Boîte de dialogue de confirmation avant d'interrompre l'analyse.
    fn stop_confirmation(&mut self, ctx: &egui::Context) {
        if !self.confirm_stop {
            return;
        }

        let strings = self.strings();
        let mut open = true;
        let mut decision: Option<bool> = None;
        egui::Window::new(strings.confirm_stop_title)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new(strings.confirm_stop_body).color(theme::TEXT),
                );
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(strings.confirm_stop_yes)
                                    .strong()
                                    .color(egui::Color32::WHITE),
                            )
                            .fill(theme::DANGER)
                            .min_size(egui::vec2(130.0, 34.0)),
                        )
                        .clicked()
                    {
                        decision = Some(true);
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(strings.confirm_stop_no).color(theme::TEXT),
                            )
                            .fill(theme::BG_CARD_HOVER)
                            .min_size(egui::vec2(160.0, 34.0)),
                        )
                        .clicked()
                    {
                        decision = Some(false);
                    }
                });
            });

        match decision {
            Some(true) => {
                self.controller.stop();
                self.confirm_stop = false;
            }
            Some(false) => self.confirm_stop = false,
            None => {
                if !open {
                    self.confirm_stop = false;
                }
            }
        }
    }
}

impl eframe::App for RecoveryRustApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.controller.is_running() {
            ctx.request_repaint_after(Duration::from_millis(200));
        }

        theme::apply(ctx);

        let style = ctx.style();

        // Couche 1 (haut) : barre supérieure — logo, titre et navigation.
        egui::TopBottomPanel::top("barre_superieure")
            .frame(
                egui::Frame::side_top_panel(&style)
                    .fill(theme::BG_SIDEBAR)
                    .inner_margin(egui::Margin::symmetric(18.0, 8.0)),
            )
            .show(ctx, |ui| self.top_bar(ui));

        // Couche 1 (bas) : barre inférieure, de même couleur que la barre du haut.
        egui::TopBottomPanel::bottom("barre_inferieure")
            .frame(
                egui::Frame::side_top_panel(&style)
                    .fill(theme::BG_SIDEBAR)
                    .inner_margin(egui::Margin::symmetric(18.0, 10.0)),
            )
            .show(ctx, |ui| self.status_bar(ui));

        // Couche 2 : zone centrale au fond plus sombre, qui accueille les blocs.
        egui::CentralPanel::default()
            .frame(
                egui::Frame::central_panel(&style)
                    .fill(theme::BG_APP)
                    .inner_margin(egui::Margin::symmetric(22.0, 18.0)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.tab {
                        Tab::Home => crate::pages::home_page(self, ui),
                        Tab::Recovery => crate::pages::recovery_page(self, ui),
                        Tab::Settings => crate::pages::settings_page(self, ui),
                        Tab::About => crate::pages::about_page(self, ui),
                    });
            });

        // Affichée en dernier pour apparaître au-dessus des autres panneaux.
        self.stop_confirmation(ctx);
    }
}

/// Nom de dossier horodaté : `AAAAMMJJ.recovery.h.min.sec`.
fn session_folder_name() -> String {
    let (year, month, day, hour, minute, second) = local_datetime();
    format!("{year:04}{month:02}{day:02}.recovery.{hour:02}.{minute:02}.{second:02}")
}

#[cfg(windows)]
fn local_datetime() -> (u16, u16, u16, u16, u16, u16) {
    #[repr(C)]
    struct SystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetLocalTime(system_time: *mut SystemTime);
    }

    let mut value: SystemTime = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut value) };
    (
        value.year,
        value.month,
        value.day,
        value.hour,
        value.minute,
        value.second,
    )
}

#[cfg(not(windows))]
fn local_datetime() -> (u16, u16, u16, u16, u16, u16) {
    use std::time::{SystemTime, UNIX_EPOCH};

    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let days = (seconds / 86_400) as i64;
    let remainder = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    (
        year as u16,
        month as u16,
        day as u16,
        (remainder / 3600) as u16,
        ((remainder % 3600) / 60) as u16,
        (remainder % 60) as u16,
    )
}

/// Conversion jours → (année, mois, jour), algorithme de Howard Hinnant.
#[cfg(not(windows))]
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}
