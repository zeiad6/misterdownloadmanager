//! The phone's Tools page (the bottom bar's fifth destination): the app's tools in one place,
//! each a row that opens the surface the desktop's menu opens for it — the same command, the
//! same window (drawn as a page on a phone), no second implementation.
//!
//! A tool is listed only when tapping it does something on a phone today: Add many links and a
//! list from the clipboard (batchphone.rs), the Link grabber (grabberphone.rs), video and audio
//! (videophone.rs), a torrent or a magnet, the queues (a page of their own, kept off the bottom
//! bar to give Files its place), the Scheduler, Settings and Help. What the page adds of itself
//! is the storage summary at its top: the files the app downloaded, their size together and the
//! room left where they are saved — three figures from the ledger and one look-up, no scan.
//!
//! Settings left the bottom bar (the design's five destinations: Home, Browser, Downloads,
//! Files, Tools); it keeps its page and its place here, and the Home page's top bar keeps a gear
//! for the same page, so nothing that led to it was removed.

use egui::{Ui, pos2, vec2};

use super::*;
use crate::app::phone::{self, Ico, Tab};
use crate::phonekit::{self as kit, Row, Trailing};

/// What a tool's row does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    /// Add many links: an address with a `*` over a range.
    Batch,
    /// Every link in the clipboard, added at once.
    BatchClipboard,
    /// The Link grabber: what a page offers.
    Grabber,
    /// Download video or audio from a page.
    Video,
    /// A magnet link or a `.torrent` file.
    Magnet,
    /// The queues' page (kept off the bottom bar).
    Queues,
    /// The Scheduler: when downloads run.
    Scheduler,
    /// Settings' first page.
    Settings,
    /// The guide, in MDM's browser.
    Help,
    /// A link as a QR code: the page shows it, and offers to download it here.
    Qr,
    /// What the files take, by kind, and the copies among them (phonestats.rs).
    Storage,
}

impl Act {
    /// The app's command for it; None for the two that open a page by its tab.
    fn cmd(self) -> Option<Cmd> {
        match self {
            Act::Batch => Some(Cmd::Batch),
            Act::BatchClipboard => Some(Cmd::BatchClipboard),
            Act::Grabber => Some(Cmd::LinkGrabber),
            Act::Video => Some(Cmd::VideoPage),
            Act::Magnet => Some(Cmd::AddMagnet),
            Act::Queues | Act::Settings | Act::Qr | Act::Storage => None,
            Act::Scheduler => Some(Cmd::Scheduler),
            Act::Help => Some(Cmd::HelpPage("")),
        }
    }
}

/// One row of the page: its icon and what it does. Its words are [`words`]', so the catalog
/// sees them as the `t()` calls they are.
struct Tool {
    pub icon: Ico,
    pub act: Act,
}

