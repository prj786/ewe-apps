//! The operations panel (`ops-panel.tsx`): a popover at the top right of the
//! window's body, under the Operations button — "Operations", Clear finished, a
//! close button, then one card per job (its label, Pause / Resume / Stop /
//! Dismiss, the bar, and what it is at). It closes on a press outside it; the
//! jobs go on either way.

use ewe::iced::widget::button as iced_button;
use ewe::iced::window;
use ewe::prelude::*;
use ewe::tr;
use ewe::widget::{
    button as text_button, column, container, divider, ellipsis, icon_button, indeterminate, row,
    scrollable, space, text, tooltip,
};

use super::job::{Job, JobState};
use super::watch::watch;
use super::{Msg, key};
use crate::app::{Files, Message};
use crate::style;

fn ops(m: Msg) -> Message {
    Message::Ops(m)
}

/// The popover, placed: `top: space-xs; right: space-s` of the body (the window
/// under the top bar), `panel-sm` wide.
pub fn view<'a>(files: &'a Files, win: window::Id) -> Option<Element<'a, Message>> {
    if !files.ops.panel_open(win) {
        return None;
    }
    let k = key(win);
    let jobs: Vec<&Job> = files.ops.jobs.iter().filter(|j| j.window == k).collect();
    if jobs.is_empty() {
        return None;
    }
    let t = ewe::theme::tokens();
    let s = &t.size;

    let mut head = row![
        text(tr!("files-operations"))
            .size(s.font_md)
            .font(ewe::font::sans(ewe::iced::font::Weight::Semibold))
            .class(ewe::theme::Text::Primary),
        space().width(Length::Fill),
    ]
    .spacing(s.space_xs)
    .align_y(Alignment::Center);
    if jobs.iter().any(|j| j.state.finished()) {
        head = head.push(
            text_button(tr!("files-ops-clear"))
                .ghost()
                .size(ControlSize::Sm)
                .on_press(ops(Msg::ClearFinished(win))),
        );
    }
    head = head.push(
        icon_button("x", tr!("libewe-close"))
            .size(ControlSize::Sm)
            .on_press(ops(Msg::SetPanel(win, false))),
    );
    // `.ops-head { height: control-xl; padding: 0 space-s 0 space-md }`
    let head = container(head)
        .height(s.control_xl)
        .padding(Padding {
            top: 0.0,
            right: s.space_s,
            bottom: 0.0,
            left: s.space_md,
        })
        .center_y(s.control_xl)
        .width(Length::Fill);

    let mut list = column![].spacing(s.space_s).padding(s.space_s);
    for job in jobs {
        list = list.push(card(job));
    }
    let card = container(
        column![
            head,
            divider().full(),
            scrollable(list).height(Length::Shrink)
        ]
        .width(Length::Fill),
    )
    .width(s.panel_sm)
    .max_height(panel_max_height(files, win))
    .clip(true)
    .class(style::floating_flat());
    // `box-shadow: shadow-float`, as rings (see `style::float_ring`)
    let ring = style::float_ring_padding();
    let mut shadowed: Element<'a, Message> = card.into();
    for i in 0..3 {
        shadowed = container(shadowed)
            .padding(ring)
            .class(style::float_ring(i))
            .into();
    }

    let placed = container(watch(shadowed).on_outside(ops(Msg::PanelOutside(win))))
        .padding(Padding {
            top: s.bar_height + t.shape.border_1 + s.space_xs - 3.0 * ring.top,
            right: s.space_s - 3.0 * ring.right,
            bottom: 0.0,
            left: 0.0,
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::End)
        .align_y(Alignment::Start);
    Some(placed.into())
}

/// `max-height: calc(100% - var(--space-md))` of the body.
fn panel_max_height(files: &Files, win: window::Id) -> f32 {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let height = files
        .win(win)
        .map(|w| files.shot_size.1.unwrap_or(w.size.height))
        .unwrap_or(s.panel_md);
    (height - s.bar_height - t.shape.border_1 - s.space_md).max(s.control_xl)
}

