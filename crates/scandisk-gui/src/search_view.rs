//! Onglet « Recherche » : filtres combinables (nom, taille minimale, date, type), total
//! des fichiers retenus et liste des plus gros.

use eframe::egui;
use scandisk_core::analysis::SizeKind;
use scandisk_core::categories::Category;
use scandisk_core::filter::{
    DateFilter, FileFilter, MONTH_DAYS, NamePattern, SearchResult, YEAR_DAYS, now_secs, search,
};
use scandisk_core::units::{format_percent, parse_size};
use scandisk_core::{NodeId, Tree, format_size, text};

use crate::file_list::FileList;
use crate::fonts::Weighted;
use crate::format;
use crate::icons::{self, Icon};
use crate::view::{DisplayOptions, MenuState, ViewAction, empty_state};
use crate::widgets::{field, together};

/// Nombre de fichiers listés.
const FILES_SHOWN: usize = 500;

/// Choix de date proposés.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DatePreset {
    #[default]
    Any,
    NewerMonth,
    NewerSixMonths,
    OlderSixMonths,
    OlderYear,
    OlderThreeYears,
}

impl DatePreset {
    const ALL: [DatePreset; 6] = [
        DatePreset::Any,
        DatePreset::NewerMonth,
        DatePreset::NewerSixMonths,
        DatePreset::OlderSixMonths,
        DatePreset::OlderYear,
        DatePreset::OlderThreeYears,
    ];

    fn label(self) -> &'static str {
        match self {
            DatePreset::Any => text::GUI_DATE_ANY.get(),
            DatePreset::NewerMonth => text::GUI_DATE_NEWER_MONTH.get(),
            DatePreset::NewerSixMonths => text::GUI_DATE_NEWER_6M.get(),
            DatePreset::OlderSixMonths => text::GUI_DATE_OLDER_6M.get(),
            DatePreset::OlderYear => text::GUI_DATE_OLDER_1Y.get(),
            DatePreset::OlderThreeYears => text::GUI_DATE_OLDER_3Y.get(),
        }
    }

    fn filter(self) -> DateFilter {
        match self {
            DatePreset::Any => DateFilter::Any,
            DatePreset::NewerMonth => DateFilter::NewerThan(MONTH_DAYS),
            DatePreset::NewerSixMonths => DateFilter::NewerThan(6 * MONTH_DAYS),
            DatePreset::OlderSixMonths => DateFilter::OlderThan(6 * MONTH_DAYS),
            DatePreset::OlderYear => DateFilter::OlderThan(YEAR_DAYS),
            DatePreset::OlderThreeYears => DateFilter::OlderThan(3 * YEAR_DAYS),
        }
    }
}

/// État de l'onglet : saisies de l'utilisateur et dernier résultat.
#[derive(Default)]
pub struct SearchView {
    pub pattern: String,
    pub min_size: String,
    pub date: DatePreset,
    pub category: Option<Category>,
    /// Filtre et taille de référence du dernier résultat (`None` : à recalculer).
    applied: Option<(FileFilter, SizeKind)>,
    result: SearchResult,
    pub list: FileList,
    /// Le champ du nom doit prendre le clavier (Ctrl + F).
    pub focus_name: bool,
}

impl SearchView {
    /// L'arbre a changé : la recherche sera relancée au prochain affichage.
    pub fn invalidate(&mut self) {
        self.applied = None;
    }

