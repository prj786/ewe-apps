//! The few looks of ewe Files no design-system card has, as `files.css` wrote
//! them, from tokens only: place rows, tab chips, crumbs, the view switch, column
//! headers, the sunken fields. Each is a `Button::custom` / `Container::custom`
//! closure over the theme's colours and shapes.

use ewe::iced::widget::{button, container};
use ewe::iced::{Border, Shadow};
use ewe::theme::{self, Button, Container, Theme, bg, color, outline, rounded, shadow};

fn plain(fill: Option<ewe::tokens::Rgba>, text: ewe::tokens::Rgba, radius: f32) -> button::Style {
    button::Style {
        background: fill.map(bg),
        text_color: color(text),
        border: rounded(radius),
        shadow: Shadow::default(),
        snap: true,
    }
}

/// `.fm-place`: `text-secondary`, `surface-hover` on hover; active =
/// `surface-selected` + `text-primary` + `shadow-sm`; `setup` / `offline` rows in
/// `text-muted`.
pub fn place(active: bool, muted: bool) -> Button<'static> {
    Button::custom(move |t: &Theme, status| {
        let c = &t.tokens().color;
        let r = t.tokens().shape.secondary;
        if active {
            return button::Style {
                shadow: shadow(t.tokens().shadow.sm),
                ..plain(Some(c.surface_selected), c.text_primary, r)
            };
        }
        match status {
            button::Status::Hovered | button::Status::Pressed => {
                plain(Some(c.surface_hover), c.text_primary, r)
            }
            _ => plain(
                None,
                if muted {
                    c.text_muted
                } else {
                    c.text_secondary
                },
                r,
            ),
        }
    })
}

/// `.tab`: `text-secondary`, a transparent outline, `primary` radius; selected =
/// `surface-selected` + `border-subtle` + `text-primary` + `shadow-sm`.
pub fn tab(selected: bool) -> Button<'static> {
    Button::custom(move |t: &Theme, status| {
        let tk = t.tokens();
        let c = &tk.color;
        let r = tk.shape.primary;
        if selected {
            return button::Style {
                shadow: shadow(tk.shadow.sm),
                border: outline(c.border_subtle, tk.shape.border_1, r),
                ..plain(Some(c.surface_selected), c.text_primary, r)
            };
        }
        match status {
            button::Status::Hovered | button::Status::Pressed => {
                plain(Some(c.surface_hover), c.text_primary, r)
            }
            _ => plain(None, c.text_secondary, r),
        }
    })
}

/// `.tab-close`: `text-muted`, `surface-pressed` on hover, `secondary` radius.
pub fn tab_close() -> Button<'static> {
    Button::custom(|t: &Theme, status| {
        let c = &t.tokens().color;
        let r = t.tokens().shape.secondary;
        match status {
            button::Status::Hovered | button::Status::Pressed => {
                plain(Some(c.surface_pressed), c.text_primary, r)
            }
            _ => plain(None, c.text_muted, r),
        }
    })
}

/// `.fm-crumb`: `text-secondary` (`text-primary` for the last), `surface-hover` on hover.
pub fn crumb(last: bool) -> Button<'static> {
    Button::custom(move |t: &Theme, status| {
        let c = &t.tokens().color;
        let r = t.tokens().shape.secondary;
        match status {
            button::Status::Hovered | button::Status::Pressed => {
                plain(Some(c.surface_hover), c.text_primary, r)
            }
            _ => plain(
                None,
                if last {
                    c.text_primary
                } else {
                    c.text_secondary
                },
                r,
            ),
        }
    })
}

/// `.fm-view`: one of the two view buttons; on = `surface-overlay` +
/// `text-primary` + `shadow-sm`, off = `text-muted`.
pub fn view_switch(on: bool) -> Button<'static> {
    Button::custom(move |t: &Theme, status| {
        let tk = t.tokens();
        let c = &tk.color;
        let r = tk.shape.secondary;
        if on {
            return button::Style {
                shadow: shadow(tk.shadow.sm),
                ..plain(Some(c.surface_overlay), c.text_primary, r)
            };
        }
        match status {
            button::Status::Hovered | button::Status::Pressed => plain(None, c.text_primary, r),
            _ => plain(None, c.text_muted, r),
        }
    })
}

