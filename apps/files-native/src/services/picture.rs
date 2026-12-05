//! Pictures for quick look and the preview pane, decoded on a worker at the size
//! they are shown (`max` on the long side, device pixels) with the EXIF
//! orientation applied. Phone pictures (HEIC/HEIF) go through the core's
//! viewable JPEG copy (`picture::converted`, `heif-dec`), AVIF and JPEG XL
//! through the core's converter; SVG is drawn by iced's `svg` from the file.
//! [`Pictures`] keeps the last few, so ← → back and forth does not decode again.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use ewe::iced::Task;
use ewe::widget::Handle;
use ewe_app_core::{picture, thumbs};

/// A decoded picture.
#[derive(Debug, Clone)]
pub enum Picture {
    /// Pixels at (at most) the size asked for; `natural` is the file's own size.
    Raster {
        handle: Handle,
        width: u32,
        height: u32,
        natural: (u32, u32),
    },
    /// A vector picture, drawn from the file.
    Svg(PathBuf),
}

impl Picture {
    /// Drawn smaller than the file is (a click shows it at 100 %).
    pub fn is_reduced(&self) -> bool {
        match self {
            Picture::Raster { width, natural, .. } => *width < natural.0,
            Picture::Svg(_) => false,
        }
    }
}

/// What a decode answers.
#[derive(Debug, Clone)]
pub struct Decoded {
    pub path: PathBuf,
    /// `None` = full size.
    pub max: Option<u32>,
    pub result: Result<Picture, String>,
}

fn is_svg(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("svg"))
}

/// Decode `path`, at most `max` pixels on its long side (`None`: full size).
pub fn decode(path: &Path, max: Option<u32>) -> Result<Picture, String> {
    use image::{DynamicImage, ImageDecoder, ImageReader};
    if is_svg(path) {
        return if path.is_file() {
            Ok(Picture::Svg(path.to_path_buf()))
        } else {
            Err("not found".into())
        };
    }
    let root = picture::root_beside(&thumbs::Thumbs::default_root());
    let mut img: DynamicImage = if picture::needs_conversion(path) {
        // HEIC/HEIF: the viewable JPEG (upright already: heif-dec applies the rotation)
        let jpg = picture::converted(&root, path).ok_or("cannot convert")?;
        image::open(&jpg).map_err(|e| e.to_string())?
    } else if picture::thumb_needs_conversion(path) {
        // AVIF, JPEG XL: through the core's converter (heif-dec, djxl)
        picture::decode_for_thumbnail(&root, path).ok_or("cannot convert")?
    } else {
        let reader = ImageReader::open(path)
            .map_err(|e| e.to_string())?
            .with_guessed_format()
            .map_err(|e| e.to_string())?;
        let mut decoder = reader.into_decoder().map_err(|e| e.to_string())?;
        let orientation = decoder
            .orientation()
            .unwrap_or(image::metadata::Orientation::NoTransforms);
        let mut img = DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
        img.apply_orientation(orientation);
        img
    };
    let natural = (img.width(), img.height());
    if let Some(max) = max
        && (img.width() > max || img.height() > max)
    {
        // far bigger than shown (a phone photo): the fast box average, which
        // looks the same at a quarter of the size and costs a fraction of a
        // filtered resize; near the size shown: bilinear (Triangle)
        img = if img.width().max(img.height()) > 2 * max {
            img.thumbnail(max, max)
        } else {
            img.resize(max, max, image::imageops::FilterType::Triangle)
        };
    }
    let rgba = img.into_rgba8();
    let (width, height) = rgba.dimensions();
    Ok(Picture::Raster {
        handle: Handle::from_rgba(width, height, rgba.into_raw()),
        width,
        height,
        natural,
    })
}

/// Decode on a worker.
pub fn load(path: PathBuf, max: Option<u32>) -> Task<Decoded> {
    ewe::desktop::blocking(move || {
        let result = decode(&path, max);
        Decoded { path, max, result }
    })
}

