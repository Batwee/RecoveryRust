//! components — composants d'interface réutilisables (cartes, stepper, logo,
//! icônes vectorielles, statistiques, formatage).

use std::path::Path;

use eframe::egui::{self, Align2, Color32, FontId, Rounding, Stroke};

use crate::theme;

/// Icônes vectorielles dessinées par le painter (aucune police requise).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    /// Accueil (maison).
    Home,
    /// Récupération (flèche circulaire).
    Recovery,
    /// Paramètres (engrenage simplifié).
    Settings,
    /// À propos (information).
    About,
    /// Disque / périphérique.
    Drive,
}

/// Encadre un bloc de contenu dans une carte arrondie.
pub fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::none()
        .fill(theme::BG_CARD)
        .stroke(Stroke::new(1.0_f32, theme::BORDER))
        .rounding(Rounding::same(theme::R_CARD))
        .inner_margin(egui::Margin::same(18.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Bandeau d'information coloré (conseil, avertissement…).
pub fn banner(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::none()
        .fill(theme::ACCENT_SOFT)
        .stroke(Stroke::new(1.0_f32, color))
        .rounding(Rounding::same(theme::R_ITEM))
        .inner_margin(egui::Margin::symmetric(14.0, 10.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new(text).color(theme::TEXT));
        });
}

/// Titre d'étape avec sous-titre.
pub fn step_title(ui: &mut egui::Ui, title: &str, subtitle: &str) {
    ui.label(egui::RichText::new(title).size(19.0).strong().color(theme::TEXT));
    ui.add_space(2.0);
    ui.label(egui::RichText::new(subtitle).size(13.0).color(theme::TEXT_WEAK));
}

/// Badge (pastille) de texte court.
pub fn badge(ui: &mut egui::Ui, text: &str, color: Color32) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), FontId::proportional(11.0), color);
    let size = egui::vec2(galley.size().x + 18.0, 22.0);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, Rounding::same(11.0), theme::ACCENT_SOFT);
    painter.rect_stroke(rect, Rounding::same(11.0), Stroke::new(1.0_f32, theme::BORDER_HI));
    painter.galley(rect.center() - galley.size() / 2.0, galley, color);
}

/// Affiche une ligne « libellé : valeur ».
pub fn stat(ui: &mut egui::Ui, label: &str, value: impl std::fmt::Display) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).color(theme::TEXT_WEAK).size(13.0));
        ui.label(egui::RichText::new(value.to_string()).color(theme::TEXT).size(13.0));
    });
}

/// État d'une case à cocher ternaire (tout, rien ou partiel).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TriState {
    /// Aucun élément coché.
    Unchecked,
    /// Tous les éléments cochés.
    Checked,
    /// Sélection partielle.
    Indeterminate,
}

/// Dessine une case à cocher ternaire dans le rectangle `rect`.
fn draw_checkbox(painter: &egui::Painter, rect: egui::Rect, state: TriState, hovered: bool) {
    let rounding = Rounding::same(5.0);
    let (bg, border) = if state == TriState::Unchecked {
        (
            if hovered { theme::BG_CARD_HOVER } else { theme::BG_INPUT },
            if hovered { theme::BORDER_HI } else { theme::BORDER },
        )
    } else {
        (theme::ACCENT, theme::ACCENT)
    };
    painter.rect_filled(rect, rounding, bg);
    painter.rect_stroke(rect, rounding, Stroke::new(1.0_f32, border));

    let stroke = Stroke::new(2.0_f32, Color32::WHITE);
    let c = rect.center();
    let s = rect.width();
    match state {
        TriState::Checked => {
            painter.line_segment(
                [c + egui::vec2(-s * 0.22, 0.0), c + egui::vec2(-s * 0.06, s * 0.18)],
                stroke,
            );
            painter.line_segment(
                [c + egui::vec2(-s * 0.06, s * 0.18), c + egui::vec2(s * 0.24, -s * 0.20)],
                stroke,
            );
        }
        TriState::Indeterminate => {
            let half = s * 0.22;
            painter.line_segment(
                [egui::pos2(c.x - half, c.y), egui::pos2(c.x + half, c.y)],
                stroke,
            );
        }
        TriState::Unchecked => {}
    }
}

