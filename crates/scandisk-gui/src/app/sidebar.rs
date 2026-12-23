//! Barre latérale : analyse d'un dossier, écrans de l'analyse (Vue d'ensemble, Types,
//! Âge, Recherche, Doublons, Évolution, Rapports), lecteurs avec leur jauge d'occupation,
//! analyses enregistrées récemment.

use std::path::PathBuf;

use eframe::egui::{
    self, Align2, Color32, FontId, Frame, Key, Margin, Modifiers, Painter, Rect, Role, Sense,
    Stroke, StrokeKind, Vec2, WidgetInfo, pos2,
};
use scandisk_core::health::{Health, Verdict};
use scandisk_core::platform::Volume;
use scandisk_core::text::{self, COLON};
use scandisk_core::{UnitSystem, format_size};

use super::{ExportKind, ScanDiskApp, Tab};
use crate::fonts::{Weight, Weighted};
use crate::home;
use crate::icon;
use crate::icons::{self, Icon};
use crate::palette::{
    NAV_BUTTON, NAV_DANGER, NAV_FOCUS, NAV_GOOD, NAV_HOVER, NAV_LINE, NAV_MUTED, NAV_PAGE,
    NAV_TRACK, NAV_WARNING, Palette,
};
use crate::style;
use crate::widgets::{self, SMALL, elide, follow_focus, gauge, set_sidebar};

/// Largeur de la barre latérale, et largeur réduite aux icônes quand la fenêtre est
/// étroite (fenêtre par défaut sur un écran de 1024 × 768) : le contenu garde alors la place
/// des colonnes de ses tableaux.
pub(super) const WIDTH: f32 = 204.0;
pub(super) const COMPACT_WIDTH: f32 = 64.0;
const COMPACT_BELOW: f32 = SMALL;
/// Plus étroite encore, elle s'ouvre par-dessus le contenu.
const OPENS_FROM: f32 = 700.0;

/// Largeur de la barre latérale pour une fenêtre de largeur `window` ; `names` : choix fait
/// avec le bouton de la barre, qui passe avant la largeur tant que le contenu garde sa place.
pub(super) fn width(window: f32, names: Option<bool>) -> f32 {
    if window >= OPENS_FROM && names.unwrap_or(window >= COMPACT_BELOW) {
        WIDTH
    } else {
        COMPACT_WIDTH
    }
}

/// Place de la barre ouverte par-dessus le contenu.
fn above(ctx: &egui::Context) -> Rect {
    let screen = ctx.content_rect();
    Rect::from_min_size(screen.min, Vec2::new(WIDTH, screen.height()))
}

/// La barre latérale est réduite aux icônes (libellés au survol).
fn compact(ui: &egui::Ui) -> bool {
    ui.available_width() < WIDTH / 2.0
}
/// Marge de la barre, de chaque côté.
const SIDE: f32 = 12.0;
/// Hauteur d'une ligne et d'un lecteur (nom, jauge, chiffres).
const ITEM_HEIGHT: f32 = 32.0;
const DRIVE_HEIGHT: f32 = 58.0;
/// Ligne « Santé : bonne » sous les chiffres, quand la santé du disque est connue.
const HEALTH_LINE: f32 = 16.0;
/// Milieu de l'icône et début du libellé, depuis le bord de la ligne.
const ICON_X: f32 = 22.0;
const TEXT_LEFT: f32 = 43.0;
const ICON: f32 = 20.0;
const LOGO: f32 = 30.0;
/// Texte secondaire, et sa plus petite taille quand la place manque.
const SUB_SIZE: f32 = 12.0;
const SUB_LEAST: f32 = 11.5;
/// Largeur de l'infobulle d'une page.
const PAGE_TOOLTIP: f32 = 260.0;

