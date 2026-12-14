//! The PDF extras under ewe::test and on real files: forms (read, filled over
//! the page, `--fill=`, saved with their fields), locked PDFs (the dialog,
//! right and wrong passwords, the secret never kept), Print (refused in tests,
//! the private copy), the wheel in single-page mode, Send to <phone> (a
//! stand-in `ewe-mobile`). The PDFs are written here by hand, so the tests need
//! nothing but poppler-glib.

use std::path::{Path, PathBuf};

use ewe::iced::keyboard::Modifiers;
use ewe::iced::mouse::ScrollDelta;
use ewe::iced::{Size, Task};
use ewe::test;
use ewe_poppler::{Document, FieldKind, FieldValue, OpenError};
use ewe_viewer_next::app::{Message, TabMsg, View, Viewer};
use ewe_viewer_next::phone::{self, Phone};
use ewe_viewer_next::view::pdf::{self, Mode, engine::Engine, forms, password::Secret, print};

const SIZE: Size = Size::new(1280.0, 720.0);

// ---------------------------------------------------------------------------
// Test documents
// ---------------------------------------------------------------------------

fn pdf_of(objects: &[Vec<u8>], trailer_extra: &str) -> Vec<u8> {
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(o);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
    );
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R {trailer_extra} >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    out
}

fn stream(body: &[u8], extra: &str) -> Vec<u8> {
    let mut o = format!("<< /Length {} {extra} >>\nstream\n", body.len()).into_bytes();
    o.extend_from_slice(body);
    o.extend_from_slice(b"\nendstream");
    o
}

/// One page with a text field (name = "Ada"), a check box (agree, off), a
/// radio group (size: S / M, none on), a drop-down (colour: Red / Green /
/// Blue = Green), a text box of several lines (notes = "one") and a push
/// button (go, drawn black).
fn form_pdf() -> Vec<u8> {
    let labels =
        b"BT /F1 18 Tf 72 740 Td (Application form) Tj ET\nBT /F1 11 Tf 72 700 Td (Name:) Tj ET\n";
    let o = |s: &str| s.as_bytes().to_vec();
    pdf_of(
        &[
            o(
                "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [6 0 R 7 0 R 8 0 R 11 0 R 12 0 R 13 0 R] /NeedAppearances true /DR << /Font << /Helv 4 0 R >> >> /DA (/Helv 11 Tf 0 g) >> >>",
            ),
            o("<< /Type /Pages /Kids [3 0 R] /Count 1 >>"),
            o(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 5 0 R /Resources << /Font << /F1 4 0 R >> >> /Annots [6 0 R 7 0 R 9 0 R 10 0 R 11 0 R 12 0 R 13 0 R] >>",
            ),
            o("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>"),
            stream(labels, ""),
            o(
                "<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /V (Ada) /Rect [130 690 400 712] /DA (/Helv 11 Tf 0 g) /F 4 /P 3 0 R >>",
            ),
            o(
                "<< /Type /Annot /Subtype /Widget /FT /Btn /T (agree) /V /Off /AS /Off /Rect [130 645 144 659] /F 4 /P 3 0 R /AP << /N << /Yes 14 0 R /Off 15 0 R >> >> >>",
            ),
            o("<< /FT /Btn /Ff 49152 /T (size) /V /Off /Kids [9 0 R 10 0 R] >>"),
            o(
                "<< /Type /Annot /Subtype /Widget /Parent 8 0 R /Rect [130 600 144 614] /AS /Off /F 4 /P 3 0 R /AP << /N << /S 14 0 R /Off 15 0 R >> >> >>",
            ),
            o(
                "<< /Type /Annot /Subtype /Widget /Parent 8 0 R /Rect [160 600 174 614] /AS /Off /F 4 /P 3 0 R /AP << /N << /M 14 0 R /Off 15 0 R >> >> >>",
            ),
            o(
                "<< /Type /Annot /Subtype /Widget /FT /Ch /Ff 131072 /T (colour) /Opt [(Red) (Green) (Blue)] /V (Green) /Rect [130 550 260 568] /DA (/Helv 10 Tf 0 g) /F 4 /P 3 0 R >>",
            ),
            o(
                "<< /Type /Annot /Subtype /Widget /FT /Tx /Ff 4096 /T (notes) /V (one) /Rect [130 450 400 530] /DA (/Helv 10 Tf 0 g) /F 4 /P 3 0 R >>",
            ),
            o(
                "<< /Type /Annot /Subtype /Widget /FT /Btn /Ff 65536 /T (go) /Rect [430 690 520 712] /F 4 /P 3 0 R /MK << /CA (Print) >> /AP << /N 16 0 R >> >>",
            ),
            stream(
                b"0 0 0 rg 3 3 8 8 re f 0 0 14 14 re S",
                "/BBox [0 0 14 14] /Subtype /Form",
            ),
            stream(b"0 0 14 14 re S", "/BBox [0 0 14 14] /Subtype /Form"),
            stream(
                b"0 0 0 rg 0 0 90 22 re f",
                "/BBox [0 0 90 22] /Subtype /Form",
            ),
        ],
        "",
    )
}

