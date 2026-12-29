//! The phone's Files page (the bottom bar's fourth destination): the files the app downloaded,
//! as a file manager. Everything on it comes from the downloads' own ledger — the name, the
//! folder, the size and the moment each one finished — so the page costs no second index, no
//! media scan and no permission: a file is here because the download that made it is complete.
//!
//! - The app bar: a search (the names and the folders, whatever the kind chosen) and the sort
//!   (the newest first, by name, or the biggest first).
//! - The chips: every file, then the kinds the file icons already sort (sound, video, pictures,
//!   archives, the rest: `phonefiletree::Kind`, one list for the torrent's files and this page),
//!   each with its count.
//! - The rows: a file's name, its size and the moment it finished, in its folder; a tap opens
//!   it (a folder, for a torrent or a gallery, opens in the file manager), a long press opens
//!   what can be done with it — Open, Share, Show in folder, Rename or move, Verify checksum,
//!   Test or Extract an archive, and the two removals, the list's alone or with the file.
//!   Every one of those is the desktop's own command ([`Cmd`]), run by [`App::run`]: the phone
//!   has no second way to delete a file.
//! - Nothing finished yet: the way in, Add link.
//!
//! The page's own state (the query, the kind, the sort, whether the search shows) is kept with
//! the window's memory, as the page's tab is, not in the app's settings file.

use egui::{Ui, pos2, vec2};

use super::*;
use crate::app::phone::{Ico, Tab, held_long, kind_ink};
use crate::phonefiletree::Kind;
use crate::phonekit::{self as kit, Row, Trailing};

/// The order of the rows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Sort {
    /// The moment each finished, the newest first.
    #[default]
    Recent,
    /// By name, A to Z (the interface language's letters).
    Name,
    /// The biggest first.
    Size,
}

impl Sort {
    const ALL: [Sort; 3] = [Sort::Recent, Sort::Name, Sort::Size];

    fn label(self) -> &'static str {
        match self {
            // i18n: the phone's Files page, the sort sheet: the files finished last at the top
            Sort::Recent => crate::i18n::t("Newest first"),
            // i18n: the phone's Files page, the sort sheet: the files by name, A to Z
            Sort::Name => crate::i18n::t("Name (A to Z)"),
            // i18n: the phone's Files page, the sort sheet: the biggest files at the top
            Sort::Size => crate::i18n::t("Largest first"),
        }
    }
}

/// The page's choices, kept with the window's memory.
#[derive(Clone, Debug, Default)]
pub(crate) struct FilesState {
    pub query: String,
    /// None: every kind.
    pub kind: Option<Kind>,
    pub sort: Sort,
    /// The search box is out (the app bar's search button, Back closes it).
    pub searching: bool,
}

/// One file of the page, made from a finished download.
#[derive(Clone, Debug)]
pub(crate) struct FileEntry {
    /// The download that made it: what every action names.
    pub id: u64,
    pub name: String,
    /// Where it is, as the ledger has it.
    pub folder: String,
    /// The last folder of `folder`, said under the name ("in Download/Movies").
    pub folder_leaf: String,
    pub size: u64,
    /// When it finished, in the interface's date format.
    pub date: String,
    /// For the newest first: the same moment, read back.
    pub(crate) stamp: Option<chrono::NaiveDateTime>,
    pub kind: Kind,
    /// A torrent's, a gallery's or a ZIP pick's: `dest` is a folder, not a file.
    pub is_folder: bool,
}

impl FileEntry {
    /// The line under its name: its size, when it finished, and the folder it is in.
    fn summary(&self) -> String {
        let size = crate::model::size(self.size);
        if self.folder_leaf.is_empty() {
            format!("{size} · {}", self.date)
        } else {
            crate::i18n::fmt(
                // i18n: the phone's Files page, under a file's name: its size and date, then the folder it is in; {size} and {date} are figures, {folder} a folder's name
                crate::i18n::t("{size} · {date} · in {folder}"),
                &[
                    ("size", &crate::i18n::isolate(&size)),
                    ("date", &crate::i18n::isolate(&self.date)),
                    ("folder", &crate::i18n::ltr(&self.folder_leaf)),
                ],
            )
        }
    }
}

