//! ewe Viewer on libewe (`ewe-viewer-next` until the switch). `--version` prints
//! JSON; the launch flags and the `--shot=` scenes: docs/VIEWER-LIBEWE.md.

fn main() -> ewe::iced::Result {
    ewe_app_core::trace::mark("main");
    // The software renderer unless the environment chose one (ewe Files measured
    // it: docs/FILES-LIBEWE.md "Renderer"); `ICED_BACKEND=wgpu` turns the GPU on.
    if std::env::var_os("ICED_BACKEND").is_none() {
        // SAFETY: the first thing main does, before any thread exists.
        unsafe { std::env::set_var("ICED_BACKEND", "tiny-skia") };
    }
    ewe::app::run::<ewe_viewer_next::Viewer>()
}