fn rc4(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut s: Vec<u8> = (0..=255).collect();
    let mut j = 0u8;
    for i in 0..256 {
        j = j.wrapping_add(s[i]).wrapping_add(key[i % key.len()]);
        s.swap(i, j as usize);
    }
    let (mut i, mut j) = (0u8, 0u8);
    data.iter()
        .map(|b| {
            i = i.wrapping_add(1);
            j = j.wrapping_add(s[i as usize]);
            s.swap(i as usize, j as usize);
            b ^ s[s[i as usize].wrapping_add(s[j as usize]) as usize]
        })
        .collect()
}

fn md5(parts: &[&[u8]]) -> [u8; 16] {
    use md5::{Digest, Md5};
    let mut h = Md5::new();
    for p in parts {
        h.update(p);
    }
    h.finalize().into()
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02X}")).collect()
}

/// A one-page PDF locked with the user password "ewe" (the Standard security
/// handler, revision 2: 40-bit RC4), written by hand.
fn locked_pdf() -> Vec<u8> {
    const PAD: [u8; 32] = [
        0x28, 0xBF, 0x4E, 0x5E, 0x4E, 0x75, 0x8A, 0x41, 0x64, 0x00, 0x4E, 0x56, 0xFF, 0xFA, 0x01,
        0x08, 0x2E, 0x2E, 0x00, 0xB6, 0xD0, 0x68, 0x3E, 0x80, 0x2F, 0x0C, 0xA9, 0xFE, 0x64, 0x53,
        0x69, 0x7A,
    ];
    let pad = |pw: &[u8]| {
        let mut out = pw.to_vec();
        out.extend_from_slice(&PAD[..32 - pw.len()]);
        out
    };
    let (user, owner) = (pad(b"ewe"), pad(b"shepherd"));
    let o = rc4(&md5(&[&owner])[..5], &user);
    let p: i32 = -4;
    let id = *b"ewe-viewer-tests";
    let key = md5(&[&user, &o, &p.to_le_bytes(), &id]);
    let key = &key[..5];
    let u = rc4(key, &PAD);
    let obj_key = |n: u32| {
        let k = md5(&[key, &[n as u8, (n >> 8) as u8, (n >> 16) as u8, 0, 0]]);
        k[..10].to_vec()
    };
    let content = b"BT /F1 24 Tf 72 700 Td (Locked page) Tj ET";
    let s = |t: &str| t.as_bytes().to_vec();
    pdf_of(
        &[
            s("<< /Type /Catalog /Pages 2 0 R >>"),
            s("<< /Type /Pages /Kids [3 0 R] /Count 1 >>"),
            s(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 5 0 R /Resources << /Font << /F1 4 0 R >> >> >>",
            ),
            s("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>"),
            stream(&rc4(&obj_key(5), content), ""),
            s(&format!(
                "<< /Filter /Standard /V 1 /R 2 /O <{}> /U <{}> /P {p} >>",
                hex(&o),
                hex(&u)
            )),
        ],
        &format!("/Encrypt 6 0 R /ID [<{0}> <{0}>]", hex(&id)),
    )
}

fn write(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, bytes).unwrap();
    p
}

