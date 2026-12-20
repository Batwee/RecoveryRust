//! theme — palette et style modernes (thème sombre bleuté) de RecoveryRust.

use eframe::egui::{self, Color32, Rounding, Stroke};

// --- Palette ---------------------------------------------------------------

/// Fond général de l'application.
pub const BG_APP: Color32 = Color32::from_rgb(0x0b, 0x12, 0x20);
/// Fond de la barre latérale et de la barre d'état.
pub const BG_SIDEBAR: Color32 = Color32::from_rgb(0x0d, 0x15, 0x28);
/// Fond des cartes.
pub const BG_CARD: Color32 = Color32::from_rgb(0x14, 0x1f, 0x38);
/// Fond des cartes survolées / secondaires.
pub const BG_CARD_HOVER: Color32 = Color32::from_rgb(0x1a, 0x28, 0x46);
/// Fond des champs de saisie et tuiles neutres.
pub const BG_INPUT: Color32 = Color32::from_rgb(0x0f, 0x18, 0x2e);

/// Bordure subtile.
pub const BORDER: Color32 = Color32::from_rgb(0x24, 0x34, 0x54);
/// Bordure accentuée.
pub const BORDER_HI: Color32 = Color32::from_rgb(0x33, 0x4a, 0x72);

/// Bleu électrique (accent principal).
pub const ACCENT: Color32 = Color32::from_rgb(0x2f, 0x81, 0xf7);
/// Bleu électrique clair (survol, pointes).
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(0x5a, 0xa0, 0xff);
/// Bleu foncé (fonds des éléments actifs).
pub const ACCENT_SOFT: Color32 = Color32::from_rgb(0x17, 0x2b, 0x52);
/// Violet (accent secondaire).
pub const VIOLET: Color32 = Color32::from_rgb(0x8b, 0x5c, 0xf6);
/// Cyan (détails, liens).
pub const CYAN: Color32 = Color32::from_rgb(0x38, 0xbd, 0xf8);

/// Texte principal.
pub const TEXT: Color32 = Color32::from_rgb(0xe6, 0xed, 0xf7);
/// Texte secondaire.
pub const TEXT_WEAK: Color32 = Color32::from_rgb(0x93, 0xa7, 0xc4);

/// Succès.
pub const SUCCESS: Color32 = Color32::from_rgb(0x22, 0xc5, 0x5e);
/// Avertissement.
pub const WARNING: Color32 = Color32::from_rgb(0xf5, 0xa6, 0x23);
/// Erreur.
pub const DANGER: Color32 = Color32::from_rgb(0xef, 0x44, 0x44);

/// Rayon d'arrondi des cartes.
pub const R_CARD: f32 = 14.0;
/// Rayon d'arrondi des éléments (boutons, champs, tuiles).
pub const R_ITEM: f32 = 10.0;

/// Applique le thème sombre bleuté au contexte `egui`.
pub fn apply(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    let v = &mut style.visuals;

    v.dark_mode = true;
    v.override_text_color = Some(TEXT);
    v.panel_fill = BG_APP;
    v.window_fill = BG_CARD;
    v.extreme_bg_color = BG_INPUT;
    v.faint_bg_color = BG_CARD;
    v.window_rounding = Rounding::same(R_CARD);
    v.menu_rounding = Rounding::same(R_ITEM);
    v.window_stroke = Stroke::new(1.0_f32, BORDER);
    v.hyperlink_color = CYAN;
    v.selection.bg_fill = ACCENT_SOFT;
    v.selection.stroke = Stroke::new(1.0_f32, ACCENT);

    let w = &mut v.widgets;
    // Éléments non interactifs (fonds de fenêtres, séparateurs).
    w.noninteractive.bg_fill = BG_CARD;
    w.noninteractive.weak_bg_fill = BG_CARD;
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    w.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    w.noninteractive.rounding = Rounding::same(R_ITEM);
    // Éléments au repos (boutons, cases).
    w.inactive.bg_fill = BG_CARD_HOVER;
    w.inactive.weak_bg_fill = BG_CARD_HOVER;
    w.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    w.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    w.inactive.rounding = Rounding::same(R_ITEM);
    // Éléments survolés.
    w.hovered.bg_fill = ACCENT_SOFT;
    w.hovered.weak_bg_fill = ACCENT_SOFT;
    w.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    w.hovered.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    w.hovered.rounding = Rounding::same(R_ITEM);
    // Éléments actifs (cliqués).
    w.active.bg_fill = ACCENT;
    w.active.weak_bg_fill = ACCENT;
    w.active.bg_stroke = Stroke::new(1.0_f32, ACCENT_HOVER);
    w.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    w.active.rounding = Rounding::same(R_ITEM);

    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(14.0, 8.0);
    style.spacing.scroll.bar_width = 8.0;

    ctx.set_style(style);
}

