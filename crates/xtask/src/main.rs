use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use xtask::fixtures::{self, Set};
use xtask::targets;

#[derive(Parser)]
#[command(about = "NameChanger workspace tasks")]
struct Cli {
    #[command(subcommand)]
    task: Task,
}

#[derive(Subcommand)]
enum Task {
    /// Write the generated fixture trees and their manifests.
    Fixtures {
        /// Which set to write; `all` writes every set.
        #[arg(value_enum, default_value = "all")]
        set: Which,
        /// Parent folder of the set trees. Default: `.demo/` in the workspace for demo,
        /// `$HOME/.cache/namechanger-fixtures/` for correctness and capacity.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Measure every target in the technical briefing. Run it on a release build, after
    /// `scripts/bundle.sh` for the sizes.
    Bench {
        /// Write the measures as JSON lines to this file.
        #[arg(long)]
        out: Option<PathBuf>,
        /// Print the change against the JSON lines of an earlier run.
        #[arg(long)]
        compare: Option<PathBuf>,
        /// With --compare, fail when a measure is worse by more than this many percent.
        #[arg(long, value_name = "PERCENT", requires = "compare")]
        fail_over: Option<f64>,
        /// The app binary to launch. Default: the release namechanger-app next to xtask.
        #[arg(long)]
        app: Option<PathBuf>,
    },
    /// Check that the app's English and German catalogs have the same keys.
    Locales,
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum Which {
    Correctness,
    Demo,
    Capacity,
    All,
}

fn main() -> ExitCode {
    let (set, out) = match Cli::parse().task {
        Task::Fixtures { set, out } => (set, out),
        Task::Bench {
            out,
            compare,
            fail_over,
            app,
        } => {
            let options = targets::Options {
                out,
                compare,
                fail_over,
                app,
            };
            return match targets::run(&options) {
                Ok(true) => ExitCode::SUCCESS,
                Ok(false) => ExitCode::FAILURE,
                Err(error) => {
                    eprintln!("bench: {error}");
                    ExitCode::FAILURE
                }
            };
        }
        Task::Locales => return xtask::locales::run(),
    };
    let sets = match set {
        Which::Correctness => vec![Set::Correctness],
        Which::Demo => vec![Set::Demo],
        Which::Capacity => vec![Set::Capacity],
        Which::All => Set::ALL.to_vec(),
    };
    for set in sets {
        let Some(out) = out.clone().or_else(|| default_out(set)) else {
            eprintln!("HOME is not set, pass --out");
            return ExitCode::FAILURE;
        };
        match fixtures::generate(set, &out) {
            Ok(done) => println!(
                "{:<12} {}  {:>6} entries  {:>6.2} s  {}",
                set.name(),
                done.digest,
                done.entries,
                done.elapsed.as_secs_f64(),
                done.root.display()
            ),
            Err(error) => {
                eprintln!("{}: {error}", set.name());
                return ExitCode::FAILURE;
            }
        }
    }
    ExitCode::SUCCESS
}

fn default_out(set: Set) -> Option<PathBuf> {
    match set {
        Set::Demo => Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .map(|workspace| workspace.join(".demo")),
        Set::Correctness | Set::Capacity => std::env::var_os("HOME")
            .map(|home| PathBuf::from(home).join(".cache/namechanger-fixtures")),
    }
}
