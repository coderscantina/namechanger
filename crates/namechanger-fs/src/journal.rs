//! The persistent rename journal: apply, recovery of an interrupted entry, and the file IO.
//! Undo, redo and the history are in `history.rs`. Format: `docs/contracts/rename-plan.md`.

use std::borrow::Borrow;
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::fs::{File, OpenOptions, TryLockError};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::DirEntryExt;
use std::path::{Path, PathBuf};

use jiff::{SignedDuration, Timestamp};
use namechanger_core::journal::{Header, JournalError, JournalLine, Step, VERSION};
use namechanger_core::{Item, ItemKind, PlanStep, Platform};

use crate::apply::{Expect, StepFailure, check, rename_exclusive};

/// How many entries the history keeps.
pub const KEEP: usize = 100;
/// Completed steps buffered before their `done` lines are written out.
const FLUSH_EVERY: u64 = 256;

/// The journal folder in the data dir. Cheap to open; every call reads the folder afresh, so
/// the app and the CLI see each other's entries.
#[derive(Clone, Debug)]
pub struct Journal {
    dir: PathBuf,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error("{}, line {line}: {message}", path.display())]
    Corrupt {
        path: PathBuf,
        line: usize,
        message: String,
    },
    /// A path the journal can't store, such as a folder name that is not UTF-8.
    #[error(transparent)]
    Line(#[from] JournalError),
    #[error("the plan names item {0}, the batch has fewer")]
    NoSuchItem(usize),
    /// A step failed and the apply stopped. Steps before it ran; [`Journal::undo`] with `id`
    /// rolls them back.
    #[error("the apply stopped after {done} steps at {failure}")]
    Stopped {
        id: String,
        done: u64,
        failure: StepFailure,
    },
    /// The [`ApplyOptions::crash_after`] test hook fired.
    #[error("test crash after {0} steps")]
    Crashed(u64),
    #[error("no journal entry {0}")]
    NotFound(String),
    #[error("journal entry {0} was interrupted, recover it first")]
    Interrupted(String),
    #[error("journal entry {0} is not interrupted")]
    NotInterrupted(String),
    #[error("journal entry {0} is in use by another NameChanger process")]
    InUse(String),
    #[error("journal entry {0} is undone already")]
    NotUndoable(String),
    #[error("journal entry {0} is not an undo that can be redone")]
    NotRedoable(String),
    #[error("nothing to undo")]
    NothingToUndo,
    #[error("nothing to redo")]
    NothingToRedo,
}

/// How far a run is, reported every 256 steps and at the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub done: u64,
    pub total: u64,
}

#[derive(Clone, Copy, Default)]
pub struct ApplyOptions<'a> {
    pub progress: Option<&'a dyn Fn(Progress)>,
    /// Test hook: return [`Error::Crashed`] right after this many steps, dropping the `done`
    /// lines not yet written and the footer, as a killed process would.
    pub crash_after: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ApplyReport {
    pub steps: u64,
    /// Items renamed, counting a temp name hop once.
    pub items: u64,
}

/// The result of undo, redo and recovery.
#[derive(Debug)]
pub struct Outcome {
    /// The entry written: the new undo or redo entry, or the recovered entry after
    /// [`Recovery::Finish`].
    pub id: String,
    /// The rule list to restore, in the preset format.
    pub preset: String,
    pub done: u64,
    /// Steps whose file was gone, changed or blocked. The rest ran.
    pub skipped: Vec<StepFailure>,
}

/// What to do with an entry that has no footer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recovery {
    /// Put back every step that ran, as an undo entry.
    Rollback,
    /// Run the steps that did not.
    Finish,
}

impl Journal {
    /// Opens `<data_dir>/journal`, creating it if needed. See [`crate::data_dir`].
    pub fn open(data_dir: &Path) -> Result<Self, Error> {
        let dir = data_dir.join("journal");
        std::fs::create_dir_all(&dir).map_err(io_error(&dir))?;
        Ok(Self { dir })
    }

    /// A fresh sortable id for the next apply. Pass it to `build_plan` for the temp names and
    /// then to [`Journal::apply`].
    pub fn new_id(&self) -> String {
        let mut now = Timestamp::now();
        loop {
            let id = format!(
                "{}-{:06}",
                now.strftime("%Y%m%d-%H%M%S"),
                now.subsec_microsecond()
            );
            if !self.path(&id).exists() {
                return id;
            }
            now += SignedDuration::from_micros(1);
        }
    }

