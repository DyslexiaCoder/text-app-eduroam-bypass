use eframe::egui;

pub fn show_log_window(ctx: &egui::Context, show_logs: &mut bool, logs: &mut Vec<String>) {
    if !*show_logs {
        return;
    }

    let viewport_id = egui::ViewportId::from_hash_of("eduroam_log_window");
    let builder = egui::ViewportBuilder::default()
        .with_title("Connection Logs")
        .with_inner_size([440.0, 320.0]);

    ctx.show_viewport_immediate(viewport_id, builder, |ctx, _class| {
        // Handle the user clicking the OS 'X' close button on the log window
        if ctx.input(|i| i.viewport().close_requested()) {
            *show_logs = false;
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Connection Logs");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Clear").clicked() {
                        logs.clear();
                    }
                });
            });

            ui.separator();

            // Always-visible vertical & horizontal scrollbars
            egui::ScrollArea::both()
                .id_salt("separate_log_scroll")
                .auto_shrink([false, false])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    for (i, entry) in logs.iter().enumerate() {
                        ui.monospace(format!("[{}] {}", i + 1, entry));
                    }
                });
        });
    });
}
