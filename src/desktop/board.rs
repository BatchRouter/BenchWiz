//! Offline comparisons. Change the suite ID and history filename whenever the
//! workloads, measurement protocol, references or score formula change.
use std::cmp::Reverse;
use std::env;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

pub const UNITS: [&str; 10] = [
    "Mops/s", "Mops/s", "MP/s", "GB/s", "M/s", "MB/s", "MB/s", "FPS", "FPS", "FPS",
];
pub const BASE: [f64; 10] = [4000., 32000., 1400., 16., 7., 1000., 2000., 60., 60., 60.];
const GROUPS: [std::ops::Range<usize>; 4] = [0..3, 3..5, 5..7, 7..10];
const MAX_RUNS: usize = 1000;
const MAX_HISTORY_BYTES: u64 = 4 * 1024 * 1024;
const MAX_SHARE_BYTES: u64 = 16 * 1024;
const LEGACY_HISTORY: &str = if cfg!(debug_assertions) {
    "history-v2-debug.json"
} else {
    "history-v2.json"
};
const HISTORY: &str = if cfg!(debug_assertions) {
    "history-v3-debug.json"
} else {
    "history-v3.json"
};
const LOCK: &str = "history.lock";
const SESSION: &str = "hardware.lock";

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
enum Suite {
    #[cfg_attr(debug_assertions, serde(rename = "benchwiz-hardware-v2-debug"))]
    #[cfg_attr(not(debug_assertions), serde(rename = "benchwiz-hardware-v2"))]
    V2,
    #[default]
    #[cfg_attr(debug_assertions, serde(rename = "benchwiz-hardware-v3-debug"))]
    #[cfg_attr(not(debug_assertions), serde(rename = "benchwiz-hardware-v3"))]
    V3,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Preset {
    #[serde(rename = "1080p")]
    Hd,
    #[default]
    #[serde(rename = "1440p")]
    Qhd,
    #[serde(rename = "4K")]
    Ultra,
    Extreme,
}

impl Preset {
    pub const ALL: [Self; 4] = [Self::Hd, Self::Qhd, Self::Ultra, Self::Extreme];

    pub fn label(self) -> &'static str {
        match self {
            Self::Hd => "1080p",
            Self::Qhd => "1440p",
            Self::Ultra => "4K",
            Self::Extreme => "Extreme",
        }
    }

    pub fn resolution(self) -> [u32; 2] {
        match self {
            Self::Hd => [1920, 1080],
            Self::Qhd => [2560, 1440],
            Self::Ultra | Self::Extreme => [3840, 2160],
        }
    }

    pub fn seconds(self) -> u32 {
        match self {
            Self::Extreme => 20,
            _ => 8,
        }
    }

