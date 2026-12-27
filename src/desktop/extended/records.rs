use super::{TESTS, Test};
use crate::desktop::board::{Run, check_export_path, history_path, read, save};
use serde::{Deserialize, Deserializer, Serialize};
use std::fs::{self, File};
use std::path::Path;

const MAX_REPORTS: usize = 100;
const MAX_ARCHIVE_BYTES: u64 = 32 * 1024 * 1024;
const FILE: &str = if cfg!(debug_assertions) {
    "advanced-v1-debug.json"
} else {
    "advanced-v1.json"
};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultRow {
    pub test: Test,
    pub samples: Vec<f64>,
    pub detail: String,
    pub error: Option<String>,
}
impl ResultRow {
    pub fn new(test: Test) -> Self {
        Self {
            test,
            samples: Vec::new(),
            detail: String::new(),
            error: None,
        }
    }
    fn valid_samples(&self) -> bool {
        let reference = self.test.spec().reference;
        self.samples.iter().all(|&rate| {
            rate > 0. && rate <= 1e12 && rate / reference * 1000. <= f64::from(u32::MAX)
        })
    }

    pub fn rate(&self) -> Option<f64> {
        if self.error.is_some() || !matches!(self.samples.len(), 1 | 3 | 5) || !self.valid_samples()
        {
            return None;
        }
        let mut v = self.samples.clone();
        v.sort_by(f64::total_cmp);
        Some(v[v.len() / 2])
    }
    pub fn points(&self) -> Option<u32> {
        Some(
            (self.rate()? / self.test.spec().reference * 1000.)
                .round()
                .max(1.) as u32,
        )
    }
}

// Standard medians are derived, so the JSON only includes the raw passes.
// Rebuild them for both archive loads and stand-alone report round trips.
fn read_standard<'de, D: Deserializer<'de>>(input: D) -> Result<Option<Run>, D::Error> {
    let mut standard = Option::<Run>::deserialize(input)?;
    if let Some(run) = &mut standard {
        run.summarize();
    }
    Ok(standard)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    #[serde(default, deserialize_with = "read_standard")]
    pub standard: Option<Run>,
    pub at: u64,
    pub name: String,
    pub cpu: String,
    pub passes: usize,
    pub rows: Vec<ResultRow>,
}

impl Report {
    pub fn total(&self) -> Option<u32> {
        let standard = f64::from(self.standard.as_ref()?.score()?);
        let advanced = f64::from(self.score(false)?);
        Some((standard * advanced).sqrt().round() as u32)
    }
    pub fn count(&self) -> usize {
        self.rows
            .iter()
            .filter(|r| r.samples.len() == self.passes && r.rate().is_some())
            .count()
    }
    // All eight graphics and compute workloads are required. No partial score
    // inflation for a card that skipped a difficult workload.
    pub fn score(&self, graphics_only: bool) -> Option<u32> {
        self.validate().ok()?;
        let mut logs = 0.;
        let mut count = 0;
        for &test in TESTS {
            let spec = test.spec();
            if graphics_only && spec.group > 1 {
                continue;
            }
            let rate = self.rows.iter().find(|r| r.test == test)?.rate()?;
            logs += (rate / spec.reference).ln();
            count += 1;
        }
        Some(((logs / count as f64).exp() * 1000.).round().max(1.) as u32)
    }
    pub fn validate(&self) -> Result<(), String> {
        if let Some(run) = &self.standard {
            run.validate()?;
            if run.passes.len() != self.passes || !run.selected.iter().all(|v| *v) || run.imported {
                return Err("Invalid combined report".into());
            }
        }
        if !(1..=253_402_300_799).contains(&self.at)
            || self.rows.is_empty()
            || self.rows.len() > TESTS.len()
            || !matches!(self.passes, 1 | 3 | 5)
            || self.name.trim().is_empty()
            || self.name.len() > 512
            || self.cpu.trim().is_empty()
            || self.cpu.len() > 1024
        {
            return Err("Invalid advanced report".into());
        }
        for (i, r) in self.rows.iter().enumerate() {
            if self.rows[..i].iter().any(|a| a.test == r.test)
                || r.samples.len() > self.passes
                || (r.error.is_none() && r.samples.len() != self.passes)
                || !r.valid_samples()
                || r.detail.len() > 4096
                || r.error.as_ref().is_some_and(|s| s.len() > 4096)
            {
                return Err("Invalid advanced measurements".into());
            }
        }
        Ok(())
    }
    pub fn export(&self, path: &Path) -> Result<(), String> {
        check_export_path(path)?;
        self.validate()?;
        let suite = if cfg!(debug_assertions) {
            "advanced-v1-debug"
        } else {
            "advanced-v1"
        };
        save(
            path,
            &serde_json::json!({
                "suite": suite,
                "measurements": self,
                "standard_score": self.standard.as_ref().and_then(Run::score),
                "graphics_score": self.score(true),
                "advanced_score": self.score(false),
                "combined_score": self.total()
            }),
            MAX_ARCHIVE_BYTES,
        )
    }
}
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Archive {
    pub runs: Vec<Report>,
}
impl Archive {
    pub fn load() -> Result<Self, String> {
        Self::load_from(&history_path()?.with_file_name(FILE))
    }