/// Run a task to its end and take what it gave (the engine's jobs).
fn run<T: Send + 'static>(task: Task<T>) -> Vec<T> {
    use futures_lite::StreamExt;
    let Some(stream) = iced_runtime::task::into_stream(task) else {
        return Vec::new();
    };
    futures_lite::future::block_on(
        stream
            .filter_map(|a| match a {
                iced_runtime::Action::Output(t) => Some(t),
                _ => None,
            })
            .collect(),
    )
}

fn core() -> ewe::app::Core {
    test::core::<Viewer>()
}

fn send(app: &mut Viewer, id: u64, m: pdf::Msg) {
    let _ = ewe::app::App::update(app, &core(), Message::Tab(id, Box::new(TabMsg::Pdf(m))));
}

fn pdf_view(app: &Viewer) -> &pdf::PdfView {
    match &app.current().expect("a tab").view {
        View::Pdf(v) => v,
        _ => panic!("not a PDF tab"),
    }
}

/// Open `path` in a PDF tab with `flags`, its facts read by the engine for real.
fn open_pdf(app: &mut Viewer, path: &Path, flags: &[&str]) -> u64 {
    let flags = flags.iter().map(|s| s.to_string()).collect();
    let _ = app.open(vec![path.to_path_buf()], flags);
    let id = app.current().unwrap().id;
    let (engine, task) = Engine::open(path.to_path_buf(), None);
    let info = run(task).pop().unwrap().expect("the PDF opens");
    send(app, id, pdf::Msg::Opened(Box::new(Ok(info))));
    let fields = run(engine.fields()).pop().flatten();
    send(app, id, pdf::Msg::Form(forms::Msg::Loaded(fields)));
    id
}

// ---------------------------------------------------------------------------
// Forms
// ---------------------------------------------------------------------------

#[test]
fn poppler_reads_every_kind_of_field() {
    if !ewe_poppler::available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "form.pdf", &form_pdf());
    let doc = Document::open(&path, None).unwrap();
    let fields = doc.fields(0);
    let by = |n: &'static str| fields.iter().filter(move |f| f.name == n);
    let name = by("name").next().unwrap();
    assert_eq!(name.value, FieldValue::Text("Ada".into()));
    // poppler-glib says no size (always 0): the file's /DA does
    assert_eq!(name.font_size, 0.0);
    let (sizes, default) = ewe_poppler::appearance_sizes(&form_pdf());
    assert_eq!(sizes.get("name"), Some(&11.0));
    assert_eq!(sizes.get("colour"), Some(&10.0));
    assert_eq!(default, Some(11.0));
    let (engine, task) = Engine::open(path.clone(), None);
    run(task).pop().unwrap().unwrap();
    let read = run(engine.fields()).pop().flatten().unwrap();
    let size_of = |n: &str| read.iter().find(|f| f.name == n).unwrap().font_size;
    assert_eq!(
        (size_of("name"), size_of("notes"), size_of("agree")),
        (11.0, 10.0, 11.0)
    );
    // areas are points from the page's top left
    assert_eq!(
        (name.area.x0, name.area.y0, name.area.x1, name.area.y1),
        (130.0, 80.0, 400.0, 102.0)
    );
    assert!(matches!(
        name.kind,
        FieldKind::Text {
            multiline: false,
            ..
        }
    ));
    let agree = by("agree").next().unwrap();
    assert_eq!(
        (&agree.kind, &agree.value),
        (&FieldKind::Check, &FieldValue::On(false))
    );
    assert_eq!(by("size").filter(|f| f.kind == FieldKind::Radio).count(), 2);
    let colour = by("colour").next().unwrap();
    assert!(
        matches!(&colour.kind, FieldKind::Choice { combo: true, items, .. } if items == &["Red", "Green", "Blue"])
    );
    assert_eq!(
        colour.value,
        FieldValue::Choice {
            selected: vec![1],
            text: None
        }
    );
    assert!(matches!(
        by("notes").next().unwrap().kind,
        FieldKind::Text {
            multiline: true,
            ..
        }
    ));
    let go = by("go").next().unwrap();
    assert_eq!(go.kind, FieldKind::Push);
    assert!(!go.is_fillable());
}