    /// Runs `plan` with exclusive renames and an identity check before each step, journaled
    /// as entry `id`. `items` is the batch the plan was built from, `preset` the rule list in
    /// the preset format. The first failing step stops the apply with [`Error::Stopped`].
    pub fn apply<T: Borrow<Item>>(
        &self,
        id: &str,
        items: &[T],
        plan: &[PlanStep],
        preset: &str,
        options: &ApplyOptions,
    ) -> Result<ApplyReport, Error> {
        let mut steps = Vec::with_capacity(plan.len());
        let mut expects = Vec::with_capacity(plan.len());
        let mut renamed = HashSet::new();
        for (index, planned) in plan.iter().enumerate() {
            let item = items
                .get(planned.item)
                .ok_or(Error::NoSuchItem(planned.item))?
                .borrow();
            renamed.insert(planned.item);
            steps.push(Step {
                step: index as u64 + 1,
                from: planned.from.clone(),
                to: planned.to.clone(),
                dev: item.id.dev,
                ino: item.id.ino,
            });
            expects.push(Expect {
                dev: item.id.dev,
                ino: item.id.ino,
                unchanged: (item.kind == ItemKind::File).then_some((item.size, item.modified)),
            });
        }
        let report = ApplyReport {
            steps: steps.len() as u64,
            items: renamed.len() as u64,
        };
        if steps.is_empty() {
            return Ok(report);
        }
        let header = Header {
            v: VERSION,
            id: id.to_owned(),
            created: Timestamp::now(),
            platform: Platform::current(),
            preset: preset.to_owned(),
            items: report.items,
            undoes: None,
        };
        let mut writer = Writer::create(&self.dir, &header, &steps)?;
        run(
            &mut writer,
            steps.iter().zip(expects),
            Policy::Stop,
            options,
        )?;
        self.prune()?;
        Ok(report)
    }

    /// Entries without a footer whose process is gone: interrupted applies, undos or redos.
    /// Newest first. Run before anything that applies.
    pub fn pending_recovery(&self) -> Result<Vec<crate::Entry>, Error> {
        let mut pending = self.history()?;
        pending.retain(|entry| matches!(entry.state, crate::EntryState::Interrupted { .. }));
        Ok(pending)
    }

    /// Resolves an interrupted entry. First works out which steps ran beyond the last written
    /// `done` line by where each file is now, then rolls them back or runs the rest. Temp
    /// names are resolved either way, unless their target was taken meanwhile, which is
    /// reported in [`Outcome::skipped`].
    pub fn recover(
        &self,
        id: &str,
        how: Recovery,
        options: &ApplyOptions,
    ) -> Result<Outcome, Error> {
        let path = self.existing(id)?;
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .map_err(io_error(&path))?;
        if !lock(&file, &path)? {
            return Err(Error::InUse(id.to_owned()));
        }
        let entry = read_entry(&path)?;
        if entry.footer.is_some() {
            return Err(Error::NotInterrupted(id.to_owned()));
        }
        // Drop a line torn by the crash before appending.
        file.set_len(entry.complete_len).map_err(io_error(&path))?;
        let mut writer = Writer::resume(file, path, id)?;
        let ran = steps_that_ran(&entry);
        for ((step, &done), &ran) in entry.steps.iter().zip(&entry.done).zip(&ran) {
            if ran && !done {
                writer.push(&JournalLine::Done(step.step))?;
            }
        }
        match how {
            Recovery::Finish => {
                let remaining = entry
                    .steps
                    .iter()
                    .zip(&ran)
                    .filter(|(_, ran)| !**ran)
                    .map(|(step, _)| (step, replay(step)));
                let result = run(&mut writer, remaining, Policy::Skip, options)?;
                self.prune()?;
                Ok(Outcome {
                    id: id.to_owned(),
                    preset: entry.header.preset,
                    done: result.done,
                    skipped: result.skipped,
                })
            }
            Recovery::Rollback => {
                let footer = match ran.iter().position(|ran| !ran) {
                    None => JournalLine::Complete,
                    Some(index) => JournalLine::Stopped {
                        step: entry.steps[index].step,
                        error: "interrupted".into(),
                    },
                };
                writer.finish(&footer)?;
                drop(writer);
                self.reverse(id, options)
            }
        }
    }