/// Nombre d'échantillons par axe pour l'anticrénelage de l'icône (16 éch./pixel).
///
/// Comme dans `build.rs`, chaque pixel est la moyenne de plusieurs échantillons :
/// les bords des cercles et de la flèche sont ainsi lissés, ce qui évite l'aspect
/// pixelisé de l'icône dans la barre des tâches et la barre de titre.
const ICON_SUPERSAMPLE: u32 = 4;

/// Construit l'icône de fenêtre à partir du logo de l'application : carré bleu
/// nuit arrondi, disque argenté au centre et anneau bleu à flèche circulaire.
/// Dessinée en mémoire, sans dépendance externe, avec anticrénelage.
pub fn app_icon() -> egui::IconData {
    const S: u32 = 256;
    let sf = S as f32;

    // Couleurs du logo.
    let navy_top = [0x17_u8, 0x20, 0x35];
    let navy_bottom = [0x0a_u8, 0x11, 0x1e];
    let ring_blue = [0x22_u8, 0x9e, 0xff];
    let arrow_cyan = [0x38_u8, 0xc6, 0xff];
    let disk_edge = [0x93_u8, 0x9f, 0xb0];
    let hub_ring = [0x1a_u8, 0x25, 0x3b];
    let hub_hole = [0x0d_u8, 0x15, 0x26];

    let center = sf / 2.0;
    let half = sf / 2.0 - 3.0;
    let corner = sf * 0.205;

    // Géométrie de l'anneau et de la flèche (trou en haut à droite).
    let ring_inner = 0.345_f32;
    let ring_outer = 0.420_f32;
    let ring_r = (ring_inner + ring_outer) * 0.5;
    let gap_center = -0.60_f32;
    let gap_half = 0.46_f32;
    let theta = gap_center - gap_half;
    let radial = (theta.cos(), theta.sin());
    let tangent = (-theta.sin(), theta.cos());
    let base = (center + ring_r * sf * radial.0, center + ring_r * sf * radial.1);
    let head_len = sf * 0.15;
    let head_half = sf * 0.10;
    let tip = (base.0 + tangent.0 * head_len, base.1 + tangent.1 * head_len);
    let wing_a = (base.0 + radial.0 * head_half, base.1 + radial.1 * head_half);
    let wing_b = (base.0 - radial.0 * head_half, base.1 - radial.1 * head_half);
    let tail = (base.0 - tangent.0 * sf * 0.05, base.1 - tangent.1 * sf * 0.05);

    // Couleur RGBA d'un échantillon du logo au point `(fx, fy)`. Les coins
    // arrondis hors du fond sont transparents (alpha 0).
    let sample = |fx: f32, fy: f32| -> [u8; 4] {
        let hx = (fx - center).abs();
        let hy = (fy - center).abs();
        let qx = hx - (half - corner);
        let qy = hy - (half - corner);
        let dist = if qx > 0.0 && qy > 0.0 {
            (qx * qx + qy * qy).sqrt()
        } else {
            qx.max(qy)
        };
        if dist > corner {
            return [0, 0, 0, 0]; // hors du carré arrondi
        }

        // Fond bleu nuit dégradé.
        let t = fy / sf;
        let mut color = [
            lerp(navy_top[0], navy_bottom[0], t),
            lerp(navy_top[1], navy_bottom[1], t),
            lerp(navy_top[2], navy_bottom[2], t),
        ];

        let dx = (fx - center) / sf;
        let dy = (fy - center) / sf;
        let d = (dx * dx + dy * dy).sqrt();

        // Disque argenté (dégradé vertical lisse : un détail concentrique à
        // haute fréquence produirait un moiré illisible, aspect pixelisé).
        if d < 0.300 {
            let shade = (234.0_f32 - 82.0_f32 * t).clamp(0.0, 255.0) as u8;
            color = [shade, shade, ((shade as f32) * 1.02).min(255.0) as u8];
            if d > 0.280 {
                color = disk_edge;
            }
        }
        // Moyeu sombre puis trou central.
        if d < 0.150 {
            color = hub_ring;
        }
        if d < 0.080 {
            color = hub_hole;
        }

        // Anneau bleu (interrompu au niveau de la flèche).
        let angle = dy.atan2(dx);
        if d >= ring_inner && d <= ring_outer && angle_distance(angle, gap_center) >= gap_half {
            color = ring_blue;
        }

        // Pointe de la flèche.
        if in_triangle((fx, fy), wing_a, tip, tail) || in_triangle((fx, fy), tail, tip, wing_b) {
            color = arrow_cyan;
        }

        [color[0], color[1], color[2], 255]
    };

    let samples = ICON_SUPERSAMPLE * ICON_SUPERSAMPLE;
    let mut rgba = vec![0u8; (S * S * 4) as usize];
    for y in 0..S {
        for x in 0..S {
            let mut acc = [0_u32; 4];
            for sy in 0..ICON_SUPERSAMPLE {
                for sx in 0..ICON_SUPERSAMPLE {
                    let fx = x as f32 + (sx as f32 + 0.5) / ICON_SUPERSAMPLE as f32;
                    let fy = y as f32 + (sy as f32 + 0.5) / ICON_SUPERSAMPLE as f32;
                    let color = sample(fx, fy);
                    acc[0] += color[0] as u32;
                    acc[1] += color[1] as u32;
                    acc[2] += color[2] as u32;
                    acc[3] += color[3] as u32;
                }
            }
            let index = ((y * S + x) * 4) as usize;
            rgba[index] = (acc[0] / samples) as u8;
            rgba[index + 1] = (acc[1] / samples) as u8;
            rgba[index + 2] = (acc[2] / samples) as u8;
            rgba[index + 3] = (acc[3] / samples) as u8;
        }
    }

    egui::IconData {
        rgba,
        width: S,
        height: S,
    }
}

