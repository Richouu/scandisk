//! Affichage de secours sous Windows, en DirectX 11 sur le rendu logiciel de Windows.
//!
//! eframe dessine avec DirectX 12. Sans carte graphique compatible, il lui faut le rendu
//! logiciel DirectX 12 de Windows, qui n'existe que depuis Windows 10 1709 : sur Windows Server
//! 2016, aucune fenêtre ne s'ouvre. Celui de DirectX 11 y est. Ce module remplace eframe dans ce
//! seul cas : une fenêtre winit, les entrées par egui-winit, et le dessin par [`painter`].

mod painter;

use std::iter::once;
use std::sync::Arc;
use std::time::Instant;

use eframe::egui::{
    Context, ViewportBuilder, ViewportCommand, ViewportEvent, ViewportId, ViewportInfo,
};
use egui_winit::accesskit_winit;
use egui_winit::winit::application::ApplicationHandler;
use egui_winit::winit::dpi::PhysicalPosition;
use egui_winit::winit::event::WindowEvent;
use egui_winit::winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use egui_winit::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use egui_winit::winit::window::{Window, WindowId};
use windows::Win32::Foundation::HWND;

use crate::MakeApp;
use painter::{MAX_TEXTURE_SIDE, Painter, Surface};

/// Ouvre la fenêtre et rend la main à sa fermeture. Sans position demandée, la fenêtre est
/// centrée sur son écran.
pub fn run(viewport: ViewportBuilder, make: MakeApp) -> Result<(), String> {
    let event_loop = EventLoop::with_user_event().build().map_err(text)?;
    let mut host = Host {
        proxy: event_loop.create_proxy(),
        start: Some((viewport, make)),
        open: None,
        wake: None,
        result: Ok(()),
    };
    event_loop.run_app(&mut host).map_err(text)?;
    host.result
}

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

#[derive(Debug)]
enum Event {
    /// egui veut une nouvelle image à cet instant.
    Repaint(Instant),
    Accessibility(accesskit_winit::Event),
}

impl From<accesskit_winit::Event> for Event {
    fn from(event: accesskit_winit::Event) -> Event {
        Event::Accessibility(event)
    }
}

struct Host {
    proxy: EventLoopProxy<Event>,
    start: Option<(ViewportBuilder, MakeApp)>,
    open: Option<Open>,
    /// Prochaine image demandée.
    wake: Option<Instant>,
    result: Result<(), String>,
}

struct Open {
    app: Box<dyn eframe::App>,
    frame: eframe::Frame,
    context: Context,
    input: egui_winit::State,
    info: ViewportInfo,
    painter: Painter,
    surface: Surface,
    // En dernier : la surface est libérée avant sa fenêtre.
    window: Window,
}

impl Open {
    fn new(
        event_loop: &ActiveEventLoop,
        proxy: &EventLoopProxy<Event>,
        viewport: ViewportBuilder,
        make: MakeApp,
    ) -> Result<Open, String> {
        let context = Context::default();
        context.options_mut(|options| {
            options.max_passes = std::num::NonZeroUsize::MIN.saturating_add(1)
        });
        context.add_font_provider(Arc::new(
            egui_system_font_provider::SystemFontProvider::new(),
        ));
        let centered = viewport.position.is_none();
        let window = egui_winit::create_window(&context, event_loop, &viewport.with_visible(false))
            .map_err(text)?;
        if let (true, Some(monitor)) = (centered, window.current_monitor()) {
            let (screen, size, origin) = (monitor.size(), window.outer_size(), monitor.position());
            let middle = |screen: u32, size: u32| {
                i32::try_from(screen.saturating_sub(size) / 2).unwrap_or_default()
            };
            window.set_outer_position(PhysicalPosition::new(
                origin.x + middle(screen.width, size.width),
                origin.y + middle(screen.height, size.height),
            ));
        }
        let mut input = egui_winit::State::new(
            context.clone(),
            ViewportId::ROOT,
            event_loop,
            Some(window.scale_factor() as f32),
            window.theme(),
            Some(MAX_TEXTURE_SIDE),
        );
        input.init_accesskit(event_loop, &window, proxy.clone());
        let repaint = proxy.clone();
        context.set_request_repaint_callback(move |info| {
            if let Some(at) = Instant::now().checked_add(info.delay) {
                // Échoue seulement quand la fenêtre est déjà fermée.
                let _ = repaint.send_event(Event::Repaint(at));
            }
        });
        let painter = Painter::new().map_err(text)?;
        let surface =
            Surface::new(&painter, handle(&window)?, window.inner_size().into()).map_err(text)?;
        let mut info = ViewportInfo::default();
        egui_winit::update_viewport_info(&mut info, &context, &window, true);
        Ok(Open {
            app: make(&context),
            frame: eframe::Frame::_new_kittest(),
            context,
            input,
            info,
            painter,
            surface,
            window,
        })
    }

