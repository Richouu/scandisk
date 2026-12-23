//! Écran « Rapports » : client, format, portée et niveaux à gauche, avec les rapports
//! récents dessous ; aperçu du rapport à droite (sous le formulaire si la fenêtre est
//! étroite).

use std::path::PathBuf;

use eframe::egui::{self, Align, Color32, Layout, RichText, Sense, Vec2};
use scandisk_core::analysis::{SizeKind, sorted_children};
use scandisk_core::categories::{Category, type_stats};
use scandisk_core::filter::now_secs;
use scandisk_core::text::{self, COLON};
use scandisk_core::{NodeFlags, NodeId, Tree, format_size};

use super::{ExportKind, ScanDiskApp, chart_folder};
use crate::fonts::Weighted;
use crate::icons::{self, Icon};
use crate::palette::Palette;
use crate::widgets::{card, checkbox, field, follow_focus, gauge};
use crate::{actions, format, style};

/// Largeur du formulaire, et largeurs de l'aperçu placé à sa droite.
const FORM_WIDTH: f32 = 540.0;
const FORM_MIN_WIDTH: f32 = 440.0;
const PREVIEW_MIN_WIDTH: f32 = 340.0;
const PREVIEW_MAX_WIDTH: f32 = 520.0;
/// Espace entre deux champs côte à côte, et entre deux groupes de champs.
const GAP: f32 = 12.0;
/// Hauteur d'une ligne de l'aperçu et des rapports récents.
const ROW: f32 = 22.0;
/// Largeur des barres et des tailles dans l'aperçu.
const PREVIEW_BAR: f32 = 90.0;
const PREVIEW_SIZE: f32 = 72.0;
/// Lignes de l'aperçu.
const PREVIEW_FOLDERS: usize = 6;
const PREVIEW_TYPES: usize = 3;

/// Formats proposés, dans l'ordre du sélecteur.
const FORMATS: [(ExportKind, &text::Tr); 4] = [
    (ExportKind::Pdf, &text::GUI_RB_PDF),
    (ExportKind::Html, &text::GUI_RB_HTML),
    (ExportKind::Csv, &text::GUI_RB_CSV),
    (ExportKind::Json, &text::GUI_RB_JSON),
];

/// Choix de l'étendue de l'arborescence exportée : (arborescence, niveaux).
const LEVEL_CHOICES: [(bool, Option<usize>); 6] = [
    (true, Some(1)),
    (true, Some(2)),
    (true, Some(3)),
    (true, Some(5)),
    (true, None),
    (false, None),
];

fn levels_label(full: bool, levels: Option<usize>) -> String {
    match (full, levels) {
        (false, _) => text::GUI_EXPORT_LEVELS_TOP.get().to_string(),
        (true, None) => text::GUI_EXPORT_LEVELS_ALL.get().to_string(),
        (true, Some(1)) => text::GUI_EXPORT_LEVEL_ONE.get().to_string(),
        (true, Some(n)) => format!("{n} {}", text::GUI_EXPORT_LEVELS_N.get()),
    }
}

/// Libellé discret au-dessus d'un champ.
fn field_label(ui: &mut egui::Ui, label: &str) {
    ui.label(RichText::new(label).weak());
}

/// Cellule de largeur fixe, contenu aligné selon `layout`.
fn cell<R>(
    ui: &mut egui::Ui,
    width: f32,
    layout: Layout,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    ui.allocate_ui_with_layout(Vec2::new(width, ROW), layout, |ui| {
        ui.set_min_size(Vec2::new(width, ROW));
        add(ui)
    })
    .inner
}

fn left() -> Layout {
    Layout::left_to_right(Align::Center)
}

/// Barre de proportion fine (aperçu).
fn thin_bar(ui: &mut egui::Ui, width: f32, fraction: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, ROW), Sense::hover());
    let bar = egui::Rect::from_center_size(rect.center(), Vec2::new(width, 6.0));
    let track = Palette::of(ui).gauge_track;
    gauge(ui.painter(), bar, fraction, color, track);
}

fn fraction(part: u64, whole: u64) -> f32 {
    if whole == 0 {
        0.0
    } else {
        (part as f64 / whole as f64).clamp(0.0, 1.0) as f32
    }
}

/// Données de l'aperçu, calculées une fois par dossier exporté (`Session::report_preview`,
/// remis à `None` quand l'arbre ou la taille de référence change).
pub(super) struct ReportPreview {
    /// Dossier exporté.
    scope: NodeId,
    /// Son chemin et sa taille.
    path: String,
    total: u64,
    /// Ses plus gros éléments : nom et taille.
    pub(super) folders: Vec<(String, u64)>,
    /// Ses plus grosses catégories de fichiers : catégorie et taille.
    types: Vec<(Category, u64)>,
    /// Ses éléments non lus.
    pub(super) errors: u64,
}

