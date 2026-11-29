use std::cell::{OnceCell, RefCell};
use std::path::PathBuf;
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::mpsc::TryRecvError;

use eframe::egui;
use eframe::egui_wgpu::{WgpuSetup, WgpuSetupCreateNew};

use crate::form::{Form, FormAction, Phase};
use crate::session::SessionUpdate;
use crate::store::settings_path;
use crate::windows_input::{RecordingWindow, Worker, show_launch_error};

pub fn run() -> ExitCode {
    match launch() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            show_launch_error(&format!("Could not start Autoclicker. {error}"));
            ExitCode::FAILURE
        }
    }
}

fn launch() -> Result<(), Box<dyn std::error::Error>> {
    let path = settings_path()?;
    let form = Rc::new(RefCell::new(Form::restore(&path)));
    let repaint_context = Rc::new(OnceCell::<egui::Context>::new());
    let recording_window = RecordingWindow::default();
    let event_loop_builder = recording_window.clone().key_hook({
        let form = Rc::clone(&form);
        let repaint_context = Rc::clone(&repaint_context);
        move |key| {
            let (consumed, changed) = form.borrow_mut().handle_recording_key(key);
            if changed && let Some(ctx) = repaint_context.get() {
                ctx.request_repaint();
            }
            consumed
        }
    });

    let mut graphics = WgpuSetupCreateNew::without_display_handle();
    graphics.instance_descriptor.backends = wgpu::Backends::DX12 | wgpu::Backends::VULKAN;
    graphics
        .instance_descriptor
        .backend_options
        .dx12
        .shader_compiler = wgpu::Dx12Compiler::Fxc;
    graphics.power_preference = wgpu::PowerPreference::LowPower;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([450.0, 220.0])
            .with_resizable(false),
        renderer: eframe::Renderer::Wgpu,
        event_loop_builder: Some(event_loop_builder),
        wgpu_options: eframe::WgpuConfiguration {
            wgpu_setup: WgpuSetup::CreateNew(graphics),
            ..Default::default()
        },
        ..Default::default()
    };
    eframe::run_native(
        "Autoclicker",
        options,
        Box::new(move |cc| {
            recording_window.attach(cc)?;
            repaint_context.get_or_init(|| cc.egui_ctx.clone());
            Ok(Box::new(DesktopApp {
                form,
                path,
                worker: None,
                closing: false,
            }))
        }),
    )?;
    Ok(())
}

struct DesktopApp {
    form: Rc<RefCell<Form>>,
    path: PathBuf,
    worker: Option<Worker>,
    closing: bool,
}

impl DesktopApp {
    fn arm(&mut self, ctx: &egui::Context) {
        let settings = self.form.borrow().validated_settings();
        let result = match settings {
            Ok(settings) => {
                let ctx = ctx.clone();
                Worker::start(settings, move || ctx.request_repaint())
                    .map_err(|error| error.to_string())
            }
            Err(error) => Err(error.to_string()),
        };
        match result {
            Ok(worker) => {
                self.worker = Some(worker);
                self.form.borrow_mut().set_phase(Phase::Arming);
            }
            Err(error) => self.form.borrow_mut().status = format!("Disarmed. {error}"),
        }
    }

    fn request_stop(&mut self, closing: bool) {
        let Some(worker) = &self.worker else { return };
        self.closing |= closing;
        let mut form = self.form.borrow_mut();
        if form.phase == Phase::Disarming {
            return;
        }
        match worker.request_stop() {
            Ok(()) => form.set_phase(Phase::Disarming),
            Err(error) => {
                self.closing = false;
                form.status = format!("{error} Try Disarm again.");
            }
        }
    }
}

impl eframe::App for DesktopApp {
    fn raw_input_hook(&mut self, _ctx: &egui::Context, input: &mut egui::RawInput) {
        if !input.focused
            || input
                .events
                .iter()
                .any(|event| matches!(event, egui::Event::WindowFocused(false)))
        {
            self.form.borrow_mut().cancel_recording();
        }
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.worker.is_some() && ctx.input(|input| input.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.request_stop(true);
        }

        while let Some(worker) = &self.worker {
            let update = match worker.try_update() {
                Ok(update) => update,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => SessionUpdate::Disarmed(Some(
                    "The input worker stopped unexpectedly.".to_owned(),
                )),
            };
            let done = matches!(update, SessionUpdate::Disarmed(_));
            if done {
                drop(self.worker.take());
            }
            self.form.borrow_mut().apply_update(update, &self.path);
            if done && std::mem::take(&mut self.closing) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let action = egui::Frame::central_panel(ui.style())
            .inner_margin(18)
            .show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                self.form.borrow_mut().show(ui)
            })
            .inner;
        match action {
            Some(FormAction::Arm) => self.arm(ui.ctx()),
            Some(FormAction::Disarm) => self.request_stop(false),
            None => {}
        }
    }
}
