//! The bar's menus, item for item as `VideoPlayer.tsx` built them (`itemsFor`): Speed,
//! Subtitles (+ Preferred language, Subtitle encoding, Size, Position), Audio track (+
//! Preferred language), Fit / zoom / rotate, ⋯ More. Words verbatim; the old `icon:
//! check` is libewe's `checked`, a hint ("Ctrl+O") is key caps, "in the file" a note.

use ewe::widget::{Menu, menu, menu_item};
use ewe_player_core::encodings::{TEXT_ENCODINGS, encoding_short, is_encoding};
use ewe_player_core::languages::{language_base, native_language_name};
use ewe_player_core::media::{SPEEDS, format_speed};

use super::{Menu as Kind, Msg, SubSource, audio_label};
use crate::app::{Message, Player};
use crate::state::{Fit, SubPosition, SubSize};

fn m(msg: Msg) -> Message {
    Message::Video(msg)
}

fn capital(w: &str) -> String {
    let mut c = w.chars();
    c.next()
        .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
        .unwrap_or_default()
}

impl Player {
    /// The narrow bar puts Speed and "Fit, zoom, rotate" into ⋯.
    pub fn narrow_bar(&self) -> bool {
        let w = self.stage_width();
        !self.mini && w > 0.0 && w < super::NARROW_BELOW
    }

