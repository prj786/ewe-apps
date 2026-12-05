//! The operations' cards (`dialogs.tsx`): the clash (Replace / Skip / Keep
//! both / Stop, "for every clash"; a folder over a folder is a merge), Confirm
//! (Delete forever, Empty Trash) and Rename many — and the inline name field of
//! a row (`.fm-rename` in pane.tsx).

use std::path::{Path, PathBuf};

use ewe::iced::widget::text_input;
use ewe::iced::window;
use ewe::prelude::*;
use ewe::tr;
use ewe::widget::{
    Dialog, Segment, button, column, container, dialog, ellipsis, mouse_area, row, scrollable,
    segmented, space, text, text_field,
};
use ewe_files_core::ops::{OpKind, Resolution};

use super::batch::{self, Case, Rule};
use super::job::Job;
use super::watch::watch;
use super::{BatchEdit, Msg, Renaming, rename_id};
use crate::app::{Files, Message};
use crate::model::PaneId;
use crate::model::format::{base_name, format_bytes, format_date_time};
use crate::style;
use crate::view::dialogs as dialog_slot;

fn ops(m: Msg) -> Message {
    Message::Ops(m)
}

fn close() -> Message {
    Message::Dialog(dialog_slot::Msg::Close)
}

/// A muted 12px line (`.muted`, the rows' names in Rename many).
fn muted<'a>(s: String) -> ewe::iced::widget::Text<'a, Theme> {
    let sz = &ewe::theme::tokens().size;
    text(s)
        .size(sz.font_s)
        .line_height(ewe::iced::widget::text::LineHeight::Absolute(
            sz.line_s.into(),
        ))
        .class(ewe::theme::Text::Muted)
}

// ---- the clash ------------------------------------------------------------------

/// `fmtDate`: "Dec 5, 2026, 6:44 PM", "—" for no date.
fn when(ms: i64) -> String {
    if ms == 0 {
        "—".into()
    } else {
        format_date_time(ms)
    }
}

/// `ConflictDialog`: what is there and what comes in, side by side.
pub fn conflict<'a>(job: &'a Job, all: bool) -> Dialog<'a, Message> {
    let s = &ewe::theme::tokens().size;
    let id = job.id;
    let Some(c) = job.conflict.as_ref() else {
        return dialog(String::new());
    };
    let name = base_name(Path::new(&c.dest));
    let (title, description) = if c.dir {
        (
            tr!("files-conflict-merge-title", name = name),
            tr!("files-conflict-folder-desc"),
        )
    } else {
        (
            tr!("files-conflict-replace-title", name = name),
            tr!("files-conflict-file-desc"),
        )
    };
    let meta = |size: u64, mtime: i64| -> String {
        let what = if c.dir {
            tr!("files-kind-folder")
        } else {
            format_bytes(size)
        };
        format!("{what} · {}", when(mtime))
    };
    // the card's lines stand at the page's normal line height (about 1.5 em):
    // 16 / 20 / 18 for the 11 / 13 / 12px words
    let lh = |px: f32| ewe::iced::widget::text::LineHeight::Absolute(px.into());
    let side = |head: String, file: &str, meta: String| -> Element<'a, Message> {
        container(
            column![
                text(head)
                    .size(s.font_xs)
                    .line_height(lh(s.line_s))
                    .class(ewe::theme::Text::Muted),
                ellipsis(base_name(Path::new(file)))
                    .size(s.font_md)
                    .line_height(lh(s.line_lg))
                    .font(ewe::font::sans(ewe::iced::font::Weight::Medium))
                    .width(Length::Fill),
                text(meta)
                    .size(s.font_s)
                    .line_height(lh(s.line_md))
                    .class(ewe::theme::Text::Secondary),
            ]
            .spacing(s.space_xxs),
        )
        .padding(s.space_s)
        .width(Length::Fill)
        .class(style::well(false, false))
        .into()
    };
    let incoming = if job.kind == OpKind::Move {
        tr!("files-conflict-moving")
    } else {
        tr!("files-conflict-copying")
    };
    let sides = row![
        side(
            tr!("files-conflict-there"),
            &c.dest,
            meta(c.dest_size, c.dest_mtime)
        ),
        icon("arrow-right").class(ewe::theme::Text::Muted),
        side(incoming, &c.source, meta(c.source_size, c.source_mtime)),
    ]
    .spacing(s.space_md)
    .align_y(Alignment::Center);
    let every = row![
        kit_switch(all, ops(Msg::ForAll(!all))),
        mouse_area(
            text(tr!("files-conflict-all"))
                .size(s.font_s)
                .class(ewe::theme::Text::Secondary)
        )
        .on_press(ops(Msg::ForAll(!all))),
    ]
    .spacing(s.space_s)
    .align_y(Alignment::Center);
    let answer = |choice: Resolution| ops(Msg::Resolve { id, choice });
    let foot = row![
        space().width(Length::Fill),
        button(tr!("files-conflict-stop"))
            .ghost()
            .on_press(answer(Resolution::Cancel)),
        button(tr!("files-conflict-skip")).on_press(answer(Resolution::Skip)),
        button(tr!("files-conflict-keep-both")).on_press(answer(Resolution::KeepBoth)),
        button(if c.dir {
            tr!("files-conflict-merge")
        } else {
            tr!("files-conflict-replace")
        })
        .primary()
        .id(replace_id())
        .on_press(answer(Resolution::Replace)),
    ]
    .spacing(s.space_s)
    .align_y(Alignment::Center);
    // the old card's four buttons sit in one row at the right: they are the
    // body's last part, `space-md` under the rest (the dialog's own footer has
    // room for two)
    dialog(title)
        .description(description)
        .push(column![column![sides, every].spacing(s.space_s), foot].spacing(s.space_md))
        .on_close(answer(Resolution::Cancel))
}