    /// Writes an entry that reverses the `done` steps of `id` in reverse order, skipping and
    /// reporting files that are gone or changed. Shared by undo, redo and rollback.
    pub(crate) fn reverse(&self, id: &str, options: &ApplyOptions) -> Result<Outcome, Error> {
        let entry = read_entry(&self.existing(id)?)?;
        if entry.footer.is_none() {
            return Err(Error::Interrupted(id.to_owned()));
        }
        let steps: Vec<Step> = entry
            .steps
            .iter()
            .zip(&entry.done)
            .filter(|(_, done)| **done)
            .rev()
            .enumerate()
            .map(|(index, (step, _))| Step {
                step: index as u64 + 1,
                from: step.to.clone(),
                to: step.from.clone(),
                dev: step.dev,
                ino: step.ino,
            })
            .collect();
        let items: HashSet<(u64, u64)> = steps.iter().map(|s| (s.dev, s.ino)).collect();
        let header = Header {
            v: VERSION,
            id: self.new_id(),
            created: Timestamp::now(),
            platform: Platform::current(),
            preset: entry.header.preset,
            items: items.len() as u64,
            undoes: Some(id.to_owned()),
        };
        let mut writer = Writer::create(&self.dir, &header, &steps)?;
        let result = run(
            &mut writer,
            steps.iter().map(|step| (step, replay(step))),
            Policy::Skip,
            options,
        )?;
        self.prune()?;
        Ok(Outcome {
            id: header.id,
            preset: header.preset,
            done: result.done,
            skipped: result.skipped,
        })
    }

    pub(crate) fn path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.jsonl"))
    }

    fn existing(&self, id: &str) -> Result<PathBuf, Error> {
        let path = self.path(id);
        if path.is_file() {
            Ok(path)
        } else {
            Err(Error::NotFound(id.to_owned()))
        }
    }

    /// Entry ids, oldest first.
    pub(crate) fn ids(&self) -> Result<Vec<String>, Error> {
        let mut ids = Vec::new();
        for entry in std::fs::read_dir(&self.dir).map_err(io_error(&self.dir))? {
            let path = entry.map_err(io_error(&self.dir))?.path();
            if path.extension().is_some_and(|ext| ext == "jsonl")
                && let Some(id) = path.file_stem().and_then(|stem| stem.to_str())
            {
                ids.push(id.to_owned());
            }
        }
        ids.sort_unstable();
        Ok(ids)
    }
}

/// Replays check identity only: the journal keeps no size or mtime.
fn replay(step: &Step) -> Expect {
    Expect {
        dev: step.dev,
        ino: step.ino,
        unchanged: None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Policy {
    /// Apply: the first failure stops the run.
    Stop,
    /// Undo, redo and recovery: report the failure and go on.
    Skip,
}

struct Ran {
    done: u64,
    skipped: Vec<StepFailure>,
}

/// Runs `tasks` in order, buffering `done` lines, and writes the footer.
fn run<'s>(
    writer: &mut Writer,
    tasks: impl Iterator<Item = (&'s Step, Expect)>,
    policy: Policy,
    options: &ApplyOptions,
) -> Result<Ran, Error> {
    let tasks: Vec<_> = tasks.collect();
    let total = tasks.len() as u64;
    let report = |done| {
        if let Some(progress) = options.progress {
            progress(Progress { done, total });
        }
    };
    let mut ran = Ran {
        done: 0,
        skipped: Vec::new(),
    };
    for (step, expect) in tasks {
        let result =
            check(&step.from, &expect).and_then(|()| rename_exclusive(&step.from, &step.to));
        if let Err(reason) = result {
            let failure = StepFailure {
                step: step.step,
                from: step.from.clone(),
                to: step.to.clone(),
                reason,
            };
            if policy == Policy::Skip {
                ran.skipped.push(failure);
                continue;
            }
            writer.finish(&JournalLine::Stopped {
                step: step.step,
                error: failure.reason.to_string(),
            })?;
            report(ran.done);
            return Err(Error::Stopped {
                id: writer.id.clone(),
                done: ran.done,
                failure,
            });
        }
        writer.push(&JournalLine::Done(step.step))?;
        ran.done += 1;
        if options.crash_after == Some(ran.done) {
            return Err(Error::Crashed(ran.done));
        }
        if ran.done.is_multiple_of(FLUSH_EVERY) {
            writer.flush()?;
            report(ran.done);
        }
    }
    writer.finish(&JournalLine::Complete)?;
    report(ran.done);
    Ok(ran)
}

/// Which steps of an interrupted entry ran. Steps run in order, so past the last written
/// `done` line the last step whose file sits at its exact target name marks where the run
/// got to. Scanning from the end keeps every folder path valid: a folder is renamed after
/// its contents, so while its own step has not run its path is current.
fn steps_that_ran(entry: &Parsed) -> Vec<bool> {
    let mut ran = entry.done.clone();
    let start = entry
        .done
        .iter()
        .rposition(|done| *done)
        .map_or(0, |i| i + 1);
    let mut folders: HashMap<&Path, HashMap<u64, OsString>> = HashMap::new();
    for index in (start..entry.steps.len()).rev() {
        let step = &entry.steps[index];
        let (Some(folder), Some(name)) = (step.to.parent(), step.to.file_name()) else {
            continue;
        };
        let names = folders.entry(folder).or_insert_with(|| inodes(folder));
        if names.get(&step.ino).is_some_and(|found| found == name) {
            ran[start..=index].fill(true);
            break;
        }
    }
    ran
}

/// Items of an interrupted entry with at least one step that ran, by where the files are now.
pub(crate) fn items_that_ran(path: &Path) -> Result<u64, Error> {
    let entry = read_entry(path)?;
    let ran = steps_that_ran(&entry);
    let items: HashSet<(u64, u64)> = entry
        .steps
        .iter()
        .zip(ran)
        .filter(|(_, ran)| *ran)
        .map(|(step, _)| (step.dev, step.ino))
        .collect();
    Ok(items.len() as u64)
}

/// Entry names by inode, as stored (exact case and Unicode form).
fn inodes(folder: &Path) -> HashMap<u64, OsString> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return HashMap::new();
    };
    entries
        .filter_map(Result::ok)
        .map(|entry| (entry.ino(), entry.file_name()))
        .collect()
}