/// Écrans d'une analyse, dans l'ordre de la barre latérale : icône, nom, à quoi il sert.
const SCREENS: [(Tab, Icon, &text::Tr, &text::Tr); 9] = [
    (
        Tab::Tree,
        Icon::Tree,
        &text::GUI_NAV_OVERVIEW,
        &text::PAGE_OVERVIEW,
    ),
    (
        Tab::Types,
        Icon::Grid,
        &text::GUI_NAV_TYPES,
        &text::PAGE_TYPES,
    ),
    (
        Tab::Ages,
        Icon::Clock,
        &text::GUI_NAV_AGES,
        &text::PAGE_AGES,
    ),
    (
        Tab::Search,
        Icon::Search,
        &text::GUI_NAV_SEARCH,
        &text::PAGE_SEARCH,
    ),
    (
        Tab::Duplicates,
        Icon::Duplicates,
        &text::GUI_NAV_DUPLICATES,
        &text::PAGE_DUPLICATES,
    ),
    (
        Tab::Migration,
        Icon::Move,
        &text::GUI_NAV_MIGRATION,
        &text::PAGE_MIGRATION,
    ),
    (
        Tab::Cleanup,
        Icon::Trash,
        &text::GUI_NAV_CLEANUP,
        &text::PAGE_CLEANUP,
    ),
    (
        Tab::Changes,
        Icon::Compare,
        &text::GUI_NAV_CHANGES,
        &text::PAGE_CHANGES,
    ),
    (
        Tab::Reports,
        Icon::Report,
        &text::GUI_NAV_REPORTS,
        &text::PAGE_REPORTS,
    ),
];

/// Titre d'un écran et phrase qui dit à quoi il sert, repris par la barre d'outils.
pub(super) fn screen_title(tab: Tab) -> (&'static str, &'static str) {
    let screen = SCREENS.iter().find(|(t, ..)| *t == tab);
    let (_, _, label, purpose) = screen.unwrap_or(&SCREENS[0]);
    (label.get(), purpose.get())
}

/// À droite d'une page de la barre, au survol ou dès que le clavier l'atteint : son nom et la
/// phrase écrite sous son titre.
fn page_tooltip(response: egui::Response, label: &str, purpose: &str) -> egui::Response {
    let reached = widgets::ringed(&response.ctx).is_some_and(|ringed| ringed.id == response.id);
    let mut tooltip = egui::Tooltip::for_enabled(&response);
    tooltip.popup = tooltip.popup.align(egui::RectAlign::RIGHT_START).gap(8.0);
    if reached {
        tooltip.popup = tooltip.popup.open(true);
    }
    tooltip.show(|ui| {
        ui.set_max_width(PAGE_TOOLTIP);
        ui.label(egui::RichText::new(label).semibold());
        ui.label(egui::RichText::new(purpose).weak());
    });
    response
}

/// État d'une ligne. Page ouverte : fond plus clair ; lecteur analysé : sans fond. Les deux ont
/// une icône pleine, de la couleur de ScanDisk.
#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Plain,
    Open,
    Analysed,
    Disabled,
}

impl State {
    fn enabled(enabled: bool) -> State {
        if enabled {
            State::Plain
        } else {
            State::Disabled
        }
    }

    /// Lecteur : analysé, il garde sa couleur même pendant une analyse.
    fn drive(analysed: bool, enabled: bool) -> State {
        if analysed {
            State::Analysed
        } else {
            State::enabled(enabled)
        }
    }

    /// Couleur de l'icône et du libellé.
    fn inks(self, palette: &Palette) -> (Color32, Color32) {
        match self {
            State::Plain => (palette.nav_text, palette.nav_text),
            State::Open | State::Analysed => (NAV_PAGE, Color32::WHITE),
            State::Disabled => {
                let ink = palette.nav_text.gamma_multiply(0.5);
                (ink, ink)
            }
        }
    }

    fn filled(self) -> bool {
        matches!(self, State::Open | State::Analysed)
    }
}

/// Fond d'une ligne, et icône dont le milieu est en `at`.
fn paint_line(
    painter: &Painter,
    rect: Rect,
    state: State,
    hovered: bool,
    icon: Icon,
    at: egui::Pos2,
    palette: &Palette,
) {
    if state == State::Open {
        painter.rect_filled(rect, 8, palette.nav_open);
    } else if hovered && state != State::Disabled {
        painter.rect_filled(rect, 8, NAV_HOVER);
    }
    let place = Rect::from_center_size(at, Vec2::splat(ICON));
    icons::paint_as(painter, place, icon, state.filled(), state.inks(palette).0);
}