/// A tool's name and the line under it, in the interface's language. Every string is passed to
/// `t()` here, not held in the table, so `tools/i18n/extract.py` finds it as any other.
fn words(act: Act) -> (&'static str, &'static str) {
    match act {
        Act::Batch => (
            // i18n: the phone's Tools page: add an address with a * over a range of numbers or letters
            crate::i18n::t("Add many links"),
            // i18n: the phone's Tools page, under "Add many links": what it makes
            crate::i18n::t("One address with * over a range: 1 to 20, or a to f."),
        ),
        Act::BatchClipboard => (
            // i18n: the phone's Tools page: add every link the clipboard holds, in one go
            crate::i18n::t("Links from the clipboard"),
            // i18n: the phone's Tools page, under "Links from the clipboard": what it does
            crate::i18n::t("A whole list copied from anywhere, added at once."),
        ),
        Act::Grabber => (
            // i18n: the phone's Tools page: the window that lists every file a web page offers
            crate::i18n::t("Link grabber"),
            // i18n: the phone's Tools page, under "Link grabber": what it shows
            crate::i18n::t("Every file a page offers, chosen before anything starts."),
        ),
        Act::Video => (
            // i18n: the phone's Tools page: download a video or its sound from its page
            crate::i18n::t("Video or audio"),
            // i18n: the phone's Tools page, under "Video or audio": what it does
            crate::i18n::t("A page's video or sound, at the quality you pick."),
        ),
        Act::Magnet => (
            // i18n: the phone's Tools page: add a torrent by its magnet link or its .torrent file
            crate::i18n::t("Torrent or magnet"),
            // i18n: the phone's Tools page, under "Torrent or magnet": what it asks for
            crate::i18n::t("A magnet link or a .torrent file, with its files shown first."),
        ),
        Act::Qr => (
            // i18n: the phone's Tools page: a link shown as a QR code another phone's camera can read
            crate::i18n::t("QR code of a link"),
            // i18n: the phone's Tools page, under "QR code of a link": what the page shows
            crate::i18n::t("The same link on another phone: point its camera at the square."),
        ),
        Act::Queues => (
            // i18n: the phone's Tools page: the page of the queues (downloads that wait their turn)
            crate::i18n::t("Queues"),
            // i18n: the phone's Tools page, under "Queues": what a queue is
            crate::i18n::t("Downloads that wait their turn, a few at a time."),
        ),
        Act::Storage => (
            // i18n: the phone's Tools page: the page of the downloaded files' sizes, by kind, and the copies
            crate::i18n::t("Storage"),
            // i18n: the phone's Tools page, under "Storage": what the page shows
            crate::i18n::t("What the files take, by kind, and the copies you could clear."),
        ),
        Act::Scheduler => (
            // i18n: the phone's Tools page: the Scheduler (when downloads run, and the data limit)
            crate::i18n::t("Scheduler"),
            // i18n: the phone's Tools page, under "Scheduler": what it sets
            crate::i18n::t("When downloads run, and how much data they may use."),
        ),
        Act::Settings => (
            // i18n: the phone's Tools page: the app's settings
            crate::i18n::t("Settings"),
            // i18n: the phone's Tools page, under "Settings": what it holds
            crate::i18n::t("Everything the app does, and how it does it."),
        ),
        Act::Help => (
            // i18n: the phone's Tools page: the guide, opened in MDM's own browser
            crate::i18n::t("Help"),
            // i18n: the phone's Tools page, under "Help": what it opens
            crate::i18n::t("The guide's pages, and the answers to the first questions."),
        ),
    }
}

/// The downloads' tools, in the order the page shows them: the ways to add a download first,
/// then what waits and when.
const DOWNLOADS: &[Tool] = &[
    Tool {
        icon: Ico::Plus,
        act: Act::Batch,
    },
    Tool {
        icon: Ico::Copy,
        act: Act::BatchClipboard,
    },
    Tool {
        icon: Ico::Search,
        act: Act::Grabber,
    },
    Tool {
        icon: Ico::Play,
        act: Act::Video,
    },
    Tool {
        icon: Ico::Magnet,
        act: Act::Magnet,
    },
    Tool {
        icon: Ico::Link,
        act: Act::Qr,
    },
    Tool {
        icon: Ico::Queues,
        act: Act::Queues,
    },
    Tool {
        icon: Ico::Clock,
        act: Act::Scheduler,
    },
];

/// The app's own rows, under the downloads' tools.
const APP: &[Tool] = &[
    Tool {
        icon: Ico::Chart,
        act: Act::Storage,
    },
    Tool {
        icon: Ico::Gear,
        act: Act::Settings,
    },
    Tool {
        icon: Ico::Info,
        act: Act::Help,
    },
];

/// Every tool of the page, the downloads' then the app's (the tests read it too).
#[cfg(test)]
fn every() -> impl Iterator<Item = &'static Tool> {
    DOWNLOADS.iter().chain(APP)
}

/// Whether the QR page is open (kept with the window's memory, as the pages' own state is).
fn qr_open_key() -> egui::Id {
    egui::Id::unique("phone-tools-qr-open")
}

/// The link the QR page shows.
fn qr_text_key() -> egui::Id {
    egui::Id::unique("phone-tools-qr-text")
}

