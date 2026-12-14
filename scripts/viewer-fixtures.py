#!/usr/bin/env python3
"""ewe Viewer's test documents, generated (never anybody's own files).

    scripts/viewer-fixtures.py OUTDIR [--big]

OUTDIR gets a fixture home: OUTDIR/home/Documents/… and
OUTDIR/home/.local/share/recently-used.xbel (the start screen's recent documents).
--big adds text300.pdf (300 pages) and scanned.pdf (20 scanned A4 pages) for the
measurements. Needs python-cairo and Pillow (both on the dev box); heif-enc
(libheif) for the HEIC picture, skipped without it. Deterministic (seeded).
"""
import io
import os
import random
import shutil
import subprocess
import sys
import zipfile

import cairo
from PIL import Image, ImageDraw, ImageFilter, ImageFont

random.seed(7)
WORDS = (
    "the of and to in is that for it as was with be by on not he this are or his from at "
    "which but have an they you were her she there would their we him been has when who will "
    "more no if out so said what up its about into than them can only other new some could time "
    "these two may then do first any my now such like our over man me even most made after also "
    "did many before must through back years where much your way well down should because each "
    "just those people how too little state good very make world still own see men work long get "
    "here between both life being under never day same another know while last might us great old "
    "year off come since against go came right used take three meadow flock wool pasture"
).split()
A4 = (595.28, 841.89)


def para(n):
    w = [random.choice(WORDS) for _ in range(n)]
    w[0] = w[0].capitalize()
    return " ".join(w) + "."


def find_font(bold=False):
    names = (
        ["/usr/share/fonts/TTF/DejaVuSans-Bold.ttf", "/usr/share/fonts/noto/NotoSans-Bold.ttf"]
        if bold
        else ["/usr/share/fonts/TTF/DejaVuSans.ttf", "/usr/share/fonts/noto/NotoSans-Regular.ttf"]
    )
    for c in names:
        if os.path.exists(c):
            return c
    return subprocess.check_output(["fc-match", "-f", "%{file}", "sans"]).decode()


def wrap(cr, text, width):
    lines, line = [], ""
    for w in text.split():
        if cr.text_extents((line + " " + w).strip()).x_advance > width:
            lines.append(line)
            line = w
        else:
            line = (line + " " + w).strip()
    if line:
        lines.append(line)
    return lines


# ── PDFs ─────────────────────────────────────────────────────────────────────


def guide(path, pages=12):
    """12 A4 pages: an outline two levels deep, metadata, an internal link on every
    page (to page 5), an external one, the word "shepherd" on pages 2, 5 and 9."""
    s = cairo.PDFSurface(path, *A4)
    s.set_metadata(cairo.PDFMetadata.TITLE, "The shepherd's guide")
    s.set_metadata(cairo.PDFMetadata.AUTHOR, "ewe Viewer fixtures")
    s.set_metadata(cairo.PDFMetadata.SUBJECT, "A test document")
    s.set_metadata(cairo.PDFMetadata.KEYWORDS, "sheep, wool, test")
    s.set_metadata(cairo.PDFMetadata.CREATOR, "viewer-fixtures.py")
    s.set_metadata(cairo.PDFMetadata.CREATE_DATE, "2026-12-13T10:00:00Z")
    cr = cairo.Context(s)
    chapter = 0
    for p in range(1, pages + 1):
        cr.set_source_rgb(1, 1, 1)
        cr.paint()
        cr.set_source_rgb(0.1, 0.1, 0.1)
        cr.tag_begin(cairo.TAG_DEST, f"name='p{p}'")
        cr.tag_end(cairo.TAG_DEST)
        y = 90
        if p % 3 == 1:
            chapter += 1
            cr.select_font_face("sans", cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)
            cr.set_font_size(22)
            title = f"{chapter}. " + ["Meadows", "The flock", "Wool", "Winter"][chapter - 1]
            cr.move_to(72, y)
            cr.show_text(title)
            parent = s.add_outline(cairo.PDF_OUTLINE_ROOT, title, f"page={p}", 0)
            s.add_outline(parent, f"{chapter}.1 Getting ready", f"page={p}", 0)
            s.add_outline(parent, f"{chapter}.2 On the hill", f"page={p + 1}", 0)
            y += 40
        cr.select_font_face("sans", cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_NORMAL)
        cr.set_font_size(11)
        n = 0
        while y < A4[1] - 120:
            text = para(random.randint(40, 70))
            if p in (2, 5, 9) and n == 1:
                text = "The shepherd counts the flock at dusk. " + text
            for line in wrap(cr, text, A4[0] - 144):
                if y > A4[1] - 120:
                    break
                cr.move_to(72, y)
                cr.show_text(line)
                y += 15
            y += 9
            n += 1
        cr.set_source_rgb(0.1, 0.3, 0.8)
        cr.move_to(72, A4[1] - 70)
        cr.tag_begin(cairo.TAG_LINK, "dest='p5'")
        cr.show_text("Go to page 5")
        cr.tag_end(cairo.TAG_LINK)
        cr.move_to(300, A4[1] - 70)
        cr.tag_begin(cairo.TAG_LINK, "uri='https://example.org/ewe'")
        cr.show_text("example.org/ewe")
        cr.tag_end(cairo.TAG_LINK)
        cr.set_source_rgb(0.4, 0.4, 0.4)
        cr.move_to(A4[0] / 2 - 4, A4[1] - 40)
        cr.show_text(f"{p}")
        cr.show_page()
    s.finish()


