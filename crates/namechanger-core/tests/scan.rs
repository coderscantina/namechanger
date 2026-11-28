//! The Reformat Date scan on the names of the dated correctness fixtures
//! (`crates/xtask/src/fixtures/sets.rs`, `dates/`).

use namechanger_core::dates::{Ambiguous, Found};
use namechanger_core::scan;

const DMY: [&str; 3] = [
    "Report 09.01.2024",
    "Report 13.01.2024",
    "Report 25.12.2023",
];
const MDY: [&str; 2] = ["Statement 09-13-2024", "Statement 10-02-2024"];
const AMBIGUOUS: [&str; 2] = ["Invoice 03.04.2024", "Invoice 05.06.2024"];
const FORMATS: [&str; 12] = [
    "2024-09-01 Meeting",
    "2024_09_01 Notes",
    "20240901_Scan",
    "Trip 01.09.24",
    "Budget 2024-09",
    "Party 1 Sep 2024",
    "Party Sep 1, 2024",
    "Feier 3 Okt 2024",
    "Fest 24 Dezember 2024",
    "Not a date 31.02.2024",
    "Not a date 2024-13-01",
    "Version 1.2.3",
];

fn found(format: &'static str, files: usize) -> Found {
    Found { format, files }
}

#[test]
fn day_first_group_is_decided_by_a_day_above_twelve() {
    let report = scan(DMY);
    assert_eq!(report.found, [found("DD.MM.YYYY", 3)]);
    assert!(report.ambiguous.is_empty());
}

#[test]
fn month_first_group_is_decided_by_a_day_above_twelve() {
    let report = scan(MDY);
    assert_eq!(report.found, [found("MM-DD-YYYY", 2)]);
    assert!(report.ambiguous.is_empty());
}

#[test]
fn undecidable_group_is_reported_for_the_user_to_pick() {
    let report = scan(AMBIGUOUS);
    assert!(report.found.is_empty());
    assert_eq!(
        report.ambiguous,
        [Ambiguous {
            day_first: "DD.MM.YYYY",
            month_first: "MM.DD.YYYY",
            files: 2
        }]
    );
}

#[test]
fn every_format_is_found_and_invalid_dates_are_not() {
    let report = scan(FORMATS);
    assert_eq!(
        report.found,
        [
            found("D MMM YYYY", 2),
            found("YYYY-MM-DD", 1),
            found("YYYY_MM_DD", 1),
            found("YYYYMMDD", 1),
            found("YYYY-MM", 1),
            found("MMM D, YYYY", 1),
            found("D MMMM YYYY", 1),
        ]
    );
    // `01.09.24` reads both ways and nothing else in the folder has two-digit years.
    assert_eq!(
        report.ambiguous,
        [Ambiguous {
            day_first: "DD.MM.YY",
            month_first: "MM.DD.YY",
            files: 1
        }]
    );
}

#[test]
fn the_whole_dates_folder_settles_the_ambiguous_names_by_batch_evidence() {
    let all = DMY
        .iter()
        .chain(&MDY)
        .chain(&AMBIGUOUS)
        .chain(&FORMATS)
        .copied();
    let report = scan(all);
    assert_eq!(report.found[0], found("DD.MM.YYYY", 5));
    assert!(report.found.contains(&found("MM-DD-YYYY", 2)));
    assert!(!report.found.iter().any(|f| f.format == "MM.DD.YYYY"));
    assert_eq!(report.ambiguous.len(), 1);
    assert_eq!(report.ambiguous[0].day_first, "DD.MM.YY");
}

#[test]
fn a_name_counts_once_per_format() {
    let report = scan(["2024-01-02 to 2024-03-04", "2024-05-06"]);
    assert_eq!(report.found, [found("YYYY-MM-DD", 2)]);
}