impl App {
    /// A link as a QR code: the field, the square, and the way to download it here. Another
    /// phone's camera opens the same link by pointing at it — MDM has no camera reader, and
    /// this page doesn't pretend to be one.
    fn phone_qr(&mut self, ui: &mut Ui, page: egui::Rect) {
        use kit::Type;
        let ctx = ui.ctx().clone();
        let t = kit::tones();
        let edge = crate::app::phone::EDGE;
        ui.painter().rect_filled(page, 0.0, t.surface);
        let bar = egui::Rect::from_min_size(page.min, vec2(page.width(), kit::dp::APP_BAR));
        let below = egui::Rect::from_min_max(pos2(page.min.x, bar.max.y), page.max);
        let mut body =
            ui.new_child(egui::UiBuilder::new().max_rect(below.shrink2(vec2(edge, 8.0))));
        body.set_clip_rect(below.intersect(ui.clip_rect()));
        let mut text = ctx
            .data(|d| d.get_temp::<String>(qr_text_key()))
            .unwrap_or_default();
        let mut go = false;
        let id = egui::Id::unique("phone-tools-qr");
        let full = body.available_width();
        kit::field(
            &mut body,
            id.with("link"),
            // i18n: the phone's QR page: the label over the box that holds the link
            crate::i18n::t("Link"),
            &mut text,
            kit::Keyboard::Url,
            false,
            // A URL's own shape, the same in every language: not translated (the Link grabber's
            // box is hinted the same way).
            "https://…",
            None,
        );
        body.add_space(12.0);
        // The square: on white, whatever the theme (a camera reads it so), with its quiet zone.
        let side = full
            .min((body.available_height() - 96.0).max(96.0))
            .min(320.0);
        let at = egui::Rect::from_min_size(body.cursor().min, vec2(side, side));
        if text.trim().is_empty() {
            body.painter().rect_filled(at, 16.0, t.container);
            let g = kit::layout(
                &body,
                // i18n: the phone's QR page, in the empty square: what to do first
                crate::i18n::t("Type or paste a link above: its square appears here."),
                Type::BodyMedium.font(),
                t.on_surface_variant,
                side - 32.0,
                3,
            );
            let h = g.size().y;
            body.painter().galley(
                pos2(at.center().x - g.size().x / 2.0, at.center().y - h / 2.0),
                g,
                t.on_surface_variant,
            );
        } else {
            crate::remote::paint_qr(body.painter(), at.shrink(8.0), text.trim());
        }
        body.advance_cursor_after_rect(at);
        body.add_space(16.0);
        // i18n: the phone's QR page: the button that adds the link it shows as a download here
        let add = crate::i18n::t("Download this link");
        let w = kit::button_width(&body, add);
        let btn = egui::Rect::from_min_size(body.cursor().min, vec2(w, 40.0));
        if kit::button(
            &mut body,
            winui::rect(btn),
            id.with("add"),
            add,
            kit::Style::Go,
            !text.trim().is_empty(),
            false,
        )
        .clicked()
        {
            go = true;
        }
        body.advance_cursor_after_rect(btn);
        body.add_space(8.0);
        let note = kit::layout(
            &body,
            // i18n: the phone's QR page, under the button: what the square is for
            crate::i18n::t(
                "Point another phone's camera at it to open the link there, or add it here.",
            ),
            Type::BodySmall.font(),
            t.on_surface_variant,
            full,
            3,
        );
        let npos = body.cursor().min;
        body.painter().galley(npos, note, t.on_surface_variant);
        // i18n: the phone's QR page: its title in the top bar
        let spec = kit::Bar {
            title: crate::i18n::t("QR code"),
            nav: kit::Nav::Back,
            actions: &[],
            scrolled: false,
            busy: false,
        };
        let back = kit::app_bar(ui, bar, id.with("bar"), &spec).nav;
        ctx.data_mut(|d| d.insert_temp(qr_text_key(), text.clone()));
        if back {
            ctx.data_mut(|d| d.insert_temp(qr_open_key(), false));
        }
        if go {
            ctx.data_mut(|d| d.insert_temp(qr_open_key(), false));
            self.add_url = Some(crate::dialogs::AddUrl::with_address(text.trim().to_owned()));
        }
    }
}

