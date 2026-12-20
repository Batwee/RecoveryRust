//! pages — écrans de RecoveryRust : Accueil, Récupération (parcours guidé),
//! Paramètres et À propos.

use eframe::egui::{self, Align2, Color32, FontId, RichText};
use recovery_engine::{CarveFormat, FormatCategory, IntegrityStatus};

use crate::components::{self, card, human_size, open_in_file_manager, stat, step_title, TriState};
use crate::i18n::{self, Lang, Strings};
use crate::interface::{
    config::AppConfig, RecoveryRustApp, ScanState, Tab, APP_TITLE, APP_VERSION, AUTHOR_NAME,
    CV_URL, DONATE_URL, GITHUB_URL, STEP_COUNT,
};
use crate::theme;

/// Libellés des étapes du parcours guidé, selon la langue active.
fn step_labels(strings: &Strings) -> [&'static str; STEP_COUNT] {
    [
        strings.step_device,
        strings.step_formats,
        strings.step_destination,
        strings.step_progress,
    ]
}

/// Nombre de fichiers affichés dans le journal des résultats.
const MAX_LISTED_FILES: usize = 200;

// --- Accueil ---------------------------------------------------------------

/// Page d'accueil : présentation de l'application.
pub fn home_page(app: &mut RecoveryRustApp, ui: &mut egui::Ui) {
    let strings = app.strings();
    ui.add_space(6.0);
    card(ui, |ui| {
        ui.horizontal(|ui| {
            components::logo(ui, 76.0);
            ui.add_space(16.0);
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(APP_TITLE).size(30.0).strong().color(theme::TEXT));
                    ui.add_space(6.0);
                    components::badge(
                        ui,
                        &format!("v{APP_VERSION} • {}", strings.powered_by),
                        theme::VIOLET,
                    );
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new(strings.home_tagline)
                        .size(14.0)
                        .color(theme::TEXT_WEAK),
                );
            });
        });
        ui.add_space(18.0);
        if ui
            .add(
                egui::Button::new(RichText::new(strings.home_start).strong().color(Color32::WHITE))
                    .fill(theme::ACCENT)
                    .min_size(egui::vec2(250.0, 42.0)),
            )
            .clicked()
        {
            app.tab = Tab::Recovery;
            app.step = 0;
        }
    });

    ui.add_space(14.0);

    let features = [
        (strings.feat1_title, strings.feat1_text),
        (strings.feat2_title, strings.feat2_text),
        (strings.feat3_title, strings.feat3_text),
    ];
    // Les trois cartes tiennent côte à côte tant que la fenêtre est assez large.
    // En dessous d'un seuil, elles sont empilées verticalement pour rester
    // lisibles dans une fenêtre réduite (texte jamais coupé).
    let spacing = 12.0;
    let margin = 16.0;
    let border = 1.0;
    let total = ui.available_width();
    // Largeur utile d'une carte si les trois sont côte à côte (marges et
    // bordures retirées) : c'est dans cet espace que le texte devra se replier.
    let side_by_side = (total - spacing * 2.0) / 3.0 - margin * 2.0 - border * 2.0;
    if side_by_side >= 130.0 {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = spacing;
            for (title, text) in features.iter() {
                feature_card(ui, title, text, side_by_side, margin);
            }
        });
    } else {
        let width = (total - margin * 2.0 - border * 2.0).max(80.0);
        for (title, text) in features.iter() {
            feature_card(ui, title, text, width, margin);
            ui.add_space(spacing);
        }
    }
}

/// Carte de fonctionnalité de la page d'accueil (titre + description).
///
/// Le texte est empilé verticalement et explicitement replié (`wrap`) sur la
/// largeur de la carte : sur une fenêtre intermédiaire, la description ne
/// déborde plus hors de la carte ni de l'écran.
fn feature_card(ui: &mut egui::Ui, title: &str, text: &str, width: f32, margin: f32) {
    egui::Frame::none()
        .fill(theme::BG_CARD)
        .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
        .rounding(egui::Rounding::same(theme::R_CARD))
        .inner_margin(egui::Margin::same(margin))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(width);
                ui.add(
                    egui::Label::new(
                        RichText::new(title).size(15.0).strong().color(theme::ACCENT_HOVER),
                    )
                    .wrap(true),
                );
                ui.add_space(6.0);
                ui.add(
                    egui::Label::new(RichText::new(text).size(12.5).color(theme::TEXT_WEAK))
                        .wrap(true),
                );
            });
        });
}

