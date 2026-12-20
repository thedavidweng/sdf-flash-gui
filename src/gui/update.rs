use eframe::egui;

use super::file_dialog::NativeDialog;
use super::ops;
use super::state::{AppState, StopDialog, SETTINGS_STORAGE_KEY};
use super::theme::PANEL_MARGIN;
use super::views::{
    handle_global_shortcuts, show_about_window, show_flash_failure_dialog, show_force_kill_dialog,
    show_main_ui, show_quit_confirmation_dialog, show_settings_window,
    show_stop_confirmation_dialog,
};
use super::workers::{spawn_list_drives, spawn_probe, WorkerMsg};

pub(super) struct App {
    state: AppState,
    worker_rx: std::sync::mpsc::Receiver<WorkerMsg>,
    worker_tx: std::sync::mpsc::Sender<WorkerMsg>,
    runner: std::sync::Arc<dyn crate::process::ProcessRunner>,
    #[cfg(not(target_arch = "wasm32"))]
    update_rx: Option<std::sync::mpsc::Receiver<crate::updater::Update>>,
    #[cfg(not(target_arch = "wasm32"))]
    update_install_rx: Option<std::sync::mpsc::Receiver<()>>,
    #[cfg(not(target_arch = "wasm32"))]
    pending_update: Option<crate::updater::Update>,
    #[cfg(not(target_arch = "wasm32"))]
    update_installing: bool,
}