    pub fn video_menu(&self, kind: Kind) -> Menu<'_, Message> {
        match kind {
            Kind::Speed => self.speed_menu(),
            Kind::Subs => self.subs_menu(),
            Kind::Encoding => self.encoding_menu(),
            Kind::Audio => self.audio_menu(),
            Kind::View => self.view_menu(),
            Kind::More => self.more_menu(),
        }
    }

    fn speed_menu(&self) -> Menu<'_, Message> {
        menu().items(SPEEDS.iter().map(|&s| {
            menu_item(format_speed(s))
                .checked((s - self.video.speed).abs() < 1e-6)
                .on_press(m(Msg::Speed(s)))
        }))
    }

    /// "Preferred language": automatic (the system's), off (subtitles), the file's
    /// languages by their own names.
    fn language_choices(
        &self,
        current: &str,
        found: Vec<Option<String>>,
        allow_off: bool,
        audio: bool,
    ) -> Menu<'_, Message> {
        let system = &self.system_language;
        let mut codes: Vec<String> = Vec::new();
        for c in found
            .into_iter()
            .chain(std::iter::once(Some(current.to_string())))
        {
            if let Some(b) = language_base(c.as_deref())
                && &b != system
                && !codes.contains(&b)
            {
                codes.push(b);
            }
        }
        let mut named: Vec<(String, String)> = codes
            .into_iter()
            .map(|c| {
                (
                    native_language_name(Some(&c)).unwrap_or_else(|| c.clone()),
                    c,
                )
            })
            .collect();
        named.sort_by_key(|a| a.0.to_lowercase());
        let pick = move |v: String| {
            m(if audio {
                Msg::AudioLanguage(v)
            } else {
                Msg::SubtitleLanguage(v)
            })
        };
        let mut out = menu().item(
            menu_item(format!(
                "{} (system)",
                native_language_name(Some(system)).unwrap_or_else(|| system.clone())
            ))
            .checked(current == "auto")
            .on_press(pick("auto".into())),
        );
        if allow_off {
            out = out.item(
                menu_item("Off")
                    .checked(current == "off")
                    .on_press(pick("off".into())),
            );
        }
        out.items(
            named
                .into_iter()
                .map(move |(name, c)| menu_item(name).checked(current == c).on_press(pick(c))),
        )
    }

    fn subs_menu(&self) -> Menu<'_, Message> {
        let v = &self.video;
        let p = &self.state.video;
        let active_file = self.active_file();
        let mut out = menu().item(
            menu_item("Off")
                .checked(v.active_sub.is_none())
                .on_press(m(Msg::Sub(None))),
        );
        for t in &v.subs {
            let mut item = menu_item(t.label.clone())
                .checked(v.active_sub.as_ref() == Some(&t.id))
                .on_press(m(Msg::Sub(Some(t.id.clone()))));
            if matches!(t.source, SubSource::Embedded(_)) {
                item = item.note("in the file");
            }
            out = out.item(item);
        }
        let found = v.subs.iter().map(|s| s.language.clone()).collect();
        let mut encoding = menu_item("Subtitle encoding").disabled(active_file.is_none());
        if let Some((enc, _)) = &active_file {
            encoding = encoding
                .note(encoding_short(enc))
                .submenu(self.encoding_menu());
        }
        out.divider()
            .item(
                menu_item("Preferred language")
                    .icon("languages")
                    .submenu(self.language_choices(&p.subtitle_language, found, true, false)),
            )
            .item(
                menu_item("Load subtitles…")
                    .icon("folder-open")
                    .on_press(m(Msg::LoadSubtitles)),
            )
            .item(encoding)
            .item(
                menu_item("Size").submenu(
                    menu().items(
                        [
                            SubSize::Small,
                            SubSize::Normal,
                            SubSize::Large,
                            SubSize::Huge,
                        ]
                        .into_iter()
                        .map(|s| {
                            let name = format!("{s:?}");
                            menu_item(capital(&name.to_lowercase()))
                                .checked(p.sub_size == s)
                                .on_press(m(Msg::SubSize(s)))
                        }),
                    ),
                ),
            )
            .item(
                menu_item("Position").submenu(
                    menu().items(
                        [SubPosition::Bottom, SubPosition::Raised, SubPosition::Top]
                            .into_iter()
                            .map(|s| {
                                let name = format!("{s:?}");
                                menu_item(capital(&name.to_lowercase()))
                                    .checked(p.sub_position == s)
                                    .on_press(m(Msg::SubPosition(s)))
                            }),
                    ),
                ),
            )
    }

    /// The subtitle file showing now: its encoding and whether the person chose it.
    pub fn active_file(&self) -> Option<(String, bool)> {
        let v = &self.video;
        v.subs
            .iter()
            .find(|t| v.active_sub.as_ref() == Some(&t.id))
            .and_then(|t| match &t.source {
                SubSource::File {
                    encoding, chosen, ..
                } => Some((encoding.clone(), *chosen)),
                SubSource::Embedded(_) => None,
            })
    }

    fn encoding_menu(&self) -> Menu<'_, Message> {
        let file = self.active_file();
        let chosen = file.as_ref().is_some_and(|f| f.1);
        let mut auto = menu_item("Automatic")
            .checked(!chosen)
            .on_press(m(Msg::SubEncoding(None)));
        if !chosen {
            auto = auto.note(encoding_short(
                file.as_ref().map(|f| f.0.as_str()).unwrap_or("UTF-8"),
            ));
        }
        menu()
            .item(auto)
            .divider()
            .items(TEXT_ENCODINGS.iter().map(move |(name, label)| {
                let on = chosen && file.as_ref().is_some_and(|f| is_encoding(&f.0, name));
                menu_item(*label)
                    .checked(on)
                    .on_press(m(Msg::SubEncoding(Some((*name).to_string()))))
            }))
    }

    fn audio_menu(&self) -> Menu<'_, Message> {
        let v = &self.video;
        let mut out = menu();
        if v.audio.len() < 2 {
            out = out.item(menu_item("Only one audio track").disabled(true));
        } else {
            for (i, t) in v.audio.iter().enumerate() {
                out = out.item(
                    menu_item(audio_label(t, i))
                        .checked(v.active_audio.as_ref() == Some(&t.id))
                        .on_press(m(Msg::Audio(t.id.clone()))),
                );
            }
        }
        let found = v.audio.iter().map(|t| t.language.clone()).collect();
        out.divider().item(
            menu_item("Preferred language")
                .icon("languages")
                .submenu(self.language_choices(
                    &self.state.video.audio_language,
                    found,
                    false,
                    true,
                )),
        )
    }

    fn view_menu(&self) -> Menu<'_, Message> {
        let fit = self.state.video.fit;
        menu()
            .item(
                menu_item("Fit")
                    .checked(fit == Fit::Contain)
                    .on_press(m(Msg::Fit(Fit::Contain))),
            )
            .item(
                menu_item("Fill")
                    .checked(fit == Fit::Cover)
                    .on_press(m(Msg::Fit(Fit::Cover))),
            )
            .item(
                menu_item("Zoom 1.5×")
                    .checked(fit == Fit::Zoom)
                    .on_press(m(Msg::Fit(Fit::Zoom))),
            )
            .divider()
            .item(
                menu_item("Rotate")
                    .icon("rotate-cw")
                    .shortcut(["R"])
                    .on_press(m(Msg::Rotate)),
            )
            .item(
                menu_item(if self.mini {
                    "Leave mini player"
                } else {
                    "Mini player"
                })
                .icon("picture-in-picture-2")
                .on_press(Message::Mini(!self.mini)),
            )
    }

    fn more_menu(&self) -> Menu<'_, Message> {
        let mut out = menu();
        if self.narrow_bar() {
            out = out
                .item(
                    menu_item(format!("Speed · {}", format_speed(self.video.speed)))
                        .icon("gauge")
                        .submenu(self.speed_menu()),
                )
                .item(
                    menu_item("Fit, zoom, rotate")
                        .icon("scan")
                        .submenu(self.view_menu()),
                )
                .divider();
        }
        out.item(
            menu_item("Open files…")
                .icon("folder-open")
                .shortcut(["Ctrl", "O"])
                .on_press(Message::OpenFiles),
        )
        .item(
            menu_item("Open folder…")
                .icon("folder")
                .on_press(Message::OpenFolder),
        )
        .item(
            menu_item("Open URL…")
                .icon("link")
                .shortcut(["Ctrl", "L"])
                .on_press(Message::UrlDialog(true)),
        )
        .divider()
        .item(
            menu_item("Save this frame")
                .icon("camera")
                .shortcut(["S"])
                .on_press(m(Msg::Screenshot)),
        )
        .item(
            menu_item("Audio track")
                .icon("languages")
                .submenu(self.audio_menu()),
        )
    }
}