// --- Récupération (parcours guidé) ----------------------------------------

/// Page de récupération : stepper puis étape courante.
pub fn recovery_page(app: &mut RecoveryRustApp, ui: &mut egui::Ui) {
    // La sonde des disques physiques (accès brut) n'a lieu qu'ici, après une
    // action explicite de l'utilisateur — jamais au démarrage de l'application.
    app.ensure_physical_disks();

    let labels = step_labels(app.strings());
    card(ui, |ui| {
        components::stepper(ui, &labels, app.step);
    });
    ui.add_space(14.0);

    match app.step {
        0 => step_device(app, ui),
        1 => step_formats(app, ui),
        2 => step_destination(app, ui),
        _ => step_progress(app, ui),
    }
}

/// Étape 1 : choix du périphérique.
fn step_device(app: &mut RecoveryRustApp, ui: &mut egui::Ui) {
    let strings = app.strings();
    card(ui, |ui| {
        step_title(ui, strings.step1_title, strings.step1_subtitle);
        ui.add_space(14.0);

        if app.sources.is_empty() {
            components::banner(ui, strings.no_device, theme::WARNING);
            ui.add_space(10.0);
        }

        let sources: Vec<disk_engine::Source> = app.sources.clone();
        let selected = app.selected_source;
        let card_width = ((ui.available_width() - 12.0) / 2.0).max(160.0);
        let mut clicked: Option<usize> = None;

        let mut index = 0;
        while index < sources.len() {
            ui.horizontal(|ui| {
                for i in index..(index + 2).min(sources.len()) {
                    if source_card(ui, i == selected, &sources[i], card_width, strings).clicked() {
                        clicked = Some(i);
                    }
                }
            });
            ui.add_space(10.0);
            index += 2;
        }
        if let Some(i) = clicked {
            app.selected_source = i;
        }

        ui.add_space(2.0);
        if ui
            .add(
                egui::Button::new(RichText::new(strings.refresh_disks).color(theme::TEXT))
                    .fill(theme::BG_CARD_HOVER)
                    .min_size(egui::vec2(190.0, 36.0)),
            )
            .clicked()
        {
            app.refresh_sources();
        }

        ui.add_space(14.0);
        components::banner(ui, strings.step1_banner, theme::ACCENT);
    });
}

/// Carte sélectionnable représentant une source : nom du volume, lettre de
/// lecteur, type de support, système de fichiers, capacité et modèle, afin de
/// ne pas se tromper entre deux disques.
fn source_card(
    ui: &mut egui::Ui,
    selected: bool,
    source: &disk_engine::Source,
    width: f32,
    strings: &Strings,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 94.0), egui::Sense::click());
    let hovered = response.hovered();
    let bg = if selected {
        theme::ACCENT_SOFT
    } else if hovered {
        theme::BG_CARD_HOVER
    } else {
        theme::BG_INPUT
    };
    let border = if selected { theme::ACCENT } else { theme::BORDER };

    let painter = ui.painter();
    painter.rect_filled(rect, egui::Rounding::same(theme::R_ITEM), bg);
    painter.rect_stroke(
        rect,
        egui::Rounding::same(theme::R_ITEM),
        egui::Stroke::new(1.0_f32, border),
    );

    let icon_rect = egui::Rect::from_min_size(
        egui::pos2(rect.left() + 16.0, rect.top() + 20.0),
        egui::vec2(22.0, 22.0),
    );
    components::draw_icon(
        painter,
        icon_rect,
        components::Icon::Drive,
        if selected { theme::ACCENT_HOVER } else { theme::TEXT_WEAK },
    );

    // Titre : nom du volume suivi de la lettre de lecteur.
    let name = source.label.trim();
    let title = match (name.is_empty(), drive_letter(&source.path)) {
        (false, Some(letter)) => format!("{name} ({letter})"),
        (false, None) => name.to_string(),
        (true, Some(letter)) => i18n::fill(strings.volume_name, &[&letter]),
        (true, None) => strings.source_kind_label(source.kind).to_string(),
    };

    // Ligne 2 : type de support • système de fichiers • capacité.
    let mut details = vec![source
        .media
        .clone()
        .unwrap_or_else(|| strings.source_kind_label(source.kind).to_string())];
    if let Some(file_system) = &source.file_system {
        details.push(file_system.clone());
    }
    details.push(human_size(source.size));

    // Ligne 3 : modèle / référence du matériel, sinon repère technique.
    let reference = source
        .model
        .clone()
        .unwrap_or_else(|| source.path.clone());

    painter.text(
        egui::pos2(rect.left() + 50.0, rect.top() + 24.0),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(15.0),
        theme::TEXT,
    );
    painter.text(
        egui::pos2(rect.left() + 50.0, rect.top() + 46.0),
        Align2::LEFT_CENTER,
        details.join(" • "),
        FontId::proportional(12.5),
        theme::TEXT_WEAK,
    );
    painter.text(
        egui::pos2(rect.left() + 50.0, rect.top() + 68.0),
        Align2::LEFT_CENTER,
        reference,
        FontId::proportional(11.5),
        theme::TEXT_WEAK,
    );

    if selected {
        let center = egui::pos2(rect.right() - 20.0, rect.top() + 20.0);
        painter.circle_filled(center, 9.0, theme::ACCENT);
        painter.line_segment(
            [center + egui::vec2(-4.0, 0.0), center + egui::vec2(-1.0, 3.5)],
            egui::Stroke::new(2.0_f32, Color32::WHITE),
        );
        painter.line_segment(
            [center + egui::vec2(-1.0, 3.5), center + egui::vec2(4.0, -3.5)],
            egui::Stroke::new(2.0_f32, Color32::WHITE),
        );
    }

    response
}