/// Case à cocher ternaire : cochée, décochée ou indéterminée (tiret).
///
/// Le clic est signalé par le [`egui::Response`] retourné ; l'appelant décide
/// du nouvel état.
pub fn tri_checkbox(ui: &mut egui::Ui, state: TriState) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::click());
    draw_checkbox(ui.painter(), rect, state, response.hovered());
    response
}

/// Bouton unique de sélection globale : case ternaire et libellé dynamique
/// (« Tout sélectionner » / « Tout désélectionner », fournis par l'appelant
/// selon la langue active).
pub fn select_all_button(
    ui: &mut egui::Ui,
    state: TriState,
    select_all: &str,
    deselect_all: &str,
) -> egui::Response {
    let label = if state == TriState::Checked { deselect_all } else { select_all };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), FontId::proportional(13.0), theme::TEXT);
    let padding = egui::vec2(12.0, 8.0);
    let box_size = 18.0;
    let gap = 8.0;
    let size = egui::vec2(
        padding.x * 2.0 + box_size + gap + galley.size().x,
        padding.y * 2.0 + galley.size().y.max(box_size),
    );
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let hovered = response.hovered();
    let painter = ui.painter();
    let rounding = Rounding::same(theme::R_ITEM);
    painter.rect_filled(
        rect,
        rounding,
        if hovered { theme::BG_CARD_HOVER } else { theme::BG_INPUT },
    );
    painter.rect_stroke(
        rect,
        rounding,
        Stroke::new(1.0_f32, if hovered { theme::BORDER_HI } else { theme::BORDER }),
    );

    let box_rect = egui::Rect::from_min_size(
        egui::pos2(rect.left() + padding.x, rect.center().y - box_size / 2.0),
        egui::vec2(box_size, box_size),
    );
    draw_checkbox(painter, box_rect, state, hovered);
    let text_pos = egui::pos2(box_rect.right() + gap, rect.center().y - galley.size().y / 2.0);
    painter.galley(text_pos, galley, theme::TEXT);
    response
}

/// Barre d'indicateur d'étapes (facultatif : navigation guidée).
pub fn stepper(ui: &mut egui::Ui, labels: &[&str], current: usize) {
    let count = labels.len().max(1);
    let width = ui.available_width();
    let height = 66.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let painter = ui.painter();

    let pad = 10.0;
    let step_w = (width - pad * 2.0) / count as f32;
    let cy = rect.top() + 22.0;
    let radius = 13.0;

    let x = |i: usize| rect.left() + pad + step_w * (i as f32 + 0.5);
    let first = x(0);
    let last = x(count - 1);

    // Ligne de fond puis portion parcourue.
    painter.line_segment(
        [egui::pos2(first, cy), egui::pos2(last, cy)],
        Stroke::new(2.0_f32, theme::BORDER),
    );
    if current > 0 {
        let xc = x(current.min(count - 1));
        painter.line_segment(
            [egui::pos2(first, cy), egui::pos2(xc, cy)],
            Stroke::new(2.0_f32, theme::ACCENT),
        );
    }

    for (i, label) in labels.iter().enumerate() {
        let cx = x(i);
        let done = i < current;
        let active = i == current;
        let center = egui::pos2(cx, cy);

        if done || active {
            painter.circle_filled(center, radius, theme::ACCENT);
        } else {
            painter.circle_filled(center, radius, theme::BG_INPUT);
            painter.circle_stroke(center, radius, Stroke::new(1.5_f32, theme::BORDER_HI));
        }

        if done {
            // Coche dessinée (deux segments).
            let s = radius * 0.5;
            painter.line_segment(
                [
                    center + egui::vec2(-s * 0.8, 0.0),
                    center + egui::vec2(-s * 0.1, s * 0.7),
                ],
                Stroke::new(2.2_f32, Color32::WHITE),
            );
            painter.line_segment(
                [
                    center + egui::vec2(-s * 0.1, s * 0.7),
                    center + egui::vec2(s * 0.9, -s * 0.7),
                ],
                Stroke::new(2.2_f32, Color32::WHITE),
            );
        } else {
            painter.text(
                center,
                Align2::CENTER_CENTER,
                (i + 1).to_string(),
                FontId::proportional(13.0),
                if active { Color32::WHITE } else { theme::TEXT_WEAK },
            );
        }

        let (font, color) = if active {
            (FontId::proportional(13.5), theme::TEXT)
        } else {
            (FontId::proportional(12.5), theme::TEXT_WEAK)
        };
        painter.text(
            egui::pos2(cx, cy + 27.0),
            Align2::CENTER_CENTER,
            *label,
            font,
            color,
        );
    }
}

