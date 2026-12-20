// En version publiée, l'application est purement graphique : la fenêtre de
// console Windows n'est pas ouverte. En développement, elle reste visible pour
// afficher les messages de diagnostic.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod components;
mod i18n;
mod interface;
mod pages;
mod theme;

fn main() -> Result<(), eframe::Error> {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1080.0, 780.0])
            .with_min_inner_size([760.0, 560.0])
            .with_icon(theme::app_icon()),
        ..Default::default()
    };

    // Titre de la fenêtre dans la langue mémorisée (ou détectée au premier
    // lancement), afin qu'il corresponde à l'interface affichée.
    let title = interface::config::initial_language().strings().window_title;

    eframe::run_native(
        title,
        options,
        Box::new(|creation_context| Box::new(interface::RecoveryRustApp::new(creation_context))),
    )
}