def text300(path, pages=300):
    """300 pages of text in 30 chapters, an internal and an external link a page,
    the needle "zephyrine" on pages 7, 150 and 299 (the spike's measuring file)."""
    s = cairo.PDFSurface(path, *A4)
    s.set_metadata(cairo.PDFMetadata.TITLE, "Three hundred pages")
    cr = cairo.Context(s)
    chapter = 0
    for p in range(1, pages + 1):
        cr.set_source_rgb(1, 1, 1)
        cr.paint()
        cr.set_source_rgb(0, 0, 0)
        y = 72
        cr.tag_begin(cairo.TAG_DEST, f"name='p{p}'")
        cr.tag_end(cairo.TAG_DEST)
        if p % 10 == 1:
            chapter += 1
            cr.select_font_face("sans", cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)
            cr.set_font_size(20)
            title = f"Chapter {chapter}: the flock"
            cr.move_to(72, y)
            cr.show_text(title)
            parent = s.add_outline(cairo.PDF_OUTLINE_ROOT, title, f"page={p}", 0)
            s.add_outline(parent, f"Section {chapter}.1", f"page={p + 1}", 0)
            y += 36
        cr.select_font_face("sans", cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_NORMAL)
        cr.set_font_size(10.5)
        lines = []
        while len(lines) < 52:
            words = para(random.randint(40, 90)).split()
            if p in (7, 150, 299) and len(lines) == 20:
                words[3:3] = ["zephyrine"]
            lines.extend(wrap(cr, " ".join(words), A4[0] - 144))
            lines.append("")
        for line in lines[:52]:
            if y > A4[1] - 90:
                break
            cr.move_to(72, y)
            cr.show_text(line)
            y += 13.5
        cr.set_source_rgb(0.1, 0.3, 0.8)
        cr.move_to(72, A4[1] - 60)
        cr.tag_begin(cairo.TAG_LINK, "dest='p150'")
        cr.show_text("Go to page 150")
        cr.tag_end(cairo.TAG_LINK)
        cr.move_to(300, A4[1] - 60)
        cr.tag_begin(cairo.TAG_LINK, "uri='https://example.org/ewe'")
        cr.show_text("example.org/ewe")
        cr.tag_end(cairo.TAG_LINK)
        cr.set_source_rgb(0, 0, 0)
        cr.move_to(A4[0] - 100, A4[1] - 40)
        cr.show_text(f"{p}")
        cr.show_page()
    s.finish()


def scanned(path, pages=20):
    """Each page one 2480×3508 JPEG (A4 at 300 dpi), as a scanner writes them."""
    font = ImageFont.truetype(find_font(), 42)
    s = cairo.PDFSurface(path, *A4)
    cr = cairo.Context(s)
    for i in range(1, pages + 1):
        W, H = 2480, 3508
        img = Image.new("L", (W, H), 238)
        d = ImageDraw.Draw(img)
        d.text((250, 150), f"Scanned page {i}", font=font, fill=20)
        y = 280
        while y < H - 300:
            d.text((250, y), para(14)[:80], font=font, fill=30)
            y += 70
        noise = Image.effect_noise((W, H), 18).convert("L")
        img = Image.blend(img, noise, 0.12).rotate(0.6, fillcolor=238).filter(ImageFilter.GaussianBlur(0.6))
        b = io.BytesIO()
        img.save(b, "JPEG", quality=80)
        surf = cairo.ImageSurface(cairo.FORMAT_RGB24, W, H)
        surf.set_mime_data(cairo.MIME_TYPE_JPEG, b.getvalue())
        cr.save()
        cr.scale(A4[0] / W, A4[1] / H)
        cr.set_source_surface(surf, 0, 0)
        cr.paint()
        cr.restore()
        cr.show_page()
    s.finish()