impl ReportPreview {
    fn compute(tree: &Tree, scope: NodeId, kind: SizeKind) -> ReportPreview {
        let folders = sorted_children(tree, scope, kind)
            .into_iter()
            .take(PREVIEW_FOLDERS)
            .map(|id| {
                let node = tree.get(id);
                (node.name().to_string_lossy().into_owned(), kind.of(node))
            })
            .collect();
        let types = type_stats(tree, scope, kind)
            .categories
            .into_iter()
            .take(PREVIEW_TYPES)
            .map(|c| (c.category, c.total.size(kind)))
            .collect();
        ReportPreview {
            scope,
            path: tree.path(scope).to_string_lossy().into_owned(),
            total: kind.of(tree.get(scope)),
            folders,
            types,
            errors: tree
                .descendants(scope)
                .filter(|&id| tree.get(id).flags.contains(NodeFlags::ERROR))
                .count() as u64,
        }
    }
}

impl ScanDiskApp {
    pub(super) fn reports_screen(&mut self, ui: &mut egui::Ui) {
        let inside = egui::Margin::same(18);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // L'ombre des cartes n'est pas coupée.
                egui::Frame::new().inner_margin(2).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = GAP;
                    let width = ui.available_width();
                    let form = |ui: &mut egui::Ui, app: &mut ScanDiskApp| {
                        card(ui).inner_margin(inside).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            app.report_form(ui);
                        });
                    };
                    let recent = |ui: &mut egui::Ui, app: &mut ScanDiskApp| {
                        ui.add_space(GAP - ui.spacing().item_spacing.y);
                        card(ui).inner_margin(inside).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            app.recent_reports(ui);
                        });
                    };
                    if width >= FORM_MIN_WIDTH + GAP + PREVIEW_MIN_WIDTH {
                        let left = (width - GAP - PREVIEW_MIN_WIDTH)
                            .max((width - GAP) * 0.56)
                            .min(FORM_WIDTH);
                        ui.horizontal_top(|ui| {
                            ui.vertical(|ui| {
                                ui.set_width(left);
                                form(ui, self);
                                recent(ui, self);
                            });
                            ui.vertical(|ui| {
                                ui.set_width(ui.available_width().min(PREVIEW_MAX_WIDTH));
                                self.report_preview(ui);
                            });
                        });
                    } else {
                        form(ui, self);
                        ui.add_space(GAP - ui.spacing().item_spacing.y);
                        self.report_preview(ui);
                        recent(ui, self);
                    }
                });
                follow_focus(ui);
            });
    }

    /// Client et poste, format, portée et niveaux, puis le bouton qui produit le fichier.
    fn report_form(&mut self, ui: &mut egui::Ui) {
        let half = (ui.available_width() - GAP) / 2.0;
        let enabled = self.session.is_some() && !self.busy() && self.export_rx.is_none();
        let machine = self.session.as_ref().map(|s| s.machine.clone());
        // Nom du dossier qui serait exporté avec « Dossier sélectionné ».
        let folder_name = self.session.as_ref().map(|session| {
            let tree = session.lock();
            let id = chart_folder(&tree, session.view.selected);
            if id == NodeId::ROOT {
                tree.root_path().to_string_lossy().into_owned()
            } else {
                tree.get(id).name().to_string_lossy().into_owned()
            }
        });

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            ui.vertical(|ui| {
                ui.set_width(half);
                field_label(ui, text::GUI_REPORT_CLIENT.get());
                let client = egui::TextEdit::singleline(&mut self.report_client)
                    .hint_text(text::GUI_REPORT_CLIENT_HINT.get())
                    .desired_width(half);
                ui.add(field(client));
            });
            ui.vertical(|ui| {
                ui.set_width(half);
                field_label(ui, text::GUI_REPORT_COMPUTER.get());
                let shown = machine
                    .as_ref()
                    .map(|m| format!("{} · {}", m.computer_label(), m.session_label()))
                    .unwrap_or_default();
                let size = Vec2::new(half, 34.0);
                let field = egui::Frame::new()
                    .fill(Palette::of(ui).hover)
                    .corner_radius(7)
                    .inner_margin(egui::Margin::symmetric(10, 0))
                    .show(ui, |ui| {
                        let inside = size - Vec2::new(20.0, 0.0);
                        ui.allocate_ui_with_layout(inside, left(), |ui| {
                            ui.set_min_size(inside);
                            ui.add(egui::Label::new(shown).truncate());
                        });
                    })
                    .response;
                if let Some(machine) = &machine {
                    field.on_hover_text(machine.summary());
                }
                ui.label(
                    RichText::new(text::GUI_REPORT_COMPUTER_NOTE.get())
                        .small()
                        .weak(),
                );
            });
        });

        ui.add_space(GAP);
        field_label(ui, text::GUI_REPORT_FORMAT.get());
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            for (kind, label) in FORMATS {
                let icon = match kind {
                    ExportKind::Html => Icon::Globe,
                    ExportKind::Csv => Icon::Table,
                    ExportKind::Json => Icon::Code,
                    ExportKind::Pdf | ExportKind::Snapshot => Icon::Report,
                };
                let chosen = self.report_format == kind;
                if icons::selectable(ui, chosen, icon, label.get()).clicked() {
                    self.report_format = kind;
                }
            }
        });

        ui.add_space(GAP);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            ui.vertical(|ui| {
                ui.set_width(half);
                field_label(ui, text::GUI_GROUP_SCOPE.get());
                let selection = match &folder_name {
                    Some(name) => {
                        format!("{}{COLON}{name}", text::GUI_EXPORT_SCOPE_SELECTION.get())
                    }
                    None => text::GUI_EXPORT_SCOPE_SELECTION.get().to_string(),
                };
                let current = if self.export_selection {
                    selection.clone()
                } else {
                    text::GUI_EXPORT_SCOPE_ALL.get().to_string()
                };
                egui::ComboBox::from_id_salt("report_scope")
                    .width(half)
                    .truncate()
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut self.export_selection,
                            false,
                            text::GUI_EXPORT_SCOPE_ALL.get(),
                        );
                        ui.selectable_value(&mut self.export_selection, true, selection)
                            .on_hover_text(text::GUI_EXPORT_SCOPE_HINT.get());
                    });
            });
            ui.vertical(|ui| {
                ui.set_width(half);
                field_label(ui, text::GUI_EXPORT_LEVELS.get());
                let listing = &mut self.export_listing;
                let current = levels_label(listing.full, listing.levels);
                egui::ComboBox::from_id_salt("export_levels")
                    .width(half)
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        for (full, levels) in LEVEL_CHOICES {
                            let selected =
                                listing.full == full && (!full || listing.levels == levels);
                            if ui
                                .selectable_label(selected, levels_label(full, levels))
                                .clicked()
                            {
                                listing.full = full;
                                listing.levels = levels;
                            }
                        }
                    })
                    .response
                    .on_hover_text(text::GUI_EXPORT_LEVELS_HINT.get());
                ui.add_space(4.0);
                ui.add_enabled_ui(self.export_listing.full, |ui| {
                    let label = text::GUI_EXPORT_WITH_FILES.get();
                    checkbox(ui, &mut self.export_listing.files, label);
                });
            });
        });

        ui.add_space(GAP);
        let data = matches!(self.report_format, ExportKind::Csv | ExportKind::Json);
        let label = if data {
            text::GUI_REPORT_EXPORT_DATA.get()
        } else {
            text::GUI_REPORT_GENERATE.get()
        };
        let mut generate = false;
        ui.horizontal(|ui| {
            generate = ui
                .add_enabled_ui(enabled, |ui| icons::primary(ui, None, label))
                .inner
                .clicked();
            if let Some(dir) = self.prefs.recent_reports.first().and_then(|p| p.parent()) {
                ui.add(
                    egui::Label::new(
                        RichText::new(format!(
                            "{} {}",
                            text::GUI_REPORT_SAVED_IN.get(),
                            dir.display()
                        ))
                        .small()
                        .weak(),
                    )
                    .truncate(),
                );
            }
        });
        if generate {
            let scope = self.export_scope();
            self.export(self.report_format, scope);
        }
    }

    /// Rapports produits récemment (ceux qui existent encore) : ouvrir, ou afficher dans
    /// le gestionnaire de fichiers.
    fn recent_reports(&mut self, ui: &mut egui::Ui) {
        let title = RichText::new(text::GUI_REPORT_RECENT.get());
        ui.label(title.size(style::SECTION_SIZE).semibold());
        ui.add_space(4.0);
        let reports: Vec<(PathBuf, Option<i64>)> = self
            .prefs
            .recent_reports
            .iter()
            .filter_map(|path| {
                let modified = std::fs::metadata(path).ok()?.modified().ok();
                let secs = modified
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .and_then(|d| i64::try_from(d.as_secs()).ok());
                Some((path.clone(), secs))
            })
            .collect();
        if reports.is_empty() {
            ui.label(RichText::new(text::GUI_REPORT_RECENT_EMPTY.get()).weak());
            return;
        }
        let width = ui.available_width();
        let name_w = (width * 0.48).floor();
        let date_w = 96.0;
        let reveal_w = icons::BUTTON;
        let gaps = 3.0 * ui.spacing().item_spacing.x;
        let folder_w = (width - name_w - date_w - reveal_w - gaps).max(40.0);
        ui.horizontal(|ui| {
            for (title, w) in [
                (text::GUI_REPORT_COL_NAME.get(), name_w),
                (text::GUI_REPORT_COL_FOLDER.get(), folder_w),
                (text::GUI_REPORT_COL_DATE.get(), date_w),
            ] {
                cell(ui, w, left(), |ui| {
                    ui.label(RichText::new(title).small().weak());
                });
            }
        });
        ui.separator();
        let now = now_secs();
        for (path, modified) in reports {
            ui.horizontal(|ui| {
                cell(ui, name_w, left(), |ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(Vec2::splat(icons::SIZE), Sense::hover());
                    let icon = match path.extension().and_then(|e| e.to_str()) {
                        Some("csv") => Icon::Table,
                        Some("json") => Icon::Code,
                        _ => Icon::Report,
                    };
                    icons::paint(ui.painter(), rect, icon, ui.visuals().weak_text_color());
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let link = ui
                        .add(
                            egui::Label::new(
                                RichText::new(name).color(ui.visuals().hyperlink_color),
                            )
                            .truncate()
                            .sense(Sense::click()),
                        )
                        .on_hover_text(format!(
                            "{}\n{}",
                            path.display(),
                            text::GUI_REPORT_OPEN_HINT.get()
                        ));
                    if link.clicked() {
                        actions::open(&path);
                    }
                });
                cell(ui, folder_w, left(), |ui| {
                    let folder = path
                        .parent()
                        .map(|p| p.display().to_string())
                        .unwrap_or_default();
                    ui.add(egui::Label::new(RichText::new(folder).weak()).truncate());
                });
                cell(ui, date_w, left(), |ui| {
                    ui.label(RichText::new(format::relative_date(modified, now)).weak());
                });
                if icons::icon_button(ui, Icon::Reveal, text::GUI_MENU_REVEAL.get()).clicked() {
                    actions::reveal(&path);
                }
            });
        }
    }

    /// Aperçu du rapport tel qu'il sera produit : en-tête, poste, disque, dossiers
    /// principaux, types et doublons (dossiers seuls pour les données CSV et JSON).
    fn report_preview(&mut self, ui: &mut egui::Ui) {
        let format = self.report_format;
        let (units, kind) = (self.display.units, self.display.basis);
        let client = self.report_client.trim().to_string();
        let scope = self.export_scope().unwrap_or(NodeId::ROOT);
        let busy = self.busy();
        let palette = Palette::of(ui);
        card(ui)
            .inner_margin(egui::Margin::same(18))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let Some(session) = self.session.as_mut() else {
                    ui.label(RichText::new(text::GUI_REPORT_PREVIEW_EMPTY.get()).weak());
                    return;
                };
                if busy {
                    ui.label(RichText::new(text::GUI_REPORT_PREVIEW_WAIT.get()).weak());
                    return;
                }
                if session
                    .report_preview
                    .as_ref()
                    .is_none_or(|p| p.scope != scope)
                {
                    let preview = ReportPreview::compute(&session.lock(), scope, kind);
                    session.report_preview = Some(preview);
                }
                let whole = scope == NodeId::ROOT;
                let duplicates = session.duplicates.current_report().map(|r| {
                    let space = r.space(format_size(r.wasted(), units));
                    (r.groups.len(), space, r.outdated)
                });
                let disk = session
                    .disk
                    .as_ref()
                    .filter(|d| whole && !d.network)
                    .map(|d| d.space);
                let (scanned_at, machine) = (session.scanned_at, session.machine.clone());
                let Some(preview) = session.report_preview.as_ref() else {
                    return;
                };
                let errors = preview.errors;
                let small = |s: &str| RichText::new(s).small().weak();
                let size = |bytes: u64| format_size(bytes, units);

                ui.horizontal(|ui| {
                    ui.add(egui::Label::new(small(&client)).truncate());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(small(&format::date(Some(scanned_at))));
                    });
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new(text::REPORT_TITLE.get())
                        .size(style::KEY_SIZE - 3.0)
                        .semibold(),
                );
                ui.add(egui::Label::new(RichText::new(&preview.path).strong()).truncate());
                let line = format!(
                    "{} · {} · {} {}",
                    machine.computer_label(),
                    machine.session_label(),
                    size(preview.total),
                    text::GUI_REPORT_ANALYSED.get()
                );
                ui.add(egui::Label::new(small(&line)).truncate())
                    .on_hover_text(machine.summary());
                if let Some(space) = disk {
                    let (rect, _) = ui
                        .allocate_exact_size(Vec2::new(ui.available_width(), 10.0), Sense::hover());
                    let bar =
                        egui::Rect::from_center_size(rect.center(), Vec2::new(rect.width(), 6.0));
                    let painter = ui.painter();
                    painter.rect_filled(bar, 3.0, palette.gauge_track);
                    let used = space.total.saturating_sub(space.free);
                    let used_w = bar.width() * fraction(used, space.total);
                    let analysed_w = bar.width() * fraction(preview.total.min(used), space.total);
                    let color = palette.usage(fraction(used, space.total));
                    painter.rect_filled(
                        egui::Rect::from_min_size(bar.min, Vec2::new(used_w, bar.height())),
                        3.0,
                        style::translucent(color, 110),
                    );
                    painter.rect_filled(
                        egui::Rect::from_min_size(bar.min, Vec2::new(analysed_w, bar.height())),
                        3.0,
                        color,
                    );
                }

                let section = |ui: &mut egui::Ui, title: &str| {
                    ui.add_space(GAP);
                    ui.label(small(title));
                };
                let row = |ui: &mut egui::Ui, name: &str, part: u64, color: Color32| {
                    ui.horizontal(|ui| {
                        let gaps = 2.0 * ui.spacing().item_spacing.x;
                        let name_w = ui.available_width() - PREVIEW_BAR - PREVIEW_SIZE - gaps;
                        cell(ui, name_w.max(40.0), left(), |ui| {
                            ui.add(egui::Label::new(name).truncate());
                        });
                        thin_bar(ui, PREVIEW_BAR, fraction(part, preview.total), color);
                        cell(
                            ui,
                            PREVIEW_SIZE,
                            Layout::right_to_left(Align::Center),
                            |ui| {
                                ui.label(size(part));
                            },
                        );
                    });
                };

                if matches!(format, ExportKind::Csv | ExportKind::Json) {
                    ui.add_space(GAP);
                    let note = if format == ExportKind::Csv {
                        text::GUI_REPORT_PREVIEW_CSV.get()
                    } else {
                        text::GUI_REPORT_PREVIEW_JSON.get()
                    };
                    ui.label(RichText::new(note).weak());
                }
                section(ui, text::GUI_REPORT_PREVIEW_FOLDERS.get());
                for (name, part) in &preview.folders {
                    row(ui, name, *part, palette.gauge);
                }
                if matches!(format, ExportKind::Pdf | ExportKind::Html) {
                    if !preview.types.is_empty() {
                        section(ui, text::GUI_REPORT_PREVIEW_TYPES.get());
                        for (category, part) in &preview.types {
                            row(
                                ui,
                                category.label(),
                                *part,
                                style::category_color(*category),
                            );
                        }
                    }
                    if whole {
                        section(ui, text::GUI_REPORT_PREVIEW_DUPLICATES.get());
                        let summary = match &duplicates {
                            Some((groups, space, _)) => format!(
                                "{} {} · {} {}",
                                format::count(*groups as u64),
                                text::plural(
                                    *groups as u64,
                                    &text::GUI_DUP_GROUP,
                                    &text::GUI_DUP_GROUPS
                                ),
                                space,
                                text::GUI_DUP_RECOVERABLE.get()
                            ),
                            _ => text::GUI_REPORT_PREVIEW_NO_DUPLICATES.get().to_string(),
                        };
                        ui.label(summary);
                        if duplicates.is_some_and(|(_, _, outdated)| outdated) {
                            ui.label(small(text::DUP_OUTDATED.get()));
                        }
                    }
                    if errors > 0 {
                        section(ui, text::REPORT_ERRORS.get());
                        ui.label(format!(
                            "{} · {}",
                            format::count(errors),
                            text::plural(
                                errors,
                                &text::GUI_REPORT_PREVIEW_ERRORS_ONE,
                                &text::GUI_REPORT_PREVIEW_ERRORS
                            )
                        ));
                    }
                }
                ui.add_space(GAP);
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(small(&format!(
                        "{} {}",
                        text::REPORT_FOOTER.get(),
                        env!("CARGO_PKG_VERSION")
                    )));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let label = FORMATS
                            .iter()
                            .find(|(k, _)| *k == format)
                            .map_or("", |(_, label)| label);
                        ui.label(small(label));
                    });
                });
            });
    }
}