/// Page : ligne pleine largeur, et à quoi elle sert au survol.
fn page(
    ui: &mut egui::Ui,
    state: State,
    clickable: bool,
    icon: Icon,
    label: &str,
    purpose: &str,
) -> egui::Response {
    page_tooltip(line(ui, state, clickable, icon, label), label, purpose)
}

/// Ligne pleine largeur ; le nom au survol dans la barre réduite.
fn item(
    ui: &mut egui::Ui,
    state: State,
    clickable: bool,
    icon: Icon,
    label: &str,
) -> egui::Response {
    let response = line(ui, state, clickable, icon, label);
    if compact(ui) {
        response.on_hover_text(label)
    } else {
        response
    }
}

/// Icône et libellé, coupé s'il est trop long.
fn line(
    ui: &mut egui::Ui,
    state: State,
    clickable: bool,
    icon: Icon,
    label: &str,
) -> egui::Response {
    let sense = if clickable {
        Sense::click()
    } else {
        Sense::hover()
    };
    let compact = compact(ui);
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), ITEM_HEIGHT), sense);
    response.widget_info(|| WidgetInfo::selected(Role::Button, clickable, state.filled(), label));
    if ui.is_rect_visible(rect) {
        let palette = Palette::of(ui);
        let painter = ui.painter_at(rect);
        let x = if compact {
            rect.center().x
        } else {
            rect.left() + ICON_X
        };
        let at = pos2(x, rect.center().y);
        paint_line(&painter, rect, state, response.hovered(), icon, at, palette);
        if !compact {
            let font = Weight::Medium.font(style::BODY_SIZE);
            painter.text(
                pos2(rect.left() + TEXT_LEFT, rect.center().y),
                Align2::LEFT_CENTER,
                elide(&painter, label, &font, rect.width() - TEXT_LEFT - 6.0),
                font,
                state.inks(palette).1,
            );
        }
    }
    response
}

/// Logo : l'icône du programme, dessinée à la taille exacte en pixels.
fn logo(ui: &egui::Ui, rect: Rect) {
    let ctx = ui.ctx();
    let size = (rect.width() * ctx.pixels_per_point()).round() as u32;
    let id = egui::Id::unique("sidebar-logo");
    let kept = ctx.data(|data| data.get_temp::<(u32, egui::TextureHandle)>(id));
    let texture = match kept {
        Some((drawn, texture)) if drawn == size => texture,
        _ => {
            let side = size as usize;
            let image = egui::ColorImage::from_rgba_unmultiplied([side; 2], &icon::rgba(size));
            let texture = ctx.load_texture("logo", image, egui::TextureOptions::LINEAR);
            ctx.data_mut(|data| data.insert_temp(id, (size, texture.clone())));
            texture
        }
    };
    let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    ui.painter()
        .image(texture.id(), rect, whole, Color32::WHITE);
}

/// Bouton de la barre réduit à son icône.
fn small_button(ui: &mut egui::Ui, icon: Icon, hint: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, hint));
    if response.hovered() {
        ui.painter().rect_filled(rect, 7, NAV_HOVER);
    }
    let place = Rect::from_center_size(rect.center(), Vec2::splat(18.0));
    icons::paint(ui.painter(), place, icon, Palette::of(ui).nav_text);
    response.on_hover_text(hint)
}

/// « Analyser un dossier… », seul bouton de la barre à avoir un contour.
fn pick_button(ui: &mut egui::Ui, enabled: bool) -> egui::Response {
    let label = text::GUI_PICK_FOLDER.get();
    let compact = compact(ui);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), sense);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    let fade = if enabled { 1.0 } else { 0.45 };
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 8, NAV_BUTTON);
    if enabled && response.hovered() {
        painter.rect_filled(rect, 8, NAV_HOVER);
    }
    let line = Stroke::new(1.0, NAV_LINE.gamma_multiply(fade));
    painter.rect_stroke(rect, 8, line, StrokeKind::Inside);
    let ink = Color32::WHITE.gamma_multiply(fade);
    let x = if compact {
        rect.center().x
    } else {
        rect.left() + 17.0
    };
    let place = Rect::from_center_size(pos2(x, rect.center().y), Vec2::splat(18.0));
    icons::paint(&painter, place, Icon::FolderOpen, ink);
    if compact {
        return response.on_hover_text(label);
    }
    let font = Weight::Medium.font(style::BODY_SIZE);
    painter.text(
        pos2(rect.left() + 34.0, rect.center().y),
        Align2::LEFT_CENTER,
        elide(&painter, label, &font, rect.width() - 38.0),
        font,
        ink,
    );
    response
}

