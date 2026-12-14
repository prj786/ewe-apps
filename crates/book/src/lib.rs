//! ewe Viewer's books without a UI toolkit (docs/VIEWER-LIBEWE.md, the books
//! slice): EPUB and FB2 opened from the file ([`book`], [`epub`], [`fb2`]),
//! their sections laid out by Blitz into pages on the caller's thread
//! ([`engine::Reader`]: a worker's, Blitz documents are not `Send`), every
//! request answered from the book or refused ([`gate`]), the place kept as an
//! EPUB CFI ([`cfi`]), the pages placed as foliate-js placed them ([`frame`]).

pub mod book;
pub mod cfi;
pub mod engine;
pub mod epub;
pub mod fb2;
pub mod frame;
pub mod gate;
pub mod xml;

pub use book::{Book, Format, Info, OpenError, TocItem};
pub use engine::{Flow, Laid, LinkBox, LinkTo, Look, Paper, Place, Reader, Target, Tile};