/// Extrait la lettre de lecteur d'un chemin (« C:\ » → « C: »).
fn drive_letter(path: &str) -> Option<String> {
    let bytes = path.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        Some(format!("{}:", (bytes[0] as char).to_ascii_uppercase()))
    } else {
        None
    }
}

/// Étape 2 : formats à rechercher.
fn step_formats(app: &mut RecoveryRustApp, ui: &mut egui::Ui) {
    let strings = app.strings();
    card(ui, |ui| {
        step_title(ui, strings.step2_title, strings.step2_subtitle);
        ui.add_space(14.0);

        // Raccourci général : un seul bouton qui bascule selon l'état courant
        // (indéterminé dès qu'une sélection partielle est en cours).
        let mut global_any = false;
        let mut global_all = true;
        for (format, enabled) in app.formats.iter() {
            if format.implemented() {
                global_any = true;
                global_all &= *enabled;
            }
        }
        let global_state = if global_any && global_all {
            TriState::Checked
        } else if global_any && app.formats.iter().any(|(format, enabled)| {
            format.implemented() && *enabled
        }) {
            TriState::Indeterminate
        } else {
            TriState::Unchecked
        };

        if components::select_all_button(ui, global_state, strings.select_all, strings.deselect_all)
            .clicked()
        {
            let target = global_state != TriState::Checked;
            for (format, enabled) in app.formats.iter_mut() {
                if format.implemented() {
                    *enabled = target;
                }
            }
        }
        ui.add_space(14.0);

        for category in FormatCategory::ALL {
            // État du type : au moins un format pris en charge, un seul actif,
            // et tous actifs (ou non).
            let mut has_formats = false;
            let mut any_on = false;
            let mut all_on = true;
            for (format, enabled) in app.formats.iter() {
                if format.category() == category && format.implemented() {
                    has_formats = true;
                    any_on |= *enabled;
                    all_on &= *enabled;
                }
            }
            let state = if !any_on {
                TriState::Unchecked
            } else if all_on {
                TriState::Checked
            } else {
                TriState::Indeterminate
            };

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(strings.category_label(category))
                        .size(13.0)
                        .strong()
                        .color(theme::ACCENT_HOVER),
                );
                // Coche à droite du type : sélectionne tout le type (PNG, JPG…).
                if has_formats {
                    ui.add_space(6.0);
                    if components::tri_checkbox(ui, state).clicked() {
                        let target = state != TriState::Checked;
                        for (format, enabled) in app.formats.iter_mut() {
                            if format.category() == category && format.implemented() {
                                *enabled = target;
                            }
                        }
                    }
                }
            });
            ui.add_space(6.0);

            for (format, enabled) in app.formats.iter_mut() {
                if format.category() != category {
                    continue;
                }
                format_row(ui, *format, enabled, strings);
                ui.add_space(6.0);
            }
            ui.add_space(8.0);
        }

        components::banner(ui, strings.step2_banner, theme::ACCENT);
    });
}