/// Which rows the page shows, and in which order: the model of the page, without egui.
fn shown(all: &[FileEntry], state: &FilesState) -> Vec<usize> {
    let query = state.query.trim().to_lowercase();
    let mut rows: Vec<usize> = (0..all.len())
        .filter(|i| state.kind.is_none_or(|k| all[*i].kind == k))
        .filter(|i| {
            query.is_empty()
                || all[*i].name.to_lowercase().contains(&query)
                || all[*i].folder.to_lowercase().contains(&query)
        })
        .collect();
    match state.sort {
        Sort::Recent => rows.sort_by(|a, b| {
            let (a, b) = (&all[*a], &all[*b]);
            // A stamp read back is a moment; one that couldn't be read is older than any that
            // could (a stored list from before the field, or another clock's format).
            b.stamp
                .cmp(&a.stamp)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        }),
        Sort::Name => rows.sort_by(|a, b| {
            let (a, b) = (&all[*a].name.to_lowercase(), &all[*b].name.to_lowercase());
            a.cmp(b)
        }),
        Sort::Size => rows.sort_by(|a, b| {
            all[*b]
                .size
                .cmp(&all[*a].size)
                .then_with(|| all[*a].name.cmp(&all[*b].name))
        }),
    }
    rows
}

/// A file's kind for its tile: its extension in capitals ("MP4", "ZIP"), empty when it has none
/// or one too long for a tile.
fn badge(name: &str) -> String {
    std::path::Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().to_uppercase())
        .filter(|e| !e.is_empty() && e.chars().count() <= 4)
        .unwrap_or_default()
}

/// How many files each kind has, in [`Kind::ALL`]'s order.
fn counts(all: &[FileEntry]) -> [usize; 5] {
    let mut n = [0usize; 5];
    for e in all {
        if let Some(k) = Kind::ALL.iter().position(|k| *k == e.kind) {
            n[k] += 1;
        }
    }
    n
}

/// The Files page's own state, with the window's memory. The Storage page's copy rows write it
/// too (phonestats.rs): they open the Files page searched for a name.
pub(super) fn state_key() -> egui::Id {
    egui::Id::unique("phone-files-state")
}

/// The download whose actions are in the sheet.
fn actions_key() -> egui::Id {
    egui::Id::unique("phone-files-actions")
}

fn sort_key() -> egui::Id {
    egui::Id::unique("phone-files-sort")
}

/// What can be done with one file: its name in the sheet, its icon, and the app's command. The
/// two removals are marked dangerous (their title is red), and the sheet puts its question
/// itself (phonedl.rs), as the desktop's menu does.
struct Act {
    label: &'static str,
    icon: Ico,
    cmd: Cmd,
    danger: bool,
}