/// The clash's Replace (Merge) button: the keyboard starts there, as the old
/// card's focus went to its primary button.
pub fn replace_id() -> ewe::iced::widget::Id {
    ewe::iced::widget::Id::from("ops-conflict-replace")
}

/// The kit's Switch (`.switch`): a plain thumb when off, a check when on.
fn kit_switch<'a>(on: bool, toggle: Message) -> Element<'a, Message> {
    let s = &ewe::theme::tokens().size;
    let t = ewe::theme::tokens();
    let mut thumb = container(space()).center(s.icon_xs);
    if on {
        thumb = container(icon("check").px(s.space_s)).center(s.icon_xs);
    }
    let thumb = thumb.class(style::switch_thumb(on));
    let track = ewe::iced::widget::button(
        container(thumb)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(if on { Alignment::End } else { Alignment::Start })
            .align_y(Alignment::Center),
    )
    .width(s.control_lg)
    .height(s.line_md)
    .padding(Padding {
        top: 0.0,
        bottom: 0.0,
        left: s.space_xxs,
        right: s.space_xxs,
    })
    .class(style::switch_track(on))
    .on_press(toggle.clone());
    ewe::focus::focusable(track)
        .on_activate(toggle)
        .ring(ewe::focus::Ring::Outside)
        .radius(t.shape.full)
        .into()
}

// ---- Confirm --------------------------------------------------------------------

/// What a confirmed Confirm does.
#[derive(Debug, Clone, PartialEq)]
pub enum Then {
    Delete(Option<window::Id>, Vec<PathBuf>),
    EmptyTrash(Option<window::Id>),
}

/// `ConfirmDialog`: a title, what follows, Cancel and the (danger) action.
#[derive(Debug, Clone, PartialEq)]
pub struct Confirm {
    pub title: String,
    pub description: String,
    pub action: String,
    pub then: Then,
}

pub fn confirm(c: &Confirm) -> Dialog<'_, Message> {
    dialog(c.title.clone())
        .description(c.description.clone())
        .danger()
        .close_button(true)
        .on_close(close())
        .secondary_action(tr!("files-cancel"), close())
        .primary_action(c.action.clone(), ops(Msg::Confirmed))
}

// ---- Rename many ----------------------------------------------------------------

/// One row the dialog renames.
#[derive(Debug, Clone, PartialEq)]
pub struct RenameEntry {
    pub path: PathBuf,
    pub name: String,
    pub dir: bool,
}

/// `RenameManyDialog`'s state: the rows and the rule.
#[derive(Debug, Clone, PartialEq)]
pub struct RenameMany {
    pub pane: PaneId,
    pub entries: Vec<RenameEntry>,
    pub rule: Rule,
}

/// The preview lists this many rows, then "and N more…".
const PREVIEW_ROWS: usize = 60;

impl RenameMany {
    pub fn new(pane: PaneId, entries: Vec<RenameEntry>) -> RenameMany {
        RenameMany {
            pane,
            entries,
            rule: Rule::default(),
        }
    }

