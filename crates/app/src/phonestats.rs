//! The phone's Storage page (pushed from the Tools page): what the files the app downloaded take,
//! by the kinds the file icons already sort, the biggest of them, and the copies that share a
//! name and a size in different folders. It reads the downloads' own ledger, as the Files page
//! does: no second index, no media scan, no permission.
//!
//! Nothing here deletes anything. A copy's row opens the Files page searched for that name,
//! where the app's own commands (Open, Show in folder, Remove, Remove with files, Verify
//! checksum) do the work — so this page adds a view, never a second way to touch a file. The
//! figures are the ledger's sizes of finished downloads, not a disk walk: a file the user moved
//! or deleted outside the app is not measured, which the page says in its note.

use egui::{Sense, Ui, vec2};

use super::*;
use crate::app::phone::{self, Ico, Tab};
use crate::app::phonefiles::FileEntry;
use crate::phonefiletree::Kind;
use crate::phonekit::{self as kit, Row, Trailing};

/// What one kind of file takes: how many, and their size together.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct KindUse {
    pub count: usize,
    pub bytes: u64,
}

/// Files that share a name and a size in different folders: probably one download made twice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DupGroup {
    pub name: String,
    pub size: u64,
    /// The distinct folders they are in, sorted.
    pub folders: Vec<String>,
}

impl DupGroup {
    /// The room every copy after the first takes.
    pub fn wasted(&self) -> u64 {
        self.size
            .saturating_mul(self.folders.len().saturating_sub(1) as u64)
    }
}

/// Each kind's count and size, in [`Kind::ALL`]'s order (the order of the chips and the rows).
fn by_kind(all: &[FileEntry]) -> [KindUse; Kind::ALL.len()] {
    let mut used = [KindUse::default(); Kind::ALL.len()];
    for e in all {
        if let Some(k) = Kind::ALL.iter().position(|k| *k == e.kind) {
            used[k].count += 1;
            used[k].bytes = used[k].bytes.saturating_add(e.size);
        }
    }
    used
}

/// The indices of the `n` biggest files, the biggest first (a file of no size is no file to
/// measure, and is left out).
fn largest(all: &[FileEntry], n: usize) -> Vec<usize> {
    let mut rows: Vec<usize> = (0..all.len()).filter(|i| all[*i].size > 0).collect();
    rows.sort_by(|a, b| {
        all[*b]
            .size
            .cmp(&all[*a].size)
            .then_with(|| all[*a].name.cmp(&all[*b].name))
    });
    rows.truncate(n);
    rows
}