    /// Filtre correspondant aux saisies ; `Err` si la taille est illisible.
    fn filter(&self) -> Result<FileFilter, ()> {
        let min_size = if self.min_size.trim().is_empty() {
            0
        } else {
            parse_size(&self.min_size).ok_or(())?
        };
        Ok(FileFilter {
            pattern: NamePattern::parse(&self.pattern),
            min_size,
            date: self.date.filter(),
            category: self.category,
        })
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        tree: &Tree,
        opts: DisplayOptions,
        menu: MenuState,
        actions: &mut Vec<ViewAction>,
    ) {
        let filter = self.filter_bar(ui);
        ui.add_space(6.0);
        if menu.busy() {
            empty_state(
                ui,
                Icon::Clock,
                text::GUI_EMPTY_SCANNING.get(),
                Some(text::GUI_SEARCH_WAIT.get()),
            );
            return;
        }
        // Relance la recherche seulement si un critère a changé.
        if let Ok(filter) = filter {
            if self.applied.as_ref() != Some(&(filter.clone(), opts.basis)) {
                self.result = search(
                    tree,
                    NodeId::ROOT,
                    &filter,
                    FILES_SHOWN,
                    opts.basis,
                    now_secs(),
                );
                self.applied = Some((filter, opts.basis));
            }
        }
        if self.result.total.files == 0 {
            empty_state(
                ui,
                Icon::Search,
                text::GUI_SEARCH_NONE.get(),
                Some(text::GUI_SEARCH_NONE_DETAIL.get()),
            );
            return;
        }
        let whole = opts.basis.of(tree.root());
        let found = self.result.total.size(opts.basis);
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(format!(
                    "{} {} · {}",
                    format::count(self.result.total.files),
                    text::plural(
                        self.result.total.files,
                        &text::GUI_SEARCH_RESULT_ONE,
                        &text::GUI_SEARCH_RESULT
                    ),
                    format_size(found, opts.units),
                ))
                .semibold()
                .size(15.0),
            );
            ui.label(
                egui::RichText::new(format!(
                    "({} {}) — {} {}",
                    format_percent(found, whole),
                    text::GUI_SEARCH_OF_TOTAL.get(),
                    format::count(self.result.largest.len() as u64),
                    text::plural(
                        self.result.largest.len() as u64,
                        &text::GUI_SEARCH_SHOWN_ONE,
                        &text::GUI_SEARCH_SHOWN
                    )
                ))
                .weak(),
            );
        });
        ui.add_space(4.0);
        let files = self.result.largest.clone();
        self.list
            .show(ui, "search-files", tree, &files, opts, menu, actions);
    }

    /// Barre de filtres. Renvoie le filtre saisi (ou une erreur de taille).
    fn filter_bar(&mut self, ui: &mut egui::Ui) -> Result<FileFilter, ()> {
        // Chaque libellé reste collé à son champ quand la barre passe à la ligne.
        ui.horizontal_wrapped(|ui| {
            together(ui, "name", |ui| {
                ui.label(text::GUI_SEARCH_NAME.get());
                let name = egui::TextEdit::singleline(&mut self.pattern)
                    .hint_text(text::GUI_SEARCH_NAME_HINT.get())
                    .desired_width(220.0);
                let name = ui.add(field(name));
                if std::mem::take(&mut self.focus_name) {
                    name.request_focus();
                }
                name.on_hover_text(text::GUI_SEARCH_NAME_TIP.get());
            });
            ui.add_space(8.0);

            together(ui, "size", |ui| {
                ui.label(text::GUI_SEARCH_MIN_SIZE.get());
                let invalid = self.filter().is_err();
                let mut edit = egui::TextEdit::singleline(&mut self.min_size)
                    .hint_text(text::GUI_SEARCH_MIN_HINT.get())
                    .desired_width(130.0);
                if invalid {
                    edit = edit.text_color(ui.visuals().error_fg_color);
                }
                let response = ui.add(edit);
                if invalid {
                    response.on_hover_text(text::GUI_SEARCH_SIZE_INVALID.get());
                }
            });
            ui.add_space(8.0);

            together(ui, "date", |ui| {
                ui.label(text::GUI_SEARCH_DATE.get());
                egui::ComboBox::from_id_salt("search-date")
                    .selected_text(self.date.label())
                    .show_ui(ui, |ui| {
                        for preset in DatePreset::ALL {
                            ui.selectable_value(&mut self.date, preset, preset.label());
                        }
                    });
            });
            ui.add_space(8.0);

            together(ui, "type", |ui| {
                ui.label(text::GUI_SEARCH_TYPE.get());
                let current = self
                    .category
                    .map_or(text::GUI_SEARCH_ALL_TYPES.get(), Category::label);
                egui::ComboBox::from_id_salt("search-type")
                    .selected_text(current)
                    .width(220.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut self.category,
                            None,
                            text::GUI_SEARCH_ALL_TYPES.get(),
                        );
                        for category in Category::ALL {
                            if icons::selectable(
                                ui,
                                self.category == Some(category),
                                icons::category(category),
                                category.label(),
                            )
                            .clicked()
                            {
                                self.category = Some(category);
                            }
                        }
                    });
            });
            ui.add_space(8.0);
            together(ui, "clear", |ui| {
                if icons::button(ui, Icon::Close, text::GUI_SEARCH_CLEAR.get()).clicked() {
                    self.pattern.clear();
                    self.min_size.clear();
                    self.date = DatePreset::Any;
                    self.category = None;
                }
            });
        });
        self.filter()
    }
}