/// Ligne de sélection d'un format (les formats non implémentés sont désactivés).
fn format_row(ui: &mut egui::Ui, format: CarveFormat, enabled: &mut bool, strings: &Strings) {
    let implemented = format.implemented();
    egui::Frame::none()
        .fill(theme::BG_INPUT)
        .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
        .rounding(egui::Rounding::same(theme::R_ITEM))
        .inner_margin(egui::Margin::symmetric(14.0, 10.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.add_enabled_ui(implemented, |ui| {
                    ui.checkbox(enabled, RichText::new(strings.format_label(format)).color(theme::TEXT));
                });
                if !implemented {
                    ui.add_space(6.0);
                    ui.label(RichText::new(strings.soon).color(theme::TEXT_WEAK).size(11.5));
                }
            });
        });
}

/// Étape 3 : dossier de destination.
fn step_destination(app: &mut RecoveryRustApp, ui: &mut egui::Ui) {
    let strings = app.strings();
    card(ui, |ui| {
        step_title(ui, strings.step3_title, strings.step3_subtitle);
        ui.add_space(14.0);

        ui.horizontal(|ui| {
            ui.label(RichText::new(strings.save_in).color(theme::TEXT_WEAK));
            ui.add(
                egui::TextEdit::singleline(&mut app.destination)
                    .desired_width(340.0)
                    .hint_text(strings.dest_hint),
            );
            if ui
                .add(
                    egui::Button::new(RichText::new(strings.choose_folder).color(theme::TEXT))
                        .fill(theme::BG_CARD_HOVER)
                        .min_size(egui::vec2(160.0, 30.0)),
                )
                .clicked()
            {
                if let Some(path) = rfd::FileDialog::new().pick_folder() {
                    app.destination = path.display().to_string();
                    // Mémorise le dossier choisi pour le prochain lancement.
                    app.persist_config();
                }
            }
        });

        ui.add_space(12.0);
        components::banner(ui, strings.step3_banner, theme::ACCENT);
    });
}