/// Onglet de navigation horizontal (barre supérieure) : icône + libellé, avec
/// un fond et un soulignement pour l'onglet actif.
pub fn nav_tab(ui: &mut egui::Ui, selected: bool, icon: Icon, label: &str) -> egui::Response {
    let font = FontId::proportional(14.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), theme::TEXT);

    let padding_x = 13.0;
    let icon_size = 16.0;
    let gap = 7.0;
    let width = padding_x * 2.0 + icon_size + gap + galley.size().x;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 36.0), egui::Sense::click());
    let hovered = response.hovered();

    let bg = if selected {
        theme::ACCENT_SOFT
    } else if hovered {
        theme::BG_CARD_HOVER
    } else {
        Color32::TRANSPARENT
    };
    let fg = if selected {
        theme::ACCENT_HOVER
    } else if hovered {
        theme::TEXT
    } else {
        theme::TEXT_WEAK
    };

    let painter = ui.painter();
    painter.rect_filled(rect, Rounding::same(theme::R_ITEM), bg);
    if selected {
        // Soulignement de l'onglet actif.
        let underline = egui::Rect::from_min_size(
            egui::pos2(rect.left() + 9.0, rect.bottom() - 3.0),
            egui::vec2(rect.width() - 18.0, 2.0),
        );
        painter.rect_filled(underline, Rounding::same(1.0), theme::ACCENT);
    }

    let icon_rect = egui::Rect::from_center_size(
        egui::pos2(rect.left() + padding_x + icon_size / 2.0, rect.center().y),
        egui::vec2(icon_size, icon_size),
    );
    draw_icon(painter, icon_rect, icon, fg);
    painter.text(
        egui::pos2(icon_rect.right() + gap, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        fg,
    );

    response
}

/// Dessine une icône vectorielle dans `rect`.
pub fn draw_icon(painter: &egui::Painter, rect: egui::Rect, kind: Icon, color: Color32) {
    let c = rect.center();
    let r = rect.width() * 0.5;
    let stroke = Stroke::new(1.8_f32, color);
    let none = Stroke::new(0.0_f32, Color32::TRANSPARENT);

    match kind {
        Icon::Home => {
            painter.add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(c.x, c.y - r),
                    egui::pos2(c.x - r, c.y - r * 0.15),
                    egui::pos2(c.x + r, c.y - r * 0.15),
                ],
                Color32::TRANSPARENT,
                stroke,
            ));
            let body = egui::Rect::from_center_size(
                egui::pos2(c.x, c.y + r * 0.45),
                egui::vec2(r * 1.4, r * 1.1),
            );
            painter.rect_stroke(body, Rounding::same(2.0), stroke);
        }
        Icon::Recovery => {
            painter.circle_stroke(c, r * 0.82, stroke);
            let p = egui::pos2(c.x + r * 0.82, c.y);
            painter.add(egui::Shape::convex_polygon(
                vec![
                    p + egui::vec2(r * 0.30, -r * 0.32),
                    p + egui::vec2(r * 0.30, r * 0.32),
                    p + egui::vec2(r * 0.72, 0.0),
                ],
                color,
                none,
            ));
        }
        Icon::Settings => {
            painter.circle_stroke(c, r * 0.38, stroke);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let d = egui::vec2(a.cos(), a.sin());
                painter.line_segment([c + d * r * 0.6, c + d * r], stroke);
            }
        }
        Icon::About => {
            painter.circle_stroke(c, r * 0.9, stroke);
            painter.circle_filled(egui::pos2(c.x, c.y - r * 0.38), r * 0.15, color);
            painter.line_segment(
                [egui::pos2(c.x, c.y - r * 0.02), egui::pos2(c.x, c.y + r * 0.42)],
                stroke,
            );
        }
        Icon::Drive => {
            let body = egui::Rect::from_center_size(c, egui::vec2(r * 1.7, r * 1.25));
            painter.rect_stroke(body, Rounding::same(2.5), stroke);
            painter.circle_filled(egui::pos2(c.x + r * 0.5, c.y), r * 0.15, color);
            painter.line_segment(
                [
                    egui::pos2(c.x - r * 0.6, c.y),
                    egui::pos2(c.x - r * 0.1, c.y),
                ],
                stroke,
            );
        }
    }
}