    fn load_from(path: &Path) -> Result<Self, String> {
        let file = match File::open(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e.to_string()),
            Ok(f) => f,
        };
        let archive: Self = read(file, path, MAX_ARCHIVE_BYTES)?;
        if archive.runs.len() > MAX_REPORTS {
            return Err("Advanced history too large".into());
        }
        for r in &archive.runs {
            r.validate()?;
        }
        Ok(archive)
    }
    pub fn add(r: &Report) -> Result<Self, String> {
        Self::add_to(&history_path()?.with_file_name(FILE), r)
    }

    fn add_to(path: &Path, r: &Report) -> Result<Self, String> {
        r.validate()?;
        let dir = path.parent().ok_or("Missing history directory.")?;
        fs::create_dir_all(dir)
            .map_err(|error| format!("Cannot create {}. {error}", dir.display()))?;
        let lock = File::options()
            .create(true)
            .write(true)
            .truncate(false)
            .open(path.with_file_name("advanced.lock"))
            .map_err(|e| e.to_string())?;
        lock.try_lock()
            .map_err(|_| "History busy. Export the report to keep a copy.")?;
        let mut archive = Self::load_from(path)?;
        archive.runs.insert(0, r.clone());
        archive.runs.truncate(MAX_REPORTS);
        save(path, &archive, MAX_ARCHIVE_BYTES)?;
        Ok(archive)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::board::{BASE, Preset};
    use tempfile::tempdir;

    fn reference() -> Report {
        Report {
            standard: None,
            at: 1,
            name: "Computer".into(),
            cpu: "CPU".into(),
            passes: 3,
            rows: TESTS
                .iter()
                .map(|&test| {
                    let r = test.spec().reference;
                    ResultRow {
                        test,
                        samples: vec![r * 5., r, r * 0.1],
                        detail: String::new(),
                        error: None,
                    }
                })
                .collect(),
        }
    }

    fn combined() -> Report {
        let mut run = reference();
        run.standard = Some(Run::new(
            run.name.clone(),
            run.cpu.clone(),
            "GPU".into(),
            32,
            Preset::Extreme,
            [true; 10],
            vec![BASE.map(|v| Some(v * 4.)); 3],
        ));
        run
    }

    #[test]
    fn score_requires_every_relevant_test_and_uses_medians() {
        let mut run = reference();
        run.validate().unwrap();
        assert_eq!(run.score(false), Some(1000));
        assert_eq!(run.total(), None);
        run.rows.pop();
        assert_eq!(run.total(), None);
        assert_eq!(run.score(false), None);
        assert_eq!(run.score(true), Some(1000));
        run.rows[0].error = Some("unavailable".into());
        assert_eq!(run.score(true), None);
        run.rows.push(run.rows[1].clone());
        assert!(run.validate().is_err());
    }

    #[test]
    fn combined_scores_round_trip_through_history_and_json_export() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("BenchWiz").join(FILE);
        let share = dir.path().join("report.json");
        let report = combined();
        assert_eq!(report.total(), Some(2000));
        Archive::add_to(&path, &report).unwrap();
        let archive = Archive::load_from(&path).unwrap();
        let saved = &archive.runs[0];
        assert_eq!(saved.total(), Some(2000));
        saved.export(&share).unwrap();
        let data: serde_json::Value = serde_json::from_slice(&fs::read(&share).unwrap()).unwrap();
        assert_eq!(data["standard_score"], 4000);
        assert_eq!(data["advanced_score"], 1000);
        assert_eq!(data["graphics_score"], 1000);
        assert_eq!(data["combined_score"], 2000);
        assert!(data["measurements"]["standard"].get("values").is_none());
        let mut restored: Report = serde_json::from_value(data["measurements"].clone()).unwrap();
        assert_eq!(restored.total(), Some(2000));
        restored.standard.as_mut().unwrap().passes.pop();
        assert!(restored.validate().is_err());
        assert_eq!(restored.total(), None);
    }

    #[test]
    fn incomplete_passes_and_skipped_tests_keep_only_eligible_scores() {
        let dir = tempdir().unwrap();
        let path = dir.path().join(FILE);
        let mut report = combined();
        report.rows[0].samples.truncate(1);
        assert_eq!(report.count(), TESTS.len() - 1);
        assert_eq!(report.score(true), None);
        assert_eq!(report.score(false), None);
        assert_eq!(report.total(), None);
        assert!(Archive::add_to(&path, &report).is_err());
        assert!(!path.exists());

        let mut partial = combined();
        let skipped = partial.rows.last_mut().unwrap();
        skipped.samples.truncate(1);
        skipped.error = Some("Failed on pass 2".into());
        partial.standard.as_mut().unwrap().passes[1][7] = None;
        partial.validate().unwrap();
        assert_eq!(partial.standard.as_ref().unwrap().score(), None);
        Archive::add_to(&path, &partial).unwrap();
        let history = Archive::load_from(&path).unwrap();
        let saved = &history.runs[0];
        assert_eq!(saved.score(true), Some(1000));
        assert_eq!(saved.count(), TESTS.len() - 1);
        assert_eq!(saved.score(false), None);
        assert_eq!(saved.total(), None);
        assert_eq!(saved.standard.as_ref().unwrap().score(), None);
        assert_eq!(saved.rows.last().unwrap().samples.len(), 1);
        assert_eq!(saved.rows.last().unwrap().rate(), None);
        let share = dir.path().join("partial.json");
        saved.export(&share).unwrap();
        let data: serde_json::Value = serde_json::from_slice(&fs::read(&share).unwrap()).unwrap();
        assert!(data["standard_score"].is_null());
        assert!(data["advanced_score"].is_null());
        assert!(data["combined_score"].is_null());
        assert_eq!(data["graphics_score"], 1000);
    }

    #[test]
    fn advanced_exports_locks_and_bad_history_preserve_existing_files() {
        let dir = tempdir().unwrap();
        let path = dir.path().join(FILE);
        let report = reference();
        Archive::add_to(&path, &report).unwrap();
        let original = fs::read(&path).unwrap();
        for name in [FILE, "HISTORY-V3.JSON", "advanced.lock", "hardware.lock"] {
            assert!(report.export(&dir.path().join(name)).is_err());
        }
        let lock = File::options()
            .write(true)
            .open(dir.path().join("advanced.lock"))
            .unwrap();
        lock.try_lock().unwrap();
        assert!(Archive::add_to(&path, &report).is_err());
        drop(lock);
        assert_eq!(fs::read(&path).unwrap(), original);
        let mut data: serde_json::Value = serde_json::from_slice(&original).unwrap();
        data["runs"][0]["combined_score"] = serde_json::json!(3333);
        fs::write(&path, data.to_string()).unwrap();
        assert!(Archive::add_to(&path, &report).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), data.to_string());
    }
}