/// Titre de section, discret (un simple trait dans la barre réduite). Vrai si son bouton
/// « Actualiser » est cliqué.
fn heading(ui: &mut egui::Ui, label: &str, refresh: Option<&str>) -> bool {
    if compact(ui) {
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 13.0), Sense::hover());
        let line = Stroke::new(1.0, NAV_TRACK);
        ui.painter().hline(
            rect.shrink2(Vec2::new(2.0, 0.0)).x_range(),
            rect.center().y,
            line,
        );
        return false;
    }
    ui.add_space(8.0);
    let size = Vec2::new(ui.available_width(), 28.0);
    let layout = egui::Layout::right_to_left(egui::Align::Center);
    ui.allocate_ui_with_layout(size, layout, |ui| {
        ui.set_min_height(size.y);
        let clicked = refresh.is_some_and(|hint| small_button(ui, Icon::Refresh, hint).clicked());
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.add_space(SIDE);
            let text = egui::RichText::new(label).size(SUB_SIZE).color(NAV_MUTED);
            ui.add(egui::Label::new(text).truncate());
        });
        clicked
    })
    .inner
}

/// Occupation d'un volume, sur le bleu nuit de la barre.
fn usage_color(fraction: f32) -> Color32 {
    if fraction >= 0.95 {
        NAV_DANGER
    } else if fraction >= 0.90 {
        NAV_WARNING
    } else {
        NAV_FOCUS
    }
}

/// Lecteur : icône, point de montage et nom, jauge d'occupation, « 389 Gio sur 476 Gio »,
/// puis « Santé : bonne » une fois la santé du disque lue.
fn drive(
    ui: &mut egui::Ui,
    volume: &Volume,
    units: UnitSystem,
    analysed: bool,
    enabled: bool,
    health: Option<&Health>,
) -> egui::Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let state = State::drive(analysed, enabled);
    let compact = compact(ui);
    let height = if compact {
        38.0
    } else {
        DRIVE_HEIGHT + if health.is_some() { HEALTH_LINE } else { 0.0 }
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), sense);
    let mut name = home::volume_name(volume);
    // Sous Linux, le « nom » est le périphérique (/dev/…) : rien d'utile à montrer.
    if !volume.label.is_empty() && !volume.label.starts_with("/dev/") {
        name = format!("{name} · {}", volume.label);
    }
    response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, analysed, &name));
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let palette = Palette::of(ui);
    let painter = ui.painter_at(rect);
    let (icon, _) = home::kind_label(volume.kind);
    let hovered = response.hovered();
    let space = volume.space.filter(|space| space.total > 0);
    let used = space.map(|space| {
        let used = space.total.saturating_sub(space.free);
        (used, space.total, used as f32 / space.total as f32)
    });
    if compact {
        let at = pos2(rect.center().x, rect.top() + 14.0);
        paint_line(&painter, rect, state, hovered, icon, at, palette);
        if let Some((_, _, fraction)) = used {
            let center = pos2(at.x, rect.bottom() - 8.0);
            let bar = Rect::from_center_size(center, Vec2::new(20.0, 3.0));
            gauge(&painter, bar, fraction, usage_color(fraction), NAV_TRACK);
        }
        // Une pastille orange ou rouge si le disque est à surveiller ou en mauvais état.
        if let Some(Ok(h)) = health
            && h.verdict != Verdict::Good
        {
            painter.circle_filled(at + Vec2::new(10.0, -7.0), 4.0, health_color(h.verdict));
        }
        return response;
    }
    let left = rect.left() + TEXT_LEFT;
    let top = rect.top() + 15.0;
    let at = pos2(rect.left() + ICON_X, top);
    paint_line(&painter, rect, state, hovered, icon, at, palette);
    let font = Weight::Medium.font(style::BODY_SIZE);
    painter.text(
        pos2(left, top),
        Align2::LEFT_CENTER,
        elide(&painter, &name, &font, rect.right() - 6.0 - left),
        font,
        state.inks(palette).1,
    );
    let small = FontId::proportional(SUB_SIZE);
    // Un peu plus petit plutôt que coupé.
    let fitted = |text: &str, room: f32| {
        if elide(&painter, text, &small, room) == text {
            small.clone()
        } else {
            FontId::proportional(SUB_LEAST)
        }
    };
    if let Some((used, total, fraction)) = used {
        let bar = Rect::from_min_max(pos2(left, top + 13.0), pos2(rect.right() - 4.0, top + 17.0));
        gauge(&painter, bar, fraction, usage_color(fraction), NAV_TRACK);
        let amount = format!(
            "{} {} {}",
            format_size(used, units),
            text::GUI_SIDE_OF.get(),
            format_size(total, units)
        );
        let room = rect.right() - left;
        let font = fitted(&amount, room);
        painter.text(
            pos2(left, top + 29.0),
            Align2::LEFT_CENTER,
            elide(&painter, &amount, &font, room),
            font,
            NAV_MUTED,
        );
    }
    if let Some(health) = health {
        let (label, color) = match health {
            Ok(h) => (h.verdict.label(), health_color(h.verdict)),
            Err(_) => (text::HEALTH_UNAVAILABLE.get(), NAV_MUTED),
        };
        let y = top + 45.0;
        let dot = pos2(left + 4.0, y);
        if health.is_ok() {
            painter.circle_filled(dot, 4.0, color);
        } else {
            painter.circle_stroke(dot, 3.5, Stroke::new(1.0, color));
        }
        let label = format!("{}{COLON}{label}", text::GUI_SIDE_HEALTH.get());
        let room = rect.right() - left - 13.0;
        let font = fitted(&label, room);
        painter.text(
            pos2(left + 13.0, y),
            Align2::LEFT_CENTER,
            elide(&painter, &label, &font, room),
            font,
            NAV_MUTED,
        );
    }
    response
}

