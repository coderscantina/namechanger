use std::fs;

use xtask::fixtures::{Set, generate};

#[test]
fn sets_are_deterministic_and_regenerate_in_place() {
    for set in [Set::Correctness, Set::Demo] {
        let first = tempfile::tempdir().expect("temp dir");
        let second = tempfile::tempdir().expect("temp dir");
        let a = generate(set, first.path()).expect("generates");
        let b = generate(set, second.path()).expect("generates");
        assert_eq!(a.digest, b.digest, "{}", set.name());

        // A renamed and an added file are put back by the next run.
        let entry = fs::read_dir(&a.root)
            .expect("tree")
            .next()
            .expect("entry")
            .expect("entry")
            .path();
        fs::rename(&entry, a.root.join("renamed")).expect("rename");
        fs::write(a.root.join("extra.txt"), "extra").expect("write");
        assert_eq!(
            generate(set, first.path()).expect("regenerates").digest,
            a.digest,
            "{}",
            set.name()
        );
    }
}

#[test]
fn refuses_a_folder_it_did_not_write() {
    let out = tempfile::tempdir().expect("temp dir");
    fs::create_dir(out.path().join("correctness")).expect("dir");
    fs::write(out.path().join("correctness/keep.txt"), "mine").expect("write");
    assert!(generate(Set::Correctness, out.path()).is_err());
    assert!(out.path().join("correctness/keep.txt").exists());
}