/// `.fm-head .fm-col`: `text-muted`, `text-primary` when it sorts.
pub fn column_header(on: bool) -> Button<'static> {
    Button::custom(move |t: &Theme, _status| {
        let c = &t.tokens().color;
        plain(None, if on { c.text_primary } else { c.text_muted }, 0.0)
    })
}

/// A row or tile that is selected: `accent-subtle` behind it (`.fm-row.selected`,
/// `.fm-tile.selected`).
pub fn selected(radius: f32) -> Container<'static> {
    Container::custom(move |t: &Theme| container::Style {
        background: Some(bg(t.tokens().color.accent_subtle)),
        border: rounded(radius),
        ..container::Style::default()
    })
}

/// `.fm-crumbs` / `.fm-filter` / `.fm-views`: a `surface-sunken` well with the
/// `primary` radius; `focused` draws the `focus-ring` inside (the editing path,
/// the filter with the keyboard), `on` the accent outline (a filter that narrows).
pub fn well(focused: bool, on: bool) -> Container<'static> {
    Container::custom(move |t: &Theme| {
        let tk = t.tokens();
        let c = &tk.color;
        let line = if on {
            Some(c.accent)
        } else if focused {
            Some(c.focus_ring)
        } else {
            None
        };
        container::Style {
            background: Some(bg(c.surface_sunken)),
            border: match line {
                Some(l) => outline(l, tk.shape.border_1, tk.shape.primary),
                None => rounded(tk.shape.primary),
            },
            ..container::Style::default()
        }
    })
}

/// `.fm-place-state`: the "Set up" / "Connect" chip — `surface-sunken`, `slight`
/// radius, `text-muted`; `accent` = `accent-subtle` + `accent-text` (offline).
pub fn chip(accent: bool) -> Container<'static> {
    Container::custom(move |t: &Theme| {
        let tk = t.tokens();
        let c = &tk.color;
        container::Style {
            background: Some(bg(if accent {
                c.accent_subtle
            } else {
                c.surface_sunken
            })),
            text_color: Some(color(if accent { c.accent_text } else { c.text_muted })),
            border: rounded(tk.shape.slight),
            ..container::Style::default()
        }
    })
}

/// A surface with a line on one side (`border-right` of the places column,
/// `border-bottom` of the top bar and the toolbar, `border-top` of the status
/// line): the design system draws every such line as a divider, so this is a
/// plain `surface-raised` / `surface-base` fill and the line is a `divider()`.
pub fn raised() -> Container<'static> {
    Container::custom(|t: &Theme| container::Style {
        background: Some(bg(t.tokens().color.surface_raised)),
        text_color: Some(color(t.tokens().color.text_primary)),
        ..container::Style::default()
    })
}

/// `.fm-places.drawer` / `.fm-preview.overlay`: `surface-overlay`, a
/// `border-subtle` outline, `rounded`, `shadow-float`.
pub fn floating() -> Container<'static> {
    Container::custom(|t: &Theme| {
        let tk = t.tokens();
        let c = &tk.color;
        container::Style {
            background: Some(bg(c.surface_overlay)),
            text_color: Some(color(c.text_primary)),
            border: outline(c.border_subtle, tk.shape.border_1, tk.shape.rounded),
            shadow: shadow(tk.shadow.float),
            ..container::Style::default()
        }
    })
}

/// `.fm-icon.has-thumb`: a `border-subtle` ring around a thumbnail, `primary` radius.
pub fn thumb_frame(radius: f32) -> Container<'static> {
    Container::custom(move |t: &Theme| {
        let tk = t.tokens();
        container::Style {
            border: Border {
                color: color(tk.color.border_subtle),
                width: tk.shape.border_1,
                radius: radius.into(),
            },
            ..container::Style::default()
        }
    })
}

/// `.approw` (the kit's app rows: Open with, Make an app's programs):
/// `text-primary`, `surface-hover` on hover, the chosen one `accent-subtle`;
/// `secondary` radius.
pub fn app_row(selected: bool) -> Button<'static> {
    Button::custom(move |t: &Theme, status| {
        let c = &t.tokens().color;
        let r = t.tokens().shape.secondary;
        if selected {
            return plain(Some(c.accent_subtle), c.text_primary, r);
        }
        match status {
            button::Status::Hovered | button::Status::Pressed => {
                plain(Some(c.surface_hover), c.text_primary, r)
            }
            _ => plain(None, c.text_primary, r),
        }
    })
}