    // Keep shares of the original three workloads readable in BenchWiz 0.4.0.
    fn suite(self) -> Suite {
        match self {
            Self::Extreme => Suite::V3,
            _ => Suite::V2,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Run {
    pub name: String,
    pub cpu: String,
    pub gpu: String,
    pub ram_gib: u32,
    pub at: u64,
    pub preset: Preset,
    pub selected: [bool; 10],
    pub passes: Vec<[Option<f64>; 10]>,
    // Rebuild medians from the original rates on every load and import.
    #[serde(skip)]
    pub values: [Option<f64>; 10],
    #[serde(default)]
    pub imported: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Share {
    suite: Suite,
    run: Run,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

// Use the history format's rate bounds while collecting passes as well as on import.
pub(super) fn valid_rate(index: usize, rate: f64) -> bool {
    (0.000_001..=10_000.).contains(&(rate / BASE[index]))
}

fn valid_label(text: &str, limit: usize) -> bool {
    !text.trim().is_empty()
        && text.chars().count() <= limit
        && !text.chars().any(wiz_base::terminal::misleading)
}

/// Earlier versions accepted these direction marks. A history that has them
/// still loads, without them.
fn drop_old_marks(text: &mut String) {
    let kept = text.replace(['\u{61c}', '\u{200e}', '\u{200f}'], "");
    if kept != *text {
        *text = if kept.trim().is_empty() {
            "Unnamed".into()
        } else {
            kept
        };
    }
}

impl Run {
    pub fn new(
        name: String,
        cpu: String,
        gpu: String,
        ram_gib: u32,
        preset: Preset,
        selected: [bool; 10],
        passes: Vec<[Option<f64>; 10]>,
    ) -> Self {
        let name = name.trim();
        let mut run = Self {
            name: if name.is_empty() { "Local" } else { name }.to_owned(),
            cpu,
            gpu,
            ram_gib,
            at: now(),
            preset,
            selected,
            passes,
            values: [None; 10],
            imported: false,
        };
        run.summarize();
        run
    }

    pub(super) fn summarize(&mut self) {
        self.values = std::array::from_fn(|i| {
            if !self.selected[i] || !matches!(self.passes.len(), 1 | 3 | 5) {
                return None;
            }
            let mut rates = [0.; 5];
            for (slot, pass) in rates.iter_mut().zip(&self.passes) {
                *slot = pass[i].filter(|&rate| valid_rate(i, rate))?;
            }
            let measured = &mut rates[..self.passes.len()];
            measured.sort_unstable_by(f64::total_cmp);
            Some(measured[measured.len() / 2])
        });
    }

    pub fn consistency(&self, index: usize) -> Option<f64> {
        if self.passes.len() < 2 || self.values.get(index)?.is_none() {
            return None;
        }
        let mut worst = f64::INFINITY;
        let mut best = 0_f64;
        for pass in &self.passes {
            let rate = pass[index]?;
            worst = worst.min(rate);
            best = best.max(rate);
        }
        Some(100. * (worst / best))
    }

    pub(super) fn validate(&self) -> Result<(), String> {
        if !valid_label(&self.name, 48) {
            return Err("Use a profile name with 1–48 printable characters.".into());
        }
        if !valid_label(&self.cpu, 160) || !valid_label(&self.gpu, 160) {
            return Err("CPU and GPU names must each contain 1–160 printable characters.".into());
        }
        if self.at == 0 || self.at > 253_402_300_799 || self.ram_gib > 1_048_576 {
            return Err("Invalid run date or memory capacity.".into());
        }
        if !matches!(self.passes.len(), 1 | 3 | 5) {
            return Err("Choose 1, 3 or 5 benchmark passes.".into());
        }
        if self.passes.iter().flatten().all(Option::is_none) {
            return Err("This run has no measurements.".into());
        }
        for (pass, rates) in self.passes.iter().enumerate() {
            for (index, value) in rates.iter().enumerate() {
                if let Some(rate) = value
                    && (!self.selected[index] || !valid_rate(index, *rate))
                {
                    return Err(format!(
                        "Invalid measurement {} in pass {}.",
                        index + 1,
                        pass + 1
                    ));
                }
            }
        }
        Ok(())
    }

    // Keep unrounded ratios until display. Each category carries 25% of the
    // overall score, regardless of how many measurements it contains.
    fn ratio(&self, index: usize) -> Option<f64> {
        let jobs = GROUPS.get(index)?.clone();
        let count = jobs.len();
        let mut product = 1.;
        for job in jobs {
            let ratio = self.values[job]? / BASE[job];
            if !(0.000_001..=10_000.).contains(&ratio) {
                return None;
            }
            product *= ratio;
        }
        Some(product.powf(1. / count as f64))
    }

    pub fn group(&self, index: usize) -> Option<u32> {
        Some(points(self.ratio(index)?))
    }

    pub fn score(&self) -> Option<u32> {
        if self.passes.iter().flatten().any(Option::is_none) {
            return None;
        }
        let mut product = 1.;
        for index in 0..GROUPS.len() {
            product *= self.ratio(index)?;
        }
        Some(points(product.sqrt().sqrt()))
    }

    pub fn export(&self, path: &Path) -> Result<(), String> {
        self.validate()?;
        check_export_path(path)?;
        let share = Share {
            suite: self.preset.suite(),
            run: self.clone(),
        };
        save(path, &share, MAX_SHARE_BYTES)
    }
}

fn points(ratio: f64) -> u32 {
    (1000. * ratio).round().max(1.) as u32
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Board {
    suite: Suite,
    pub runs: Vec<Run>,
    #[serde(skip)]
    path: Option<PathBuf>,
}

impl Board {
    // A lifetime separate from the history transaction prevents two BenchWiz
    // windows in one profile from measuring the same machine simultaneously.
    pub fn reserve_hardware(&self) -> Result<File, String> {
        let path = match &self.path {
            Some(path) => path.clone(),
            None => history_path()?,
        };
        let dir = path.parent().ok_or("Missing history directory.")?;
        fs::create_dir_all(dir).map_err(|e| format!("Cannot create the session directory. {e}"))?;
        let file = File::options()
            .create(true)
            .write(true)
            .truncate(false)
            .open(dir.join(SESSION))
            .map_err(|e| format!("Cannot open the session lock. {e}"))?;
        file.try_lock().map_err(|e| {
            format!("Cannot reserve hardware. Check for another running benchmark. {e}")
        })?;
        Ok(file)
    }

    pub fn load() -> Result<Self, String> {
        Self::load_from(&history_path()?)
    }

    fn read_history(path: &Path, expected: Suite) -> Result<Option<Self>, String> {
        let board: Self = match File::open(path) {
            Ok(file) => read(file, path, MAX_HISTORY_BYTES)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("Cannot open {}. {error}", path.display())),
        };
        if board.suite != expected
            || (expected == Suite::V2 && board.runs.iter().any(|run| run.preset == Preset::Extreme))
        {
            return Err(format!(
                "Incompatible benchmark history in {}.",
                path.display()
            ));
        }
        Ok(Some(board))
    }

    fn load_from(path: &Path) -> Result<Self, String> {
        // Defer migration to the first successful, locked save. Leave the v2
        // file intact for older releases and never mask a corrupt v3 history.
        let mut board = match Self::read_history(path, Suite::V3)? {
            Some(board) => board,
            None => Self::read_history(&path.with_file_name(LEGACY_HISTORY), Suite::V2)?
                .unwrap_or_default(),
        };
        board.suite = Suite::V3;
        if board.runs.len() > MAX_RUNS {
            return Err("History exceeds the 1,000-run limit.".into());
        }
        for run in &mut board.runs {
            drop_old_marks(&mut run.name);
            drop_old_marks(&mut run.cpu);
            drop_old_marks(&mut run.gpu);
            run.validate()?;
            run.summarize();
        }
        board.runs.sort_by_key(|run| Reverse(run.at));
        board.path = Some(path.to_owned());
        Ok(board)
    }

    pub fn ranking(&self, preset: Preset, passes: usize) -> Vec<usize> {
        let mut scores: Vec<_> = self
            .runs
            .iter()
            .enumerate()
            .filter(|(_, run)| run.preset == preset && run.passes.len() == passes)
            .filter_map(|(index, run)| Some((Reverse(run.score()?), index)))
            .collect();
        scores.sort_unstable();
        scores.into_iter().map(|(_, index)| index).collect()
    }

    pub fn add(&mut self, mut run: Run) -> Result<(), String> {
        run.validate()?;
        run.summarize();
        self.update(|runs| {
            if runs.iter().any(|saved| {
                saved.at == run.at
                    && saved.name == run.name
                    && saved.cpu == run.cpu
                    && saved.gpu == run.gpu
                    && saved.ram_gib == run.ram_gib
                    && saved.preset == run.preset
                    && saved.selected == run.selected
                    && saved.passes == run.passes
            }) {
                return Err("This run is already in your history.".into());
            }
            if runs.len() >= MAX_RUNS {
                return Err("History is full. Remove a run before adding another.".into());
            }
            let index = runs.partition_point(|saved| saved.at > run.at);
            runs.insert(index, run);
            Ok(())
        })
    }

    pub fn import(&mut self, path: &Path) -> Result<(), String> {
        let file =
            File::open(path).map_err(|error| format!("Cannot open {}. {error}", path.display()))?;
        let Share { suite, mut run } = read(file, path, MAX_SHARE_BYTES)?;
        if suite != run.preset.suite() {
            return Err("The result's benchmark version does not match its GPU preset.".into());
        }
        // A sender can edit any JSON field. Never trust a claim of local origin.
        run.imported = true;
        self.add(run)
    }

    pub fn remove(&mut self, index: usize) -> Result<(), String> {
        self.update(|runs| {
            if index >= runs.len() {
                return Err("That run is no longer available.".into());
            }
            runs.remove(index);
            Ok(())
        })
    }

    // The lock survives replacement of the JSON file and is released by the OS
    // on exit. A stale UI index must never remove another instance's result.
    fn update(
        &mut self,
        change: impl FnOnce(&mut Vec<Run>) -> Result<(), String>,
    ) -> Result<(), String> {
        let path = match &self.path {
            Some(path) => path.clone(),
            None => history_path()?,
        };
        let dir = path.parent().ok_or("Missing history directory.")?;
        fs::create_dir_all(dir)
            .map_err(|error| format!("Cannot create {}. {error}", dir.display()))?;
        let lock = File::options()
            .create(true)
            .write(true)
            .truncate(false)
            .open(dir.join(LOCK))
            .map_err(|error| format!("Cannot open the history lock. {error}"))?;
        lock.try_lock()
            .map_err(|error| format!("History is busy. Retry saving. {error}"))?;
        let mut current = Self::load_from(&path)?;
        if current.runs != self.runs {
            return Err("Another BenchWiz window changed history. Reload it and retry.".into());
        }
        change(&mut current.runs)?;
        save(&path, &current, MAX_HISTORY_BYTES)?;
        *self = current;
        Ok(())
    }
}

pub(super) fn history_path() -> Result<PathBuf, String> {
    #[cfg(windows)]
    let root = env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let root = env::home_dir().map(|home| home.join("Library/Application Support"));
    #[cfg(not(any(windows, target_os = "macos")))]
    let root = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| env::home_dir().map(|home| home.join(".local/share")));
    let root = root
        .filter(|path| path.is_absolute())
        .ok_or("Cannot find the local data directory.")?;
    Ok(root.join("BenchWiz").join(HISTORY))
}

pub(super) fn read<T: serde::de::DeserializeOwned>(
    file: File,
    path: &Path,
    limit: u64,
) -> Result<T, String> {
    if !file
        .metadata()
        .map_err(|error| error.to_string())?
        .is_file()
    {
        return Err("Select a regular BenchWiz JSON file.".into());
    }
    let mut bytes = Vec::new();
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("Cannot read {}. {error}", path.display()))?;
    if bytes.len() as u64 > limit {
        return Err(format!(
            "{} exceeds the {} KiB limit.",
            path.display(),
            limit / 1024
        ));
    }
    serde_json::from_slice(&bytes)
        .map_err(|error| format!("Invalid BenchWiz file {}. {error}", path.display()))
}

pub(super) fn check_export_path(path: &Path) -> Result<(), String> {
    let reserved = |path: &Path| {
        let Some(name) = path.file_name() else {
            return true;
        };
        // Windows also accepts trailing dots/spaces and named data streams.
        let name = name.to_string_lossy();
        let name = name
            .split(':')
            .next()
            .unwrap_or_default()
            .trim_end_matches(['.', ' '])
            .to_ascii_lowercase();
        name.starts_with("history-v") || name.starts_with("advanced-v") || name.ends_with(".lock")
    };
    if reserved(path) || path.canonicalize().is_ok_and(|target| reserved(&target)) {
        return Err(
            "This filename is reserved for history. Choose another, such as result.json.".into(),
        );
    }
    Ok(())
}

pub(super) fn save(path: &Path, value: &impl Serialize, limit: u64) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let write = || -> io::Result<()> {
        let mut staged = tempfile::NamedTempFile::new_in(parent)?;
        // JSON escaping can expand error and adapter labels. Never replace
        // readable history with a file that exceeds its own reader's limit.
        let bytes = serde_json::to_vec_pretty(value)?;
        if bytes.len() as u64 > limit {
            return Err(io::Error::other(format!(
                "The result exceeds the {} KiB limit.",
                limit / 1024
            )));
        }
        staged.write_all(&bytes)?;
        staged.as_file().sync_all()?;
        staged.persist(path)?;
        Ok(())
    };
    write().map_err(|error| format!("Cannot save {}. {error}", path.display()))
}

#[cfg(test)]
#[path = "board/tests.rs"]
mod tests;
