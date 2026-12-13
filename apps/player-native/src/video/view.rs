//! The video view, as `VideoPlayer.tsx` + `video.css` drew it: the stage (a hole the
//! video shows through, black until there is one), the subtitle cue, the spinner / big
//! play button / OSD / notices, the error page, the title over a dark fade at the top,
//! and the bar over a dark fade at the bottom — seek bar, transport, time, volume,
//! speed, subtitles, audio, picture, playlist, ⋯, fullscreen — with its narrow tiers
//! and the mini layout.

use ewe::Element;
use ewe::iced::alignment::{Horizontal, Vertical};
use ewe::iced::widget::{Space, button, column, container, mouse_area, row, stack, text};
use ewe::iced::{Alignment, Font, Length, Padding, font, mouse};
use ewe::icon::icon;
use ewe::theme::{Theme, color};
use ewe::widget::MenuAt;
use ewe::widget::{Placement, button as ewe_button, menu_at, segmented, spinner, tip, tooltip};
use ewe_player_core::failure::{FailureAction, FailureKind};
use ewe_player_core::media::{MAX_VOLUME, format_clock, format_speed};

use super::{Menu, Msg, SLIM_BELOW, TIGHT_BELOW, TINY_BELOW, cues};
use crate::app::{Message, Player};
use crate::state::{SubPosition, SubSize};
use crate::style;
use crate::widget::area::area;
use crate::widget::glyph::{Shape, glyph};
use crate::widget::track;

fn m(msg: Msg) -> Message {
    Message::Video(msg)
}

/// The id of a bar button, for the menu it opens.
fn menu_anchor(kind: Menu) -> ewe::iced::widget::Id {
    ewe::iced::widget::Id::new(match kind {
        Menu::Speed => "vp-speed",
        Menu::Subs | Menu::Encoding => "vp-subs",
        Menu::Audio => "vp-audio",
        Menu::View => "vp-view",
        Menu::More => "vp-more",
    })
}

impl Player {
    /// The stage's width for the bar's tiers (the `--shot-width` root counts).
    pub fn stage_width(&self) -> f32 {
        let w = self.video.stage.width as f32;
        if w > 0.0 { w } else { self.root_size().width }
    }

    fn tier_below(&self, w: f32) -> bool {
        let s = self.stage_width();
        !self.mini && s > 0.0 && s < w
    }

