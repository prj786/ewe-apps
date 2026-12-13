# ewe Viewer — screenshot scenes

Every view and flag state of ewe Viewer, for the reference shots of 0.8.1 (Tauri) and the
libewe port's `--shot=` scenes. `scripts/viewer-shots.sh` reads the table below: a scene's
arguments are given to the app as they are, a word without `--` is a file under the fixture
home's `Documents/` (`scripts/viewer-fixtures.py`). The headless cage is 1280×720;
`--shot-width=` narrows the window's root inside it (the narrow tiers). Names: `<kind>` or
`<kind>-<state>`; each shot is `<scene>-<dark|light>.png`. The `wait` column is seconds before
the shot (default 2.5).

| scene | arguments | wait |
|---|---|---|
| start | | |
| tabs | guide.pdf Pictures/Meadow.jpg README.md flock.rs | 4 |
| pdf | guide.pdf | |
| pdf-thumbs | guide.pdf --sidebar=pages | |
| pdf-contents | guide.pdf --sidebar=contents | |
| pdf-find | guide.pdf --find=shepherd | 3.5 |
| pdf-page5-fit | guide.pdf --page=5 --zoom=page-fit | |
| pdf-zoom150 | guide.pdf --zoom=1.5 | |
| pdf-two | guide.pdf --mode=two --zoom=page-fit | |
| pdf-single | guide.pdf --mode=single | |
| pdf-night | guide.pdf --night | |
| pdf-form | form.pdf | |
| pdf-scanned | scanned.pdf | 4 |
| pdf-big | text300.pdf --page=150 | 3 |
| pdf-w760 | guide.pdf --shot-width=760 | |
| pdf-w560 | guide.pdf --shot-width=560 | |
| pdf-w440 | guide.pdf --shot-width=440 | |
| pdf-w310 | guide.pdf --shot-width=310 | |
| pdf-present | guide.pdf --present | 3.5 |
| image | Pictures/Meadow.jpg | |
| image-info | Pictures/Meadow.jpg --info | |
| image-zoom200 | Pictures/Meadow.jpg --zoom=200 | |
| image-png | Pictures/sheep.png | |
| image-heic | Pictures/Phone.heic | 4 |
| image-w640 | Pictures/Meadow.jpg --shot-width=640 | |
| image-w430 | Pictures/Meadow.jpg --shot-width=430 | |
| text-code | flock.rs | |
| text-python | shear.py | |
| text-cp1251 | notes-ru.txt | |
| text-encoding-menu | notes-ru.txt --encoding-menu | |
| text-forced | notes-ru.txt --encoding=windows-1252 | |
| text-w290 | flock.rs --shot-width=290 | |
| markdown | README.md | |
| markdown-source | README.md --source | |
| book | flock.epub | 4 |
| book-toc | flock.epub --toc | 4 |
| book-scrolled | flock.epub --flow=scrolled | 4 |
| book-sepia | flock.epub --theme=sepia | 4 |
| book-fb2 | flock.fb2 | 4 |
| comic | comic.cbz | 3 |
| comic-spread | comic.cbz --spread | 3 |
| docx | report.docx | 3 |
| sheet | flock.xlsx | |
| sheet-2 | flock.xlsx --sheet=2 | |
| sheet-ods | flock.ods | |
| csv | flock.csv | |
| other | letter.odt | |
| open-with | guide.pdf --open-with | 3.5 |

## The slices' extra scenes (phase 2, shot in phase 3)

States 0.8.1 reaches with the same flags that the first table did not hold: a locked PDF
(`locked.pdf`, password `ewe`, from `viewer-fixtures.py`), filled form fields, the form at
night and narrow, a spread turned to its second page.

| scene | arguments | wait |
|---|---|---|
| x-pdf-locked | locked.pdf | 5 |
| x-pdf-form-filled | form.pdf --fill=name=Shaun --fill=agree=true | 5 |
| x-pdf-form-night | form.pdf --night | 5 |
| x-pdf-form-w560 | form.pdf --shot-width=560 | 5 |
| x-comic-spread-p2 | comic.cbz --spread --page=2 | 5 |

The port's scenes are the same names, reached with `--shot=<scene>` plus the same arguments
(the flags are real: the port honours them), so `ref/<scene>-<theme>.png` and
`new/<scene>-<theme>.png` sit side by side.