fn health_color(verdict: Verdict) -> Color32 {
    match verdict {
        Verdict::Good => NAV_GOOD,
        Verdict::Watch => NAV_WARNING,
        Verdict::Failing => NAV_DANGER,
    }
}

/// Infobulle d'un lecteur : point de montage, puis le détail de la santé du disque.
fn drive_tooltip(volume: &Volume, health: Option<&Health>, cross: bool) -> String {
    let mut tip = volume.mount_point.to_string_lossy().into_owned();
    if let Some(hint) = crate::home::volume_hint(volume, cross) {
        tip.push_str(&format!("\n{hint}"));
    }
    match health {
        Some(Ok(h)) => {
            tip.push_str(&format!(
                "\n{}{COLON}{}",
                text::HEALTH_TITLE.get(),
                h.summary()
            ));
            if !h.model.is_empty() {
                tip.push_str(&format!("\n{}", h.model));
            }
            match h.verdict {
                Verdict::Good => {}
                Verdict::Watch => tip.push_str(&format!("\n{}", text::HEALTH_WATCH_HINT.get())),
                Verdict::Failing => tip.push_str(&format!("\n{}", text::HEALTH_FAILING_HINT.get())),
            }
        }
        Some(Err(unavailable)) => tip.push_str(&format!(
            "\n{}{COLON}{} ({})",
            text::HEALTH_TITLE.get(),
            text::HEALTH_UNAVAILABLE.get(),
            unavailable.reason()
        )),
        None => {}
    }
    tip
}

impl ScanDiskApp {
    /// Barre latérale à gauche de la fenêtre.
    pub(super) fn sidebar_panel(&mut self, ui: &mut egui::Ui) {
        let nav = Palette::of(ui).nav;
        let frame = Frame::new().fill(nav).inner_margin(Margin {
            left: SIDE as i8,
            ..Margin::ZERO
        });
        self.sidebar_over &= ui.available_width() < OPENS_FROM;
        let above = above(ui.ctx());
        if self.sidebar_over {
            self.close_sidebar(ui.ctx(), above);
        }
        let panel = egui::Panel::left("sidebar")
            .resizable(false)
            .show_separator_line(false)
            .frame(frame)
            .exact_size(width(ui.available_width(), self.prefs.sidebar_names));
        if self.sidebar_over {
            panel.show(ui, |_| ());
            self.sidebar_above(ui.ctx(), frame, above);
        } else {
            let response = panel.show(ui, |ui| self.sidebar(ui)).response;
            set_sidebar(ui.ctx(), response.layer_id, response.rect);
        }
    }