    pub fn video_view(&self) -> Element<'_, Message> {
        let stage = self.stage();
        let body: Element<'_, Message> = if self.state.video.panel && !self.mini {
            row![stage, self.playlist_panel()]
                .height(Length::Fill)
                .into()
        } else {
            stage
        };
        let open = self
            .video
            .menu
            .map(|k| (MenuAt::Widget(menu_anchor(k)), self.video_menu(k)));
        menu_at(body, open)
            .placement(Placement::Above)
            .on_close(m(Msg::CloseMenu))
            .into()
    }

    /// Phase 2 (the playlist panel slice) fills this: the queue and "In this folder".
    fn playlist_panel(&self) -> Element<'_, Message> {
        crate::playlist::panel(self)
    }

    fn stage(&self) -> Element<'_, Message> {
        let tk = ewe::theme::tokens();
        let s = &tk.size;
        let v = &self.video;
        let failure = self.failure();
        let hidden = !v.visible && v.playing;

        // the hole: transparent while a video's host is under it, black before
        let hole = container(area(|r| m(Msg::Stage(r))))
            .width(Length::Fill)
            .height(Length::Fill);
        let hole = if v.session.is_some() {
            hole
        } else {
            hole.class(style::black())
        };
        let mut hole = mouse_area(hole)
            .on_press(m(Msg::Toggle))
            .on_double_click(Message::Fullscreen(!self.fullscreen))
            .on_scroll(|d| {
                let y = match d {
                    mouse::ScrollDelta::Lines { y, .. } | mouse::ScrollDelta::Pixels { y, .. } => y,
                };
                m(Msg::VolumeBy(if y > 0.0 { 0.05 } else { -0.05 }))
            });
        if hidden {
            hole = hole.interaction(mouse::Interaction::Hidden);
        }
        let mut layers: Vec<Element<'_, Message>> = vec![hole.into()];

        // the subtitle
        if failure.is_none()
            && let Some(cue) = self.cue_layer()
        {
            layers.push(cue);
        }

        // spinner, big play, "Getting the video…"
        if failure.is_none() {
            if let Some(url) = &v.resolving {
                let getting = column![
                    spinner().size(ewe::widget::IconSize::Xxl),
                    Space::new().height(s.space_s),
                    text("Getting the video…")
                        .size(s.font_lg)
                        .line_height(px(s.line_lg))
                        .font(weight(font::Weight::Medium)),
                    text(ewe_player_core::links::link_host(url))
                        .size(s.font_s)
                        .class(style::ink(style::fade(tk.color.neutral_0, 0.7))),
                ]
                .spacing(s.space_s)
                .align_x(Alignment::Center);
                layers.push(center(white(getting.into())));
            } else if v.waiting || v.explaining || (v.session.is_some() && !v.ready && v.autoplay) {
                layers.push(center(spinner().size(ewe::widget::IconSize::Xxl).into()));
            } else if !v.playing && self.item().is_some() {
                let d = s.control_2xl + s.space_md;
                let big = button(
                    container(glyph(Shape::Play, s.icon_md, color(tk.color.neutral_0)))
                        .padding(Padding {
                            left: s.space_xxs,
                            ..Padding::ZERO
                        })
                        .center(Length::Fill),
                )
                .width(d)
                .height(d)
                .padding(0)
                .class(style::big_play())
                .on_press(m(Msg::Toggle));
                layers.push(center(big.into()));
            }
        }

        // the OSD: "Volume 80 %", "+10 s", "1.5×"
        if let Some(text_) = &v.osd {
            let pill = container(
                text(text_.clone())
                    .size(s.font_lg)
                    .line_height(px(s.line_lg))
                    .font(weight(font::Weight::Medium)),
            )
            .padding([s.space_xs, s.space_md])
            .class(style::osd());
            layers.push(
                container(pill)
                    .width(Length::Fill)
                    .align_x(Horizontal::Center)
                    .padding(Padding {
                        top: s.space_xl,
                        ..Padding::ZERO
                    })
                    .into(),
            );
        }

        // "No picture: …" / "Continuing from 1:23"
        let notice: Option<Element<'_, Message>> = if let Some(t) = &v.no_picture {
            Some(self.pill("circle-alert", t.clone(), "OK", m(Msg::DismissNotice), true))
        } else {
            v.resume.map(|r| {
                self.pill(
                    "clock",
                    format!("Continuing from {}", format_clock(r.position, false)),
                    "Start over",
                    m(Msg::StartOver),
                    false,
                )
            })
        };
        if let Some(n) = notice {
            layers.push(
                container(n)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_y(Vertical::Bottom)
                    .padding(Padding {
                        left: s.space_md,
                        bottom: s.control_xl * 2.0 + s.space_lg,
                        ..Padding::ZERO
                    })
                    .into(),
            );
        }

        // the error page covers the stage
        if let Some(f) = &failure {
            layers.push(self.error_page(f));
        }

        // the title, and the bar
        let show_controls = v.visible || !v.playing || self.scene.is_some();
        if show_controls && !self.mini {
            layers.push(self.top_bar());
        }
        if show_controls {
            layers.push(
                container(self.bar())
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_y(Vertical::Bottom)
                    .into(),
            );
        }
        // the pointer anywhere over the video (the bar too) brings the controls back;
        // leaving the view hides them while playing (0.8.1's `.vp` mouse handlers)
        mouse_area(stack(layers).width(Length::Fill).height(Length::Fill))
            .on_move(|_| m(Msg::Poke))
            .on_exit(m(Msg::Leave))
            .into()
    }

    fn pill<'a>(
        &self,
        glyph_name: &'a str,
        words: String,
        action: &'a str,
        on: Message,
        warn: bool,
    ) -> Element<'a, Message> {
        let s = &ewe::theme::tokens().size;
        let mark = icon(glyph_name).size(ewe::icon::IconSize::Sm).into_text();
        let mark: Element<'a, Message> = if warn {
            mark.class(style::ink(ewe::theme::tokens().color.warning))
                .into()
        } else {
            mark.into()
        };
        let mut c = container(
            row![
                mark,
                text(words).size(s.font_md),
                ewe_button(action)
                    .ghost()
                    .size(ewe::widget::ControlSize::Sm)
                    .on_press(on)
            ]
            .spacing(s.space_s)
            .align_y(Alignment::Center),
        )
        .padding(Padding {
            top: s.space_xs,
            right: s.space_xs,
            bottom: s.space_xs,
            left: s.space_s,
        })
        .class(style::pill());
        if warn {
            c = c.max_width(s.panel_lg);
        }
        c.into()
    }

    /// `.vp-top`: the title and "2 of 5" over a fade, never taking clicks.
    fn top_bar(&self) -> Element<'_, Message> {
        let s = &ewe::theme::tokens().size;
        let mut r = row![
            text(self.title_of_item())
                .size(s.font_md)
                .line_height(px(s.line_md))
                .font(weight(font::Weight::Medium))
                .wrapping(text::Wrapping::None)
        ]
        .spacing(s.space_s)
        .align_y(Alignment::Center);
        if self.video.queue.len() > 1 {
            r = r.push(
                text(format!(
                    "{} of {}",
                    self.video.index + 1,
                    self.video.queue.len()
                ))
                .size(s.font_s)
                .class(style::ink(style::fade(
                    ewe::theme::tokens().color.neutral_0,
                    0.7,
                ))),
            );
        }
        container(r)
            .width(Length::Fill)
            .padding([s.space_s, s.space_md])
            .class(style::top_shade())
            .into()
    }

    /// The bar: the seek row, the transport row and, in the mini window, Mini | Window.
    fn bar(&self) -> Element<'_, Message> {
        let tk = ewe::theme::tokens();
        let s = &tk.size;
        let v = &self.video;
        let p = &self.state.video;
        let narrow = self.narrow_bar();
        let tight = self.tier_below(TIGHT_BELOW);
        let slim = self.tier_below(SLIM_BELOW);
        let tiny = self.tier_below(TINY_BELOW);
        let mini = self.mini;

        let seek = container(
            track::seek(v.time, v.duration, &v.buffered, |t| m(Msg::Scrub(t)))
                .on_release(m(Msg::ScrubEnd)),
        )
        .padding([0.0, s.space_s]);

        let mut r = row![].spacing(s.space_xs).align_y(Alignment::Center);
        if !tiny {
            r = r.push(bar_button(
                "skip-back",
                "Previous (P)",
                false,
                self.can_previous().then_some(m(Msg::Previous)),
            ));
        }
        if !slim {
            r = r.push(bar_button(
                "rewind",
                "Back 10 s (J)",
                false,
                Some(m(Msg::SeekBy(-10.0))),
            ));
        }
        let shape = if v.playing { Shape::Pause } else { Shape::Play };
        let play = button(
            container(glyph(shape, s.icon_md, color(tk.color.on_accent))).center(Length::Fill),
        )
        .width(s.control_xl)
        .height(s.control_xl)
        .padding(0)
        .class(style::play())
        .on_press(m(Msg::Toggle));
        r = r.push(
            container(tooltip(play, tip(if v.playing { "Pause" } else { "Play" })))
                .padding([0.0, s.space_xs]),
        );
        if !slim && !mini {
            r = r.push(bar_button(
                "fast-forward",
                "Forward 10 s (L)",
                false,
                Some(m(Msg::SeekBy(10.0))),
            ));
        }
        if !tiny && !mini {
            r = r.push(bar_button(
                "skip-forward",
                "Next (N)",
                false,
                self.can_next().then_some(m(Msg::Next)),
            ));
        }
        if !narrow {
            let small = |t: String| text(t).size(s.font_s).line_height(px(s.line_s));
            let label = row![
                small(self.time_label()),
                small(" / ".into()).class(style::ink(style::fade(tk.color.neutral_0, 0.5))),
                small(format_clock(v.duration, false)),
            ];
            let time = button(label)
                .padding([0.0, s.space_s])
                .class(style::time())
                .on_press(m(Msg::RemainingTime));
            r = r.push(tooltip(
                time,
                tip("Switch between elapsed and remaining time"),
            ));
        }
        r = r.push(Space::new().width(Length::Fill));
        if !mini {
            let vol = if p.muted { 0.0 } else { p.volume };
            let glyph_name = if p.muted || p.volume == 0.0 {
                "volume-x"
            } else if p.volume < 0.5 {
                "volume-1"
            } else {
                "volume-2"
            };
            let mut volume = row![bar_button(
                glyph_name,
                if p.muted { "Unmute (M)" } else { "Mute (M)" },
                false,
                Some(m(Msg::ToggleMute))
            )]
            .spacing(s.space_xs)
            .align_y(Alignment::Center);
            if !tight {
                volume = volume.push(
                    track::volume(vol, MAX_VOLUME, |x| m(Msg::Volume(x)))
                        .width(s.control_2xl * 2.0),
                );
            }
            if !narrow {
                volume = volume.push(
                    container(text(format!("{} %", (vol * 100.0).round() as i64)).size(s.font_xs))
                        .width(s.control_xl + s.space_xs)
                        .align_x(Horizontal::Right),
                );
            }
            r = r.push(volume);
            if !narrow {
                let chip = button(
                    row![
                        icon("gauge").size(ewe::icon::IconSize::Sm).into_text(),
                        text(format_speed(v.speed)).size(s.font_s)
                    ]
                    .spacing(s.space_xs)
                    .align_y(Alignment::Center)
                    .height(Length::Fill),
                )
                .height(s.control_md)
                .padding([0.0, s.space_s])
                .class(style::chip())
                .on_press(m(Msg::OpenMenu(Menu::Speed)));
                r = r.push(
                    container(tooltip(chip, tip("Speed ([ ])"))).id(menu_anchor(Menu::Speed)),
                );
            }
            r = r.push(
                container(bar_button(
                    "captions",
                    "Subtitles (C)",
                    v.active_sub.is_some(),
                    Some(m(Msg::OpenMenu(Menu::Subs))),
                ))
                .id(menu_anchor(Menu::Subs)),
            );
            if v.audio.len() > 1 && !narrow {
                r = r.push(
                    container(bar_button(
                        "languages",
                        "Audio track",
                        false,
                        Some(m(Msg::OpenMenu(Menu::Audio))),
                    ))
                    .id(menu_anchor(Menu::Audio)),
                );
            }
            if !narrow {
                r = r.push(
                    container(bar_button(
                        "scan",
                        "Fit, zoom, rotate",
                        false,
                        Some(m(Msg::OpenMenu(Menu::View))),
                    ))
                    .id(menu_anchor(Menu::View)),
                );
            }
            r = r.push(bar_button(
                "list-music",
                "Playlist",
                p.panel,
                Some(m(Msg::Panel)),
            ));
            r = r.push(
                container(bar_button(
                    "ellipsis",
                    "More",
                    false,
                    Some(m(Msg::OpenMenu(Menu::More))),
                ))
                .id(menu_anchor(Menu::More)),
            );
            r = r.push(bar_button(
                if self.fullscreen {
                    "minimize"
                } else {
                    "maximize"
                },
                if self.fullscreen {
                    "Leave fullscreen (F)"
                } else {
                    "Fullscreen (F)"
                },
                false,
                Some(Message::Fullscreen(!self.fullscreen)),
            ));
        }
        let mut col = column![seek, r].spacing(s.space_xs);
        if mini {
            col = col.push(
                container(
                    segmented(
                        vec![
                            ewe::widget::Segment::new(true, "Mini"),
                            ewe::widget::Segment::new(false, "Window"),
                        ],
                        true,
                    )
                    .size(ewe::widget::ControlSize::Sm)
                    .on_change(Message::Mini),
                )
                .width(Length::Fill)
                .align_x(Horizontal::Center),
            );
        }
        let top = if mini { s.space_lg } else { s.space_xl };
        let shade = container(col)
            .width(Length::Fill)
            .padding(Padding {
                top,
                right: s.space_s,
                bottom: s.space_s,
                left: s.space_s,
            })
            .class(style::bar_shade());
        mouse_area(shade)
            .on_enter(m(Msg::OverControls(true)))
            .on_exit(m(Msg::OverControls(false)))
            .on_press(Message::Nothing)
            .into()
    }

    /// The cue on screen, lifted above the bar while it shows (`--vp-cue-lift`).
    fn cue_layer(&self) -> Option<Element<'_, Message>> {
        let tk = ewe::theme::tokens();
        let s = &tk.size;
        let pos = self.video.clock.now();
        let showing = cues::at(self.active_cues(), pos);
        if showing.is_empty() {
            return None;
        }
        let (size, line) = match self.state.video.sub_size {
            SubSize::Small => (s.font_lg, s.line_lg),
            SubSize::Normal => (s.font_2xl, s.line_2xl),
            SubSize::Large => (s.font_3xl, s.line_3xl),
            SubSize::Huge => (s.font_4xl, s.line_4xl),
        };
        let mut lines = column![].align_x(Alignment::Center);
        for c in showing {
            let f = Font {
                style: if c.italic {
                    font::Style::Italic
                } else {
                    font::Style::Normal
                },
                ..ewe::font::SANS
            };
            for l in c.text.lines() {
                lines = lines.push(
                    container(
                        text(l.to_string())
                            .size(size)
                            .line_height(px(line))
                            .font(f)
                            .align_x(Horizontal::Center),
                    )
                    .padding([0.0, s.space_xs])
                    .class(style::cue()),
                );
            }
        }
        let bar_up = self.video.visible || !self.video.playing || self.scene.is_some();
        let bar_height = s.control_sm + s.control_xl + s.space_xs + s.space_s;
        let stage_h = self.video.stage.height.max(1) as f32;
        let (align, pad) = match self.state.video.sub_position {
            SubPosition::Bottom => {
                let lift = if bar_up { bar_height + s.space_md } else { 0.0 };
                (
                    Vertical::Bottom,
                    Padding {
                        bottom: s.space_md + lift,
                        ..Padding::ZERO
                    },
                )
            }
            SubPosition::Raised => (
                Vertical::Top,
                Padding {
                    top: stage_h * 0.78 - line,
                    ..Padding::ZERO
                },
            ),
            SubPosition::Top => (
                Vertical::Top,
                Padding {
                    top: stage_h * 0.08,
                    ..Padding::ZERO
                },
            ),
        };
        Some(
            container(lines)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Horizontal::Center)
                .align_y(align)
                .padding(pad)
                .into(),
        )
    }

    /// `.vp-error`: the empty state saying why, and what can be done.
    fn error_page(&self, f: &ewe_player_core::failure::PlayFailure) -> Element<'_, Message> {
        let s = &ewe::theme::tokens().size;
        let glyph_name = match f.kind {
            FailureKind::Page | FailureKind::NeedsYtdlp => "globe",
            _ => "circle-alert",
        };
        let it = self.item();
        let remote = it.is_some_and(|i| i.remote);
        let web = it.is_some_and(|i| ewe_player_core::links::is_web(&i.path));
        let mpv = self.support.is_some_and(|x| x.mpv);
        let can_next = self.can_next();
        let mut actions = row![].spacing(s.space_s);
        let mut first = true;
        for a in &f.actions {
            let (label, glyph_name) = match a {
                FailureAction::OpenWith if !remote => ("Open with another app", "external-link"),
                FailureAction::Browser if web => ("Open in ewe Browser", "globe"),
                FailureAction::Mpv if mpv => ("Open in mpv", "film"),
                FailureAction::Retry => ("Try again", "rotate-cw"),
                _ => continue,
            };
            let mut b = ewe_button(label)
                .icon(glyph_name)
                .on_press(m(Msg::Failure(*a)));
            if first && !can_next {
                b = b.primary();
            }
            first = false;
            actions = actions.push(b);
        }
        if can_next {
            actions = actions.push(
                ewe_button("Next")
                    .icon("skip-forward")
                    .primary()
                    .on_press(m(Msg::Next)),
            );
        }
        let page = column![
            warning_state(glyph_name, f.title.clone(), f.detail.clone()),
            actions
        ]
        .spacing(s.space_md)
        .align_x(Alignment::Center);
        container(page)
            .padding(s.space_lg)
            .center(Length::Fill)
            .class(style::error_page())
            .into()
    }
}

