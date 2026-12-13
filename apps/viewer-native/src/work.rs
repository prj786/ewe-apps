//! Work off the UI thread that a crafted file cannot turn into a dead app.
//!
//! Every reader (a sheet, a Word document, a book, a comic, a picture's EXIF, a
//! text in some encoding, the recent files) runs here or on a worker that
//! catches its own jobs ([`catch`]). The release profile unwinds (`panic =
//! "unwind"`), so a bug a file finds costs that one tab — the view hears an
//! error ([`Fallback`]) instead of the process aborting with every tab in it.

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};

use ewe::iced::Task;

/// What a job answers when it panicked: the error a view already shows.
pub trait Fallback {
    fn after_panic(words: String) -> Self;
}

impl<T, E: From<String>> Fallback for Result<T, E> {
    fn after_panic(words: String) -> Self {
        Err(E::from(words))
    }
}

impl<T> Fallback for Option<T> {
    fn after_panic(_: String) -> Self {
        None
    }
}

impl<T> Fallback for Vec<T> {
    fn after_panic(_: String) -> Self {
        Vec::new()
    }
}

impl Fallback for bool {
    fn after_panic(_: String) -> Self {
        false
    }
}

impl Fallback for u64 {
    fn after_panic(_: String) -> Self {
        0
    }
}

impl Fallback for () {
    fn after_panic(_: String) -> Self {}
}

impl<T: Fallback> Fallback for Box<T> {
    fn after_panic(words: String) -> Self {
        Box::new(T::after_panic(words))
    }
}

impl<T: Fallback> Fallback for std::sync::Arc<T> {
    fn after_panic(words: String) -> Self {
        std::sync::Arc::new(T::after_panic(words))
    }
}

impl<A: Fallback, B: Fallback> Fallback for (A, B) {
    fn after_panic(words: String) -> Self {
        (A::after_panic(words.clone()), B::after_panic(words))
    }
}

impl Fallback for std::path::PathBuf {
    fn after_panic(_: String) -> Self {
        std::path::PathBuf::new()
    }
}

impl Fallback for ewe_viewer_core::memory::Memory {
    fn after_panic(_: String) -> Self {
        ewe_viewer_core::memory::Memory::new()
    }
}

impl Fallback for crate::settings::Settings {
    fn after_panic(_: String) -> Self {
        crate::settings::Settings::default()
    }
}

impl Fallback for ewe_viewer_core::files::ImageInfo {
    fn after_panic(_: String) -> Self {
        ewe_viewer_core::files::ImageInfo {
            stat: Default::default(),
            exif: None,
        }
    }
}

impl Fallback for crate::phone::SendOutcome {
    fn after_panic(words: String) -> Self {
        crate::phone::SendOutcome::failure(words)
    }
}

/// The words a panic leaves for the person: the file could not be read.
pub fn words(panic: Box<dyn Any + Send>) -> String {
    let why = panic
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_default();
    if why.is_empty() {
        "This file could not be read.".into()
    } else {
        format!("This file could not be read ({why}).")
    }
}

/// Run `f`, a panic in it answered as `T::after_panic`.
pub fn catch<T: Fallback>(f: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|p| T::after_panic(words(p)))
}

/// `ewe::desktop::blocking`, a panic in `f` answered as `T::after_panic`.
pub fn blocking<T, F>(f: F) -> Task<T>
where
    T: Fallback + Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    ewe::desktop::blocking(move || catch(f))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_is_an_answer() {
        let r: Result<u32, String> = catch(|| panic!("a crafted cell"));
        assert_eq!(
            r,
            Err("This file could not be read (a crafted cell).".into())
        );
        let o: Option<u32> = catch(|| -> Option<u32> { panic!("x") });
        assert_eq!(o, None);
        assert_eq!(catch(|| 7u64), 7);
    }
}