    /// Une image : entrées, interface, commandes de fenêtre, dessin. Vrai s'il faut fermer.
    fn show(&mut self, event_loop: &ActiveEventLoop) -> Result<bool, String> {
        egui_winit::update_viewport_info(&mut self.info, &self.context, &self.window, false);
        let closing = self.info.close_requested();
        let mut raw = self.input.take_egui_input(&self.window);
        raw.viewports = once((ViewportId::ROOT, self.info.clone())).collect();
        self.info.events.clear();
        self.app.raw_input_hook(&self.context, &mut raw);
        let output = self.context.run_ui(raw, |ui| {
            let context = ui.ctx().clone();
            self.app.logic(&context, &mut self.frame);
            self.app.ui(ui, &mut self.frame);
        });
        self.input.handle_platform_output_with_event_loop(
            &self.window,
            event_loop,
            output.platform_output,
        );
        let commands: Vec<ViewportCommand> = output
            .viewport_output
            .into_iter()
            .filter(|(id, _)| *id == ViewportId::ROOT)
            .flat_map(|(_, viewport)| viewport.commands)
            .collect();
        let kept_open = commands.contains(&ViewportCommand::CancelClose);
        egui_winit::process_viewport_commands(
            &self.context,
            &mut self.info,
            commands,
            &self.window,
            &mut Vec::new(),
        );
        if self.info.close_requested() {
            self.context.request_repaint();
        }
        let triangles = self
            .context
            .tessellate(output.shapes, output.pixels_per_point);
        let background = self.app.clear_color(&self.context.global_style().visuals);
        self.surface
            .show(
                &mut self.painter,
                self.window.inner_size().into(),
                output.pixels_per_point,
                background,
                &triangles,
                output.textures_delta,
            )
            .map_err(text)?;
        Ok(closing && !kept_open)
    }
}

impl Host {
    fn show(&mut self, event_loop: &ActiveEventLoop) {
        let Some(open) = &mut self.open else { return };
        match open.show(event_loop) {
            Ok(false) => {}
            Ok(true) => event_loop.exit(),
            Err(error) => {
                self.result = Err(error);
                event_loop.exit();
            }
        }
    }
}

impl ApplicationHandler<Event> for Host {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let Some((viewport, make)) = self.start.take() else {
            return;
        };
        match Open::new(event_loop, &self.proxy, viewport, make) {
            Ok(open) => {
                // Dessinée une fois avant d'être montrée : pas de fenêtre vide au départ.
                self.open = Some(open);
                self.show(event_loop);
                if let Some(open) = &self.open {
                    open.window.set_visible(true);
                }
            }
            Err(error) => {
                self.result = Err(error);
                event_loop.exit();
            }
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: Event) {
        match event {
            Event::Repaint(at) => self.wake = Some(self.wake.map_or(at, |wake| wake.min(at))),
            Event::Accessibility(event) => {
                let Some(open) = &mut self.open else { return };
                match event.window_event {
                    accesskit_winit::WindowEvent::InitialTreeRequested => {
                        open.context.enable_accesskit();
                        self.show(event_loop);
                    }
                    accesskit_winit::WindowEvent::ActionRequested(request) => {
                        open.input.on_accesskit_action_request(request);
                        open.window.request_redraw();
                    }
                    accesskit_winit::WindowEvent::AccessibilityDeactivated => {
                        open.context.disable_accesskit();
                    }
                }
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(open) = &mut self.open else { return };
        match event {
            WindowEvent::RedrawRequested => self.show(event_loop),
            // Tout de suite : une fenêtre réduite n'est plus redessinée.
            WindowEvent::CloseRequested => {
                open.info.events.push(ViewportEvent::Close);
                self.show(event_loop);
            }
            event => {
                if open.input.on_window_event(&open.window, &event).repaint {
                    open.window.request_redraw();
                }
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        event_loop.set_control_flow(match (self.wake, &self.open) {
            (Some(at), Some(open)) if at <= Instant::now() => {
                self.wake = None;
                open.window.request_redraw();
                ControlFlow::Wait
            }
            (Some(at), Some(_)) => ControlFlow::WaitUntil(at),
            _ => ControlFlow::Wait,
        });
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        if let Some(open) = &mut self.open {
            open.context.on_exit();
            open.app.on_exit();
        }
    }
}

fn handle(window: &Window) -> Result<HWND, String> {
    match window.window_handle().map_err(text)?.as_raw() {
        RawWindowHandle::Win32(handle) => Ok(HWND(handle.hwnd.get() as *mut _)),
        _ => Err("HWND".to_owned()),
    }
}