/// Alloue une case et y dessine le logo de l'application.
pub fn logo(ui: &mut egui::Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    paint_logo(ui.painter(), rect);
}

/// Dessine le logo (carré bleu nuit, disque argenté et anneau bleu à flèche
/// circulaire) dans `rect`.
pub fn paint_logo(painter: &egui::Painter, rect: egui::Rect) {
    let s = rect.width();
    let radius = s * 0.24;
    let c = rect.center();

    // Fond bleu nuit arrondi.
    painter.rect_filled(rect, Rounding::same(radius), Color32::from_rgb(0x12, 0x1c, 0x30));
    painter.rect_stroke(rect, Rounding::same(radius), Stroke::new(1.0_f32, theme::BORDER));

    // Disque argenté : cercles concentriques simulant le dégradé métallique.
    let disk_r = s * 0.30;
    painter.circle_filled(c, disk_r, Color32::from_rgb(0x8f, 0x9b, 0xac));
    painter.circle_filled(c, disk_r * 0.94, Color32::from_rgb(0xb6, 0xc0, 0xcd));
    painter.circle_filled(c, disk_r * 0.82, Color32::from_rgb(0xd3, 0xdb, 0xe5));
    painter.circle_filled(c, disk_r * 0.68, Color32::from_rgb(0xe6, 0xeb, 0xf2));
    painter.circle_filled(c, disk_r * 0.56, Color32::from_rgb(0xd0, 0xd8, 0xe2));

    // Moyeu sombre (anneau puis trou central).
    painter.circle_filled(c, disk_r * 0.50, Color32::from_rgb(0x1a, 0x25, 0x3b));
    painter.circle_filled(c, disk_r * 0.30, Color32::from_rgb(0x0f, 0x18, 0x2b));

    // Anneau bleu interrompu en haut à droite, puis pointe de flèche.
    let ring_r = s * 0.383;
    let thickness = s * 0.062;
    let gap_center = -0.60_f32;
    let gap_half = 0.46_f32;
    let start = gap_center + gap_half;
    let end = gap_center - gap_half + std::f32::consts::TAU;
    let segments = 72;
    let ring_color = Color32::from_rgb(0x22, 0x9e, 0xff);
    let mut previous: Option<egui::Pos2> = None;
    for i in 0..=segments {
        let t = start + (end - start) * (i as f32 / segments as f32);
        let p = c + egui::vec2(ring_r * t.cos(), ring_r * t.sin());
        if let Some(prev) = previous {
            painter.line_segment([prev, p], Stroke::new(thickness, ring_color));
        }
        previous = Some(p);
    }

    let theta = gap_center - gap_half;
    let radial = egui::vec2(theta.cos(), theta.sin());
    let tangent = egui::vec2(-theta.sin(), theta.cos());
    let base = c + radial * ring_r;
    let tip = base + tangent * (s * 0.15);
    let wing_a = base + radial * (s * 0.10);
    let wing_b = base - radial * (s * 0.10);
    painter.add(egui::Shape::convex_polygon(
        vec![wing_a, tip, wing_b],
        Color32::from_rgb(0x38, 0xc6, 0xff),
        Stroke::new(0.0_f32, Color32::TRANSPARENT),
    ));
}

/// Formate une taille en octets de façon lisible.
pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["o", "Ko", "Mo", "Go", "To"];
    if bytes == 0 {
        return "0 o".to_string();
    }
    let mut value = bytes as f64;
    let mut unit = 0usize;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} o")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// Ouvre un dossier dans le gestionnaire de fichiers du système.
pub fn open_in_file_manager(path: &Path) {
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer").arg(path).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(path).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(path).spawn();
}

/// Ouvre une adresse web dans le navigateur par défaut du système.
pub fn open_url(url: &str) {
    if url.is_empty() {
        return;
    }
    #[cfg(windows)]
    let _ = std::process::Command::new("cmd")
        .args(["/C", "start", "", url])
        .spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}