def form(path):
    """One page with an AcroForm: a text field (name, "Ada"), a checkbox (agree),
    a link, an outline entry."""
    objs = []

    def add(s):
        objs.append(s)
        return len(objs)

    content = (
        b"BT /F1 18 Tf 72 740 Td (Application form) Tj ET\n"
        b"BT /F1 11 Tf 72 700 Td (Name:) Tj ET\n"
        b"BT /F1 11 Tf 72 650 Td (I agree:) Tj ET\n"
        b"BT /F1 11 Tf 72 600 Td (Read the terms at example.org/terms) Tj ET\n"
    )
    catalog = add(None)
    pages = add(None)
    add(None)  # the page, 3
    font = add(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
    cs = add(b"<< /Length %d >>\nstream\n" % len(content) + content + b"\nendstream")

    def xobj(ops):
        return b"<< /Length %d /BBox [0 0 14 14] /Subtype /Form >>\nstream\n" % len(ops) + ops + b"\nendstream"

    ap_on = add(xobj(b"0 0 0 rg 3 3 8 8 re f 0 0 14 14 re S"))
    ap_off = add(xobj(b"0 0 14 14 re S"))
    tx = add(
        b"<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /V (Ada) /Rect [130 690 400 712] "
        b"/DA (/Helv 11 Tf 0 g) /F 4 /P 3 0 R /MK << /BC [0 0 0] >> >>"
    )
    cb = add(
        b"<< /Type /Annot /Subtype /Widget /FT /Btn /T (agree) /V /Off /AS /Off /Rect [130 645 144 659] "
        b"/F 4 /P 3 0 R /AP << /N << /Yes %d 0 R /Off %d 0 R >> >> >>" % (ap_on, ap_off)
    )
    link = add(
        b"<< /Type /Annot /Subtype /Link /Rect [180 595 290 612] /Border [0 0 0] "
        b"/A << /S /URI /URI (https://example.org/terms) >> >>"
    )
    item = add(None)
    outlines = add(None)
    objs[item - 1] = b"<< /Title (Application form) /Parent %d 0 R /Dest [3 0 R /XYZ 0 792 0] >>" % outlines
    objs[outlines - 1] = b"<< /Type /Outlines /First %d 0 R /Last %d 0 R /Count 1 >>" % (item, item)
    objs[catalog - 1] = (
        b"<< /Type /Catalog /Pages 2 0 R /Outlines %d 0 R "
        b"/AcroForm << /Fields [%d 0 R %d 0 R] /NeedAppearances true "
        b"/DR << /Font << /Helv %d 0 R >> >> /DA (/Helv 11 Tf 0 g) >> >>" % (outlines, tx, cb, font)
    )
    objs[pages - 1] = b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>"
    objs[2] = (
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents %d 0 R "
        b"/Resources << /Font << /F1 %d 0 R >> >> /Annots [%d 0 R %d 0 R %d 0 R] >>" % (cs, font, tx, cb, link)
    )
    out = bytearray(b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n")
    offs = []
    for i, o in enumerate(objs, 1):
        offs.append(len(out))
        out += b"%d 0 obj\n" % i + o + b"\nendobj\n"
    xref = len(out)
    out += b"xref\n0 %d\n0000000000 65535 f \n" % (len(objs) + 1)
    for o in offs:
        out += b"%010d 00000 n \n" % o
    out += b"trailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n" % (len(objs) + 1, xref)
    with open(path, "wb") as f:
        f.write(out)


# ── books and comics ─────────────────────────────────────────────────────────


def epub(path, chapters=6):
    z = zipfile.ZipFile(path, "w")
    z.writestr(zipfile.ZipInfo("mimetype"), "application/epub+zip", compress_type=zipfile.ZIP_STORED)
    z.writestr(
        "META-INF/container.xml",
        '<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">'
        '<rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>',
    )
    items, spine, nav = [], [], []
    img = Image.new("RGB", (600, 400), (90, 140, 90))
    ImageDraw.Draw(img).ellipse((200, 100, 400, 300), fill=(240, 240, 230))
    b = io.BytesIO()
    img.save(b, "PNG")
    z.writestr("OEBPS/sheep.png", b.getvalue())
    z.writestr("OEBPS/style.css", "body{font-family:serif;line-height:1.5} h1{font-size:1.6em} .note{font-size:.8em}")
    for c in range(1, chapters + 1):
        body = "".join(f"<p>{para(random.randint(60, 140))}</p>" for _ in range(24))
        body = body.replace("<p>", f'<p>A footnote<a epub:type="noteref" href="#n{c}">{c}</a>. ', 1)
        x = (
            '<?xml version="1.0" encoding="utf-8"?><html xmlns="http://www.w3.org/1999/xhtml" '
            'xmlns:epub="http://www.idpf.org/2007/ops"><head><title>Chapter {c}</title>'
            '<link rel="stylesheet" href="style.css"/></head><body><h1>Chapter {c}</h1>'
            '<img src="sheep.png" alt="a sheep"/>{body}<aside epub:type="footnote" id="n{c}">'
            '<p class="note">The note of chapter {c}.</p></aside></body></html>'
        ).format(c=c, body=body)
        z.writestr(f"OEBPS/c{c}.xhtml", x)
        items.append(f'<item id="c{c}" href="c{c}.xhtml" media-type="application/xhtml+xml"/>')
        spine.append(f'<itemref idref="c{c}"/>')
        nav.append(f'<li><a href="c{c}.xhtml">Chapter {c}</a></li>')
    z.writestr(
        "OEBPS/nav.xhtml",
        '<?xml version="1.0" encoding="utf-8"?><html xmlns="http://www.w3.org/1999/xhtml" '
        'xmlns:epub="http://www.idpf.org/2007/ops"><head><title>Contents</title></head><body>'
        '<nav epub:type="toc"><ol>' + "".join(nav) + "</ol></nav></body></html>",
    )
    z.writestr(
        "OEBPS/content.opf",
        '<?xml version="1.0" encoding="utf-8"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0" '
        'unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/">'
        '<dc:identifier id="id">urn:uuid:ewe-viewer-fixture-book</dc:identifier><dc:title>The Flock</dc:title>'
        '<dc:creator>ewe Viewer fixtures</dc:creator><dc:language>en</dc:language>'
        '<meta property="dcterms:modified">2026-12-13T00:00:00Z</meta></metadata><manifest>'
        '<item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>'
        '<item id="css" href="style.css" media-type="text/css"/><item id="img" href="sheep.png" media-type="image/png"/>'
        + "".join(items)
        + "</manifest><spine>"
        + "".join(spine)
        + "</spine></package>",
    )
    z.close()


def fb2(path):
    secs = "".join(
        f"<section><title><p>Chapter {c}</p></title>" + "".join(f"<p>{para(80)}</p>" for _ in range(16)) + "</section>"
        for c in range(1, 5)
    )
    with open(path, "w") as f:
        f.write(
            '<?xml version="1.0" encoding="utf-8"?><FictionBook xmlns="http://www.gribuser.ru/xml/fictionbook/2.0">'
            "<description><title-info><book-title>The Flock (FB2)</book-title><lang>en</lang></title-info>"
            "</description><body>" + secs + "</body></FictionBook>"
        )


def cbz(path, pages=12):
    font = ImageFont.truetype(find_font(True), 90)
    z = zipfile.ZipFile(path, "w")
    for i in range(1, pages + 1):
        img = Image.new("RGB", (1600, 2400), (random.randint(150, 250), random.randint(150, 250), random.randint(150, 250)))
        d = ImageDraw.Draw(img)
        for _ in range(10):
            x, y = random.randint(0, 1400), random.randint(0, 2200)
            d.rectangle((x, y, x + random.randint(80, 400), y + random.randint(80, 400)), outline=(0, 0, 0), width=8)
        d.text((100, 100), f"Page {i}", font=font, fill=(0, 0, 0))
        b = io.BytesIO()
        img.save(b, "JPEG", quality=85)
        z.writestr(f"Flock Comic/{i:03d}.jpg", b.getvalue(), compress_type=zipfile.ZIP_STORED)
    z.close()


# ── office ───────────────────────────────────────────────────────────────────

CT = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'


def docx(path):
    paras = [
        ("Title", "Flock report"),
        ("Heading1", "Summary"),
        (None, para(60)),
        (None, para(45)),
        ("Heading1", "The numbers"),
        (None, para(30)),
    ]
    body = ""
    for style, text in paras:
        ppr = f'<w:pPr><w:pStyle w:val="{style}"/></w:pPr>' if style else ""
        body += f'<w:p>{ppr}<w:r><w:t xml:space="preserve">{text}</w:t></w:r></w:p>'
    rows = [("Field", "Sheep", "Wool (kg)"), ("North", "42", "126"), ("South", "17", "51")]
    tbl = '<w:tbl><w:tblPr><w:tblStyle w:val="TableGrid"/><w:tblW w:w="0" w:type="auto"/></w:tblPr>'
    for r in rows:
        tbl += "<w:tr>" + "".join(f"<w:tc><w:p><w:r><w:t>{c}</w:t></w:r></w:p></w:tc>" for c in r) + "</w:tr>"
    tbl += "</w:tbl>"
    body += tbl + f'<w:p><w:r><w:rPr><w:b/></w:rPr><w:t xml:space="preserve">Bold. </w:t></w:r><w:r><w:t>{para(20)}</w:t></w:r></w:p>'
    doc = (
        CT + '<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>'
        + body
        + '<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>'
        "</w:body></w:document>"
    )
    styles = (
        CT + '<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">'
        '<w:style w:type="paragraph" w:styleId="Title"><w:name w:val="Title"/><w:rPr><w:sz w:val="56"/></w:rPr></w:style>'
        '<w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:rPr><w:b/><w:sz w:val="32"/></w:rPr></w:style>'
        "</w:styles>"
    )
    z = zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED)
    z.writestr(
        "[Content_Types].xml",
        CT + '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
        '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
        '<Default Extension="xml" ContentType="application/xml"/>'
        '<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>'
        '<Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>'
        "</Types>",
    )
    z.writestr(
        "_rels/.rels",
        CT + '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
        '<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>'
        "</Relationships>",
    )
    z.writestr(
        "word/_rels/document.xml.rels",
        CT + '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
        '<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>'
        "</Relationships>",
    )
    z.writestr("word/document.xml", doc)
    z.writestr("word/styles.xml", styles)
    z.close()


def col(n):
    s = ""
    n += 1
    while n:
        n, r = divmod(n - 1, 26)
        s = chr(65 + r) + s
    return s


SHEET_ROWS = [["Month", "Field", "Sheep", "Wool (kg)", "Price"]] + [
    [m, f, str(random.randint(10, 60)), str(random.randint(30, 200)), f"{random.uniform(2, 9):.2f}"]
    for m in ["January", "February", "March", "April", "May", "June", "July", "August"]
    for f in ["North", "South", "Hill"]
]


def xlsx(path):
    def sheet(rows):
        x = CT + '<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>'
        for r, row in enumerate(rows):
            x += f'<row r="{r + 1}">'
            for c, v in enumerate(row):
                ref = f"{col(c)}{r + 1}"
                try:
                    float(v)
                    x += f'<c r="{ref}"><v>{v}</v></c>'
                except ValueError:
                    x += f'<c r="{ref}" t="inlineStr"><is><t>{v}</t></is></c>'
            x += "</row>"
        return x + "</sheetData></worksheet>"

    z = zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED)
    z.writestr(
        "[Content_Types].xml",
        CT + '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
        '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
        '<Default Extension="xml" ContentType="application/xml"/>'
        '<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>'
        '<Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>'
        '<Override PartName="/xl/worksheets/sheet2.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>'
        "</Types>",
    )
    z.writestr(
        "_rels/.rels",
        CT + '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
        '<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>'
        "</Relationships>",
    )
    z.writestr(
        "xl/workbook.xml",
        CT + '<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" '
        'xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets>'
        '<sheet name="Flock" sheetId="1" r:id="rId1"/><sheet name="Notes" sheetId="2" r:id="rId2"/></sheets></workbook>',
    )
    z.writestr(
        "xl/_rels/workbook.xml.rels",
        CT + '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
        '<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>'
        '<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet2.xml"/>'
        "</Relationships>",
    )
    z.writestr("xl/worksheets/sheet1.xml", sheet(SHEET_ROWS))
    z.writestr("xl/worksheets/sheet2.xml", sheet([["Note"], ["Shear in May"], ["Count at dusk"]]))
    z.close()


