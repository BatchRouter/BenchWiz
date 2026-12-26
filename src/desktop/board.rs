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
const HISTORY: &str = if cfg!(debug_assertions) {
    "history-v1-debug.json"
} else {
    "history-v1.json"
};
const LOCK: &str = "history.lock";
const SESSION: &str = "hardware.lock";

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
enum Suite {
    #[default]
    #[cfg_attr(debug_assertions, serde(rename = "benchwiz-hardware-v1-debug"))]
    #[cfg_attr(not(debug_assertions), serde(rename = "benchwiz-hardware-v1"))]
    V1,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Run {
    pub name: String,
    pub cpu: String,
    pub gpu: String,
    pub ram_gib: u32,
    pub at: u64,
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

fn valid_label(text: &str, limit: usize) -> bool {
    !text.trim().is_empty()
        && text.chars().count() <= limit
        && !text.chars().any(|c| {
            c.is_control() || matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
}

impl Run {
    pub fn new(
        name: String,
        cpu: String,
        gpu: String,
        ram_gib: u32,
        values: [Option<f64>; 10],
    ) -> Self {
        let name = name.trim();
        Self {
            name: if name.is_empty() { "Local" } else { name }.to_owned(),
            cpu,
            gpu,
            ram_gib,
            at: now(),
            values,
            imported: false,
        }
    }

    fn validate(&self) -> Result<(), String> {
        if !valid_label(&self.name, 48) {
            return Err("Use a profile name with 1–48 printable characters.".into());
        }
        if !valid_label(&self.cpu, 160) || !valid_label(&self.gpu, 160) {
            return Err("CPU and GPU names must each contain 1–160 printable characters.".into());
        }
        if self.at == 0 || self.at > 253_402_300_799 || self.ram_gib > 1_048_576 {
            return Err("Invalid run date or memory capacity.".into());
        }
        if self.values.iter().all(Option::is_none) {
            return Err("This run has no measurements.".into());
        }
        for (index, value) in self.values.iter().enumerate() {
            if let Some(rate) = value
                && !(0.000_001..=10_000.).contains(&(rate / BASE[index]))
            {
                return Err(format!(
                    "Invalid or out-of-range measurement {}.",
                    index + 1
                ));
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
        let mut product = 1.;
        for index in 0..GROUPS.len() {
            product *= self.ratio(index)?;
        }
        Some(points(product.sqrt().sqrt()))
    }

    pub fn export(&self, path: &Path) -> Result<(), String> {
        self.validate()?;
        if path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| {
                name.eq_ignore_ascii_case("history-v1.json")
                    || name.eq_ignore_ascii_case("history-v1-debug.json")
                    || name.eq_ignore_ascii_case(LOCK)
                    || name.eq_ignore_ascii_case(SESSION)
            })
        {
            return Err(
                "This filename is reserved for history. Choose another, such as result.json."
                    .into(),
            );
        }
        let share = Share {
            suite: Suite::V1,
            run: self.clone(),
        };
        save(path, &share)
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

    fn load_from(path: &Path) -> Result<Self, String> {
        let mut board: Self = match File::open(path) {
            Ok(file) => read(file, path, 4 * 1024 * 1024)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(error) => return Err(format!("Cannot open {}. {error}", path.display())),
        };
        if board.runs.len() > MAX_RUNS {
            return Err("History exceeds the 1,000-run limit.".into());
        }
        for run in &board.runs {
            run.validate()?;
        }
        board.runs.sort_by_key(|run| Reverse(run.at));
        board.path = Some(path.to_owned());
        Ok(board)
    }

    pub fn ranking(&self) -> Vec<usize> {
        let mut scores: Vec<_> = self
            .runs
            .iter()
            .enumerate()
            .filter_map(|(index, run)| Some((Reverse(run.score()?), index)))
            .collect();
        scores.sort_unstable();
        scores.into_iter().map(|(_, index)| index).collect()
    }

    pub fn add(&mut self, run: Run) -> Result<(), String> {
        run.validate()?;
        self.update(|runs| {
            if runs.iter().any(|saved| {
                saved.at == run.at
                    && saved.name == run.name
                    && saved.cpu == run.cpu
                    && saved.gpu == run.gpu
                    && saved.ram_gib == run.ram_gib
                    && saved.values == run.values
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
        let Share { mut run, .. } = read(file, path, 16 * 1024)?;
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
        save(&path, &current)?;
        *self = current;
        Ok(())
    }
}

fn history_path() -> Result<PathBuf, String> {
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

fn read<T: serde::de::DeserializeOwned>(file: File, path: &Path, limit: u64) -> Result<T, String> {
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
        .map_err(|error| format!("Invalid BenchWiz v1 file {}. {error}", path.display()))
}

fn save(path: &Path, value: &impl Serialize) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let write = || -> io::Result<()> {
        let mut staged = tempfile::NamedTempFile::new_in(parent)?;
        let bytes = serde_json::to_vec_pretty(value)?;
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