/// `.fm-place-eject`: a small round button in a device row — `text-muted`
/// (`accent-text` in the active row, as every icon there), `surface-pressed` +
/// `text-primary` on hover.
pub fn eject(active: bool) -> Button<'static> {
    Button::custom(move |t: &Theme, status| {
        let c = &t.tokens().color;
        let r = t.tokens().shape.full;
        match status {
            button::Status::Hovered | button::Status::Pressed => {
                plain(Some(c.surface_pressed), c.text_primary, r)
            }
            _ => plain(None, if active { c.accent_text } else { c.text_muted }, r),
        }
    })
}

/// `.install-dialog`: the Install view over a window — the dialog's own surface
/// (`surface-overlay`, a `border-subtle` outline, `rounded`, `shadow-float`).
pub fn install_card() -> Container<'static> {
    Container::custom(|t: &Theme| {
        let tk = t.tokens();
        let c = &tk.color;
        container::Style {
            background: Some(bg(c.surface_overlay)),
            text_color: Some(color(c.text_primary)),
            border: outline(c.border_subtle, tk.shape.border_1, tk.shape.rounded),
            shadow: shadow(tk.shadow.float),
            ..container::Style::default()
        }
    })
}

/// `.install-error`: eep's words on `danger-subtle`, `primary` radius.
pub fn install_error() -> Container<'static> {
    Container::custom(|t: &Theme| {
        let tk = t.tokens();
        container::Style {
            background: Some(bg(tk.color.danger_subtle)),
            text_color: Some(color(tk.color.danger)),
            border: rounded(tk.shape.primary),
            ..container::Style::default()
        }
    })
}

/// The text class of a kind's icon (`.fm-icon.kind-*`): folders and apps in
/// `accent-text`, pictures and video `info`, audio `success`, archives and disk
/// images `warning`, PDFs `danger`, the rest `text-secondary`.
pub fn kind_tone(kind: crate::model::FileKind, executable: bool) -> theme::Text {
    use crate::model::FileKind::*;
    match kind {
        Folder | Package | Executable | App => theme::Text::Accent,
        Image | Video => theme::Text::Tone(Tone::Info),
        Audio => theme::Text::Tone(Tone::Success),
        Archive | Disk => theme::Text::Tone(Tone::Warning),
        Pdf => theme::Text::Tone(Tone::Danger),
        _ if executable => theme::Text::Tone(Tone::Success),
        _ => theme::Text::Secondary,
    }
}

pub use ewe::theme::Tone;

// ---- operations (ops-panel.tsx, the rename field, cut rows) ------------------

/// `.op`: one job in the operations panel — `surface-overlay`, a `border-subtle`
/// outline, `primary` radius.
pub fn op_card() -> Container<'static> {
    Container::custom(|t: &Theme| {
        let tk = t.tokens();
        let c = &tk.color;
        container::Style {
            background: Some(bg(c.surface_overlay)),
            border: outline(c.border_subtle, tk.shape.border_1, tk.shape.primary),
            ..container::Style::default()
        }
    })
}

/// `.progress`: the kit's hairline track — `surface-pressed`, fully rounded.
pub fn bar_track() -> Container<'static> {
    Container::custom(|t: &Theme| {
        let tk = t.tokens();
        container::Style {
            background: Some(bg(tk.color.surface_pressed)),
            border: rounded(tk.shape.full),
            ..container::Style::default()
        }
    })
}

/// `.progress-fill` in its status colour: `accent`, `success`, `warning`
/// (paused, waiting for an answer) or `danger` (failed).
pub fn bar_fill(tone: crate::view::ops::BarTone) -> Container<'static> {
    use crate::view::ops::BarTone;
    Container::custom(move |t: &Theme| {
        let tk = t.tokens();
        let c = &tk.color;
        let fill = match tone {
            BarTone::Accent => c.accent,
            BarTone::Success => c.success,
            BarTone::Warning => c.warning,
            BarTone::Danger => c.danger,
        };
        container::Style {
            background: Some(bg(fill)),
            border: rounded(tk.shape.full),
            ..container::Style::default()
        }
    })
}

/// `.fm-rename`: the inline name field — `surface-overlay`, a `focus-ring`
/// outline, `secondary` radius (the input inside draws no box).
pub fn rename_field() -> Container<'static> {
    Container::custom(|t: &Theme| {
        let tk = t.tokens();
        let c = &tk.color;
        container::Style {
            background: Some(bg(c.surface_overlay)),
            border: outline(c.focus_ring, tk.shape.border_1, tk.shape.secondary),
            ..container::Style::default()
        }
    })
}