def ods(path):
    def table(name, rows):
        x = f'<table:table table:name="{name}">'
        for row in rows:
            x += "<table:table-row>"
            for v in row:
                try:
                    float(v)
                    x += f'<table:table-cell office:value-type="float" office:value="{v}"><text:p>{v}</text:p></table:table-cell>'
                except ValueError:
                    x += f'<table:table-cell office:value-type="string"><text:p>{v}</text:p></table:table-cell>'
            x += "</table:table-row>"
        return x + "</table:table>"

    content = (
        CT + '<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" '
        'xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" '
        'xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.3"><office:body><office:spreadsheet>'
        + table("Flock", SHEET_ROWS[:13])
        + "</office:spreadsheet></office:body></office:document-content>"
    )
    z = zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED)
    z.writestr(zipfile.ZipInfo("mimetype"), "application/vnd.oasis.opendocument.spreadsheet", compress_type=zipfile.ZIP_STORED)
    z.writestr(
        "META-INF/manifest.xml",
        CT + '<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.3">'
        '<manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.spreadsheet"/>'
        '<manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/></manifest:manifest>',
    )
    z.writestr("content.xml", content)
    z.close()


def odt(path):
    z = zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED)
    z.writestr(zipfile.ZipInfo("mimetype"), "application/vnd.oasis.opendocument.text", compress_type=zipfile.ZIP_STORED)
    z.writestr(
        "META-INF/manifest.xml",
        CT + '<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.3">'
        '<manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.text"/>'
        '<manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/></manifest:manifest>',
    )
    z.writestr(
        "content.xml",
        CT + '<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" '
        'xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.3"><office:body><office:text>'
        f"<text:p>{para(40)}</text:p></office:text></office:body></office:document-content>",
    )
    z.close()