#[test]
fn a_page_is_drawn_without_its_fillable_fields_but_keeps_its_buttons() {
    if !ewe_poppler::available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "form.pdf", &form_pdf());
    let doc = Document::open(&path, None).unwrap();
    let scale = 1.0;
    let full = doc.render(0, scale, 0).unwrap();
    let view = doc.render_view(0, scale, 0).unwrap();
    let px = |p: &ewe_poppler::Pixels, x: u32, y: u32| {
        let i = ((y * p.width + x) * 4) as usize;
        [p.rgba[i], p.rgba[i + 1], p.rgba[i + 2]]
    };
    let ink = |p: &ewe_poppler::Pixels, x0: u32, y0: u32, x1: u32, y1: u32| {
        (y0..y1)
            .flat_map(|y| (x0..x1).map(move |x| (x, y)))
            .filter(|&(x, y)| px(p, x, y) != [255, 255, 255])
            .count()
    };
    // the text field's words are poppler's in the full drawing, gone from the
    // view's (it draws its own); nothing of the check box either
    assert_eq!(ink(&view, 129, 132, 146, 148), 0);
    assert!(ink(&full, 131, 81, 399, 101) > 0, "poppler wrote Ada");
    assert_eq!(ink(&view, 131, 81, 399, 101), 0);
    // the push button stays poppler's (its caption): the same pixels in both
    let area = |p: &ewe_poppler::Pixels, x0: u32, y0: u32, x1: u32, y1: u32| {
        (y0..y1)
            .flat_map(|y| (x0..x1).map(move |x| (x, y)))
            .map(|(x, y)| px(p, x, y))
            .collect::<Vec<_>>()
    };
    assert!(ink(&full, 430, 80, 520, 102) > 0);
    assert_eq!(
        area(&full, 430, 80, 520, 102),
        area(&view, 430, 80, 520, 102)
    );
    // turned a quarter, the button is still kept where it went
    let turned = doc.render_view(0, scale, 90).unwrap();
    let whole = doc.render(0, scale, 90).unwrap();
    assert_eq!((turned.width, turned.height), (792, 612));
    assert!(ink(&whole, 690, 430, 712, 520) > 0);
    assert_eq!(
        area(&whole, 690, 430, 712, 520),
        area(&turned, 690, 430, 712, 520)
    );
}

#[test]
fn filled_fields_are_saved_into_the_copy() {
    if !ewe_poppler::available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "form.pdf", &form_pdf());
    let mut app = Viewer::new(SIZE);
    let id = open_pdf(&mut app, &path, &[]);
    assert!(pdf_view(&app).form.has_fields());
    assert!(!pdf_view(&app).dirty(), "nothing filled yet");
    let index = |app: &Viewer, name: &str| {
        pdf_view(app)
            .form
            .fields
            .iter()
            .position(|f| f.name == name)
            .unwrap()
    };
    let (name, agree) = (index(&app, "name"), index(&app, "agree"));
    send(
        &mut app,
        id,
        pdf::Msg::Form(forms::Msg::Text(name, "Grace Hopper".into())),
    );
    send(&mut app, id, pdf::Msg::Form(forms::Msg::Press(agree)));
    let colour = index(&app, "colour");
    send(
        &mut app,
        id,
        pdf::Msg::Form(forms::Msg::Pick(colour, "Blue".into())),
    );
    let radios: Vec<usize> = (0..pdf_view(&app).form.fields.len())
        .filter(|&i| pdf_view(&app).form.fields[i].name == "size")
        .collect();
    send(&mut app, id, pdf::Msg::Form(forms::Msg::Press(radios[1])));
    let v = pdf_view(&app);
    assert!(v.dirty());
    assert_eq!(v.form.value_of("agree"), Some(&FieldValue::On(true)));
    assert_eq!(v.form.values[radios[0]], FieldValue::On(false));
    assert_eq!(v.form.values[radios[1]], FieldValue::On(true));

    // Save a copy with the filled fields: what the engine's job does
    let to = dir.path().join("form (copy).pdf");
    let (engine, opened) = Engine::open(path.clone(), None);
    run(opened).pop().unwrap().unwrap();
    let r = run(engine.save_as(v.form.changes(), to.clone()))
        .pop()
        .flatten();
    assert_eq!(r, Some(Ok(())));
    // no half file left beside it
    let left: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().ends_with(".part"))
        .collect();
    assert!(left.is_empty());

    // the copy holds the fields; the original does not
    let copy = Document::open(&to, None).unwrap();
    let fields = copy.fields(0);
    let get = |n: &str| fields.iter().find(|f| f.name == n).unwrap().value.clone();
    assert_eq!(get("name"), FieldValue::Text("Grace Hopper".into()));
    assert_eq!(get("agree"), FieldValue::On(true));
    assert_eq!(
        get("colour"),
        FieldValue::Choice {
            selected: vec![2],
            text: None
        }
    );
    let sizes: Vec<FieldValue> = fields
        .iter()
        .filter(|f| f.name == "size")
        .map(|f| f.value.clone())
        .collect();
    assert_eq!(sizes, vec![FieldValue::On(false), FieldValue::On(true)]);
    let original = Document::open(&path, None).unwrap().fields(0);
    assert_eq!(
        original.iter().find(|f| f.name == "name").unwrap().value,
        FieldValue::Text("Ada".into())
    );

    // the result says "Saved …" and the form is clean again
    let _ = ewe::app::App::update(
        &mut app,
        &core(),
        Message::Tab(
            id,
            Box::new(TabMsg::Pdf(pdf::Msg::SaveTo(Some(to.clone())))),
        ),
    );
    send(&mut app, id, pdf::Msg::Saved(Ok("form (copy).pdf".into())));
    assert!(!pdf_view(&app).dirty());
}

