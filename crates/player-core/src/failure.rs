//! The sentence shown when a file or a link does not play, honest about why —
//! `@ewe/shared` `player.ts` (`codecWords`, `decodeFailureMessage`), ported word for word.

use crate::links::ResolvedLink;
use crate::probe::ProbedStream;
use crate::support::MediaSupport;

/// ffprobe / GStreamer codec ids → plain words, and whether gst-libav decodes it.
pub fn codec_words(codec: &str) -> (String, bool) {
    let c = codec.to_lowercase();
    if c.starts_with("pcm_") {
        return ("uncompressed PCM audio".into(), false);
    }
    if c.starts_with("adpcm_") {
        return ("ADPCM audio".into(), true);
    }
    let hit = match c.as_str() {
        "h264" | "avc" => ("H.264 video", false),
        "hevc" | "h265" => ("HEVC (H.265) video", false),
        "vp8" => ("VP8 video", false),
        "vp9" => ("VP9 video", false),
        "av1" => ("AV1 video", false),
        "theora" => ("Theora video", false),
        "mpeg2video" => ("MPEG-2 video", false),
        "mpeg1video" => ("MPEG-1 video", true),
        "mpeg4" => ("MPEG-4 Part 2 video (DivX / Xvid)", true),
        "msmpeg4v1" | "msmpeg4v2" => ("Microsoft MPEG-4 video", true),
        "msmpeg4v3" => ("Microsoft MPEG-4 (DivX 3) video", true),
        "wmv1" | "wmv2" => ("Windows Media video", true),
        "wmv3" => ("Windows Media video 9", true),
        "vc1" => ("VC-1 video", true),
        "mjpeg" => ("Motion JPEG video", false),
        "prores" => ("Apple ProRes video", true),
        "dnxhd" => ("Avid DNxHD video", true),
        "h263" => ("H.263 video", true),
        "flv1" => ("Flash video", true),
        "rv40" => ("RealVideo", true),
        "aac" => ("AAC audio", false),
        "mp3" => ("MP3 audio", false),
        "mp2" => ("MPEG audio layer 2", true),
        "opus" => ("Opus audio", false),
        "vorbis" => ("Vorbis audio", false),
        "flac" => ("FLAC audio", false),
        "alac" => ("Apple Lossless audio", true),
        "ac3" => ("Dolby Digital (AC-3) audio", true),
        "eac3" => ("Dolby Digital Plus (E-AC-3) audio", true),
        "truehd" => ("Dolby TrueHD audio", true),
        "dts" => ("DTS audio", true),
        "wmav1" | "wmav2" => ("Windows Media audio", true),
        "wmapro" => ("Windows Media audio Pro", true),
        "wmalossless" => ("Windows Media audio Lossless", true),
        "cook" => ("RealAudio", true),
        "amr_nb" => ("AMR audio", true),
        "ape" => ("Monkey’s Audio", true),
        "tta" => ("TTA audio", true),
        "wavpack" => ("WavPack audio", false),
        _ => return (format!("{codec} (unknown codec)"), true),
    };
    (hit.0.to_string(), hit.1)
}

/// What the error page can offer (it drops what this machine cannot do, like mpv).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureAction {
    OpenWith,
    Browser,
    Mpv,
    Retry,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureKind {
    /// a web page with no video on it
    Page,
    /// a web page, and yt-dlp is missing
    NeedsYtdlp,
    /// the site locks the video
    Drm,
    /// yt-dlp could not get the video (login, region, private…)
    Link,
    /// the site sends it in a form the player cannot stream
    Unplayable,
    /// gst-libav is missing and the codec needs it
    Libav,
    /// the decoder is there and refused
    Codec,
    /// the connection or the read broke
    Network,
    /// nothing recognises it
    Unknown,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlayFailure {
    pub title: String,
    pub detail: String,
    pub kind: FailureKind,
    pub actions: Vec<FailureAction>,
}

/// What is known when something did not play.
#[derive(Debug, Clone, Default)]
pub struct FailureFacts<'a> {
    /// the file name, or the video's title
    pub name: String,
    pub remote: bool,
    /// ffprobe's streams; `None` when there was no probe (or it could not run)
    pub streams: Option<&'a [ProbedStream]>,
    /// HTMLMediaElement's codes, which the GStreamer errors map onto: 1 aborted, 2
    /// network (a read that broke), 3 decode, 4 not supported
    pub media_error_code: Option<u8>,
    /// `None` while unknown: nothing is then blamed on a missing package
    pub support: Option<MediaSupport>,
    /// for links: what the core found behind it
    pub link: Option<&'a ResolvedLink>,
}