impl App {
    /// The Tools page in `page` (over the bottom bar): what is on the phone, the ways to add a
    /// download, and the app's own rows.
    pub(super) fn phone_tools(&mut self, ui: &mut Ui, page: egui::Rect) {
        use kit::Type;
        let ctx = ui.ctx().clone();
        if ctx.data(|d| d.get_temp::<bool>(qr_open_key()).unwrap_or(false)) {
            self.phone_qr(ui, page);
            return;
        }
        let t = kit::tones();
        let bar = egui::Rect::from_min_size(page.min, vec2(page.width(), kit::dp::APP_BAR));
        ui.painter().rect_filled(page, 0.0, t.surface);
        let below = egui::Rect::from_min_max(pos2(page.min.x, bar.max.y), page.max);
        let mut body = ui.new_child(egui::UiBuilder::new().max_rect(below));
        body.set_clip_rect(below.intersect(ui.clip_rect()));
        let entries = self.file_entries();
        let free = self.free_space();
        let total = entries.len();
        let bytes: u64 = entries.iter().map(|e| e.size).sum();
        let edge = crate::app::phone::EDGE;
        let id = egui::Id::unique("phone-tools");
        let mut run: Option<Act> = None;
        let mut go: Option<Tab> = None;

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
                let card_w = (full - 2.0 * edge).max(0.0);
                // What is on the phone: the files, their size, the room left; and the way to
                // the Files page, which holds them. The card rises the last few dp into place
                // and its figures fade in as the page opens, one beat after the page itself.
                let alpha = kit::stagger(&ctx, id, 0, 0.22);
                let left = ui.cursor().min.x;
                let third = (card_w - 32.0) / 3.0;
                let col = |k: usize| {
                    if crate::i18n::rtl() {
                        left + card_w - 16.0 - third * k as f32
                    } else {
                        left + 16.0 + third * k as f32
                    }
                };
                let facts = [
                    (
                        crate::i18n::integer(kit::count(&ctx, id.with("files"), total as u64, 0.5)),
                        // i18n: the phone's Tools page, the storage card: how many files the app downloaded
                        crate::i18n::t("Files"),
                    ),
                    (
                        crate::model::size(bytes),
                        // i18n: the phone's Tools page, the storage card: the size of those files together
                        crate::i18n::t("Downloaded"),
                    ),
                    (
                        free.map(crate::model::size)
                            // i18n: the phone's Tools page: the storage's free space could not be read
                            .unwrap_or_else(|| crate::i18n::t("Unknown").to_owned()),
                        // i18n: the phone's Tools page, the storage card: the room left where downloads are saved
                        crate::i18n::t("Free"),
                    ),
                ];
                // The figures are laid out before the card's height is known: a label that wraps
                // (a long translation, a large font) makes the card taller, and the button under
                // them never lands on it.
                let text_w = third - 12.0;
                let ink = |c: egui::Color32| c.gamma_multiply(alpha);
                let mut laid = Vec::with_capacity(facts.len());
                for (k, (figure, label)) in facts.iter().enumerate() {
                    let fg = kit::layout(
                        ui,
                        figure,
                        Type::TitleMedium.font(),
                        ink(t.on_surface),
                        text_w,
                        1,
                    );
                    let lg = kit::layout(
                        ui,
                        label,
                        Type::BodySmall.font(),
                        ink(t.on_surface_variant),
                        text_w,
                        2,
                    );
                    laid.push((col(k), fg, lg));
                }
                let block = laid
                    .iter()
                    .map(|(_, fg, lg)| fg.size().y + 2.0 + lg.size().y)
                    .fold(0.0, f32::max);
                let card_h = 16.0 + block + 12.0 + 40.0 + 16.0;
                let dy = (1.0 - alpha) * 10.0;
                let (cell, _) = ui.allocate_exact_size(vec2(full, card_h), egui::Sense::hover());
                let card = winui::rect(egui::Rect::from_min_size(cell.min, vec2(card_w, card_h)))
                    .translate(vec2(0.0, dy));
                ui.painter()
                    .rect_filled(card, 16.0, t.container.gamma_multiply(alpha));
                for (x, fg, lg) in laid {
                    let y = card.min.y + 16.0;
                    let fh = fg.size().y;
                    kit::draw_from_start(ui, fg, x, y);
                    kit::draw_from_start(ui, lg, x, y + fh + 2.0);
                }
                let manage_y = card.max.y - 16.0 - 40.0;
                // i18n: the phone's Tools page, on the storage card: open the Files page
                let manage = crate::i18n::t("Manage files");
                let w = kit::button_width(ui, manage);
                let btn = kit::from_start(kit::start_x(card, 16.0), manage_y, w, 40.0);
                if kit::button(
                    ui,
                    winui::rect(btn),
                    id.with("manage"),
                    manage,
                    kit::Style::Tonal,
                    true,
                    false,
                )
                .clicked()
                {
                    go = Some(Tab::Files);
                }
                ui.add_space(8.0);

                for (group, tools) in [
                    // i18n: the phone's Tools page: the heading over the ways to add a download
                    (crate::i18n::t("Add a download"), DOWNLOADS),
                    // i18n: the phone's Tools page: the heading over the app's own rows
                    (crate::i18n::t("The app"), APP),
                ] {
                    kit::section_header(ui, group);
                    for tool in tools {
                        let (label, summary) = words(tool.act);
                        let row = Row::new(label)
                            .summary(summary)
                            .icon(tool.icon)
                            .trailing(Trailing::Chevron);
                        if kit::row(ui, id.with(("tool", tool.act as u8)), &row).clicked() {
                            kit::haptic();
                            run = Some(tool.act);
                        }
                    }
                }
                ui.add_space(16.0);
            },
        );
        let scrolled = scroll.state.clamped_offset().y > 1.0;
        // i18n: the phone's Tools page: the top bar's button that opens the app's settings
        let bar_actions = [(Ico::Gear, crate::i18n::t("Settings"))];
        let spec = kit::Bar {
            title: Tab::Tools.label(),
            nav: kit::Nav::None,
            actions: &bar_actions,
            scrolled,
            busy: false,
        };
        if kit::app_bar(ui, bar, id.with("bar"), &spec).action == Some(0) {
            go = Some(Tab::Settings);
        }
        if let Some(tab) = go {
            phone::set_tab(&ctx, tab);
        }
        if let Some(act) = run {
            match act.cmd() {
                Some(cmd) => self.run(cmd, None, &ctx),
                // The pages and the QR view the bottom bar doesn't hold.
                None => match act {
                    Act::Queues => phone::set_tab(&ctx, Tab::Queues),
                    Act::Settings => phone::set_tab(&ctx, Tab::Settings),
                    Act::Storage => self.phone_open(crate::app::phone::PhonePage::Stats),
                    // The square of a link, in this page.
                    _ => {
                        ctx.data_mut(|d| d.insert_temp(qr_open_key(), true));
                    }
                },
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_is_listed_once_with_its_words() {
        let mut labels: Vec<&str> = every().map(|t| words(t.act).0).collect();
        assert!(labels.len() >= 9, "the page lists {} tools", labels.len());
        assert!(every().all(|t| !words(t.act).1.trim().is_empty()));
        let before = labels.len();
        labels.sort();
        labels.dedup();
        assert_eq!(labels.len(), before, "a tool is listed twice");
        // Every action but the pages and the QR view has the app's command behind it.
        for tool in every() {
            let own_surface = matches!(
                tool.act,
                Act::Queues | Act::Settings | Act::Qr | Act::Storage
            );
            assert_eq!(
                tool.act.cmd().is_none(),
                own_surface,
                "{}",
                words(tool.act).0
            );
        }
    }

    #[test]
    fn the_commands_are_the_apps_own() {
        assert!(matches!(Act::Batch.cmd(), Some(Cmd::Batch)));
        assert!(matches!(
            Act::BatchClipboard.cmd(),
            Some(Cmd::BatchClipboard)
        ));
        assert!(matches!(Act::Grabber.cmd(), Some(Cmd::LinkGrabber)));
        assert!(matches!(Act::Video.cmd(), Some(Cmd::VideoPage)));
        assert!(matches!(Act::Magnet.cmd(), Some(Cmd::AddMagnet)));
        assert!(matches!(Act::Scheduler.cmd(), Some(Cmd::Scheduler)));
        assert!(matches!(Act::Help.cmd(), Some(Cmd::HelpPage(""))));
        assert!(Act::Queues.cmd().is_none());
        assert!(Act::Settings.cmd().is_none());
        assert!(Act::Qr.cmd().is_none());
        assert!(Act::Storage.cmd().is_none());
    }

    /// The QR page's square: the encoders's capacity (MDM's own `qrcodegen`, as the paired
    /// device's code uses), and a link too long for it is refused instead of drawn wrong.
    #[test]
    fn a_link_becomes_a_square_and_a_too_long_one_is_refused() {
        let ok = qrcodegen::QrCode::encode_text(
            "https://example.com/a/movie.mkv?token=0123456789abcdef",
            qrcodegen::QrCodeEcc::Medium,
        )
        .expect("a normal link fits");
        assert!((21..=177).contains(&ok.size()));
        assert!(
            qrcodegen::QrCode::encode_text(&"x".repeat(4000), qrcodegen::QrCodeEcc::Medium)
                .is_err()
        );
    }
}