/// The actions the sheet offers for `e`, in the order it offers them.
fn actions(e: &FileEntry) -> Vec<Act> {
    let mut out = vec![Act {
        // i18n: the phone's Files page, a file's sheet: open the file in its app
        label: crate::i18n::t("Open"),
        icon: Ico::File,
        cmd: if e.is_folder {
            Cmd::OpenFolder
        } else {
            Cmd::Open
        },
        danger: false,
    }];
    if !e.is_folder {
        out.push(Act {
            // i18n: the phone's Files page, a file's sheet: Android's share sheet for the file
            label: crate::i18n::t("Share"),
            icon: Ico::Share,
            cmd: Cmd::ShareFile,
            danger: false,
        });
    }
    out.push(Act {
        // i18n: the phone's Files page, a file's sheet: open the folder the file is in
        label: crate::i18n::t("Show in folder"),
        icon: Ico::Folder,
        cmd: Cmd::OpenFolder,
        danger: false,
    });
    out.push(Act {
        // i18n: the phone's Files page, a file's sheet: rename the file or move it elsewhere
        label: crate::i18n::t("Rename or move"),
        icon: Ico::Pencil,
        cmd: Cmd::MoveRename,
        danger: false,
    });
    if !e.is_folder {
        out.push(Act {
            // i18n: the phone's Files page, a file's sheet: compare the file's hash with one typed or published
            label: crate::i18n::t("Verify checksum..."),
            icon: Ico::Shield,
            cmd: Cmd::VerifyChecksum,
            danger: false,
        });
    }
    if e.kind == Kind::Archives {
        out.push(Act {
            // i18n: the phone's Files page, a file's sheet: read the archive and report damage
            label: crate::i18n::t("Test the archive"),
            icon: Ico::Check,
            cmd: Cmd::TestArchive,
            danger: false,
        });
        out.push(Act {
            // i18n: the phone's Files page, a file's sheet: unpack the archive here
            label: crate::i18n::t("Extract"),
            icon: Ico::Folder,
            cmd: Cmd::Extract,
            danger: false,
        });
    }
    out.push(Act {
        // i18n: the phone's Files page, a file's sheet: take the finished download off the list, keeping the file
        label: crate::i18n::t("Remove from the list"),
        icon: Ico::Close,
        cmd: Cmd::Remove,
        danger: true,
    });
    out.push(Act {
        // i18n: the phone's Files page, a file's sheet: delete the finished download and its file from the phone
        label: crate::i18n::t("Delete from the phone too"),
        icon: Ico::Trash,
        cmd: Cmd::RemoveWithFiles,
        danger: true,
    });
    out
}

impl App {
    /// The page's files: every download that is complete and still listed (a deletion a moment
    /// ago, with Undo still offered, is not, as on the Downloads page, #2481).
    pub(super) fn file_entries(&self) -> Vec<FileEntry> {
        self.items
            .iter()
            .filter(|i| i.status == model::Status::Complete)
            .filter(|i| !(self.phone_trash.is_some() && self.in_trash(i.id)))
            .map(|i| {
                let is_folder = i.torrent.is_some() || i.gallery.is_some() || i.zip.is_some();
                let folder = if is_folder {
                    i.dest.display().to_string()
                } else {
                    i.dest
                        .parent()
                        .map(|p| p.display().to_string())
                        .unwrap_or_default()
                };
                let folder_leaf = std::path::Path::new(&folder)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                FileEntry {
                    id: i.id,
                    name: i.file_name.clone(),
                    folder,
                    folder_leaf,
                    size: i.size.unwrap_or(i.downloaded),
                    date: i
                        .finished
                        .as_deref()
                        .map(crate::model::date_text)
                        // i18n: the phone's Files page: a file whose finishing moment the list doesn't hold (saved before it was kept)
                        .unwrap_or_else(|| crate::i18n::t("Unknown").to_owned()),
                    stamp: i.finished.as_deref().and_then(crate::model::stamp_time),
                    kind: Kind::of(&i.file_name),
                    is_folder,
                }
            })
            .collect()
    }

    /// The Files page in `page` (over the bottom bar): its app bar, the search, the counts, the
    /// chips and the files; a row's sheet and the sort's over them.
    pub(super) fn phone_files(
        &mut self,
        ui: &mut Ui,
        page: egui::Rect,
        chosen: &mut Option<(Cmd, Option<u64>)>,
    ) {
        let ctx = ui.ctx().clone();
        let t = kit::tones();
        let bar = egui::Rect::from_min_size(page.min, vec2(page.width(), kit::dp::APP_BAR));
        ui.painter().rect_filled(page, 0.0, t.surface);
        let below = egui::Rect::from_min_max(pos2(page.min.x, bar.max.y), page.max);
        let mut body = ui.new_child(egui::UiBuilder::new().max_rect(below));
        body.set_clip_rect(below.intersect(ui.clip_rect()));

        let entries = self.file_entries();
        let free = self.free_space();
        let mut state = ctx
            .data(|d| d.get_temp::<FilesState>(state_key()))
            .unwrap_or_default();
        let mut actions_at: Option<u64> = ctx.data(|d| d.get_temp::<u64>(actions_key()));
        let mut sort_open = ctx
            .data(|d| d.get_temp::<bool>(sort_key()))
            .unwrap_or(false);
        // Back closes the search before it leaves the page (a sheet over it closes first:
        // `kit::floating`).
        if state.searching
            && !crate::phonekit::floating(&ctx)
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            state.searching = false;
        }