#[test]
fn fill_flags_fill_the_form_by_name() {
    if !ewe_poppler::available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "form.pdf", &form_pdf());
    let mut app = Viewer::new(SIZE);
    open_pdf(
        &mut app,
        &path,
        &[
            "--fill=name=Lin",
            "--fill=agree=Yes",
            "--fill=size=2",
            "--fill=colour=Red",
            "--fill=notes=two lines",
            "--fill=nobody=x",
        ],
    );
    let f = &pdf_view(&app).form;
    assert!(f.dirty, "a form given --fill= is filled (0.8.1)");
    assert_eq!(f.value_of("name"), Some(&FieldValue::Text("Lin".into())));
    assert_eq!(f.value_of("agree"), Some(&FieldValue::On(true)));
    assert_eq!(
        f.value_of("colour"),
        Some(&FieldValue::Choice {
            selected: vec![0],
            text: None
        })
    );
    assert_eq!(
        f.value_of("notes"),
        Some(&FieldValue::Text("two lines".into()))
    );
    let sizes: Vec<&FieldValue> = f
        .fields
        .iter()
        .zip(&f.values)
        .filter(|(fd, _)| fd.name == "size")
        .map(|(_, v)| v)
        .collect();
    assert_eq!(sizes, vec![&FieldValue::On(false), &FieldValue::On(true)]);
    // Off unchecks
    let mut f2 = forms::Form::default();
    f2.load(f.fields.clone(), &[("agree".into(), "Off".into())]);
    assert_eq!(f2.value_of("agree"), Some(&FieldValue::On(false)));
}

#[test]
fn a_filled_form_says_so_in_the_bar_and_the_menu() {
    if !ewe_poppler::available() {
        return;
    }
    let pin = test::dark();
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "form.pdf", &form_pdf());
    let mut app = Viewer::new(SIZE);
    open_pdf(&mut app, &path, &["--fill=name=Lin"]);
    let core = core();
    let mut ui = pin.app(&app, &core);
    // the toolbar's "Save a copy" (full width) and the field's words on the page
    assert!(ui.has_text("Save a copy"));
    assert!(ui.has_text("Lin"));
    ui.click_text("Save a copy");
    assert!(matches!(
        ui.messages().last(),
        Some(Message::Tab(_, m)) if matches!(**m, TabMsg::Pdf(pdf::Msg::SaveCopy))
    ));
}