/// `.op`: one job.
fn card<'a>(job: &'a Job) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let id = job.id;
    let mut actions = row![].align_y(Alignment::Center);
    match job.state {
        JobState::Running => {
            actions = actions.push(
                icon_button("pause", tr!("files-op-pause"))
                    .size(ControlSize::Sm)
                    .on_press(ops(Msg::Pause(id))),
            );
        }
        JobState::Paused => {
            actions = actions.push(
                icon_button("play", tr!("files-op-resume"))
                    .size(ControlSize::Sm)
                    .on_press(ops(Msg::Resume(id))),
            );
        }
        _ => {}
    }
    actions = actions.push(if job.state.finished() {
        icon_button("x", tr!("files-op-dismiss"))
            .size(ControlSize::Sm)
            .on_press(ops(Msg::Dismiss(id)))
    } else {
        icon_button("x", tr!("files-op-stop"))
            .size(ControlSize::Sm)
            .on_press(ops(Msg::Cancel(id)))
    });
    let top = row![
        ellipsis(job.label.clone())
            .size(s.font_s)
            .font(ewe::font::sans(ewe::iced::font::Weight::Medium))
            .class(ewe::theme::Text::Primary)
            .width(Length::Fill),
        actions,
    ]
    .spacing(s.space_xs)
    .align_y(Alignment::Center);

    let failed = job.state == JobState::Failed;
    let tone = if failed {
        ewe::theme::Text::Tone(Tone::Danger)
    } else {
        ewe::theme::Text::Muted
    };
    let line = |words: String| {
        ellipsis(words)
            .size(s.font_xs)
            .line_height(ewe::iced::widget::text::LineHeight::Absolute(
                s.line_xs.into(),
            ))
            .class(tone)
    };
    let mut detail = row![].spacing(s.space_xs).align_y(Alignment::Center);
    if failed {
        detail = detail.push(icon("circle-alert").size(IconSize::Xs).class(tone));
    }
    detail = detail.push(line(job.detail()).width(Length::Fill));
    if let Some(name) = job.current_name() {
        // `.op-current { max-width: 45% }` of the card's inner width; the name
        // takes what it needs up to that
        let inner = s.panel_sm - 4.0 * s.space_s - 2.0 * t.shape.border_1;
        let guess = name.chars().count() as f32 * s.font_xs * 0.55;
        let width = guess.min(inner * 0.45);
        detail = detail.push(
            line(name)
                .width(width)
                .align_x(ewe::iced::alignment::Horizontal::Right),
        );
    }

    container(column![top, bar(job), detail].spacing(s.space_xs))
        .padding(s.space_s)
        .width(Length::Fill)
        .class(style::op_card())
        .into()
}

/// The kit's hairline bar (`ProgressBar`): `space-xs` tall, the status colour;
/// the indeterminate sweep while the job has not begun.
fn bar<'a>(job: &Job) -> Element<'a, Message> {
    let s = &ewe::theme::tokens().size;
    let Some(f) = job.fraction() else {
        return indeterminate().into();
    };
    // fill portions out of 1000: the bar is a few hundred pixels wide
    let done = (f.clamp(0.0, 1.0) * 1000.0).round() as u16;
    let mut track = row![].height(s.space_xs).width(Length::Fill);
    if done > 0 {
        track = track.push(
            container(space())
                .width(Length::FillPortion(done))
                .height(s.space_xs)
                .class(style::bar_fill(job.tone())),
        );
    }
    if done < 1000 {
        track = track.push(space().width(Length::FillPortion(1000 - done)));
    }
    container(track)
        .width(Length::Fill)
        .height(s.space_xs)
        .clip(true)
        .class(style::bar_track())
        .into()
}

/// The Operations button: the turning arrows while a job runs (in the accent
/// colour), a tick when all are done; lit while the panel is open.
pub fn button<'a>(files: &'a Files, win: window::Id) -> Option<Element<'a, Message>> {
    if !files.ops.has_jobs_in(win) {
        return None;
    }
    let running = files.ops.running_in(win);
    let open = files.ops.panel_open(win);
    let name = if running {
        "refresh-cw"
    } else {
        "circle-check"
    };
    let press = ops(Msg::SetPanel(win, !open));
    if open || !running {
        return Some(
            icon_button(name, tr!("files-operations"))
                .selected(open)
                .on_press(press)
                .into(),
        );
    }
    // `.fm-ops-btn.running .icon { color: accent-text }`: an icon button whose
    // glyph wears the accent while the panel is closed
    let (side, glyph) = ControlSize::Md.icon_button();
    let b = iced_button(
        container(icon(name).px(glyph).class(ewe::theme::Text::Accent)).center(Length::Fill),
    )
    .padding(0)
    .width(side)
    .height(side)
    .on_press(press)
    .class(ewe::theme::Button::Icon {
        variant: ewe::theme::IconVariant::Ghost,
        round: false,
        selected: false,
    });
    Some(tooltip(b, tr!("files-operations")).into())
}