/// Étape 4 : lancement, progression et résultats.
fn step_progress(app: &mut RecoveryRustApp, ui: &mut egui::Ui) {
    let strings = app.strings();
    let shared = app.controller.shared().clone();

    card(ui, |ui| {
        step_title(ui, strings.step4_title, strings.step4_subtitle);
        ui.add_space(14.0);

        if !app.notice.is_empty() {
            ui.add_space(8.0);
            components::banner(ui, &app.notice, theme::DANGER);
        }

        ui.add_space(14.0);
        let bar_width = ui.available_width();
        match shared.fraction() {
            Some(fraction) => {
                ui.add(egui::ProgressBar::new(fraction).show_percentage().desired_width(bar_width));
            }
            None => {
                ui.add(
                    egui::ProgressBar::new(0.0)
                        .animate(shared.state() == ScanState::Running)
                        .desired_width(bar_width),
                );
            }
        }

        ui.add_space(10.0);
        stat(
            ui,
            strings.scanned,
            format!("{} / {}", human_size(shared.scanned()), human_size(shared.total())),
        );
        stat(ui, strings.files_recovered, shared.found());

        let message = shared.message();
        if !message.is_empty() {
            ui.add_space(6.0);
            ui.label(RichText::new(message).color(theme::TEXT_WEAK).size(12.5));
        }

        if let Some(summary) = shared.summary() {
            ui.add_space(6.0);
            stat(ui, strings.stat_aside, summary.files_set_aside);
            stat(ui, strings.stat_partial, summary.files_partial);
            stat(ui, strings.stat_duplicates, summary.duplicates_removed);
            stat(ui, strings.stat_discarded, summary.files_discarded);
            stat(ui, strings.stat_duration, format!("{:.1} s", summary.elapsed_ms as f64 / 1000.0));
            ui.add_space(10.0);
            if ui
                .add(
                    egui::Button::new(RichText::new(strings.open_results).color(theme::TEXT))
                        .fill(theme::BG_CARD_HOVER)
                        .min_size(egui::vec2(240.0, 34.0)),
                )
                .clicked()
            {
                open_in_file_manager(&summary.output_dir);
            }

            // Actions post-scan : proposées après le scan (ou à son arrêt), sous
            // la barre de progression. Chaque action n'apparaît que si plus de
            // cinq fichiers concernés ont été récupérés, et tout se fait au clic
            // dans la page (aucune fenêtre modale).
            let offer_docs =
                summary.files_documents > recovery_engine::postscan::RENAME_DOCUMENTS_MIN;
            let offer_photos =
                summary.files_jpeg > recovery_engine::postscan::EXIF_RENAME_MIN_JPEG;
            if offer_docs || offer_photos {
                ui.add_space(12.0);
                ui.separator();
                ui.add_space(6.0);
                ui.label(RichText::new(strings.postscan_title).strong().color(theme::TEXT));
                ui.add_space(6.0);

                // Renommage des documents d'après leur titre interne.
                if offer_docs {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(strings.doc_rename_action).color(theme::TEXT),
                            )
                            .fill(theme::BG_CARD_HOVER)
                            .min_size(egui::vec2(320.0, 34.0)),
                        )
                        .clicked()
                    {
                        app.postscan_notice =
                            match recovery_engine::postscan::rename_documents(&summary.output_dir) {
                                Ok(outcome) => i18n::fill(
                                    strings.doc_rename_result,
                                    &[&outcome.renamed.to_string()],
                                ),
                                Err(error) => {
                                    i18n::fill(strings.postscan_error, &[&error.to_string()])
                                }
                            };
                    }
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(strings.doc_rename_hint)
                            .color(theme::TEXT_WEAK)
                            .size(12.0),
                    );
                    ui.add_space(10.0);
                }

                // Renommage des photos par date EXIF (tri chronologique).
                if offer_photos {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(strings.exif_rename_action).color(theme::TEXT),
                            )
                            .fill(theme::BG_CARD_HOVER)
                            .min_size(egui::vec2(320.0, 34.0)),
                        )
                        .clicked()
                    {
                        app.postscan_notice =
                            match recovery_engine::postscan::rename_by_exif(&summary.output_dir) {
                                Ok(outcome) => i18n::fill(
                                    strings.postscan_result,
                                    &[&outcome.renamed.to_string()],
                                ),
                                Err(error) => {
                                    i18n::fill(strings.postscan_error, &[&error.to_string()])
                                }
                            };
                    }
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(strings.exif_rename_hint)
                            .color(theme::TEXT_WEAK)
                            .size(12.0),
                    );
                }

                if !app.postscan_notice.is_empty() {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(&app.postscan_notice)
                            .color(theme::SUCCESS)
                            .size(12.5),
                    );
                }
            }
        }

        let files = shared.recent_files(MAX_LISTED_FILES);
        if !files.is_empty() {
            ui.add_space(12.0);
            ui.separator();
            ui.add_space(6.0);
            ui.label(RichText::new(strings.last_files).strong().color(theme::TEXT));
            ui.add_space(6.0);
            egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                for file in &files {
                    let color = match file.status {
                        IntegrityStatus::Verified => theme::SUCCESS,
                        IntegrityStatus::Incomplete => theme::WARNING,
                        IntegrityStatus::Suspect => theme::DANGER,
                    };
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&file.name).monospace().color(theme::TEXT));
                        ui.label(RichText::new(human_size(file.size)).color(theme::TEXT_WEAK).size(12.0));
                        ui.label(RichText::new(strings.status_label(file.status)).color(color).size(12.0));
                        ui.label(
                            RichText::new(short_hash(&file.sha256))
                                .monospace()
                                .color(theme::TEXT_WEAK)
                                .size(11.0),
                        );
                    });
                }
            });
        }
    });
}

// --- Paramètres ------------------------------------------------------------

/// Page des paramètres : valeurs par défaut de la configuration.
pub fn settings_page(app: &mut RecoveryRustApp, ui: &mut egui::Ui) {
    let strings = app.strings();
    ui.add_space(6.0);
    card(ui, |ui| {
        step_title(ui, strings.settings_title, strings.settings_subtitle);
        ui.add_space(14.0);

        // Sélecteur de langue : la modification ne touche que la clé de langue
        // du fichier de configuration ; les autres réglages sont préservés.
        // Le retour à la ligne automatique (wrapped) garde les dix langues
        // visibles quelle que soit la largeur de la fenêtre.
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(strings.language_label).color(theme::TEXT_WEAK).size(13.0));
            let mut chosen = app.lang;
            for language in Lang::ALL {
                let active = language == app.lang;
                let text = RichText::new(language.label()).color(if active {
                    theme::ACCENT_HOVER
                } else {
                    theme::TEXT
                });
                if ui.selectable_label(active, text).clicked() {
                    chosen = language;
                }
            }
            if chosen != app.lang {
                app.set_language(chosen);
            }
        });

        ui.add_space(14.0);

        stat(
            ui,
            strings.stat_dest_default,
            if app.destination.is_empty() {
                strings.no_dest.to_string()
            } else {
                app.destination.clone()
            },
        );

        let formats: Vec<&str> = app
            .formats
            .iter()
            .filter(|(_, enabled)| *enabled)
            .map(|(format, _)| strings.format_label(*format))
            .collect();
        stat(
            ui,
            strings.stat_formats_default,
            if formats.is_empty() {
                strings.value_none.to_string()
            } else {
                formats.join(", ")
            },
        );
        stat(
            ui,
            strings.stat_config_file,
            crate::interface::config::user_config_path().display().to_string(),
        );

        ui.add_space(14.0);
        components::banner(ui, strings.settings_banner, theme::ACCENT);

        ui.add_space(14.0);
        if ui
            .add(
                egui::Button::new(RichText::new(strings.reset_button).color(theme::TEXT))
                    .fill(theme::BG_CARD_HOVER)
                    .min_size(egui::vec2(300.0, 38.0)),
            )
            .clicked()
        {
            let configuration = AppConfig::load_default();
            app.destination = configuration.destination.clone();
            app.formats = configuration.format_flags();
        }
    });
}

