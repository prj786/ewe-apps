//! The places panel (`places.tsx`): Places, Cloud, Synced, Bookmarks, Devices,
//! Other — rows with a glyph, a label and a chip ("Set up", "Connect", the
//! Trash's count), the active one lit; the plug button at the bottom. In a
//! compact window it is a drawer over the pane.

use std::path::PathBuf;

use ewe::iced::widget::{button, scrollable};
use ewe::iced::window;
use ewe::prelude::*;
use ewe::tr;
use ewe::widget::{column, container, ellipsis, icon_button, row, space, text};
use ewe_files_core::devices::Device;
use ewe_files_core::places::Place;

use super::Layout;
use crate::app::{Files, Message, PlacesMsg, Tier, Win};
use crate::model::pane::TRASH;
use crate::style;

const GROUPS: [(&str, &str); 6] = [
    ("places", "files-group-places"),
    ("cloud", "files-group-cloud"),
    ("synced", "files-group-synced"),
    ("bookmarks", "files-group-bookmarks"),
    ("devices", "files-group-devices"),
    ("other", "files-group-other"),
];

/// `PLACE_ICON`: a place's icon name as Lucide knows it.
fn place_icon(name: &str) -> &str {
    match name {
        "file" => "file-text",
        "drive" => "hard-drive",
        "video" => "film",
        other => other,
    }
}

fn inside(active: &str, path: &str) -> bool {
    active == path
        || (path == "/" && active.starts_with('/'))
        || active.starts_with(&format!("{path}/"))
}

/// `activeId`: the deepest place that holds the active path (the Trash only
/// when it is open) — unless a device row of its own is deeper.
fn active_place<'a>(places: &'a [Place], extra: &[&Device], active: &str) -> Option<&'a str> {
    let mut best: Option<&Place> = None;
    for p in places {
        let holds = if p.path == TRASH {
            active == TRASH
        } else {
            inside(active, &p.path)
        };
        if holds && best.is_none_or(|b| p.path.len() > b.path.len()) {
            best = Some(p);
        }
    }
    let best = best?;
    let deeper_device = extra.iter().any(|d| {
        d.path
            .as_deref()
            .is_some_and(|p| p.len() > best.path.len() && inside(active, p))
    });
    if deeper_device {
        None
    } else {
        Some(best.id.as_str())
    }
}