/// Applique aux bordures de la fenêtre le bleu foncé de l'interface.
///
/// Sur Windows 11, la barre de titre native reçoit la même teinte que la barre
/// latérale ; sur Windows 10, le mode sombre est au moins activé. Sur les autres
/// systèmes, la barre de titre reste gérée par l'OS.
pub fn apply_window_frame(creation_context: &eframe::CreationContext<'_>) {
    #[cfg(windows)]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        if let Ok(handle) = creation_context.window_handle() {
            if let RawWindowHandle::Win32(win32) = handle.as_raw() {
                dark_title_bar(win32.hwnd.get());
            }
        }
    }
    #[cfg(not(windows))]
    let _ = creation_context;
}

/// Peint la barre de titre de la fenêtre en bleu foncé via l'API DWM.
#[cfg(windows)]
fn dark_title_bar(hwnd: isize) {
    use std::ffi::c_void;

    // Attributs DWM : mode sombre natif (19 sur les anciens Windows 10, 20 pour
    // les versions récentes) et couleur personnalisée de la barre de titre
    // (Windows 11, build 22000+).
    const DWMWA_USE_IMMERSIVE_DARK_MODE_OLD: u32 = 19;
    const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
    const DWMWA_CAPTION_COLOR: u32 = 35;
    const DWMWA_TEXT_COLOR: u32 = 36;

    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: *mut c_void,
            attribute: u32,
            value: *const c_void,
            size: u32,
        ) -> i32;
    }

    // DWM attend une couleur COLORREF (0x00BBGGRR), et non RGBA.
    let colorref = |color: Color32| -> u32 {
        (color.r() as u32) | ((color.g() as u32) << 8) | ((color.b() as u32) << 16)
    };

    let hwnd = hwnd as *mut c_void;
    let dark: i32 = 1;
    let caption = colorref(BG_SIDEBAR);
    let text = colorref(TEXT);

    // Les attributs non gérés (Windows 10) renvoient une erreur sans conséquence.
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const i32 as *const c_void,
            4,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE_OLD,
            &dark as *const i32 as *const c_void,
            4,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR,
            &caption as *const u32 as *const c_void,
            4,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_TEXT_COLOR,
            &text as *const u32 as *const c_void,
            4,
        );
    }
}

/// Interpolation linéaire entre deux composantes `u8`.
fn lerp(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t).clamp(0.0, 255.0) as u8
}

/// Écart angulaire minimal (valeur absolue) entre deux angles, en radians.
fn angle_distance(a: f32, b: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    let mut d = (a - b) % tau;
    if d > std::f32::consts::PI {
        d -= tau;
    } else if d < -std::f32::consts::PI {
        d += tau;
    }
    d.abs()
}

/// Test d'appartenance d'un point à un triangle.
fn in_triangle(p: (f32, f32), a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> bool {
    let d1 = cross(p, a, b);
    let d2 = cross(p, b, c);
    let d3 = cross(p, c, a);
    let has_neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let has_pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(has_neg && has_pos)
}

/// Produit vectoriel signé utilisé par [`in_triangle`].
fn cross(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    (p.0 - b.0) * (a.1 - b.1) - (a.0 - b.0) * (p.1 - b.1)
}