/// The copies: one group per name and size, in at least two different folders, the group that
/// wastes the most room first. A name's case and a size are all it takes to suspect a copy; a
/// file of no size is not measured.
fn duplicates(all: &[FileEntry]) -> Vec<DupGroup> {
    let mut groups: std::collections::BTreeMap<(String, u64), (&str, Vec<String>)> =
        std::collections::BTreeMap::new();
    for e in all {
        if e.size == 0 {
            continue;
        }
        let group = groups
            .entry((e.name.to_lowercase(), e.size))
            .or_insert_with(|| (e.name.as_str(), Vec::new()));
        if !group.1.contains(&e.folder) {
            group.1.push(e.folder.clone());
        }
    }
    let mut out: Vec<DupGroup> = groups
        .into_iter()
        .filter(|(_, (_, folders))| folders.len() > 1)
        .map(|((_, size), (name, mut folders))| {
            folders.sort();
            DupGroup {
                name: name.to_owned(),
                size,
                folders,
            }
        })
        .collect();
    out.sort_by(|a, b| {
        b.wasted()
            .cmp(&a.wasted())
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    out
}

/// What the page's taps asked for.
#[derive(Default)]
struct Tapped {
    cmd: Option<Cmd>,
    target: Option<u64>,
    /// A copy's name: the Files page, searched for it.
    filter: Option<String>,
    /// The empty page's button: Add link.
    add: bool,
}

const HERO_H: f32 = 132.0;
const KIND_H: f32 = 68.0;
/// How many big files and copy groups the page lists before it says how many more there are.
const LISTED: usize = 6;

impl App {
    /// The Storage page in `full`: true when it closes (its Back).
    pub(super) fn phone_stats(&mut self, ui: &mut Ui, full: egui::Rect) -> bool {
        let ctx = ui.ctx().clone();
        let entries = self.file_entries();
        let free = self.free_space();
        let by = by_kind(&entries);
        let total = entries
            .iter()
            .fold(0u64, |sum, e| sum.saturating_add(e.size));
        let big = largest(&entries, LISTED);
        let dups = duplicates(&entries);
        let wasted = dups
            .iter()
            .fold(0u64, |sum, g| sum.saturating_add(g.wasted()));
        let mut tapped = Tapped::default();
        // i18n: the phone's Storage page: its title in the top bar
        let heading = crate::i18n::t("Storage");
        let (_, bar) = Self::system_frame(ui, full, "stats", heading, &[], |ui| {
            ui.add_space(8.0);
            if entries.is_empty() {
                let size = ui.available_size();
                let (empty, _) =
                    ui.allocate_exact_size(vec2(size.x, size.y.min(420.0)), Sense::hover());
                tapped.add = kit::empty_state(
                    ui,
                    winui::rect(empty),
                    Ico::Folder,
                    // i18n: the phone's Storage page, before any file finished
                    crate::i18n::t("Nothing downloaded yet"),
                    // i18n: the phone's Storage page, under "Nothing downloaded yet": what appears here
                    crate::i18n::t(
                        "A download you finish appears here, with its size and its kind.",
                    ),
                    // i18n: the phone's Storage page, the empty page's button: add a download by its address
                    Some(crate::i18n::t("Add link")),
                );
                ui.add_space(16.0);
                return;
            }
            hero(ui, total, entries.len(), free);
            kind_section(ui, &by, total);
            largest_section(ui, &entries, &big, &mut tapped);
            copies_section(ui, &dups, wasted, &mut tapped);
        });
        if bar.nav {
            return true;
        }
        if tapped.add {
            self.run(Cmd::AddUrl, None, &ctx);
        }
        if let Some(cmd) = tapped.cmd {
            self.run(cmd, tapped.target, &ctx);
        }
        if let Some(name) = tapped.filter {
            // The Files page, searched for that name: the file's own commands do the rest.
            let key = super::phonefiles::state_key();
            let mut state = ctx
                .data(|d| d.get_temp::<super::phonefiles::FilesState>(key))
                .unwrap_or_default();
            state.query = name;
            state.kind = None;
            state.searching = true;
            ctx.data_mut(|d| d.insert_temp(key, state));
            phone::set_tab(&ctx, Tab::Files);
            self.phone_page_back(&ctx);
        }
        false
    }
}

/// The page's first card: what the finished files take together, how many they are, and the room
/// left where downloads are saved.
fn hero(ui: &mut Ui, total: u64, files: usize, free: Option<u64>) {
    let t = kit::tones();
    let (card, _) = ui.allocate_exact_size(vec2(ui.available_width(), HERO_H), Sense::hover());
    ui.painter().rect_filled(card, 20.0, t.container);
    let inner = card.shrink2(vec2(20.0, 16.0));
    let width = inner.width();
    // i18n: the phone's Storage page, the first card: the size of every file the app downloaded
    let label = kit::layout(
        ui,
        crate::i18n::t("Downloaded"),
        kit::Type::BodyMedium.font(),
        t.on_surface_variant,
        width,
        1,
    );
    kit::draw_from_start(ui, label.clone(), kit::start_x(inner, 0.0), inner.min.y);
    let size = crate::model::size(total);
    let figure = kit::layout(
        ui,
        &size,
        kit::Type::DisplaySmall.font(),
        t.on_surface,
        width,
        1,
    );
    kit::draw_from_start(
        ui,
        figure.clone(),
        kit::start_x(inner, 0.0),
        inner.min.y + label.size().y + 2.0,
    );
    if files > 0 {
        let n = crate::i18n::tn(files as u64, "{n} file", "{n} files");
        let g = kit::layout(
            ui,
            &n,
            kit::Type::BodySmall.font(),
            t.on_surface_variant,
            width,
            1,
        );
        kit::draw_from_start(
            ui,
            g.clone(),
            kit::start_x(inner, 0.0),
            inner.max.y - g.size().y,
        );
    }
    if let Some(free) = free {
        // i18n: the phone's Storage page, the first card: the room left where downloads are saved
        let flabel = kit::layout(
            ui,
            crate::i18n::t("Free"),
            kit::Type::BodySmall.font(),
            t.on_surface_variant,
            width,
            1,
        );
        let free = crate::model::size(free);
        let fsize = kit::layout(
            ui,
            &free,
            kit::Type::TitleMedium.font(),
            t.on_surface,
            width,
            1,
        );
        let y = inner.min.y;
        let end = kit::end_x(inner, 0.0);
        kit::draw_from_end(ui, flabel, end, y);
        kit::draw_from_end(ui, fsize, end, y + 20.0);
    }
}

/// The files by kind: how many, how big, and their share of everything downloaded, over a bar
/// that shows the share at a glance.
fn kind_section(ui: &mut Ui, by: &[KindUse; Kind::ALL.len()], total: u64) {
    let t = kit::tones();
    // i18n: the phone's Storage page: the heading over the files' kinds
    kit::section_header(ui, crate::i18n::t("By kind"));
    let width = ui.available_width();
    for (k, kind) in Kind::ALL.iter().enumerate() {
        let use_ = by[k];
        let (cell, _) = ui.allocate_exact_size(vec2(width, KIND_H), Sense::hover());
        let label = kind.label();
        let g = kit::layout(
            ui,
            label,
            kit::Type::TitleSmall.font(),
            t.on_surface,
            width - 72.0,
            1,
        );
        let share = if total == 0 {
            0.0
        } else {
            use_.bytes as f64 / total as f64
        };
        let pct = crate::i18n::percent(share, 0);
        let pg = kit::layout(
            ui,
            &pct,
            kit::Type::BodyMedium.font(),
            t.on_surface_variant,
            72.0,
            1,
        );
        let top = cell.min.y + 10.0;
        kit::draw_from_start(ui, g.clone(), kit::start_x(cell, 0.0), top);
        kit::draw_from_end(ui, pg, kit::end_x(cell, 0.0), top);
        let n = crate::i18n::tn(use_.count as u64, "{n} file", "{n} files");
        let line = format!("{n} · {}", crate::model::size(use_.bytes));
        let lg = kit::layout(
            ui,
            &line,
            kit::Type::BodySmall.font(),
            t.on_surface_variant,
            width,
            1,
        );
        let ly = top + g.size().y + 2.0;
        kit::draw_from_start(ui, lg.clone(), kit::start_x(cell, 0.0), ly);
        let bar = kit::from_start(kit::start_x(cell, 0.0), cell.max.y - 12.0, width, 4.0);
        ui.painter().rect_filled(bar, 2.0, t.progress_track);
        if share > 0.0 {
            let filled = kit::from_start(
                kit::start_x(cell, 0.0),
                bar.min.y,
                width * (share as f32).clamp(0.01, 1.0),
                4.0,
            );
            ui.painter().rect_filled(filled, 2.0, t.primary);
        }
    }
}

/// The biggest files: a tap opens one, as the Files page's own tap does.
fn largest_section(ui: &mut Ui, all: &[FileEntry], big: &[usize], tapped: &mut Tapped) {
    // i18n: the phone's Storage page: the heading over the biggest downloaded files
    kit::section_header(ui, crate::i18n::t("Largest files"));
    let id = egui::Id::unique("phone-stats-biggest");
    for &i in big {
        let e = &all[i];
        let summary = if e.folder_leaf.is_empty() {
            crate::model::size(e.size)
        } else {
            crate::i18n::fmt(
                // i18n: the phone's Storage page, under a big file's name: its size, then the folder it is in; {size} a size, {folder} a folder's name
                crate::i18n::t("{size} · in {folder}"),
                &[
                    ("size", &crate::i18n::isolate(&crate::model::size(e.size))),
                    ("folder", &crate::i18n::ltr(&e.folder_leaf)),
                ],
            )
        };
        let row = Row::new(&e.name)
            .summary(&summary)
            .icon(if e.is_folder { Ico::Folder } else { Ico::File })
            .trailing(Trailing::Chevron);
        if kit::row(ui, id.with(("big", e.id)), &row).clicked() {
            tapped.cmd = Some(if e.is_folder {
                Cmd::OpenFolder
            } else {
                Cmd::Open
            });
            tapped.target = Some(e.id);
        }
    }
}

/// The copies that share a name and a size in different folders. A tap opens the Files page
/// searched for that name; this page itself deletes nothing.
fn copies_section(ui: &mut Ui, groups: &[DupGroup], wasted: u64, tapped: &mut Tapped) {
    if groups.is_empty() {
        return;
    }
    let t = kit::tones();
    // i18n: the phone's Storage page: the heading over files that share a name and a size
    kit::section_header(ui, crate::i18n::t("Possible duplicates"));
    let width = ui.available_width();
    if wasted > 0 {
        let line = crate::i18n::fmt(
            // i18n: the phone's Storage page, under "Possible duplicates": the room every extra copy takes; {size} a size
            crate::i18n::t("{size} could be freed"),
            &[("size", &crate::i18n::isolate(&crate::model::size(wasted)))],
        );
        let g = kit::layout(
            ui,
            &line,
            kit::Type::BodySmall.font(),
            t.on_surface_variant,
            width,
            2,
        );
        let (cell, _) = ui.allocate_exact_size(vec2(width, g.size().y + 8.0), Sense::hover());
        kit::draw_from_start(ui, g, kit::start_x(cell, 0.0), cell.min.y);
    }
    let id = egui::Id::unique("phone-stats-copies");
    let shown = groups.len().min(LISTED);
    for group in &groups[..shown] {
        // i18n: the phone's Storage page, by a copy's name: how many files share that name and size
        let copies = crate::i18n::tn(group.folders.len() as u64, "{n} copy", "{n} copies");
        let summary = format!("{} · {copies}", crate::model::size(group.size));
        let row = Row::new(&group.name)
            .summary(&summary)
            .icon(Ico::Copy)
            .trailing(Trailing::Chevron);
        if kit::row(ui, id.with(("copy", group.name.as_str())), &row).clicked() {
            tapped.filter = Some(group.name.clone());
        }
    }
    // i18n: the phone's Storage page, under the copies: what makes a copy, and that the page deletes nothing
    let note = kit::layout(
        ui,
        crate::i18n::t("Same name and size, in different folders. Nothing is deleted from here."),
        kit::Type::BodySmall.font(),
        t.on_surface_variant,
        width,
        3,
    );
    let (cell, _) = ui.allocate_exact_size(vec2(width, note.size().y + 16.0), Sense::hover());
    kit::draw_from_start(ui, note, kit::start_x(cell, 0.0), cell.min.y + 8.0);
    if groups.len() > shown {
        // i18n: the phone's Storage page, under the copies it lists: how many more groups there are
        let more = crate::i18n::tn(
            (groups.len() - shown) as u64,
            "{n} more group",
            "{n} more groups",
        );
        let g = kit::layout(
            ui,
            &more,
            kit::Type::BodySmall.font(),
            t.on_surface_variant,
            width,
            1,
        );
        let (cell, _) = ui.allocate_exact_size(vec2(width, g.size().y + 8.0), Sense::hover());
        kit::draw_from_start(ui, g, kit::start_x(cell, 0.0), cell.min.y);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(id: u64, name: &str, folder: &str, size: u64) -> FileEntry {
        FileEntry {
            id,
            name: name.to_owned(),
            folder: folder.to_owned(),
            folder_leaf: folder.rsplit('/').next().unwrap_or(folder).to_owned(),
            size,
            date: String::new(),
            stamp: None,
            kind: Kind::of(name),
            is_folder: false,
        }
    }

    #[test]
    fn every_kind_is_counted_and_the_bytes_add_up() {
        let files = [
            file(1, "a.mp3", "/d", 10),
            file(2, "b.flac", "/d", 20),
            file(3, "c.mp4", "/d", 40),
            file(4, "d.zip", "/d", 80),
            file(5, "e.bin", "/d", 160),
        ];
        let by = by_kind(&files);
        assert_eq!(by[0].count, 2);
        assert_eq!(by[0].bytes, 30);
        assert_eq!(by[1].count, 1);
        assert_eq!(by[2].count, 0);
        assert_eq!(by[3].count, 1);
        assert_eq!(by[4].count, 1);
        let sum: u64 = by.iter().map(|k| k.bytes).sum();
        assert_eq!(sum, 310);
    }

    #[test]
    fn the_biggest_are_first_and_a_file_of_no_size_is_left_out() {
        let files = [
            file(1, "small.bin", "/d", 5),
            file(2, "empty.bin", "/d", 0),
            file(3, "big.bin", "/d", 900),
            file(4, "middle.bin", "/d", 50),
        ];
        let big = largest(&files, 2);
        assert_eq!(big, vec![2, 3]);
        assert!(largest(&files, 10).len() == 3);
    }

    #[test]
    fn a_copy_needs_a_second_folder() {
        let same = [
            file(1, "movie.mkv", "/a", 100),
            file(2, "movie.mkv", "/a", 100),
        ];
        assert!(duplicates(&same).is_empty(), "one folder is not a copy");
        let two = [
            file(1, "movie.mkv", "/a", 100),
            file(2, "movie.mkv", "/b", 100),
            file(3, "movie.mkv", "/c", 99),
        ];
        let groups = duplicates(&two);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].name, "movie.mkv");
        assert_eq!(groups[0].folders, vec!["/a", "/b"]);
        assert_eq!(groups[0].wasted(), 100);
    }

    #[test]
    fn the_case_of_a_name_does_not_hide_a_copy() {
        let files = [file(1, "Film.MKV", "/a", 7), file(2, "film.mkv", "/b", 7)];
        let groups = duplicates(&files);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].size, 7);
    }

    #[test]
    fn the_group_that_wastes_the_most_room_comes_first() {
        let files = [
            file(1, "a.bin", "/a", 10),
            file(2, "a.bin", "/b", 10),
            file(3, "b.bin", "/a", 500),
            file(4, "b.bin", "/b", 500),
            file(5, "b.bin", "/c", 500),
        ];
        let groups = duplicates(&files);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].name, "b.bin");
        assert_eq!(groups[0].wasted(), 1000);
        assert_eq!(groups[1].wasted(), 10);
    }
}