#[test]
fn a_read_only_field_stays_as_it_is() {
    let mut f = forms::Form::default();
    let mut field = ewe_poppler::Field {
        id: 1,
        page: 0,
        area: ewe_poppler::Rect::default(),
        name: "fixed".into(),
        label: None,
        kind: FieldKind::Check,
        value: FieldValue::On(false),
        read_only: true,
        font_size: 0.0,
    };
    f.load(vec![field.clone()], &[]);
    f.update(forms::Msg::Press(0));
    assert_eq!(f.values[0], FieldValue::On(false));
    assert!(!f.dirty);
    field.read_only = false;
    f.load(vec![field], &[]);
    f.update(forms::Msg::Press(0));
    assert_eq!(f.changes(), vec![(1, FieldValue::On(true))]);
}

// ---------------------------------------------------------------------------
// Passwords
// ---------------------------------------------------------------------------

#[test]
fn a_locked_pdf_opens_with_its_password_only() {
    if !ewe_poppler::available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "locked.pdf", &locked_pdf());
    let open = |pw: Option<&str>| {
        let (_e, task) = Engine::open(path.clone(), pw.map(|p| Secret::new(p.into())));
        run(task).pop().unwrap().map(|i| i.sizes.len())
    };
    assert_eq!(open(None), Err(OpenError::NeedsPassword));
    assert_eq!(open(Some("wolf")), Err(OpenError::WrongPassword));
    assert_eq!(open(Some("ewe")), Ok(1));
    let doc = Document::open(&path, Some("ewe")).unwrap();
    assert!(doc.text(0).unwrap().text().contains("Locked page"));
}

#[test]
fn the_password_dialog_asks_again_and_cancel_closes_the_tab() {
    let mut app = Viewer::new(SIZE);
    let path = PathBuf::from("/tmp/locked.pdf");
    let _ = app.open(vec![path.clone()], Vec::new());
    let id = app.current().unwrap().id;
    send(
        &mut app,
        id,
        pdf::Msg::Opened(Box::new(Err(OpenError::NeedsPassword))),
    );
    {
        let core = core();
        let mut ui = test::light().app(&app, &core);
        assert!(ui.has_text("This PDF is locked"));
        assert!(ui.has_text("Type the password to open it."));
        assert!(!ui.has_text("Loading"), "nothing behind the dialog");
    }
    // typed and tried: the dialog goes while the PDF opens again
    send(
        &mut app,
        id,
        pdf::Msg::PasswordInput(Secret::new("wolf".into())),
    );
    let v = pdf_view(&app);
    assert!(
        !format!("{v:?}").contains("wolf"),
        "the password never prints"
    );
    send(&mut app, id, pdf::Msg::Unlock);
    assert!(pdf_view(&app).unlock.is_none());
    send(
        &mut app,
        id,
        pdf::Msg::Opened(Box::new(Err(OpenError::WrongPassword))),
    );
    {
        let core = core();
        let mut ui = test::light().app(&app, &core);
        assert!(ui.has_text("That password did not open it. Try again."));
    }
    // keys belong to the dialog
    let _ = ewe::app::App::update(
        &mut app,
        &core(),
        Message::Key(
            ewe::iced::keyboard::Key::Character("j".into()),
            Some('j'),
            Modifiers::empty(),
            false,
        ),
    );
    assert_eq!(pdf_view(&app).page, 0);
    // Cancel closes the tab
    send(&mut app, id, pdf::Msg::CancelUnlock);
    assert!(app.tabs.is_empty());
}

#[test]
fn the_password_never_reaches_the_memory() {
    if !ewe_poppler::available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "locked.pdf", &locked_pdf());
    let mut app = Viewer::new(SIZE);
    let _ = app.open(vec![path.clone()], Vec::new());
    let id = app.current().unwrap().id;
    send(
        &mut app,
        id,
        pdf::Msg::Opened(Box::new(Err(OpenError::NeedsPassword))),
    );
    send(
        &mut app,
        id,
        pdf::Msg::PasswordInput(Secret::new("ewe".into())),
    );
    send(&mut app, id, pdf::Msg::Unlock);
    let (_e, task) = Engine::open(path.clone(), Some(Secret::new("ewe".into())));
    let info = run(task).pop().unwrap().unwrap();
    send(&mut app, id, pdf::Msg::Opened(Box::new(Ok(info))));
    send(&mut app, id, pdf::Msg::Step(0));
    let json = String::from_utf8(app.memory.to_json()).unwrap();
    assert!(json.contains("locked.pdf"), "the place is remembered");
    assert!(!json.contains("\"ewe\""), "the password is not");
}

