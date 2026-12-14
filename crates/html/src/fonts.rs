//! One font set for every document in the process: the system's fonts,
//! scanned once, plus the app's own faces ([`add_faces`]). Each document gets
//! a clone ([`context`]) — a Blitz document keeps its own `FontContext`, but
//! the collection behind the clones is the one scanned here.

use std::sync::{Arc, Mutex, OnceLock};

use blitz_dom::FontContext;

/// Faces the app brings (its own font, embedded), added before the system's.
static FACES: OnceLock<&'static [&'static [u8]]> = OnceLock::new();
static SHARED: OnceLock<Mutex<FontContext>> = OnceLock::new();

fn register(ctx: &mut FontContext, faces: &[&'static [u8]]) {
    for face in faces {
        let data: Arc<dyn AsRef<[u8]> + Send + Sync> = Arc::new(*face);
        ctx.collection
            .register_fonts(parley::fontique::Blob::new(data), None);
    }
}

fn shared() -> &'static Mutex<FontContext> {
    SHARED.get_or_init(|| {
        let mut ctx = FontContext::default();
        register(&mut ctx, FACES.get().copied().unwrap_or_default());
        Mutex::new(ctx)
    })
}

/// Give documents the app's own faces — libewe embeds Geist as static TTFs
/// (`ewe::font::FILES`), while the system's copy is a variable WOFF2 the font
/// scan cannot read (without them Blitz fell back to another sans). Call once,
/// at start; a later call is ignored.
pub fn add_faces(faces: &'static [&'static [u8]]) {
    if FACES.set(faces).is_ok()
        && let Some(s) = SHARED.get()
    {
        // documents were made before: the faces join the set they clone from
        register(&mut s.lock().unwrap_or_else(|e| e.into_inner()), faces);
    }
}

/// The font set for a new document.
pub fn context() -> FontContext {
    shared().lock().unwrap_or_else(|e| e.into_inner()).clone()
}