# ── text ─────────────────────────────────────────────────────────────────────

README = """# The flock

A small **Markdown** file for ewe Viewer: headings, a list, a table, code, a
picture and links. See [the numbers](#the-numbers) or [the guide](guide.pdf).

![A sheep in a field](Pictures/sheep.png)

## Getting ready

- Count the sheep at dusk
- Check the fence on the hill
  - twice in winter
- [x] Shear in May
- [ ] Sell the wool

> The shepherd who counts twice sleeps well.

## The numbers

| Field | Sheep | Wool (kg) |
| ----- | ----: | --------: |
| North |    42 |       126 |
| South |    17 |        51 |

```rust
fn count(flock: &[Sheep]) -> usize {
    flock.iter().filter(|s| s.home).count()
}
```

Inline `code`, *emphasis*, and a link to [example.org](https://example.org/ewe).

---

That is all.
"""

RUST = """//! The flock, counted.

use std::collections::HashMap;

/// One sheep.
#[derive(Debug, Clone)]
pub struct Sheep {
    pub name: String,
    pub wool_kg: f32,
    pub home: bool,
}

/// How many are home, per field.
pub fn count(flock: &[Sheep], fields: &HashMap<String, Vec<usize>>) -> HashMap<String, usize> {
    let mut out = HashMap::new();
    for (field, members) in fields {
        let n = members.iter().filter(|&&i| flock[i].home).count();
        out.insert(field.clone(), n); // 42 at dusk
    }
    out
}

fn main() {
    let flock = vec![Sheep { name: "Dolly".into(), wool_kg: 3.5, home: true }];
    println!("{} sheep, {:.1} kg of wool", flock.len(), flock[0].wool_kg);
}
"""