// ---------------------------------------------------------------------------
// Print
// ---------------------------------------------------------------------------

#[test]
fn printing_is_refused_in_tests_and_the_private_copy_goes_away() {
    print::refuse_all();
    assert!(print::refused());
    // the portal is never reached
    let r = futures_lite::future::block_on(print::print(
        "guide".into(),
        PathBuf::from("/nonexistent.pdf"),
        None,
    ));
    assert_eq!(r, Err(print::REFUSED.to_string()));
    // Ctrl+P says so in a toast and starts nothing
    let mut app = Viewer::new(SIZE);
    let _ = app.open(vec!["/tmp/guide.pdf".into()], Vec::new());
    let id = app.current().unwrap().id;
    let info = pdf::engine::Info {
        sizes: vec![(595.0, 842.0); 3],
        meta: Default::default(),
        outline: Vec::new(),
    };
    send(&mut app, id, pdf::Msg::Opened(Box::new(Ok(info))));
    let _ = ewe::app::App::update(
        &mut app,
        &core(),
        Message::Key(
            ewe::iced::keyboard::Key::Character("p".into()),
            Some('p'),
            Modifiers::CTRL,
            false,
        ),
    );
    assert!(!pdf_view(&app).printing);
    let pin = test::dark();
    let core = core();
    let mut ui = pin.app(&app, &core);
    assert!(ui.has_text(print::REFUSED));
}

#[test]
fn a_filled_form_prints_from_a_private_copy() {
    if !ewe_poppler::available() {
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "form.pdf", &form_pdf());
    let (engine, task) = Engine::open(path.clone(), None);
    run(task).pop().unwrap().unwrap();
    let fields = run(engine.fields()).pop().flatten().unwrap();
    let mut form = forms::Form::default();
    form.load(fields, &[("name".into(), "Printed".into())]);
    let copy = run(engine.save_private(form.changes()))
        .pop()
        .flatten()
        .unwrap()
        .unwrap();
    let mode = std::fs::metadata(copy.path()).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600, "nobody else reads the filled copy");
    let filled = Document::open(copy.path(), None).unwrap().fields(0);
    assert_eq!(
        filled.iter().find(|f| f.name == "name").unwrap().value,
        FieldValue::Text("Printed".into())
    );
    let at = copy.path().to_path_buf();
    drop(copy);
    assert!(!at.exists(), "removed after the print");
}

// ---------------------------------------------------------------------------
// Single page: the wheel turns pages
// ---------------------------------------------------------------------------

#[test]
fn the_wheel_turns_pages_in_single_page_mode_only() {
    let mut app = Viewer::new(SIZE);
    let _ = app.open(vec!["/tmp/guide.pdf".into()], vec!["--mode=single".into()]);
    let id = app.current().unwrap().id;
    let info = pdf::engine::Info {
        sizes: vec![(595.0, 842.0); 5],
        meta: Default::default(),
        outline: Vec::new(),
    };
    send(&mut app, id, pdf::Msg::Opened(Box::new(Ok(info))));
    assert_eq!(pdf_view(&app).mode, Mode::Single);
    let notch = |y| pdf::Msg::Wheel(ScrollDelta::Lines { x: 0.0, y });
    send(&mut app, id, notch(-1.0));
    assert_eq!(pdf_view(&app).page, 1);
    send(&mut app, id, notch(-1.0));
    send(&mut app, id, notch(1.0));
    assert_eq!(pdf_view(&app).page, 1);
    // a touchpad swipe of small deltas: one page
    for _ in 0..30 {
        send(
            &mut app,
            id,
            pdf::Msg::Wheel(ScrollDelta::Pixels { x: 0.0, y: -6.0 }),
        );
    }
    assert_eq!(pdf_view(&app).page, 2);
    // continuous pages scroll; the wheel turns nothing
    send(&mut app, id, pdf::Msg::Mode(Mode::Continuous));
    send(&mut app, id, notch(-1.0));
    assert_eq!(pdf_view(&app).page, 2);
}