        let id = egui::Id::unique("phone-files");
        let edge = crate::app::phone::EDGE;
        let n = counts(&entries);
        let total = entries.len();
        let bytes: u64 = entries.iter().map(|e| e.size).sum();
        let mut sort_tapped = false;

        let scroll = kit::scroll(
            &mut body,
            id,
            egui::ScrollArea::vertical()
                .id_salt(id)
                .auto_shrink([false, false]),
            |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.add_space(8.0);
                let full = ui.available_width();
                // The search, when the app bar's button asked for it: the keyboard's room is
                // the list's, as on the Downloads page.
                if state.searching {
                    let (r, _) = ui.allocate_exact_size(vec2(full, 56.0), egui::Sense::hover());
                    let field = winui::rect(egui::Rect::from_min_size(
                        pos2(r.min.x + edge, r.min.y + 4.0),
                        vec2((full - 2.0 * edge).max(40.0), 48.0),
                    ));
                    let resp = kit::search_bar(
                        ui,
                        field,
                        id.with("search"),
                        &mut state.query,
                        // i18n: the phone's Files page: the hint in the search field, which searches the files' names and folders
                        crate::i18n::t("Search files"),
                    );
                    if resp.has_focus() {
                        kit::want_keyboard(kit::Keyboard::Text);
                    }
                }
                // The counts: how many files, their size together, and the room left where they
                // are saved — the same look-up the Home page reads, never a scan.
                let head_h = 40.0;
                let (head, _) = ui.allocate_exact_size(vec2(full, head_h), egui::Sense::hover());
                let line = crate::i18n::fmt(
                    // i18n: the phone's Files page, above the list: how many files it holds and their size together; {n} a count, {size} a size
                    crate::i18n::t("{n} files · {size}"),
                    &[
                        ("n", &crate::i18n::integer(total as u64)),
                        ("size", &crate::i18n::isolate(&crate::model::size(bytes))),
                    ],
                );
                let g = kit::layout(
                    ui,
                    &line,
                    kit::Type::BodyMedium.font(),
                    t.on_surface_variant,
                    (full - 2.0 * edge).max(40.0),
                    1,
                );
                let gh = g.size().y;
                kit::draw_from_start(ui, g, kit::start_x(head, edge), head.center().y - gh / 2.0);
                if let Some(free) = free {
                    let free_line = crate::i18n::fmt(
                        // i18n: the phone's Files page, at the end of the line above the list: how much room is left where downloads are saved; {size} a size
                        crate::i18n::t("{size} free"),
                        &[("size", &crate::i18n::isolate(&crate::model::size(free)))],
                    );
                    let fg = kit::layout(
                        ui,
                        &free_line,
                        kit::Type::BodyMedium.font(),
                        t.on_surface_variant,
                        (full - 2.0 * edge).max(40.0),
                        1,
                    );
                    let fh = fg.size().y;
                    kit::draw_from_end(ui, fg, kit::end_x(head, edge), head.center().y - fh / 2.0);
                }
                // The chips: every file, then each kind with its count (the chips of the
                // Downloads page: 32 dp, wrapped so a long language still shows them all).
                let chips: Vec<(String, Option<Kind>)> = std::iter::once((
                    format!(
                        "{} ({})",
                        crate::i18n::t("All"),
                        crate::i18n::integer(total as u64)
                    ),
                    None,
                ))
                .chain(Kind::ALL.iter().enumerate().map(|(k, kind)| {
                    (
                        format!("{} ({})", kind.label(), crate::i18n::integer(n[k] as u64)),
                        Some(*kind),
                    )
                }))
                .collect();
                let room = (full - 2.0 * edge).max(40.0);
                let widths: Vec<f32> = chips
                    .iter()
                    .map(|(label, kind)| kit::chip_width(ui, label, state.kind == *kind))
                    .collect();
                let mut rows_h = 0.0;
                let mut x = 0.0;
                for w in &widths {
                    if x > 0.0 && x + w > room {
                        x = 0.0;
                        rows_h += 40.0;
                    }
                    x += w + 8.0;
                }
                let strip_h = rows_h + 40.0;
                let (strip, _) = ui.allocate_exact_size(vec2(full, strip_h), egui::Sense::hover());
                let mut cx = 0.0;
                let mut cy = 0.0;
                for ((label, kind), w) in chips.iter().zip(&widths) {
                    if cx > 0.0 && cx + w > room {
                        cx = 0.0;
                        cy += 40.0;
                    }
                    let cell = egui::Rect::from_min_size(
                        pos2(strip.min.x + edge + cx, strip.min.y + cy + 4.0),
                        vec2(*w, 32.0),
                    );
                    let screen = winui::rect(cell);
                    let on = state.kind == *kind;
                    if kit::chip(ui, screen, id.with(("chip", label.as_str())), label, on).clicked()
                    {
                        state.kind = *kind;
                    }
                    cx += w + 8.0;
                }
                // The files.
                let rows = shown(&entries, &state);
                if rows.is_empty() {
                    let (empty, _) =
                        ui.allocate_exact_size(vec2(full, 300.0), egui::Sense::hover());
                    let has_any = !entries.is_empty();
                    let tapped = kit::empty_state(
                        ui,
                        winui::rect(empty),
                        Ico::Folder,
                        if has_any {
                            // i18n: the phone's Files page: nothing matches the search or the kind chosen
                            crate::i18n::t("No file matches")
                        } else {
                            // i18n: the phone's Files page, before any file finished
                            crate::i18n::t("No files yet")
                        },
                        if has_any {
                            // i18n: the phone's Files page, under "No file matches": what to do
                            crate::i18n::t("Try another word, or another kind of file.")
                        } else {
                            // i18n: the phone's Files page, under "No files yet": what to do
                            crate::i18n::t("A download you finish is here, with its file.")
                        },
                        Some(if has_any {
                            // i18n: the phone's Files page, the empty list's button: clears the search and the kind
                            crate::i18n::t("Show every file")
                        } else {
                            // i18n: the phone's main button: add a download by its address (opens Add a link)
                            crate::i18n::t("Add link")
                        }),
                    );
                    if tapped {
                        if has_any {
                            state.query.clear();
                            state.kind = None;
                        } else {
                            *chosen = Some((Cmd::AddUrl, None));
                        }
                    }
                }
                for k in rows {
                    let e = &entries[k];
                    let summary = e.summary();
                    // A file wears its kind on a tile, as the download list draws it; a folder (a
                    // torrent's, a gallery's) keeps the folder mark instead.
                    let kind = badge(&e.name);
                    let row = Row::new(&e.name)
                        .summary(&summary)
                        .trailing(Trailing::Chevron);
                    let row = if e.is_folder {
                        row.icon(Ico::Folder)
                    } else {
                        row.tile(&kind, kind_ink(&e.name))
                    };
                    let resp = kit::row(ui, id.with(("file", e.id)), &row);
                    if resp.clicked() {
                        *chosen = Some((
                            if e.is_folder {
                                Cmd::OpenFolder
                            } else {
                                Cmd::Open
                            },
                            Some(e.id),
                        ));
                    } else if held_long(ui, &resp) {
                        kit::haptic();
                        actions_at = Some(e.id);
                    }
                }
                ui.add_space(16.0);
            },
        );
        let scrolled = scroll.state.clamped_offset().y > 1.0;
        // i18n: the phone's Files page: the top bar's button that searches the files by name or folder
        // i18n: the phone's Files page: the top bar's button that chooses the order of the files
        let bar_actions = [
            (Ico::Search, crate::i18n::t("Search files")),
            (Ico::Sort, crate::i18n::t("Sort")),
        ];
        let spec = kit::Bar {
            title: Tab::Files.label(),
            nav: kit::Nav::None,
            actions: &bar_actions,
            scrolled,
            busy: false,
        };
        let out = kit::app_bar(ui, bar, id.with("bar"), &spec);
        match out.action {
            Some(0) => {
                state.searching = true;
                ctx.data_mut(|d| d.insert_temp(id.with("focus"), true));
            }
            Some(1) => sort_tapped = true,
            _ => {}
        }
        if sort_tapped {
            sort_open = true;
        }

        // The sort's sheet: three ways, the one in use marked.
        if sort_open {
            let mut pick = None;
            let (_, closed) = kit::sheet(
                &ctx,
                id.with("sort-sheet"),
                // i18n: the phone's Files page: the sort sheet's title
                Some(crate::i18n::t("Sort")),
                |ui| {
                    for s in Sort::ALL {
                        let r = kit::row(
                            ui,
                            id.with(("sort", s.label())),
                            &Row::new(s.label()).trailing(Trailing::Check(s == state.sort)),
                        );
                        if r.clicked() {
                            pick = Some(s);
                        }
                    }
                },
            );
            if let Some(s) = pick {
                state.sort = s;
                sort_open = false;
            } else if closed {
                sort_open = false;
            }
        }

        // A file's sheet: what can be done with it, the file's name as its title.
        if let Some(at) = actions_at
            && let Some(e) = entries.iter().find(|e| e.id == at)
        {
            let list = actions(e);
            let mut picked: Option<Cmd> = None;
            let (_, closed) = kit::sheet(&ctx, id.with("act-sheet"), Some(&e.name), |ui| {
                for a in &list {
                    let mut row = Row::new(a.label).icon(a.icon);
                    if a.danger {
                        row = row.danger();
                    }
                    if kit::row(ui, id.with(("act", a.label)), &row).clicked() {
                        picked = Some(a.cmd);
                    }
                }
            });
            if let Some(cmd) = picked {
                *chosen = Some((cmd, Some(e.id)));
                actions_at = None;
            } else if closed {
                actions_at = None;
            }
        }

        ctx.data_mut(|d| {
            d.insert_temp(state_key(), state);
            match actions_at {
                Some(at) => {
                    d.insert_temp(actions_key(), at);
                }
                None => {
                    d.remove_temp::<u64>(actions_key());
                }
            }
            d.insert_temp(sort_key(), sort_open);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: u64, name: &str, folder: &str, size: u64, day: u32) -> FileEntry {
        let stamp =
            chrono::NaiveDate::from_ymd_opt(2026, 12, day).and_then(|d| d.and_hms_opt(10, 0, 0));
        FileEntry {
            id,
            name: name.to_owned(),
            folder: folder.to_owned(),
            folder_leaf: folder
                .rsplit('/')
                .next()
                .filter(|l| !l.is_empty())
                .unwrap_or("")
                .to_owned(),
            size,
            date: format!("Dec {day:02} 10:00:00 2026"),
            stamp,
            kind: Kind::of(name),
            is_folder: false,
        }
    }

    fn all() -> Vec<FileEntry> {
        vec![
            entry(1, "Song.mp3", "/storage/Download/Music", 3_000, 1),
            entry(2, "Movie.mkv", "/storage/Download/Movies", 900_000, 3),
            entry(3, "Photo.jpg", "/storage/Download/Pictures", 40_000, 2),
            entry(4, "Backup.zip", "/storage/Download/Archives", 500_000, 4),
            entry(5, "notes.txt", "/storage/Download/Documents", 900, 5),
        ]
    }

    #[test]
    fn every_kind_is_counted_once() {
        let n = counts(&all());
        assert_eq!(n, [1, 1, 1, 1, 1]);
        let mut with_other = all();
        with_other.push(entry(6, "readme", "/storage/Download", 10, 6));
        assert_eq!(counts(&with_other), [1, 1, 1, 1, 2]);
    }

    #[test]
    fn the_newest_are_first_and_a_missing_moment_goes_last() {
        let mut list = all();
        list.push(FileEntry {
            stamp: None,
            date: "Unknown".to_owned(),
            ..entry(7, "Old.bin", "/storage/Download", 1, 9)
        });
        let rows = shown(&list, &FilesState::default());
        let names: Vec<&str> = rows.iter().map(|i| list[*i].name.as_str()).collect();
        // Day 5 first, down to day 1; a file with no moment kept goes after every one that has.
        assert_eq!(
            names,
            [
                "notes.txt",
                "Backup.zip",
                "Movie.mkv",
                "Photo.jpg",
                "Song.mp3",
                "Old.bin"
            ]
        );
    }

    #[test]
    fn by_name_and_by_size() {
        let list = all();
        let mut state = FilesState {
            sort: Sort::Name,
            ..Default::default()
        };
        let names: Vec<String> = shown(&list, &state)
            .iter()
            .map(|i| list[*i].name.clone())
            .collect();
        // A to Z in the language's letters, so a small letter doesn't fall behind every capital.
        assert_eq!(
            names,
            [
                "Backup.zip",
                "Movie.mkv",
                "notes.txt",
                "Photo.jpg",
                "Song.mp3"
            ]
        );
        state.sort = Sort::Size;
        let sizes: Vec<u64> = shown(&list, &state).iter().map(|i| list[*i].size).collect();
        assert_eq!(sizes, [900_000, 500_000, 40_000, 3_000, 900]);
    }

    #[test]
    fn a_kind_and_a_word_narrow_the_list() {
        let list = all();
        let state = FilesState {
            kind: Some(Kind::Pictures),
            ..Default::default()
        };
        let rows = shown(&list, &state);
        assert_eq!(rows.len(), 1);
        assert_eq!(list[rows[0]].name, "Photo.jpg");
        // The search reads the folder too, not only the name.
        let state = FilesState {
            query: "movies".to_owned(),
            ..Default::default()
        };
        let rows = shown(&list, &state);
        assert_eq!(rows.len(), 1);
        assert_eq!(list[rows[0]].name, "Movie.mkv");
        // Nothing says "movie" in the pictures only.
        let state = FilesState {
            query: "movie".to_owned(),
            kind: Some(Kind::Pictures),
            ..Default::default()
        };
        assert!(shown(&list, &state).is_empty());
    }

    #[test]
    fn an_archive_can_be_tested_and_extracted_and_a_file_can_be_shared() {
        let zip = entry(4, "Backup.zip", "/storage/Download", 500_000, 4);
        let labels: Vec<&str> = actions(&zip).iter().map(|a| a.label).collect();
        assert!(labels.contains(&"Test the archive"));
        assert!(labels.contains(&"Extract"));
        assert!(labels.contains(&"Share"));
        assert!(labels.contains(&"Verify checksum..."));
        // The removals are the last two, and both dangerous.
        let acts = actions(&zip);
        let tail: Vec<bool> = acts[acts.len() - 2..].iter().map(|a| a.danger).collect();
        assert_eq!(tail, [true, true]);
        // A folder (a torrent) opens in the file manager and isn't shared as a file.
        let folder = FileEntry {
            is_folder: true,
            ..entry(8, "Some.Torrent", "/storage/Download", 10, 8)
        };
        let labels: Vec<&str> = actions(&folder).iter().map(|a| a.label).collect();
        assert!(!labels.contains(&"Share"));
        assert!(labels.contains(&"Show in folder"));
    }
}
