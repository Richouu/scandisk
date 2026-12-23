//! Réglages › Nouveautés : le journal `CHANGELOG.md` (anglais) ou `CHANGELOG.fr.md`
//! (français), intégrés au binaire, annoncé après chaque mise à jour, comme dans NetScout.

use eframe::egui;
use scandisk_core::lang::{self, Lang};
use scandisk_core::text;

use crate::fonts::Weighted;

const CHANGELOG_EN: &str = include_str!("../../../CHANGELOG.md");
const CHANGELOG_FR: &str = include_str!("../../../CHANGELOG.fr.md");
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Journal dans la langue de l'interface.
fn changelog() -> &'static str {
    match lang::current() {
        Lang::Fr => CHANGELOG_FR,
        Lang::En => CHANGELOG_EN,
    }
}

/// Une version du journal : son titre et ses changements.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub title: String,
    pub items: Vec<String>,
}

/// Contenu du dialogue des nouveautés.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct News {
    /// « Ce qui a changé depuis la version 0.2.0 : » pour une annonce, sinon rien.
    pub intro: Option<String>,
    pub releases: Vec<Release>,
    /// Annonce après une mise à jour : sa fermeture marque la version comme vue.
    pub announcement: bool,
    /// Versions annoncées (vue, actuelle) : de quoi recomposer l'annonce dans une autre
    /// langue.
    range: Option<(String, String)>,
}

impl News {
    /// Le même dialogue, recomposé dans la langue de l'interface (après un changement de
    /// langue).
    pub fn relocalized(&self) -> News {
        match &self.range {
            Some((seen, current)) => {
                news_since(changelog(), seen, current).unwrap_or_else(|| self.clone())
            }
            None => all(),
        }
    }
}

/// Un titre « ## » par version, puis une ligne « - » par changement ; le reste est ignoré.
/// Une ligne indentée qui suit un changement le prolonge (texte replié à la main). Les
/// accents graves du Markdown (`code`) sont retirés : le dialogue affiche du texte brut.
fn parse(text: &str) -> Vec<Release> {
    let mut releases: Vec<Release> = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(title) = trimmed.strip_prefix("## ") {
            releases.push(Release {
                title: title.trim().to_owned(),
                items: Vec::new(),
            });
            continue;
        }
        let Some(release) = releases.last_mut() else {
            continue;
        };
        if let Some(item) = trimmed.strip_prefix("- ") {
            release.items.push(item.trim().replace('`', ""));
        } else if !trimmed.is_empty() && line.starts_with(' ') {
            if let Some(last) = release.items.last_mut() {
                last.push(' ');
                last.push_str(&trimmed.replace('`', ""));
            }
        }
    }
    releases
}

/// Nombres en tête d'un titre, révision du paquet comprise : « 0.2.1-2 — … » donne
/// `[0, 2, 1, 2]`.
fn version_key(title: &str) -> Vec<u64> {
    title
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .split(['.', '-'])
        .map_while(|part| part.parse().ok())
        .collect()
}

/// Préférences sans version vue : écrites par ScanDisk 0.2.0, la dernière version qui ne
/// la notait pas.
const UNRECORDED_VERSION: &str = "0.2.0";

/// Nouveautés à annoncer au lancement : chaque version publiée après `seen`, jusqu'à
/// `current` comprise.
fn announcement(changelog: &str, seen: &str, current: &str) -> Option<Vec<Release>> {
    let current = version_key(current);
    let seen = version_key(seen);
    let releases: Vec<Release> = parse(changelog)
        .into_iter()
        .filter(|release| {
            let key = version_key(&release.title);
            key <= current && key > seen
        })
        .collect();
    (!releases.is_empty()).then_some(releases)
}

/// Au lancement : l'annonce à afficher, ou `None`. Rien au premier lancement, ni si la
/// version vue est celle-ci. `seen_version` n'est mis à jour ici que
/// s'il n'y a rien à annoncer ; sinon il l'est à la fermeture du dialogue, pour qu'un
/// lancement que personne n'a regardé ne fasse pas perdre l'annonce.
pub fn begin(seen_version: &mut Option<String>, existing_user: bool) -> Option<News> {
    begin_with(seen_version, existing_user, changelog(), VERSION)
}