PYTHON = '''"""Shear the flock."""
import json


def shear(flock, month="May"):
    total = 0.0
    for sheep in flock:
        if sheep.get("home"):
            total += sheep["wool_kg"]  # kilograms
    return {"month": month, "wool": round(total, 1)}


if __name__ == "__main__":
    print(json.dumps(shear([{"home": True, "wool_kg": 3.5}])))
'''

CP1251 = """Овцы на лугу

Пастух считает стадо на закате. Сорок две овцы на северном поле,
семнадцать на южном. Шерсть стригут в мае.
"""


def write(path, text, encoding="utf-8"):
    with open(path, "w", encoding=encoding) as f:
        f.write(text)


# ── pictures ─────────────────────────────────────────────────────────────────


def landscape(w, h, seed):
    rnd = random.Random(seed)
    img = Image.new("RGB", (w, h))
    d = ImageDraw.Draw(img)
    top, bottom = (rnd.randint(90, 160), rnd.randint(150, 200), 240), (250, rnd.randint(190, 230), 170)
    for y in range(h // 2):
        t = y / (h // 2)
        d.line([(0, y), (w, y)], fill=tuple(int(a + (b - a) * t) for a, b in zip(top, bottom)))
    for y in range(h // 2, h):
        t = (y - h // 2) / (h // 2)
        d.line([(0, y), (w, y)], fill=(int(70 + 30 * t), int(140 - 40 * t), int(60 + 10 * t)))
    for _ in range(14):
        x, y = rnd.randint(0, w), rnd.randint(h // 2 + h // 10, h - h // 10)
        r = rnd.randint(w // 60, w // 35)
        d.ellipse((x - r, y - r * 0.7, x + r, y + r * 0.7), fill=(245, 245, 235))
        d.ellipse((x + r * 0.7, y - r * 0.6, x + r * 1.3, y), fill=(40, 40, 40))
    return img.filter(ImageFilter.GaussianBlur(1))


def exif_jpeg(path, img):
    exif = Image.Exif()
    exif[0x010F] = "FUJIFILM"
    exif[0x0110] = "X-T5"
    exif[0x0131] = "viewer-fixtures"
    exif[0x0132] = "2026:10:04 17:42:10"
    ifd = exif.get_ifd(0x8769)
    ifd[0x9003] = "2026:10:04 17:42:10"
    ifd[0x829A] = (1, 250)
    ifd[0x829D] = (56, 10)
    ifd[0x8827] = 200
    ifd[0x920A] = (230, 10)
    ifd[0xA405] = 35
    ifd[0xA434] = "XF23mmF1.4 R"
    gps = exif.get_ifd(0x8825)
    gps[1] = "N"
    gps[2] = (41.0, 42.0, 57.6)
    gps[3] = "E"
    gps[4] = (44.0, 47.0, 34.8)
    img.save(path, "JPEG", quality=88, exif=exif)


def pictures(d):
    os.makedirs(d, exist_ok=True)
    exif_jpeg(os.path.join(d, "Meadow.jpg"), landscape(4000, 3000, 1))
    landscape(1920, 1280, 2).save(os.path.join(d, "Dawn.jpg"), quality=88)
    landscape(1200, 1600, 3).save(os.path.join(d, "Hill.png"))
    sheep = Image.new("RGBA", (640, 480), (0, 0, 0, 0))
    sd = ImageDraw.Draw(sheep)
    sd.ellipse((120, 140, 470, 380), fill=(246, 246, 238, 255))
    sd.ellipse((420, 160, 560, 280), fill=(50, 50, 50, 255))
    for x in (180, 250, 340, 410):
        sd.rectangle((x, 360, x + 22, 450), fill=(50, 50, 50, 255))
    sheep.save(os.path.join(d, "sheep.png"))
    if shutil.which("heif-enc"):
        tmp = os.path.join(d, ".phone.png")
        landscape(1600, 1200, 4).save(tmp)
        subprocess.run(["heif-enc", "-q", "70", tmp, "-o", os.path.join(d, "Phone.heic")], check=False,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        os.remove(tmp)


# ── the home ─────────────────────────────────────────────────────────────────


def xbel(home, paths):
    """recently-used.xbel: the start screen's recent documents, newest first."""
    from urllib.parse import quote

    out = ['<?xml version="1.0" encoding="UTF-8"?>',
           '<xbel version="1.0" xmlns:bookmark="http://www.freedesktop.org/standards/desktop-bookmarks" '
           'xmlns:mime="http://www.freedesktop.org/standards/shared-mime-info">']
    for i, (p, mime) in enumerate(paths):
        t = f"2026-12-{13 - i // 3:02d}T{10 - i % 3:02d}:00:00.000000Z"
        out.append(
            f'  <bookmark href="file://{quote(p)}" added="{t}" modified="{t}" visited="{t}">'
            f'<info><metadata owner="http://freedesktop.org"><mime:mime-type type="{mime}"/>'
            '<bookmark:applications><bookmark:application name="ewe Viewer" exec="&apos;ewe-viewer %u&apos;" '
            f'modified="{t}" count="1"/></bookmark:applications></metadata></info></bookmark>'
        )
    out.append("</xbel>")
    os.makedirs(os.path.join(home, ".local/share"), exist_ok=True)
    write(os.path.join(home, ".local/share/recently-used.xbel"), "\n".join(out) + "\n")


def locked(path):
    """A one-page PDF locked with the user password "ewe" (RC4 40-bit, R2) — the
    document tests/pdfx.rs writes (the password scene)."""
    import hashlib
    pad_bytes = bytes([0x28, 0xBF, 0x4E, 0x5E, 0x4E, 0x75, 0x8A, 0x41, 0x64, 0x00, 0x4E, 0x56,
                       0xFF, 0xFA, 0x01, 0x08, 0x2E, 0x2E, 0x00, 0xB6, 0xD0, 0x68, 0x3E, 0x80,
                       0x2F, 0x0C, 0xA9, 0xFE, 0x64, 0x53, 0x69, 0x7A])

    def rc4(key, data):
        s = list(range(256))
        j = 0
        for i in range(256):
            j = (j + s[i] + key[i % len(key)]) % 256
            s[i], s[j] = s[j], s[i]
        i = j = 0
        out = bytearray()
        for b in data:
            i = (i + 1) % 256
            j = (j + s[i]) % 256
            s[i], s[j] = s[j], s[i]
            out.append(b ^ s[(s[i] + s[j]) % 256])
        return bytes(out)

    def pad(pw):
        return pw + pad_bytes[:32 - len(pw)]

    user, owner = pad(b"ewe"), pad(b"shepherd")
    o = rc4(hashlib.md5(owner).digest()[:5], user)
    p = -4
    ident = b"ewe-viewer-tests"
    key = hashlib.md5(user + o + p.to_bytes(4, "little", signed=True) + ident).digest()[:5]
    u = rc4(key, pad_bytes)

    def objkey(n):
        return hashlib.md5(key + bytes([n & 255, (n >> 8) & 255, (n >> 16) & 255, 0, 0])).digest()[:10]

    enc = rc4(objkey(5), b"BT /F1 24 Tf 72 700 Td (Locked page) Tj ET")
    objs = [
        b"<< /Type /Catalog /Pages 2 0 R >>",
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 5 0 R "
        b"/Resources << /Font << /F1 4 0 R >> >> >>",
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
        b"<< /Length %d >>\nstream\n" % len(enc) + enc + b"\nendstream",
        b"<< /Filter /Standard /V 1 /R 2 /O <%s> /U <%s> /P %d >>"
        % (o.hex().upper().encode(), u.hex().upper().encode(), p),
    ]
    out = bytearray(b"%PDF-1.7\n")
    offs = []
    for i, ob in enumerate(objs, 1):
        offs.append(len(out))
        out += b"%d 0 obj\n" % i + ob + b"\nendobj\n"
    x = len(out)
    out += b"xref\n0 %d\n0000000000 65535 f \n" % (len(objs) + 1)
    for of in offs:
        out += b"%010d 00000 n \n" % of
    h = ident.hex().upper().encode()
    out += b"trailer\n<< /Size %d /Root 1 0 R /Encrypt 6 0 R /ID [<%s> <%s>] >>\nstartxref\n%d\n%%%%EOF\n" % (
        len(objs) + 1, h, h, x)
    with open(path, "wb") as f:
        f.write(out)


def main():
    out = sys.argv[1]
    big = "--big" in sys.argv
    home = os.path.join(out, "home")
    docs = os.path.join(home, "Documents")
    pics = os.path.join(docs, "Pictures")
    os.makedirs(docs, exist_ok=True)
    guide(os.path.join(docs, "guide.pdf"))
    form(os.path.join(docs, "form.pdf"))
    locked(os.path.join(docs, "locked.pdf"))
    epub(os.path.join(docs, "flock.epub"))
    fb2(os.path.join(docs, "flock.fb2"))
    cbz(os.path.join(docs, "comic.cbz"))
    docx(os.path.join(docs, "report.docx"))
    xlsx(os.path.join(docs, "flock.xlsx"))
    ods(os.path.join(docs, "flock.ods"))
    odt(os.path.join(docs, "letter.odt"))
    with open(os.path.join(docs, "flock.csv"), "w") as f:
        for row in SHEET_ROWS:
            f.write(",".join(row) + "\n")
    write(os.path.join(docs, "README.md"), README)
    write(os.path.join(docs, "flock.rs"), RUST)
    write(os.path.join(docs, "shear.py"), PYTHON)
    write(os.path.join(docs, "notes-ru.txt"), CP1251, "cp1251")
    pictures(pics)
    if big:
        text300(os.path.join(docs, "text300.pdf"))
        scanned(os.path.join(docs, "scanned.pdf"))
    xbel(home, [
        (os.path.join(docs, "guide.pdf"), "application/pdf"),
        (os.path.join(pics, "Meadow.jpg"), "image/jpeg"),
        (os.path.join(docs, "README.md"), "text/markdown"),
        (os.path.join(docs, "flock.epub"), "application/epub+zip"),
        (os.path.join(docs, "flock.xlsx"), "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"),
        (os.path.join(docs, "flock.rs"), "text/rust"),
        (os.path.join(pics, "Dawn.jpg"), "image/jpeg"),
        (os.path.join(docs, "report.docx"), "application/vnd.openxmlformats-officedocument.wordprocessingml.document"),
    ])
    print(home)


if __name__ == "__main__":
    main()