impl App {
    #[cfg_attr(target_arch = "wasm32", allow(unused_variables))]
    pub(super) fn new(
        mut state: AppState,
        runner: std::sync::Arc<dyn crate::process::ProcessRunner>,
        ctx: &egui::Context,
    ) -> Self {
        let (worker_tx, worker_rx) = std::sync::mpsc::channel();

        if ops::backend_configured(&state) {
            spawn_list_drives(&worker_tx, &mut state, &runner, false);
        } else {
            ops::refresh_drives(&mut state);
        }

        #[cfg(not(target_arch = "wasm32"))]
        let update_rx = if crate::updater::supported() {
            let repaint_ctx = ctx.clone();
            Some(crate::updater::spawn_check(
                crate::updater::RemoteChecker,
                move || repaint_ctx.request_repaint(),
            ))
        } else {
            None
        };

        Self {
            state,
            worker_rx,
            worker_tx,
            runner,
            #[cfg(not(target_arch = "wasm32"))]
            update_rx,
            #[cfg(not(target_arch = "wasm32"))]
            update_install_rx: None,
            #[cfg(not(target_arch = "wasm32"))]
            pending_update: None,
            #[cfg(not(target_arch = "wasm32"))]
            update_installing: false,
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn spawn_install(update: crate::updater::Update) -> std::sync::mpsc::Receiver<()> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || match update.download_and_install() {
        Ok(()) => {
            crate::updater::relaunch();
        }
        Err(e) => {
            eprintln!("update install failed: {e}");
            let _ = tx.send(());
        }
    });
    rx
}

impl App {
    #[cfg(not(target_arch = "wasm32"))]
    fn show_update_bar(&mut self, ui: &mut egui::Ui) {
        use crate::i18n::{t, t_with_args, L10nKey};
        let lang = self.state.chrome.resolved_lang;
        let Some(update) = self.pending_update.clone() else {
            return;
        };
        let installing = self.update_installing;
        let mut install_clicked = false;
        let mut later_clicked = false;
        ui.horizontal(|ui| {
            let text = if installing {
                t(L10nKey::UpdateInstalling, lang).to_string()
            } else {
                t_with_args(
                    L10nKey::UpdateAvailable,
                    lang,
                    &[("version", update.version.as_str())],
                )
            };
            ui.label(text);
            ui.add_enabled_ui(!installing && !self.state.runtime.busy, |ui| {
                if ui.button(t(L10nKey::BtnInstallRelaunch, lang)).clicked() {
                    install_clicked = true;
                }
                if ui.button(t(L10nKey::BtnLater, lang)).clicked() {
                    later_clicked = true;
                }
            });
        });
        if install_clicked {
            self.update_installing = true;
            self.state.runtime.busy = true;
            self.update_install_rx = Some(spawn_install(update));
        }
        if later_clicked {
            self.pending_update = None;
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().close_requested()) {
            ops::on_viewport_close_requested(ctx, &mut self.state);
        }

        let ctx_for_worker = if self.state.chrome.exiting {
            None
        } else {
            Some(ctx)
        };
        super::workers::poll_worker(&mut self.state, &self.worker_rx, ctx_for_worker);

        #[cfg(not(target_arch = "wasm32"))]
        {
            let received = self.update_rx.as_ref().and_then(|rx| rx.try_recv().ok());
            if let Some(update) = received {
                self.pending_update = Some(update);
                self.update_rx = None;
            }
            if self.update_installing {
                if let Some(rx) = &self.update_install_rx {
                    if rx.try_recv().is_ok() {
                        self.update_installing = false;
                        self.update_install_rx = None;
                        self.state.runtime.busy = false;
                    }
                }
            }
        }

        if self.state.chrome.exiting {
            return;
        }

        handle_global_shortcuts(ctx, &mut self.state, &self.worker_tx, &self.runner);

        if ops::backend_configured(&self.state)
            && !self.state.runtime.busy
            && !self.state.runtime.probing
            && self.state.drive.selected_drive != self.state.drive.last_probed_drive
        {
            if let Some(idx) = self.state.drive.selected_drive {
                spawn_probe(&self.worker_tx, &mut self.state, idx, &self.runner);
            }
        }

        if self.state.flash.pending_recover_browse {
            self.state.flash.pending_recover_browse = false;
            ops::prompt_recovery_wrong_firmware(&mut self.state, &NativeDialog);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if self.state.chrome.exiting {
            egui::CentralPanel::default().show(ui, |_ui| {});
            return;
        }

        let ctx = ui.ctx().clone();
        let modal_open = self.state.chrome.show_quit_confirmation
            || self.state.chrome.show_flash_failure_dialog
            || self.state.runtime.stop_dialog != StopDialog::None;

        let panel_frame =
            egui::Frame::central_panel(ui.style()).inner_margin(egui::Margin::same(PANEL_MARGIN));
        egui::CentralPanel::default()
            .frame(panel_frame)
            .show(ui, |ui| {
                ui.add_enabled_ui(!modal_open, |ui| {
                    #[cfg(not(target_arch = "wasm32"))]
                    if self.pending_update.is_some() {
                        self.show_update_bar(ui);
                        ui.separator();
                    }
                    show_main_ui(ui, &ctx, &mut self.state, &self.worker_tx, &self.runner);
                });
            });

        if self.state.chrome.show_settings {
            self.state.chrome.settings_nudge_until = None;
            show_settings_window(
                &ctx,
                &mut self.state,
                &self.worker_tx,
                &self.runner,
                &NativeDialog,
            );
        }

        if self.state.chrome.show_about {
            show_about_window(&ctx, &mut self.state);
        }

        if self.state.chrome.show_quit_confirmation {
            show_quit_confirmation_dialog(&ctx, &mut self.state);
        }
        if self.state.chrome.show_flash_failure_dialog {
            show_flash_failure_dialog(&ctx, &mut self.state);
        }
        if self.state.runtime.stop_dialog == StopDialog::ConfirmStop {
            show_stop_confirmation_dialog(&ctx, &mut self.state);
        }
        if self.state.runtime.stop_dialog == StopDialog::ConfirmForceKill {
            show_force_kill_dialog(&ctx, &mut self.state);
        }
    }

    fn save(&mut self, _storage: &mut dyn eframe::Storage) {
        let settings = self.state.snapshot_settings();
        eframe::set_value(_storage, SETTINGS_STORAGE_KEY, &settings);
    }
}