    pub fn names(&self) -> Vec<String> {
        let pairs: Vec<(String, bool)> = self
            .entries
            .iter()
            .map(|e| (e.name.clone(), e.dir))
            .collect();
        batch::names(&pairs, &self.rule)
    }

    pub fn problems(&self) -> usize {
        batch::problems(&self.names())
    }

    /// The rows whose name changes, with their new names.
    pub fn pairs(&self) -> Vec<(PathBuf, String)> {
        self.entries
            .iter()
            .zip(self.names())
            .filter(|(e, n)| *n != e.name)
            .map(|(e, n)| (e.path.clone(), n))
            .collect()
    }

    pub fn edit(&mut self, edit: BatchEdit) {
        let r = &mut self.rule;
        match edit {
            BatchEdit::Find(v) => r.find = v,
            BatchEdit::Replace(v) => r.replace = v,
            BatchEdit::Prefix(v) => r.prefix = v,
            BatchEdit::Suffix(v) => r.suffix = v,
            BatchEdit::Digits(d) => r.number_digits = d,
            BatchEdit::Start(v) => {
                // `Math.max(0, Number(v) || 0)`
                r.number_start = v.trim().parse().unwrap_or(0);
                r.start_text = v;
            }
            BatchEdit::Case(c) => r.case = c,
        }
    }
}

pub fn rename_many<'a>(_files: &'a Files, d: &'a RenameMany) -> Dialog<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let names = d.names();
    let problems = batch::problems(&names);
    let changed = names
        .iter()
        .zip(&d.entries)
        .filter(|(n, e)| **n != e.name)
        .count();
    let edit = |f: fn(String) -> BatchEdit| move |v: String| ops(Msg::Batch(f(v)));
    let field = |placeholder: String, value: &str, f: fn(String) -> BatchEdit| {
        text_field(placeholder, value.to_string())
            .on_input(edit(f))
            .on_submit(ops(Msg::BatchSubmit))
    };
    let r = &d.rule;
    let grid = column![
        row![
            field(tr!("files-rename-find"), &r.find, BatchEdit::Find),
            field(tr!("files-rename-replace"), &r.replace, BatchEdit::Replace),
        ]
        .spacing(s.space_s),
        row![
            field(tr!("files-rename-before"), &r.prefix, BatchEdit::Prefix),
            field(tr!("files-rename-after"), &r.suffix, BatchEdit::Suffix),
        ]
        .spacing(s.space_s),
    ]
    .spacing(s.space_s);

    let mut numbering = row![
        muted(tr!("files-rename-numbering")),
        segmented(
            [
                Segment::new(0u8, tr!("files-rename-off")),
                Segment::new(1u8, "1, 2, 3"),
                Segment::new(2u8, "01, 02"),
                Segment::new(3u8, "001"),
            ],
            r.number_digits,
        )
        .size(ControlSize::Sm)
        .on_change(|n| ops(Msg::Batch(BatchEdit::Digits(n)))),
    ]
    .spacing(s.space_s)
    .align_y(Alignment::Center);
    if r.number_digits > 0 {
        numbering = numbering.push(
            text_field(tr!("files-rename-start"), r.start_text.clone())
                .size(ControlSize::Sm)
                .mono(true)
                .width(4.0 * s.control_lg)
                .on_input(edit(BatchEdit::Start)),
        );
    }
    let case = row![
        muted(tr!("files-rename-case")),
        segmented(
            [
                Segment::new(Case::Keep, tr!("files-rename-keep")),
                Segment::new(Case::Lower, tr!("files-rename-lower")),
                Segment::new(Case::Upper, tr!("files-rename-upper")),
                Segment::new(Case::Title, tr!("files-rename-title-case")),
            ],
            r.case,
        )
        .size(ControlSize::Sm)
        .on_change(|c| ops(Msg::Batch(BatchEdit::Case(c)))),
    ]
    .spacing(s.space_s)
    .align_y(Alignment::Center);

    let mut lines = column![].width(Length::Fill);
    for (e, new) in d.entries.iter().zip(&names).take(PREVIEW_ROWS) {
        let tone = if *new != e.name {
            ewe::theme::Text::Primary
        } else {
            ewe::theme::Text::Muted
        };
        let new_tone = if batch::is_file_name(new) {
            tone
        } else {
            ewe::theme::Text::Tone(Tone::Danger)
        };
        lines = lines.push(
            row![
                ellipsis(e.name.clone())
                    .size(s.font_s)
                    .class(tone)
                    .width(Length::Fill),
                icon("arrow-right").size(IconSize::Xs).class(tone),
                ellipsis(new.clone())
                    .size(s.font_s)
                    .class(new_tone)
                    .width(Length::Fill),
            ]
            .spacing(s.space_s)
            .height(s.control_sm)
            .align_y(Alignment::Center),
        );
    }
    if d.entries.len() > PREVIEW_ROWS {
        lines = lines.push(muted(tr!(
            "files-rename-more",
            count = d.entries.len() - PREVIEW_ROWS
        )));
    }
    // `.rename-preview { max-height: 220px }`
    const PREVIEW_MAX: f32 = 220.0; // ewe-lint: allow
    let preview = container(
        scrollable(container(lines).padding(Padding {
            top: s.space_xs,
            bottom: s.space_xs,
            left: s.space_s,
            right: s.space_s,
        }))
        .width(Length::Fill),
    )
    .max_height(PREVIEW_MAX)
    .width(Length::Fill)
    .class(style::well(false, false));

    let mut body = column![grid, numbering, case, preview]
        .spacing(s.space_s)
        .width(Length::Fill);
    if problems > 0 {
        body = body.push(
            text(tr!("files-rename-problems", count = problems))
                .size(s.font_s)
                .class(ewe::theme::Text::Tone(Tone::Danger)),
        );
    }
    let label = if changed > 0 {
        tr!("files-rename-action-n", count = changed)
    } else {
        tr!("files-rename-action")
    };
    dialog(tr!("files-rename-many-title", count = d.entries.len()))
        .description(tr!("files-rename-many-desc"))
        .lg()
        .close_button(true)
        .on_close(close())
        .push(body)
        .secondary_action(tr!("files-cancel"), close())
        .primary_action_maybe(
            label,
            (problems == 0 && changed > 0).then(|| ops(Msg::BatchSubmit)),
        )
}