    /// Échap ou un clic ailleurs referme la barre ouverte par-dessus le contenu ; le choix
    /// d'un écran aussi.
    fn close_sidebar(&mut self, ctx: &egui::Context, rect: Rect) {
        let escape = !self.dialog_open(ctx)
            && ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
        let elsewhere = ctx.input(|input| {
            let pos = input.pointer.interact_pos();
            input.pointer.any_pressed() && pos.is_some_and(|pos| !rect.contains(pos))
        });
        if escape || elsewhere {
            self.sidebar_over = false;
            self.sidebar_moved = escape;
        }
    }

    /// Barre ouverte par-dessus le contenu d'une fenêtre étroite.
    fn sidebar_above(&mut self, ctx: &egui::Context, frame: Frame, rect: Rect) {
        let area = egui::Area::new(egui::Id::unique("sidebar-over"))
            .order(egui::Order::Middle)
            .fixed_pos(rect.min)
            .show(ctx, |ui| {
                // Le voile reçoit le clic qui referme la barre, à la place du contenu ; le
                // clavier ne s'y arrête pas.
                let screen = ctx.content_rect();
                ui.set_clip_rect(screen);
                ui.allocate_rect(screen, Sense::CLICK);
                ui.painter().rect_filled(screen, 0.0, style::light_veil());
                ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                    let frame = frame.shadow(ui.visuals().popup_shadow);
                    frame.show(ui, |ui| {
                        ui.set_min_size(ui.available_size());
                        self.sidebar(ui);
                    });
                });
            });
        set_sidebar(ctx, area.response.layer_id, rect);
    }

    /// Dessine la barre latérale et exécute l'action choisie.
    fn sidebar(&mut self, ui: &mut egui::Ui) {
        let busy = self.busy();
        ui.spacing_mut().item_spacing.y = 1.0;
        // Poignée de défilement claire sur le bleu nuit.
        let widgets = &mut ui.visuals_mut().widgets;
        for w in [
            &mut widgets.inactive,
            &mut widgets.hovered,
            &mut widgets.active,
        ] {
            w.fg_stroke.color = Color32::WHITE;
        }
        // La marge droite est à l'intérieur : la poignée se range contre le bord.
        let inside = Frame::new().inner_margin(Margin {
            right: SIDE as i8,
            ..Margin::ZERO
        });
        inside.show(ui, |ui| self.sidebar_top(ui, busy));
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                inside.show(ui, |ui| {
                    self.screens(ui);
                    self.drives(ui, busy);
                    self.saved(ui, busy);
                    ui.add_space(12.0);
                });
                follow_focus(ui);
            });
    }

    /// Logo, nom, bouton qui réduit ou agrandit la barre, et « Analyser un dossier… ».
    fn sidebar_top(&mut self, ui: &mut egui::Ui, busy: bool) {
        let compact = compact(ui);
        let size = Vec2::new(ui.available_width(), LOGO);
        let moved = std::mem::take(&mut self.sidebar_moved);
        let follow = |button: egui::Response| {
            if moved {
                button.request_focus();
            }
            button.clicked()
        };
        let mut toggled = false;
        if compact {
            ui.add_space(17.0);
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            logo(ui, Rect::from_center_size(rect.center(), Vec2::splat(LOGO)));
            ui.add_space(10.0);
            let label = text::GUI_SIDE_EXPAND.get();
            toggled = follow(item(ui, State::Plain, true, Icon::Sidebar, label));
            ui.add_space(1.0);
        } else {
            ui.add_space(20.0);
            let layout = egui::Layout::right_to_left(egui::Align::Center);
            ui.allocate_ui_with_layout(size, layout, |ui| {
                ui.set_min_height(size.y);
                let label = text::GUI_SIDE_COLLAPSE.get();
                toggled = follow(small_button(ui, Icon::Sidebar, label));
                let left = ui.max_rect().left() + 8.0;
                let middle = ui.max_rect().center().y;
                let place =
                    Rect::from_center_size(pos2(left + LOGO / 2.0, middle), Vec2::splat(LOGO));
                logo(ui, place);
                ui.painter().text(
                    pos2(place.right() + 11.0, middle),
                    Align2::LEFT_CENTER,
                    text::GUI_APP_TITLE.get(),
                    Weight::SemiBold.font(17.0),
                    Color32::WHITE,
                );
            });
            ui.add_space(14.0);
        }
        if pick_button(ui, !busy).clicked() {
            self.pick_folder();
        }
        if toggled && ui.ctx().content_rect().width() < OPENS_FROM {
            self.sidebar_over = compact;
            self.sidebar_moved = true;
        } else if toggled {
            self.prefs.sidebar_names = Some(compact);
            self.prefs_dirty_since
                .get_or_insert_with(std::time::Instant::now);
        }
        ui.add_space(6.0);
    }

    /// Écrans de l'analyse affichée (grisés sans analyse ; « Évolution » après une
    /// comparaison seulement), puis « Programmes », qui n'en dépend pas.
    fn screens(&mut self, ui: &mut egui::Ui) {
        let programs = self.programs.open;
        // Sans analyse, l'accueil n'a pas d'autre entrée d'où y revenir.
        if self.programs_available
            && self.session.is_none()
            && page(
                ui,
                if programs { State::Plain } else { State::Open },
                true,
                Icon::Home,
                text::GUI_NAV_HOME.get(),
                text::PAGE_HOME.get(),
            )
            .clicked()
        {
            self.programs.open = false;
            self.sidebar_over = false;
        }
        let current = self.session.as_ref().map(|s| s.tab);
        let has_changes = self
            .session
            .as_ref()
            .is_some_and(|s| s.changes.comparison.is_some());
        self.screen_rects.clear();
        for (tab, icon, label, purpose) in SCREENS {
            if tab == Tab::Changes && !has_changes {
                continue;
            }
            let state = if current == Some(tab) && !programs {
                State::Open
            } else {
                State::enabled(current.is_some())
            };
            let purpose = if tab == Tab::Migration {
                &text::PAGE_MIGRATION_TIP
            } else {
                purpose
            };
            let response = page(ui, state, current.is_some(), icon, label, purpose);
            self.screen_rects.push((tab, response.rect));
            if response.clicked() {
                if let Some(session) = self.session.as_mut() {
                    session.tab = tab;
                }
                self.programs.open = false;
                self.sidebar_over = false;
            }
        }
        if self.programs_available
            && page(
                ui,
                if programs { State::Open } else { State::Plain },
                true,
                Icon::Package,
                text::GUI_NAV_PROGRAMS.get(),
                text::PAGE_PROGRAMS.get(),
            )
            .clicked()
        {
            self.programs.open = true;
            self.sidebar_over = false;
        }
    }

    /// Lecteurs : un clic lance l'analyse du lecteur entier.
    fn drives(&mut self, ui: &mut egui::Ui, busy: bool) {
        let refresh = text::GUI_SIDE_DRIVES_REFRESH.get();
        if heading(ui, text::GUI_SIDE_DRIVES.get(), Some(refresh)) {
            self.refresh_volumes();
        }
        let analysed = self
            .session
            .as_ref()
            .map(|s| s.lock().root_path().to_path_buf());
        let mut chosen: Option<PathBuf> = None;
        if let Some(folder) = &self.personal
            && item(
                ui,
                State::drive(analysed.as_ref() == Some(folder), !busy),
                !busy,
                Icon::Home,
                text::GUI_HOME_PERSONAL.get(),
            )
            .on_hover_text(folder.to_string_lossy())
            .clicked()
        {
            chosen = Some(folder.clone());
        }
        if let Some(volumes) = self.volumes.as_deref() {
            for g in home::group(volumes) {
                let volume = g.primary;
                let selected = analysed.as_deref() == Some(volume.mount_point.as_path());
                let health = self.health.get(&volume.mount_point);
                let response = drive(ui, volume, self.display.units, selected, !busy, health)
                    .on_hover_text(drive_tooltip(volume, health, self.options.cross_mounts));
                if response.clicked() {
                    chosen = Some(volume.mount_point.clone());
                }
            }
        } else {
            ui.horizontal(|ui| {
                ui.add_space(SIDE);
                ui.add(egui::Spinner::new().size(16.0).color(NAV_MUTED));
                if !compact(ui) {
                    let text = egui::RichText::new(text::GUI_HOME_LOADING.get());
                    let text = text.size(SUB_SIZE).color(NAV_MUTED);
                    ui.add(egui::Label::new(text).truncate());
                }
            });
        }
        if let Some(path) = chosen {
            self.start_scan(&path);
        }
    }

    /// Analyses enregistrées récemment, puis ouvrir, enregistrer et comparer.
    fn saved(&mut self, ui: &mut egui::Ui, busy: bool) {
        heading(ui, text::GUI_SIDE_SAVED.get(), None);
        let usable = State::enabled(!busy);
        let mut chosen = None;
        for path in &self.prefs.recent_scans {
            let name = path
                .file_stem()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.to_string_lossy().into_owned());
            if item(ui, usable, !busy, Icon::Clock, &name)
                .on_hover_text(path.to_string_lossy())
                .clicked()
            {
                chosen = Some(path.clone());
            }
        }
        if let Some(path) = chosen {
            self.open_snapshot_file(path);
        }
        let has_session = self.session.is_some();
        if item(
            ui,
            usable,
            !busy,
            Icon::FolderOpen,
            text::GUI_SIDE_OPEN.get(),
        )
        .on_hover_text(text::GUI_SIDE_OPEN_HINT.get())
        .clicked()
        {
            self.open_snapshot();
        }
        let can_save = has_session && !busy;
        let state = State::enabled(can_save);
        if item(ui, state, can_save, Icon::Save, text::GUI_SIDE_SAVE.get())
            .on_hover_text(text::GUI_SIDE_SAVE_HINT.get())
            .clicked()
        {
            self.export(ExportKind::Snapshot, None);
        }
        if item(
            ui,
            state,
            can_save,
            Icon::Compare,
            text::GUI_SIDE_COMPARE.get(),
        )
        .on_hover_text(text::GUI_SIDE_COMPARE_HINT.get())
        .clicked()
        {
            self.compare_snapshot();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scandisk_core::health::{DiskHealth, Unavailable};
    use scandisk_core::platform::VolumeKind;

    /// « Tout le système » dit que les autres disques restent à part.
    #[test]
    fn the_whole_system_tells_what_it_leaves_out() {
        let volume = Volume {
            mount_point: PathBuf::from("/"),
            label: "/dev/nvme0n1p2".into(),
            fs_type: "btrfs".into(),
            kind: VolumeKind::Fixed,
            space: None,
        };
        assert_eq!(
            drive_tooltip(&volume, None, false),
            format!("/\n{}", text::GUI_WHOLE_SYSTEM_HINT.get())
        );
        // Points de montage traversés : les autres disques sont inclus.
        assert_eq!(
            drive_tooltip(&volume, None, true),
            format!("/\n{}", text::GUI_WHOLE_SYSTEM_CROSS_HINT.get())
        );
    }

    #[test]
    fn drive_tooltip_details_the_disk_health() {
        let volume = Volume {
            mount_point: PathBuf::from("C:\\"),
            label: "Windows".into(),
            fs_type: "NTFS".into(),
            kind: VolumeKind::Fixed,
            space: None,
        };
        assert_eq!(drive_tooltip(&volume, None, false), "C:\\");
        let worn = DiskHealth {
            model: "Samsung SSD 860 EVO".into(),
            verdict: Verdict::Watch,
            hours: None,
            wear: Some(93),
            bad_sectors: None,
            temperature: None,
            read_at: None,
            disks: 1,
        };
        assert_eq!(
            drive_tooltip(&volume, Some(&Ok(worn)), false),
            format!(
                "C:\\\nSanté du disque : à surveiller · usure\u{a0}93\u{a0}%\nSamsung SSD 860 EVO\n{}",
                text::HEALTH_WATCH_HINT.get()
            )
        );
        assert_eq!(
            drive_tooltip(&volume, Some(&Err(Unavailable::ToolMissing)), false),
            format!(
                "C:\\\nSanté du disque : non disponible ({})",
                text::HEALTH_TOOL_MISSING.get()
            )
        );
    }
}