fn begin_with(
    seen_version: &mut Option<String>,
    existing_user: bool,
    changelog: &str,
    current: &str,
) -> Option<News> {
    if seen_version.as_deref() == Some(current) {
        return None;
    }
    let seen = seen_version
        .as_deref()
        .or(existing_user.then_some(UNRECORDED_VERSION));
    let news = seen.and_then(|seen| news_since(changelog, seen, current));
    if news.is_none() {
        *seen_version = Some(current.to_owned());
    }
    news
}

/// Annonce des versions publiées après `seen`, jusqu'à `current` comprise.
fn news_since(changelog: &str, seen: &str, current: &str) -> Option<News> {
    Some(News {
        intro: Some(format!(
            "{} {seen}{}",
            text::GUI_NEWS_SINCE.get(),
            text::COLON.get().trim_end()
        )),
        releases: announcement(changelog, seen, current)?,
        announcement: true,
        range: Some((seen.to_owned(), current.to_owned())),
    })
}

/// Tout le journal, pour Réglages › Nouveautés.
pub fn all() -> News {
    News {
        intro: None,
        releases: parse(changelog()),
        announcement: false,
        range: None,
    }
}

/// Dessine le dialogue ; renvoie `true` quand l'utilisateur le ferme.
pub fn show(ctx: &egui::Context, news: &News) -> bool {
    let mut open = true;
    let mut close = false;
    // Ni la souris ni le clavier n'atteignent ce qui est derrière.
    let behind = egui::Area::new(egui::Id::unique("news-behind"))
        .order(egui::Order::Middle)
        .fixed_pos(ctx.content_rect().min)
        .show(ctx, |ui| {
            let size = ctx.content_rect().size();
            let (rect, _) = ui.allocate_exact_size(size, egui::Sense::CLICK | egui::Sense::DRAG);
            ui.painter().rect_filled(rect, 0.0, crate::style::veil());
        });
    ctx.memory_mut(|memory| memory.set_modal_layer(behind.response.layer_id));
    egui::Window::new(format!("{} {VERSION}", text::GUI_NEWS_TITLE.get()))
        .order(egui::Order::Foreground)
        .collapsible(false)
        .resizable(true)
        .default_width(560.0)
        .max_height(ctx.content_rect().height() * 0.8)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .open(&mut open)
        .show(ctx, |ui| {
            if let Some(intro) = &news.intro {
                ui.label(egui::RichText::new(intro).semibold());
                ui.add_space(4.0);
            }
            egui::ScrollArea::vertical()
                .max_height(ctx.content_rect().height() * 0.6)
                .show(ui, |ui| {
                    for release in &news.releases {
                        ui.add_space(6.0);
                        ui.label(egui::RichText::new(&release.title).semibold().size(15.0));
                        for item in &release.items {
                            ui.horizontal_wrapped(|ui| {
                                ui.label("•");
                                ui.label(item);
                            });
                        }
                    }
                });
            ui.add_space(6.0);
            ui.vertical_centered(|ui| {
                close = crate::icons::plain(ui, text::GUI_NEWS_CLOSE.get()).clicked();
            });
        });
    close || !open || ctx.input(|input| input.key_pressed(egui::Key::Escape))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changelog_parses_versions_and_items() {
        let text = "# Titre\n\nIntro ignorée.\n\n## 1.1 — hier\n\n- Premier `--lang en`\n- Second,\n  suite `crash.log`\n\n## 1.0\n- Début\n";
        assert_eq!(
            parse(text),
            [
                Release {
                    title: "1.1 — hier".into(),
                    items: vec!["Premier --lang en".into(), "Second, suite crash.log".into()],
                },
                Release {
                    title: "1.0".into(),
                    items: vec!["Début".into()],
                },
            ]
        );
    }

    #[test]
    fn bundled_changelog_starts_with_this_version() {
        for (name, changelog) in [
            ("CHANGELOG.md", CHANGELOG_EN),
            ("CHANGELOG.fr.md", CHANGELOG_FR),
        ] {
            let releases = parse(changelog);
            assert!(releases.iter().all(|release| !release.items.is_empty()));
            let first = releases.first().map(|release| release.title.as_str());
            assert!(
                first.is_some_and(|title| title.starts_with(VERSION)),
                "{name} doit commencer par la version {VERSION}, pas {first:?}"
            );
        }
    }

    #[test]
    fn bundled_news_show_no_markdown_backticks() {
        for changelog in [CHANGELOG_EN, CHANGELOG_FR] {
            assert!(
                changelog.contains('`'),
                "le journal emploie des accents graves"
            );
            let releases = parse(changelog);
            let items = releases.iter().flat_map(|release| &release.items);
            assert!(items.clone().all(|item| !item.contains('`')));
            assert!(items.clone().any(|item| item.contains("--lang en")));
        }
    }

    #[test]
    fn both_changelogs_list_the_same_changes() {
        let outline = |changelog| -> Vec<(Vec<u64>, usize)> {
            parse(changelog)
                .iter()
                .map(|release| (version_key(&release.title), release.items.len()))
                .collect()
        };
        assert_eq!(outline(CHANGELOG_EN), outline(CHANGELOG_FR));
    }

    #[test]
    fn news_follow_a_language_switch() {
        let items_0_3_0 = |changelog| {
            parse(changelog)
                .into_iter()
                .find(|release| version_key(&release.title) == [0, 3, 0])
                .expect("0.3.0 dans le journal")
                .items
        };
        let _fr = lang::scoped(Lang::Fr);
        let mut seen = Some("0.2.0".to_owned());
        let news = begin_with(&mut seen, true, changelog(), "0.3.0").expect("annonce");
        assert_eq!(news.releases[0].items, items_0_3_0(CHANGELOG_FR));
        lang::set(Lang::En);
        let english = news.relocalized();
        assert!(english.announcement);
        assert_eq!(titles(&english), ["0.3.0", "0.2.1"]);
        assert_eq!(english.releases[0].items, items_0_3_0(CHANGELOG_EN));
        assert_eq!(
            english.intro.as_deref(),
            Some("What has changed since version 0.2.0:")
        );
        let all = all().relocalized();
        assert_eq!(all.releases, parse(CHANGELOG_EN));
        assert!(!all.announcement);
    }

    const HISTORY: &str = "# Nouveautés\n\n## 0.3.0 — plus tard\n- Trois\n\n## 0.2.1 — 2 décembre\n- Deux-un\n\n## 0.2.0 — 16 novembre\n- Deux\n\n## 0.1.0 — 11 novembre\n- Un\n";

    fn titles(news: &News) -> Vec<&str> {
        news.releases
            .iter()
            .map(|release| release.title.split_whitespace().next().unwrap_or_default())
            .collect()
    }

    #[test]
    fn every_release_since_the_seen_one_is_announced_until_closed() {
        let mut seen = Some("0.1.0".to_owned());
        let news = begin_with(&mut seen, true, HISTORY, "0.2.1").unwrap();
        assert_eq!(titles(&news), ["0.2.1", "0.2.0"]);
        assert_eq!(
            news.intro.as_deref(),
            Some("Ce qui a changé depuis la version 0.1.0 :")
        );
        assert!(news.announcement);
        assert_eq!(seen.as_deref(), Some("0.1.0"), "écrit avant la fermeture");
        let mut seen = Some("0.2.1".to_owned());
        assert!(begin_with(&mut seen, true, HISTORY, "0.2.1").is_none());
    }

    #[test]
    fn first_launch_announces_nothing_and_0_2_0_users_get_what_followed() {
        let mut seen = None;
        assert!(begin_with(&mut seen, false, HISTORY, "0.2.1").is_none());
        assert_eq!(seen.as_deref(), Some("0.2.1"));
        // Préférences de ScanDisk 0.2.0, sans version vue.
        let mut seen = None;
        let news = begin_with(&mut seen, true, HISTORY, "0.2.1").unwrap();
        assert_eq!(titles(&news), ["0.2.1"]);
        assert_eq!(
            news.intro.as_deref(),
            Some("Ce qui a changé depuis la version 0.2.0 :")
        );
        assert_eq!(seen, None);
    }

    #[test]
    fn users_of_0_2_0_are_shown_0_3_0_then_0_2_1() {
        for seen in [None, Some("0.2.0".to_owned())] {
            let mut seen = seen;
            let _fr = lang::scoped(Lang::Fr);
            let news = begin_with(&mut seen, true, CHANGELOG_FR, "0.3.0").unwrap();
            assert_eq!(titles(&news), ["0.3.0", "0.2.1"]);
            assert_eq!(
                news.intro.as_deref(),
                Some("Ce qui a changé depuis la version 0.2.0 :")
            );
        }
    }

    #[test]
    fn package_revisions_compare_after_their_version() {
        assert!(version_key("0.2.1-2 — 3 décembre") > version_key("0.2.1"));
        assert!(version_key("0.10.0") > version_key("0.9.1"));
    }
}
