//! ewe Player on libewe. `ewe-player-next --version` prints JSON; the launch flags and
//! the `--scene=` states are in `docs/PLAYER-LIBEWE.md` and `scripts/player-scenes.md`.

fn main() -> ewe::iced::Result {
    ewe_app_core::trace::mark("main");
    // The software renderer unless the environment chose one (ewe Files' measurements:
    // tiny-skia starts 2.5× faster and uses a third of the memory). The video never goes
    // through it: waylandsink hands the frames to the compositor.
    if std::env::var_os("ICED_BACKEND").is_none() {
        // SAFETY: the first thing main does, before any thread exists.
        unsafe { std::env::set_var("ICED_BACKEND", "tiny-skia") };
    }
    ewe_player_native::runtime::run::<ewe_player_native::Player>()
}