// ---------------------------------------------------------------------------
// Send to <phone>
// ---------------------------------------------------------------------------

/// A stand-in `ewe-mobile`: `--status` names one phone, `--send` writes its
/// arguments (one per line) beside itself and says they went.
fn fake_mobile(dir: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let log = dir.join("argv");
    let tool = dir.join("ewe-mobile");
    std::fs::write(
        &tool,
        format!(
            r#"#!/bin/sh
if [ "$1" = "--status" ]; then
  echo '{{"ok":true,"devices":[{{"id":"aa11","name":"Pixel","paired":true,"reachable":true}}]}}'
  exit 0
fi
for a in "$@"; do printf '%s\n' "$a" >> '{}'; done
echo '{{"ok":true,"name":"Pixel","sent":["x"],"failed":[]}}'
"#,
            log.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
    tool
}

#[test]
fn send_to_phone_goes_through_ewe_mobile() {
    let dir = tempfile::tempdir().unwrap();
    let tool = fake_mobile(dir.path());
    let phones = phone::status_with(&tool);
    assert_eq!(
        phones,
        vec![Phone {
            id: "aa11".into(),
            name: "Pixel".into()
        }]
    );
    // a name with spaces and quotes is one argument, never a shell's words
    let odd = dir.path().join("a 'guide' $(x).pdf");
    std::fs::write(&odd, b"%PDF").unwrap();
    let o = phone::send_with(&tool, "aa11", std::slice::from_ref(&odd));
    assert!(o.ok);
    assert_eq!(o.sent, 1);
    let argv = std::fs::read_to_string(dir.path().join("argv")).unwrap();
    assert_eq!(
        argv.lines().collect::<Vec<_>>(),
        vec!["--send", odd.to_str().unwrap(), "--device", "aa11"]
    );
    assert_eq!(
        phone::send_words(&o, "Pixel", 1),
        ("Sent to Pixel".into(), Some(false))
    );
}

#[test]
fn the_menus_offer_the_phone_in_reach() {
    let pin = test::dark();
    let mut app = Viewer::new(SIZE);
    let _ = app.open(vec!["/tmp/guide.pdf".into()], Vec::new());
    let id = app.current().unwrap().id;
    let _ = ewe::app::App::update(
        &mut app,
        &core(),
        Message::Phones(vec![Phone {
            id: "aa11".into(),
            name: "Pixel".into(),
        }]),
    );
    app.tab_menu = Some(id);
    let core = core();
    let mut ui = pin.app(&app, &core);
    assert!(ui.has_text("Send to Pixel"));
    ui.click_text("Send to Pixel");
    assert!(ui.messages().iter().any(|m| matches!(
        m,
        Message::SendTo(p, paths) if p.id == "aa11" && paths == &[PathBuf::from("/tmp/guide.pdf")]
    )));
}

#[test]
fn the_picture_sends_the_one_on_the_stage() {
    // the picture's ⋯ has "Send to <phone>" (sendEntries([current()])): its item
    // asks the app to send the picture shown, with the busy toast
    let pin = test::dark();
    let mut app = Viewer::new(SIZE);
    let _ = app.open(vec!["/tmp/ewe.jpg".into()], Vec::new());
    let id = app.current().unwrap().id;
    assert!(matches!(app.current().unwrap().view, View::Image(_)));
    let pixel = Phone {
        id: "aa11".into(),
        name: "Pixel".into(),
    };
    let _ = ewe::app::App::update(
        &mut app,
        &core(),
        Message::Tab(
            id,
            Box::new(TabMsg::Image(ewe_viewer_next::view::image::Msg::SendTo(
                pixel,
            ))),
        ),
    );
    let core = core();
    let mut ui = pin.app(&app, &core);
    assert!(ui.has_text("Sending to Pixel…"));
}

#[test]
fn no_phone_no_item() {
    let pin = test::dark();
    let mut app = Viewer::new(SIZE);
    let _ = app.open(vec!["/tmp/guide.pdf".into()], Vec::new());
    app.tab_menu = app.selected;
    let core = core();
    let mut ui = pin.app(&app, &core);
    assert!(ui.has_text("Copy path"));
    assert!(!ui.has_text("Send to phone"));
}