/// `EmptyState warning` (`.empty` with `.empty-icon--warning`, no padding on the error
/// page): the glyph in a `warning-subtle` disc, the title, the words.
fn warning_state<'a>(glyph_name: &'a str, title: String, detail: String) -> Element<'a, Message> {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    let disc = container(
        icon(glyph_name)
            .size(ewe::icon::IconSize::Xl)
            .into_text()
            .class(style::ink(tk.color.warning)),
    )
    .width(s.control_2xl)
    .height(s.control_2xl)
    .center(s.control_2xl)
    .class(ewe::theme::Container::custom(|t: &Theme| {
        container::Style {
            background: Some(ewe::theme::bg(t.tokens().color.warning_subtle)),
            border: ewe::theme::rounded(t.tokens().shape.full),
            ..Default::default()
        }
    }));
    column![
        container(disc).padding(Padding {
            bottom: s.space_xs,
            ..Padding::ZERO
        }),
        text(title)
            .size(s.font_lg)
            .line_height(px(s.line_lg))
            .font(weight(font::Weight::Semibold))
            .align_x(Horizontal::Center),
        container(
            text(detail)
                .size(s.font_md)
                .line_height(px(s.line_md))
                .class(style::ink(tk.color.text_secondary))
                .align_x(Horizontal::Center)
        )
        .max_width(s.panel_md),
    ]
    .spacing(s.space_s)
    .align_x(Alignment::Center)
    .into()
}