/// Appends lines to one entry. Holds an exclusive lock on the file, so other processes see
/// the entry as in use rather than interrupted.
struct Writer {
    file: File,
    path: PathBuf,
    id: String,
    buf: Vec<u8>,
}

impl Writer {
    /// Creates `<id>.jsonl` with the header and every plan line, fsynced with its folder
    /// before the first rename.
    fn create(dir: &Path, header: &Header, steps: &[Step]) -> Result<Self, Error> {
        let path = dir.join(format!("{}.jsonl", header.id));
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(io_error(&path))?;
        if !lock(&file, &path)? {
            return Err(Error::InUse(header.id.clone()));
        }
        let mut writer = Self {
            file,
            path,
            id: header.id.clone(),
            buf: Vec::with_capacity(steps.len() * 160),
        };
        writer.push(&JournalLine::Header(header.clone()))?;
        for step in steps {
            writer.push(&JournalLine::Plan(step.clone()))?;
        }
        writer.flush()?;
        writer.sync()?;
        File::open(dir)
            .and_then(|dir| dir.sync_all())
            .map_err(io_error(dir))?;
        Ok(writer)
    }

    /// Appends to an entry already locked and truncated to its last complete line.
    fn resume(mut file: File, path: PathBuf, id: &str) -> Result<Self, Error> {
        file.seek(SeekFrom::End(0)).map_err(io_error(&path))?;
        Ok(Self {
            file,
            path,
            id: id.to_owned(),
            buf: Vec::new(),
        })
    }

    fn push(&mut self, line: &JournalLine) -> Result<(), Error> {
        self.buf.extend_from_slice(line.to_json()?.as_bytes());
        self.buf.push(b'\n');
        Ok(())
    }

    fn flush(&mut self) -> Result<(), Error> {
        self.file
            .write_all(&self.buf)
            .map_err(io_error(&self.path))?;
        self.buf.clear();
        Ok(())
    }

    fn sync(&self) -> Result<(), Error> {
        self.file.sync_all().map_err(io_error(&self.path))
    }

    fn finish(&mut self, footer: &JournalLine) -> Result<(), Error> {
        self.push(footer)?;
        self.flush()?;
        self.sync()
    }
}

/// Takes the entry's exclusive lock without waiting. `false` when another process holds it.
fn lock(file: &File, path: &Path) -> Result<bool, Error> {
    match file.try_lock() {
        Ok(()) => Ok(true),
        Err(TryLockError::WouldBlock) => Ok(false),
        Err(TryLockError::Error(error)) => Err(io_error(path)(error)),
    }
}

