//! ewe Files on libewe. `ewe-files-next --version` prints JSON; see
//! `docs/FILES-LIBEWE.md` for the launch flags and the `--shot=` scenes.

fn main() -> ewe::iced::Result {
    ewe_app_core::trace::mark("main");
    // The software renderer unless the environment chose one. Measured in headless
    // cage on the dev box (docs/FILES-LIBEWE.md, "Renderer"): wgpu over Vulkan
    // costs ~250 ms of start-up and ~150 MB of PSS for a window of text and
    // glyphs that tiny-skia draws the same; `ICED_BACKEND=wgpu` turns it back on.
    if std::env::var_os("ICED_BACKEND").is_none() {
        // SAFETY: the first thing main does, before any thread exists.
        unsafe { std::env::set_var("ICED_BACKEND", "tiny-skia") };
    }
    ewe_files::i18n();
    ewe::app::run::<ewe_files::Files>()
}