// ---- the inline name field ------------------------------------------------------

/// `.fm-rename`: a `control-sm` field in a list row, two lines tall and centred
/// in a tile. Enter or a press outside renames, Esc stops.
pub fn rename_field<'a>(r: &Renaming, centered: bool) -> Element<'a, Message> {
    let s = &ewe::theme::tokens().size;
    let mut input = text_input("", &r.value)
        .id(rename_id(r.pane))
        .on_input(|v| ops(Msg::RenameInput(v)))
        .on_submit(ops(Msg::RenameCommit))
        .size(s.font_s)
        .font(ewe::font::SANS)
        .padding(Padding {
            top: 0.0,
            bottom: 0.0,
            left: s.space_xs,
            right: s.space_xs,
        })
        .class(ewe::theme::TextField::Bare);
    if centered {
        input = input.align_x(ewe::iced::alignment::Horizontal::Center);
    }
    let height = if centered {
        2.0 * s.line_s
    } else {
        s.control_sm
    };
    let boxed = container(input)
        .height(height)
        .width(Length::Fill)
        .center_y(height)
        .class(style::rename_field());
    watch(boxed)
        .on_outside(ops(Msg::RenameCommit))
        .on_escape(ops(Msg::RenameCancel))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rename_many_counts_what_changes() {
        let mut d = RenameMany::new(
            PaneId(1),
            vec![
                RenameEntry {
                    path: "/h/a.txt".into(),
                    name: "a.txt".into(),
                    dir: false,
                },
                RenameEntry {
                    path: "/h/b.txt".into(),
                    name: "b.txt".into(),
                    dir: false,
                },
            ],
        );
        assert!(d.pairs().is_empty());
        d.edit(BatchEdit::Prefix("x-".into()));
        assert_eq!(
            d.pairs(),
            [
                (PathBuf::from("/h/a.txt"), "x-a.txt".to_string()),
                (PathBuf::from("/h/b.txt"), "x-b.txt".to_string())
            ]
        );
        d.edit(BatchEdit::Find("a".into()));
        d.edit(BatchEdit::Replace("b".into()));
        assert_eq!(d.problems(), 1, "two rows would be called x-b.txt");
        d.edit(BatchEdit::Start("x".into()));
        assert_eq!(d.rule.number_start, 0);
    }
}