pub const LIBAV_ADVICE: &str = "Install it with Komble or `sudo pacman -S gst-libav`.";
pub const YTDLP_ADVICE: &str = "Install it with Komble or `sudo pacman -S yt-dlp`.";

fn link_failure(facts: &FailureFacts<'_>, link: &ResolvedLink) -> PlayFailure {
    let site = link.site.clone().unwrap_or_else(|| "The site".to_string());
    let f = |title: String, detail: String, kind, actions: &[FailureAction]| PlayFailure {
        title,
        detail,
        kind,
        actions: actions.to_vec(),
    };
    use FailureAction::*;
    match link.problem.as_deref() {
        Some("no-ytdlp") => f(
            "This is a web page, not a video file".into(),
            format!(
                "ewe Player gets the video out of a page with yt-dlp, which is not installed. {YTDLP_ADVICE}"
            ),
            FailureKind::NeedsYtdlp,
            &[Browser],
        ),
        Some("drm") => f(
            "This video is locked".into(),
            format!("{site} protects it with DRM, so it plays only on the site itself."),
            FailureKind::Drm,
            &[Browser],
        ),
        Some("unplayable") => f(
            format!("Cannot play {}", facts.name),
            format!("{site} sends this video in a form ewe Player cannot stream."),
            FailureKind::Unplayable,
            &[Mpv, Browser],
        ),
        Some("error") => f(
            "Could not get the video".into(),
            link.message
                .clone()
                .unwrap_or_else(|| "yt-dlp could not read the page.".into()),
            FailureKind::Link,
            &[Retry, Browser],
        ),
        _ => f(
            "This is a web page, not a video file".into(),
            "ewe Player found no video on it that it can play.".into(),
            FailureKind::Page,
            &[Browser],
        ),
    }
}

