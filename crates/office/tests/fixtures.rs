//! The phase-0 fixtures (`scripts/viewer-fixtures.py OUT`), when they are there:
//! `EWE_VIEWER_FIXTURES=<OUT>/home/Documents cargo test -p ewe-office -- --ignored --nocapture`.

use std::path::PathBuf;

fn dir() -> Option<PathBuf> {
    std::env::var_os("EWE_VIEWER_FIXTURES").map(PathBuf::from)
}

#[test]
#[ignore = "needs the fixture home"]
fn the_fixtures_read() {
    let Some(d) = dir() else { return };
    for name in ["flock.xlsx", "flock.ods"] {
        let sheets = ewe_office::sheet::read(&d.join(name)).unwrap();
        for s in &sheets {
            println!("{name} / {}: {} rows × {}", s.name, s.rows.len(), s.columns);
            for r in s.rows.iter().take(4) {
                println!("  {r:?}");
            }
        }
    }
    let (csv, enc) = ewe_office::sheet::read_csv(&d.join("flock.csv")).unwrap();
    println!(
        "flock.csv ({enc}): {} rows × {}: {:?}",
        csv.rows.len(),
        csv.columns,
        csv.rows.get(9)
    );
    let html = ewe_office::docx::convert(&d.join("report.docx"), &Default::default()).unwrap();
    println!(
        "report.docx: {} pages {:?}\n{}",
        html.pages.len(),
        html.pages,
        html.html
    );
}