/// The last few pictures decoded, by path and size.
#[derive(Debug, Default)]
pub struct Pictures {
    kept: VecDeque<Decoded>,
    pending: Vec<(PathBuf, Option<u32>)>,
}

impl Pictures {
    /// Pictures kept (the one shown, its neighbours, the full-size one).
    pub const KEEP: usize = 4;

    /// The picture, when it is here.
    pub fn get(&self, path: &Path, max: Option<u32>) -> Option<&Result<Picture, String>> {
        self.kept
            .iter()
            .find(|d| d.path == path && d.max == max)
            .map(|d| &d.result)
    }

    /// Start decoding unless it is here or on its way.
    pub fn want(&mut self, path: &Path, max: Option<u32>) -> Task<Decoded> {
        let key = (path.to_path_buf(), max);
        if self.get(path, max).is_some() || self.pending.contains(&key) {
            return Task::none();
        }
        self.pending.push(key);
        load(path.to_path_buf(), max)
    }

    /// Keep `d`; at most one full-size decode (`max: None`) is ever kept — a
    /// 100 % view of a 48-megapixel photo is 190 MB of pixels, and the one
    /// shown is the only one that can be looked at.
    pub fn update(&mut self, d: Decoded) {
        self.pending.retain(|(p, m)| !(*p == d.path && *m == d.max));
        self.kept.retain(|k| {
            !(k.path == d.path && k.max == d.max) && !(d.max.is_none() && k.max.is_none())
        });
        self.kept.push_front(d);
        self.kept.truncate(Self::KEEP);
    }

    /// Let everything go (quick look closed).
    pub fn clear(&mut self) {
        self.kept.clear();
        self.pending.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(path: &Path, w: u32, h: u32) {
        let img = image::RgbaImage::from_pixel(w, h, image::Rgba([200, 100, 50, 255]));
        img.save(path).unwrap();
    }

    #[test]
    fn a_big_picture_is_decoded_at_the_size_asked_for() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("big.png");
        png(&p, 800, 400);
        let pic = decode(&p, Some(200)).unwrap();
        match &pic {
            Picture::Raster {
                width,
                height,
                natural,
                ..
            } => {
                assert_eq!((*width, *height), (200, 100));
                assert_eq!(*natural, (800, 400));
            }
            Picture::Svg(_) => panic!("raster"),
        }
        assert!(pic.is_reduced());
        let small = decode(&p, Some(2000)).unwrap();
        assert!(!small.is_reduced());
        assert!(decode(&dir.path().join("none.png"), None).is_err());
    }

    #[test]
    fn at_most_one_full_size_decode_is_kept() {
        let mut pics = Pictures::default();
        let full = |i: u32| Decoded {
            path: PathBuf::from(format!("/p/{i}.png")),
            max: None,
            result: Err("x".into()),
        };
        pics.update(full(1));
        pics.update(Decoded {
            path: PathBuf::from("/p/1.png"),
            max: Some(10),
            result: Err("x".into()),
        });
        pics.update(full(2));
        assert!(pics.get(Path::new("/p/2.png"), None).is_some());
        assert!(
            pics.get(Path::new("/p/1.png"), None).is_none(),
            "the earlier full-size decode went"
        );
        assert!(
            pics.get(Path::new("/p/1.png"), Some(10)).is_some(),
            "the fitted one stays"
        );
    }

    #[test]
    fn the_cache_keeps_a_few() {
        let mut pics = Pictures::default();
        for i in 0..6 {
            pics.update(Decoded {
                path: PathBuf::from(format!("/p/{i}.png")),
                max: Some(10),
                result: Err("x".into()),
            });
        }
        assert!(pics.get(Path::new("/p/5.png"), Some(10)).is_some());
        assert!(pics.get(Path::new("/p/0.png"), Some(10)).is_none());
    }
}