/// The sentence shown when a file or a link does not play.
pub fn decode_failure_message(facts: &FailureFacts<'_>) -> PlayFailure {
    use FailureAction::*;
    if facts.remote
        && let Some(link) = facts.link
        && (link.kind == "page" || link.kind == "failed")
    {
        return link_failure(facts, link);
    }
    let title = format!("Cannot play {}", facts.name);
    let elsewhere: Vec<FailureAction> = if facts.remote {
        vec![Mpv, Browser]
    } else {
        vec![OpenWith]
    };
    let libav_missing = facts.support.is_some_and(|s| !s.libav);
    let what = if facts.remote { "stream" } else { "file" };
    let media: Vec<&ProbedStream> = facts
        .streams
        .unwrap_or(&[])
        .iter()
        .filter(|s| s.kind == "video" || s.kind == "audio")
        .collect();
    if !media.is_empty() {
        let words: Vec<(String, bool)> = media.iter().map(|s| codec_words(&s.codec)).collect();
        let mut list: Vec<String> = Vec::new();
        for (label, _) in &words {
            if !list.contains(label) {
                list.push(label.clone());
            }
        }
        let joined = match list.as_slice() {
            [] => String::new(),
            [one] => one.clone(),
            [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
        };
        if libav_missing && words.iter().any(|w| w.1) {
            return PlayFailure {
                title,
                detail: format!(
                    "It uses {joined}. Decoding it needs gst-libav (FFmpeg codecs for GStreamer), which is not installed. {LIBAV_ADVICE}"
                ),
                kind: FailureKind::Libav,
                actions: elsewhere,
            };
        }
        return PlayFailure {
            title,
            detail: format!(
                "It uses {joined}. The decoder for it on this machine refused the {what}."
            ),
            kind: FailureKind::Codec,
            actions: elsewhere,
        };
    }
    if facts.media_error_code == Some(2) {
        return if facts.remote {
            PlayFailure {
                title,
                detail: "The connection broke while it was loading.".into(),
                kind: FailureKind::Network,
                actions: vec![Retry, Browser],
            }
        } else {
            PlayFailure {
                title,
                detail: "The file could not be read to the end.".into(),
                kind: FailureKind::Network,
                actions: vec![OpenWith],
            }
        };
    }
    if libav_missing {
        return PlayFailure {
            title,
            detail: format!(
                "GStreamer on this machine does not know its format, and gst-libav (FFmpeg codecs for GStreamer), which reads most formats, is not installed. {LIBAV_ADVICE}"
            ),
            kind: FailureKind::Libav,
            actions: elsewhere,
        };
    }
    if facts.remote {
        return PlayFailure {
            title,
            detail: "The address did not answer with a video or sound ewe Player can play.".into(),
            kind: FailureKind::Unknown,
            actions: elsewhere,
        };
    }
    PlayFailure {
        title,
        detail: if facts.streams.is_none() {
            "GStreamer on this machine could not open it.".into()
        } else {
            "Neither GStreamer nor FFmpeg on this machine recognise its format: it may be damaged, or not a video at all."
                .into()
        },
        kind: FailureKind::Unknown,
        actions: elsewhere,
    }
}

/// The "No picture" notice: sound plays, the video codec has no decoder.
pub fn no_picture_message(codec: &str, libav: bool) -> String {
    let (label, needs_libav) = codec_words(codec);
    format!(
        "No picture: the video is {label}{}. Playing the sound only.",
        if needs_libav && !libav {
            ", which needs gst-libav (not installed)"
        } else {
            " and its decoder refused it"
        }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stream(kind: &str, codec: &str) -> ProbedStream {
        ProbedStream {
            kind: kind.into(),
            codec: codec.into(),
            language: None,
            title: None,
        }
    }

    #[test]
    fn codecs_in_words() {
        assert_eq!(codec_words("wmv2"), ("Windows Media video".into(), true));
        assert_eq!(
            codec_words("pcm_s16le"),
            ("uncompressed PCM audio".into(), false)
        );
        assert_eq!(codec_words("zork"), ("zork (unknown codec)".into(), true));
    }

    #[test]
    fn failures_say_why() {
        let streams = [stream("video", "wmv2"), stream("audio", "wmav2")];
        let no_libav = MediaSupport {
            libav: false,
            ytdlp: false,
            mpv: false,
        };
        let f = decode_failure_message(&FailureFacts {
            name: "old.wmv".into(),
            streams: Some(&streams),
            support: Some(no_libav),
            ..Default::default()
        });
        assert_eq!(f.kind, FailureKind::Libav);
        assert_eq!(f.title, "Cannot play old.wmv");
        assert!(f.detail.starts_with(
            "It uses Windows Media video and Windows Media audio. Decoding it needs gst-libav"
        ));
        assert_eq!(f.actions, vec![FailureAction::OpenWith]);
        let refused = decode_failure_message(&FailureFacts {
            name: "x.mp4".into(),
            streams: Some(&[stream("video", "h264")]),
            support: Some(MediaSupport {
                libav: true,
                ytdlp: true,
                mpv: true,
            }),
            ..Default::default()
        });
        assert_eq!(
            refused.detail,
            "It uses H.264 video. The decoder for it on this machine refused the file."
        );
        let broken = decode_failure_message(&FailureFacts {
            name: "b.mp4".into(),
            streams: Some(&[]),
            ..Default::default()
        });
        assert_eq!(broken.kind, FailureKind::Unknown);
        assert!(broken.detail.starts_with("Neither GStreamer nor FFmpeg"));
        let link = ResolvedLink {
            kind: "page".into(),
            problem: Some("drm".into()),
            site: Some("vimeo.com".into()),
            ..Default::default()
        };
        let locked = decode_failure_message(&FailureFacts {
            name: "v".into(),
            remote: true,
            link: Some(&link),
            ..Default::default()
        });
        assert_eq!(locked.title, "This video is locked");
        assert_eq!(
            locked.detail,
            "vimeo.com protects it with DRM, so it plays only on the site itself."
        );
        let net = decode_failure_message(&FailureFacts {
            name: "s".into(),
            remote: true,
            media_error_code: Some(2),
            ..Default::default()
        });
        assert_eq!(
            (net.kind, net.actions),
            (
                FailureKind::Network,
                vec![FailureAction::Retry, FailureAction::Browser]
            )
        );
        assert_eq!(
            no_picture_message("mpeg4", false),
            "No picture: the video is MPEG-4 Part 2 video (DivX / Xvid), which needs gst-libav (not installed). Playing the sound only."
        );
    }
}