// --- À propos --------------------------------------------------------------

/// Page « À propos » : informations sur l'application.
pub fn about_page(app: &mut RecoveryRustApp, ui: &mut egui::Ui) {
    let strings = app.strings();
    ui.add_space(6.0);
    card(ui, |ui| {
        ui.horizontal(|ui| {
            components::logo(ui, 64.0);
            ui.add_space(16.0);
            ui.vertical(|ui| {
                ui.label(RichText::new(APP_TITLE).size(24.0).strong().color(theme::TEXT));
                ui.add_space(2.0);
                components::badge(
                    ui,
                    &format!("v{APP_VERSION} • {}", strings.powered_by),
                    theme::VIOLET,
                );
            });
        });

        ui.add_space(18.0);
        ui.label(RichText::new(strings.about_text).size(13.0).color(theme::TEXT_WEAK));

        ui.add_space(12.0);
        ui.label(RichText::new(strings.about_credit).size(13.0).color(theme::TEXT_WEAK));

        // Lien cliquable vers le CV de l'auteur : renseigné uniquement dans la
        // version française (voir `about_cv` dans l'i18n).
        if !strings.about_cv.is_empty() {
            ui.add_space(6.0);
            ui.hyperlink_to(
                RichText::new(strings.about_cv).size(13.0).color(theme::ACCENT),
                CV_URL,
            );
        }

        ui.add_space(16.0);
        stat(ui, strings.about_author, AUTHOR_NAME);
        stat(ui, strings.about_language, "100 % Rust");
        stat(ui, strings.about_ui, "eframe / egui");
        stat(ui, strings.about_license, "GPL-2.0-or-later");
        stat(ui, strings.about_analysis, strings.about_analysis_value);
    });

    ui.add_space(14.0);
    support_card(app, ui);
}

/// Encart « Soutenir le projet » : noter le projet sur GitHub et faire un don.
fn support_card(app: &mut RecoveryRustApp, ui: &mut egui::Ui) {
    let strings = app.strings();
    card(ui, |ui| {
        ui.label(RichText::new(strings.support_title).size(16.0).strong().color(theme::TEXT));
        ui.add_space(4.0);
        ui.label(RichText::new(strings.support_text).size(12.5).color(theme::TEXT_WEAK));
        ui.add_space(12.0);

        let mut action: Option<&str> = None;
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(strings.support_github)
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(theme::ACCENT)
                    .min_size(egui::vec2(232.0, 38.0)),
                )
                .clicked()
            {
                action = Some(GITHUB_URL);
            }

            if ui
                .add(
                    egui::Button::new(
                        RichText::new(strings.support_donate).strong().color(Color32::WHITE),
                    )
                    .fill(theme::VIOLET)
                    .min_size(egui::vec2(180.0, 38.0)),
                )
                .clicked()
            {
                action = Some(DONATE_URL);
            }
        });

        // Tant que les adresses ne sont pas renseignées, on informe l'utilisateur
        // au lieu d'ouvrir un lien inexistant.
        if let Some(url) = action {
            if url.is_empty() {
                app.support_notice = strings.support_soon.to_string();
            } else {
                components::open_url(url);
                app.support_notice.clear();
            }
        }

        if !app.support_notice.is_empty() {
            ui.add_space(10.0);
            components::banner(ui, &app.support_notice, theme::ACCENT_HOVER);
        }
    });
}

/// Réduit une empreinte à ses 16 premiers caractères pour l'affichage.
fn short_hash(hash: &str) -> String {
    if hash.len() > 16 {
        format!("{}…", &hash[..16])
    } else {
        hash.to_string()
    }
}