/// `.fm-row.cut` / `.fm-tile.cut` (`opacity: 0.5`): a text class at half its alpha.
pub fn faded(class: theme::Text) -> theme::Text {
    let t = ewe::theme::tokens();
    let c = &t.color;
    let rgba = match class {
        theme::Text::Inherit | theme::Text::Primary => c.text_primary,
        theme::Text::Secondary => c.text_secondary,
        theme::Text::Muted => c.text_muted,
        theme::Text::Disabled => c.text_disabled,
        theme::Text::Accent => c.accent_text,
        theme::Text::OnAccent => c.on_accent,
        theme::Text::Tone(tone) => tone.strong(c),
        theme::Text::Role(r) => r,
        theme::Text::OnAccentFaded(a) => c.on_accent.with_alpha(c.on_accent.a * a),
    };
    theme::Text::Role(rgba.with_alpha(rgba.a * CUT_OPACITY))
}

/// `.fm-row.cut { opacity: 0.5 }`.
const CUT_OPACITY: f32 = 0.5;

/// Half a veil of the window's ground over a cut row's thumbnail (an image has
/// no opacity of its own).
pub fn cut_veil() -> Container<'static> {
    Container::custom(|t: &Theme| {
        let c = &t.tokens().color;
        container::Style {
            background: Some(bg(c.surface_base.with_alpha(CUT_OPACITY))),
            ..container::Style::default()
        }
    })
}

/// The kit's `.switch` track (`control-lg` × `line-height-md`): `surface-sunken`
/// with a `border-strong` line (`text-secondary` on hover); on = `accent`
/// (`accent-hover` on hover). Drawn from quads: libewe's switch strokes its
/// off-mark as canvas geometry, which dims a modal card under tiny-skia.
pub fn switch_track(on: bool) -> Button<'static> {
    Button::custom(move |t: &Theme, status| {
        let tk = t.tokens();
        let c = &tk.color;
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let (fill, line) = match (on, hovered) {
            (true, false) => (c.accent, c.accent),
            (true, true) => (c.accent_hover, c.accent_hover),
            (false, false) => (c.surface_sunken, c.border_strong),
            (false, true) => (c.surface_sunken, c.text_secondary),
        };
        button::Style {
            background: Some(bg(fill)),
            text_color: color(if on { c.accent } else { c.surface_sunken }),
            border: outline(line, tk.shape.border_1, tk.shape.full),
            shadow: Shadow::default(),
            snap: true,
        }
    })
}

/// `.switch-thumb`: an `icon-xs` disc, `text-secondary` (on: `on-accent`).
pub fn switch_thumb(on: bool) -> Container<'static> {
    Container::custom(move |t: &Theme| {
        let tk = t.tokens();
        let c = &tk.color;
        container::Style {
            background: Some(bg(if on { c.on_accent } else { c.text_secondary })),
            text_color: Some(color(if on { c.accent } else { c.surface_sunken })),
            border: rounded(tk.shape.full),
            ..container::Style::default()
        }
    })
}

/// `.ops` without its shadow: `surface-overlay`, a `border-subtle` outline,
/// `rounded` (the shadow is [`float_ring`]s around it).
pub fn floating_flat() -> Container<'static> {
    Container::custom(|t: &Theme| {
        let tk = t.tokens();
        let c = &tk.color;
        container::Style {
            background: Some(bg(c.surface_overlay)),
            text_color: Some(color(c.text_primary)),
            border: outline(c.border_subtle, tk.shape.border_1, tk.shape.rounded),
            ..container::Style::default()
        }
    })
}

/// How much of `shadow-float`'s alpha each ring carries, inner first: the
/// blur's fall-off (`1 - smoothstep(-blur, blur, d)`) sampled at a sixth, a
/// half and five sixths of the blur, as nested layers.
const RING_SHARE: [f32; 3] = [0.21, 0.124, 0.035];