pub fn view<'a>(
    files: &'a Files,
    id: window::Id,
    win: &'a Win,
    layout: &Layout,
    drawer: bool,
) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let chips = layout.tier != Tier::Medium;
    let active_path = files
        .panes
        .get(&win.active_pane())
        .map(|p| p.path.to_string_lossy().into_owned())
        .unwrap_or_default();
    // GVFS mounts and /run/media folders already appear as places; devices add the rest
    let extra: Vec<&Device> = files
        .devices
        .iter()
        .filter(|d| {
            d.path
                .as_ref()
                .is_none_or(|dp| !files.places.iter().any(|p| &p.path == dp))
        })
        .collect();
    let active_id = active_place(&files.places, &extra, &active_path);

    let mut col = column![].spacing(s.space_xxs).width(Length::Fill);
    let mut first_group = true;
    for (group, label_id) in GROUPS {
        let rows: Vec<(usize, &Place)> = files
            .places
            .iter()
            .enumerate()
            .filter(|(_, p)| p.group == group)
            .collect();
        let devices_here = group == "devices";
        if rows.is_empty() && !(devices_here && !extra.is_empty()) {
            continue;
        }
        let top = if first_group { s.space_xs } else { s.space_s };
        first_group = false;
        col = col.push(
            container(
                text(tr!(label_id))
                    .size(s.font_xs)
                    .line_height(ewe::iced::widget::text::LineHeight::Absolute(
                        s.line_xs.into(),
                    ))
                    .font(ewe::font::sans(ewe::iced::font::Weight::Semibold))
                    .class(ewe::theme::Text::Muted),
            )
            .padding(Padding {
                top,
                right: s.space_s,
                bottom: s.space_xs,
                left: s.space_s,
            }),
        );
        for (i, place) in rows {
            let active = active_id == Some(place.id.as_str());
            let muted = matches!(place.state, "setup" | "offline");
            let chip = match place.state {
                "setup" => Some((tr!("files-set-up"), false)),
                "offline" if place.mount.is_some() => Some((tr!("files-connect"), true)),
                // the Trash says how much it holds
                _ if place.path == TRASH => files
                    .ops
                    .trash_count
                    .filter(|n| *n > 0)
                    .map(|n| (n.to_string(), false)),
                // apps are installing: "43%", "…", or how many (`.installing`)
                _ if place.id == "applications" => {
                    crate::view::devices::place_chip(files).map(|c| (c, true))
                }
                _ => None,
            };
            let row = place_row(
                place_icon(place.icon),
                &place.label,
                active,
                muted,
                chip.filter(|_| chips),
                Message::Places(id, PlacesMsg::Open(i)),
            );
            // a right press: the place's menu; a drop: into the place (the
            // Trash: move to Trash); a place that is not set up or not
            // connected takes none
            let row = ewe::iced::widget::mouse_area(row)
                .on_right_press(Message::Menu(crate::view::menus::Msg::PlacePress(id, i)));
            let row = if !place.path.is_empty() && !muted {
                crate::view::dnd::target(row, PathBuf::from(&place.path), true)
            } else {
                row.into()
            };
            col = col.push(row);
        }
        if devices_here {
            for d in &extra {
                let active = d.path.as_deref().is_some_and(|p| inside(&active_path, p));
                // the devices area draws its rows: Connect, away, the eject button;
                // a mounted one takes drops
                let row = ewe::iced::widget::mouse_area(crate::view::devices::device_row(
                    d, id, active, chips,
                ))
                .on_right_press(Message::Menu(
                    crate::view::menus::Msg::DevicePress(id, d.id.clone()),
                ));
                let row = match &d.path {
                    Some(p) => crate::view::dnd::target(row, PathBuf::from(p), true),
                    None => row.into(),
                };
                col = col.push(row);
            }
        }
    }

    let foot = container(
        row![
            space().width(Length::Fill),
            icon_button("plug", tr!("files-connect-server"))
                .size(ControlSize::Sm)
                .on_press(Message::Places(id, PlacesMsg::Connect))
        ]
        .align_y(Alignment::Center),
    )
    .padding(Padding {
        top: s.space_s,
        ..Padding::ZERO
    })
    .width(Length::Fill);

    // `.fm-places { overflow-y: auto }` with no visible bar: a bar drawn over
    // the rows would sit on the chips ("Set up", the Trash's count)
    let rows = scrollable(col)
        .direction(ewe::iced::widget::scrollable::Direction::Vertical(
            ewe::iced::widget::scrollable::Scrollbar::new()
                .width(0)
                .scroller_width(0)
                .margin(0),
        ))
        .height(Length::Fill)
        .width(Length::Fill);
    let body = column![rows, foot].height(Length::Fill).width(Length::Fill);
    let width = if drawer {
        Layout::PLACES_WIDE.min(layout.size.width - s.space_xl)
    } else {
        layout.places_width
    };
    let panel = container(body)
        .padding(s.space_s)
        .width(width)
        .height(Length::Fill);
    if drawer {
        panel.class(style::floating()).into()
    } else {
        super::raised(panel).height(Length::Fill).into()
    }
}

fn place_row<'a>(
    icon_name: &'a str,
    label: &'a str,
    active: bool,
    muted: bool,
    chip: Option<(String, bool)>,
    on_press: Message,
) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let glyph_tone = if active {
        ewe::theme::Text::Accent
    } else {
        ewe::theme::Text::Muted
    };
    let mut inner = row![icon(icon_name).size(IconSize::Md).class(glyph_tone)]
        .spacing(s.space_s + s.space_xxs)
        .height(Length::Fill)
        .align_y(Alignment::Center);
    let mut name = ellipsis(label).style(Type::Body).width(Length::Fill);
    if active {
        name = name.font(ewe::font::sans(ewe::iced::font::Weight::Medium));
    }
    inner = inner.push(name);
    if let Some((word, accent)) = chip {
        inner = inner.push(
            container(text(word).size(s.font_xs).line_height(
                ewe::iced::widget::text::LineHeight::Absolute(s.line_xs.into()),
            ))
            .padding(Padding {
                top: 0.0,
                bottom: 0.0,
                left: s.space_xs,
                right: s.space_xs,
            })
            .class(style::chip(accent)),
        );
    }
    button(inner)
        .class(style::place(active, muted))
        .height(s.control_lg)
        .padding(Padding {
            top: 0.0,
            bottom: 0.0,
            left: s.space_s,
            right: s.space_s,
        })
        .width(Length::Fill)
        .on_press(on_press)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(id: &str, path: &str) -> Place {
        Place {
            id: id.into(),
            label: id.into(),
            path: path.into(),
            group: "places",
            icon: "folder",
            state: "ready",
            mount: None,
            sync: None,
        }
    }

    #[test]
    fn the_deepest_place_is_active() {
        let places = vec![
            place("home", "/home/me"),
            place("docs", "/home/me/Documents"),
            place("fs", "/"),
            place("trash", TRASH),
        ];
        assert_eq!(
            active_place(&places, &[], "/home/me/Documents/Taxes"),
            Some("docs")
        );
        assert_eq!(
            active_place(&places, &[], "/home/me/Pictures"),
            Some("home")
        );
        assert_eq!(active_place(&places, &[], "/etc"), Some("fs"));
        assert_eq!(active_place(&places, &[], TRASH), Some("trash"));
    }
}
