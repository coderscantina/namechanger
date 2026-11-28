# Milestone 06: Import and filter

## Outcome

Files and folders come into a batch fast, with every subfolder if wanted, and filters narrow the batch by kind, name, size, regex and EXIF date.

## Dependencies and ownership

Requires 01 and 04. Platform owns the import and filter modules in `crates/namechanger-fs`.

## Work

1. Import of paths: files, folders as renamable items, folders expanded with or without subfolders. Packages as one item. Hidden files skipped unless enabled. Symlinks are renamed as links, never followed for expansion.
2. A parallel walk that streams items in batches, so the list fills while a large folder is still being read.
3. Duplicate paths are added once. Items remember their import root for Path Component.
4. Filters: kind (image, audio, video, document, folder, other), name contains, size range, regex on the name, EXIF date range. Filters compose with AND. The EXIF date filter loads the field through meta.
5. Sorting: natural name order, date, size, kind, and manual order, which the Serializer follows.

## Acceptance criteria

- Importing the 100k-file set recursively takes at most 1.5 s on the floor machine, and the first rows are available within 100 ms.
- Packages, hidden files, symlinks and nested folders import as specified on the correctness set.
- Each filter has a test on fixtures; filtered-out items are reported as excluded.
- Natural sort puts `file2` before `file10`.

## Evidence and handoff

Report in `docs/evidence/m06-import-and-filter.md` with timings. Consumed by 07 and 10.