/// Whether another process holds the entry's lock, i.e. is still writing it.
pub(crate) fn in_use(path: &Path) -> Result<bool, Error> {
    let file = File::open(path).map_err(io_error(path))?;
    Ok(!lock(&file, path)?)
}

pub(crate) enum Footer {
    Complete,
    Stopped { step: u64, error: String },
}

/// A whole entry.
pub(crate) struct Parsed {
    pub header: Header,
    pub steps: Vec<Step>,
    /// Per step, whether its `done` line was written.
    pub done: Vec<bool>,
    pub footer: Option<Footer>,
    /// Bytes up to the end of the last complete line.
    pub complete_len: u64,
}

pub(crate) fn read_entry(path: &Path) -> Result<Parsed, Error> {
    let file = File::open(path).map_err(io_error(path))?;
    let mut reader = BufReader::new(file);
    let mut line = String::new();
    let mut header = None;
    let mut steps = Vec::new();
    let mut done = Vec::new();
    let mut footer = None;
    let mut complete_len = 0;
    for number in 1.. {
        line.clear();
        let read = reader.read_line(&mut line).map_err(io_error(path))?;
        if read == 0 || !line.ends_with('\n') {
            break;
        }
        let corrupt = |message: String| Error::Corrupt {
            path: path.to_owned(),
            line: number,
            message,
        };
        let parsed = JournalLine::parse(line.trim_end()).map_err(|e| corrupt(e.to_string()))?;
        match (parsed, &header) {
            (JournalLine::Header(h), None) => header = Some(h),
            (_, None) => return Err(corrupt("the first line is not a header".into())),
            (JournalLine::Header(_), Some(_)) => return Err(corrupt("a second header".into())),
            (JournalLine::Plan(step), _) => {
                steps.push(step);
                done.push(false);
            }
            (JournalLine::Done(n), _) => {
                let slot = n
                    .checked_sub(1)
                    .and_then(|i| done.get_mut(i as usize))
                    .ok_or_else(|| corrupt(format!("`done` names step {n}, not in the plan")))?;
                *slot = true;
            }
            (JournalLine::Complete, _) => footer = Some(Footer::Complete),
            (JournalLine::Stopped { step, error }, _) => {
                footer = Some(Footer::Stopped { step, error })
            }
        }
        complete_len += read as u64;
    }
    let header = header.ok_or_else(|| Error::Corrupt {
        path: path.to_owned(),
        line: 1,
        message: "no header".into(),
    })?;
    Ok(Parsed {
        header,
        steps,
        done,
        footer,
        complete_len,
    })
}

/// The header and footer of an entry, reading only its first line and its tail. `None` for a
/// file whose header was never written.
pub(crate) fn read_summary(path: &Path) -> Result<Option<(Header, Option<Footer>)>, Error> {
    let mut file = File::open(path).map_err(io_error(path))?;
    let mut first = String::new();
    BufReader::new(&mut file)
        .read_line(&mut first)
        .map_err(io_error(path))?;
    if !first.ends_with('\n') {
        return Ok(None);
    }
    let header = match JournalLine::parse(first.trim_end()) {
        Ok(JournalLine::Header(header)) => header,
        _ => {
            return Err(Error::Corrupt {
                path: path.to_owned(),
                line: 1,
                message: "the first line is not a header".into(),
            });
        }
    };
    // A footer is short; the tail holds it whole.
    let len = file.metadata().map_err(io_error(path))?.len();
    let start = len.saturating_sub(4096).max(first.len() as u64);
    file.seek(SeekFrom::Start(start)).map_err(io_error(path))?;
    let mut tail = Vec::new();
    file.read_to_end(&mut tail).map_err(io_error(path))?;
    let footer = tail
        .strip_suffix(b"\n")
        .map(|body| body.rsplit(|&b| b == b'\n').next().unwrap_or(body))
        .and_then(|last| std::str::from_utf8(last).ok())
        .and_then(|last| match JournalLine::parse(last) {
            Ok(JournalLine::Complete) => Some(Footer::Complete),
            Ok(JournalLine::Stopped { step, error }) => Some(Footer::Stopped { step, error }),
            _ => None,
        });
    Ok(Some((header, footer)))
}

pub(crate) fn io_error(path: &Path) -> impl FnOnce(io::Error) -> Error + '_ {
    move |source| Error::Io {
        path: path.to_owned(),
        source,
    }
}