/// One ring (0 = inner) of `shadow-float` around a card that is redrawn in
/// parts. iced's tiny-skia draws a quad's shadow without the clip of a partial
/// redraw, so a card whose content changes (the operations panel ~8 times a
/// second) got its own shadow painted over it again and again and dimmed;
/// plain quads keep to the clip. Back to `shadow` once iced_tiny_skia clips it.
pub fn float_ring(ring: usize) -> Container<'static> {
    Container::custom(move |t: &Theme| {
        let tk = t.tokens();
        let Some(sh) = tk.shadow.float else {
            return container::Style::default();
        };
        let step = sh.blur / RING_SHARE.len() as f32;
        container::Style {
            background: Some(bg(sh.color.with_alpha(sh.color.a * RING_SHARE[ring]))),
            border: rounded(tk.shape.rounded + step * (ring as f32 + 1.0)),
            ..container::Style::default()
        }
    })
}

/// The rings' padding: `blur / 3` a side, `y` shifting them down.
pub fn float_ring_padding() -> ewe::iced::Padding {
    let t = ewe::theme::tokens();
    match t.shadow.float {
        Some(sh) => {
            let step = sh.blur / RING_SHARE.len() as f32;
            let dy = sh.y / RING_SHARE.len() as f32;
            ewe::iced::Padding {
                top: (step - dy).max(0.0),
                bottom: step + dy,
                left: step,
                right: step,
            }
        }
        None => ewe::iced::Padding::ZERO,
    }
}

/// `.approw--more` ("Other apps…" in Open with): an app row's shape,
/// `text-secondary`, `surface-hover` under the pointer.
pub fn app_row_more() -> Button<'static> {
    Button::custom(move |t: &Theme, status| {
        let tk = t.tokens();
        let c = &tk.color;
        let r = tk.shape.secondary;
        match status {
            button::Status::Hovered | button::Status::Pressed => {
                plain(Some(c.surface_hover), c.text_secondary, r)
            }
            _ => plain(None, c.text_secondary, r),
        }
    })
}

/// The kit's `.seg` well, stretched to a dialog body's width (its choices stay
/// at the start): `surface-sunken`, a 1px `border-subtle`, the `primary` radius.
pub fn segmented_well() -> Container<'static> {
    Container::custom(move |t: &Theme| {
        let tk = t.tokens();
        container::Style {
            background: Some(bg(tk.color.surface_sunken)),
            border: theme::outline(tk.color.border_subtle, tk.shape.border_1, tk.shape.primary),
            ..container::Style::default()
        }
    })
}

// ---- look (phase 2d): quick look, its documents, the search strip ----------

/// `.mv`: the quick look over the window — `black` at 94 %, `neutral-50` text.
pub fn viewer_backdrop() -> Container<'static> {
    Container::custom(|t: &Theme| {
        let c = &t.tokens().color;
        container::Style {
            background: Some(bg(c.black.with_alpha(0.94))),
            text_color: Some(color(c.neutral_50)),
            ..container::Style::default()
        }
    })
}

/// `.mv .iconbtn`: `neutral-300`; hover `neutral-0` at 12 % behind `neutral-0`.
pub fn viewer_button() -> Button<'static> {
    Button::custom(|t: &Theme, status| {
        let tk = t.tokens();
        let c = &tk.color;
        match status {
            button::Status::Hovered | button::Status::Pressed => plain(
                Some(c.neutral_0.with_alpha(0.12)),
                c.neutral_0,
                tk.shape.secondary,
            ),
            _ => plain(None, c.neutral_300, tk.shape.secondary),
        }
    })
}

/// `.mv-nav`: a round `control-2xl` button, `neutral-0` at 10 % (22 % on hover),
/// `neutral-50` chevron.
pub fn viewer_nav() -> Button<'static> {
    Button::custom(|t: &Theme, status| {
        let tk = t.tokens();
        let c = &tk.color;
        let a = match status {
            button::Status::Hovered | button::Status::Pressed => 0.22,
            _ => 0.10,
        };
        plain(Some(c.neutral_0.with_alpha(a)), c.neutral_50, tk.shape.full)
    })
}

/// `.mv-image`: `secondary` corners and `0 space-s space-lg` of `black` at 60 %.
pub fn picture_frame() -> Container<'static> {
    Container::custom(|t: &Theme| {
        let tk = t.tokens();
        container::Style {
            border: rounded(tk.shape.secondary),
            shadow: Shadow {
                color: color(tk.color.black.with_alpha(0.6)),
                offset: ewe::iced::Vector::new(0.0, tk.size.space_s),
                blur_radius: tk.size.space_lg,
            },
            ..container::Style::default()
        }
    })
}