/// A button of the bar (`.vp-controls .iconbtn`): `control-md` square, a hint.
fn bar_button<'a>(
    glyph_name: &'a str,
    label: &'a str,
    active: bool,
    on: Option<Message>,
) -> Element<'a, Message> {
    let s = &ewe::theme::tokens().size;
    let b = button(container(icon(glyph_name).into_text()).center(Length::Fill))
        .width(s.control_md)
        .height(s.control_md)
        .padding(0)
        .class(style::bar_button(active))
        .on_press_maybe(on);
    tooltip(b, tip(label)).into()
}

fn center(e: Element<'_, Message>) -> Element<'_, Message> {
    container(e).center(Length::Fill).into()
}

fn white(e: Element<'_, Message>) -> Element<'_, Message> {
    container(e)
        .class(ewe::theme::Container::custom(|t: &Theme| {
            container::Style {
                text_color: Some(color(t.tokens().color.neutral_0)),
                ..Default::default()
            }
        }))
        .into()
}

pub fn px(v: f32) -> ewe::iced::widget::text::LineHeight {
    ewe::iced::widget::text::LineHeight::Absolute(ewe::iced::Pixels(v))
}

pub fn weight(w: font::Weight) -> Font {
    Font {
        weight: w,
        ..ewe::font::SANS
    }
}