/// `.mv-video`: `black` behind the picture, `secondary` corners.
pub fn video_frame() -> Container<'static> {
    Container::custom(|t: &Theme| {
        let tk = t.tokens();
        container::Style {
            background: Some(bg(tk.color.black)),
            border: rounded(tk.shape.secondary),
            ..container::Style::default()
        }
    })
}

/// The media controls' bar, `primary` corners, `neutral-50` text: over a
/// video `black` at 55 %; under an audio file's name (on the quick look's black)
/// `neutral-0` at 16 %, the grey bar WebKit's audio controls were.
pub fn media_bar(over_video: bool) -> Container<'static> {
    Container::custom(move |t: &Theme| {
        let tk = t.tokens();
        let fill = if over_video {
            tk.color.black.with_alpha(0.55)
        } else {
            tk.color.neutral_0.with_alpha(0.16)
        };
        container::Style {
            background: Some(bg(fill)),
            text_color: Some(color(tk.color.neutral_50)),
            border: rounded(tk.shape.primary),
            ..container::Style::default()
        }
    })
}

/// `.mv-audio-art`: `accent` 18 % into `black`, `rounded`, an `accent` glyph.
pub fn audio_art() -> Container<'static> {
    Container::custom(|t: &Theme| {
        let tk = t.tokens();
        let c = &tk.color;
        container::Style {
            background: Some(bg(c.black.mix(c.accent, 0.18))),
            text_color: Some(color(c.accent)),
            border: rounded(tk.shape.rounded),
            ..container::Style::default()
        }
    })
}

/// `.tv`: the text or Markdown sheet — `surface-raised`, a `border-subtle`
/// line, `rounded`, `text-primary`. (Its `shadow-float` fell on the 94 % black
/// of the quick look and never showed; under tiny-skia a shadow is drawn
/// without the damage clip and darkened the sheet when its text landed — see
/// [`floating_flat`] — so it is left out.)
pub fn sheet() -> Container<'static> {
    Container::custom(|t: &Theme| {
        let tk = t.tokens();
        let c = &tk.color;
        container::Style {
            background: Some(bg(c.surface_raised)),
            text_color: Some(color(c.text_primary)),
            border: outline(c.border_subtle, tk.shape.border_1, tk.shape.rounded),
            ..container::Style::default()
        }
    })
}

/// `.pdf`: the pages' well — `neutral-900`, `rounded`.
pub fn pdf_well() -> Container<'static> {
    Container::custom(|t: &Theme| {
        let tk = t.tokens();
        container::Style {
            background: Some(bg(tk.color.neutral_900)),
            border: rounded(tk.shape.rounded),
            ..container::Style::default()
        }
    })
}

/// `.pdf-page` / `.fm-preview-img.paper`: white paper with `shadow-float`.
pub fn paper() -> Container<'static> {
    Container::custom(|t: &Theme| {
        let tk = t.tokens();
        container::Style {
            background: Some(bg(tk.color.neutral_0)),
            shadow: shadow(tk.shadow.float),
            ..container::Style::default()
        }
    })
}

/// `.tv-note`: a `border-subtle` line above muted words.
pub fn sheet_note() -> Container<'static> {
    Container::custom(|t: &Theme| {
        let tk = t.tokens();
        container::Style {
            text_color: Some(color(tk.color.text_muted)),
            ..container::Style::default()
        }
    })
}

/// `.fm-searchbar`: the strip over search results — `accent-subtle` behind
/// `accent-text`.
pub fn search_strip() -> Container<'static> {
    Container::custom(|t: &Theme| {
        let c = &t.tokens().color;
        container::Style {
            background: Some(bg(c.accent_subtle)),
            text_color: Some(color(c.accent_text)),
            ..container::Style::default()
        }
    })
}

/// `.btn--ghost` inside the search strip: the strip's `accent-text`, a
/// `surface-hover` fill on hover.
pub fn strip_button() -> Button<'static> {
    Button::custom(|t: &Theme, status| {
        let tk = t.tokens();
        let c = &tk.color;
        match status {
            button::Status::Hovered | button::Status::Pressed => {
                plain(Some(c.surface_hover), c.text_primary, tk.shape.secondary)
            }
            _ => plain(None, c.text_primary, tk.shape.secondary),
        }
    })
}
