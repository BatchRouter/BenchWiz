use super::{TESTS, Test};
use crate::desktop::board::{history_path, read, save};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::path::Path;
const FILE: &str = if cfg!(debug_assertions) {
    "advanced-v1-debug.json"
} else {
    "advanced-v1.json"
};

#[derive(Clone, Debug, Serialize, Deserialize)]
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
    pub fn rate(&self) -> Option<f64> {
        if self.error.is_some() || self.samples.is_empty() {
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
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Report {
    pub standard: Option<crate::desktop::board::Run>,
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
        self.rows.iter().filter(|r| r.rate().is_some()).count()
    }
    // All eight graphics and compute workloads are required. No partial score
    // inflation for a card that skipped a difficult workload.
    pub fn score(&self, graphics_only: bool) -> Option<u32> {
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
        if self.at == 0
            || self.rows.is_empty()
            || self.rows.len() > TESTS.len()
            || !matches!(self.passes, 1 | 3 | 5)
            || self.name.len() > 512
            || self.cpu.len() > 1024
        {
            return Err("Invalid advanced report".into());
        }
        for (i, r) in self.rows.iter().enumerate() {
            if self.rows[..i].iter().any(|a| a.test == r.test)
                || r.samples.len() > self.passes
                || (r.error.is_none() && r.samples.len() != self.passes)
                || r.samples
                    .iter()
                    .any(|v| !v.is_finite() || *v <= 0. || *v > 1e12)
                || r.detail.len() > 4096
                || r.error.as_ref().is_some_and(|s| s.len() > 4096)
            {
                return Err("Invalid advanced measurements".into());
            }
        }
        Ok(())
    }
    pub fn export(&self, path: &Path) -> Result<(), String> {
        if path.file_name().and_then(|s| s.to_str()).is_some_and(|s| {
            let s = s.to_ascii_lowercase();
            s.starts_with("history-v") || s.starts_with("advanced-v") || s.ends_with(".lock")
        }) {
            return Err("Choose a filename outside the reserved history names.".into());
        }
        self.validate()?;
        save(
            path,
            &serde_json::json!({"suite":if cfg!(debug_assertions){"advanced-v1-debug"}else{"advanced-v1"},"measurements":self,"graphics_score":self.score(true),"advanced_score":self.score(false),"combined_score":self.total()}),
        )
    }
}
#[derive(Default, Serialize, Deserialize)]
pub struct Archive {
    pub runs: Vec<Report>,
}
impl Archive {
    pub fn load() -> Result<Self, String> {
        let path = history_path()?.with_file_name(FILE);
        let file = match File::open(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e.to_string()),
            Ok(f) => f,
        };
        let mut archive: Self = read(file, &path, 32 * 1024 * 1024)?;
        if archive.runs.len() > 100 {
            return Err("Advanced history too large".into());
        }
        for r in &mut archive.runs {
            r.validate()?;
            if let Some(run) = &mut r.standard {
                run.summarize();
            }
        }
        Ok(archive)
    }
    pub fn add(r: &Report) -> Result<Self, String> {
        r.validate()?;
        let path = history_path()?.with_file_name(FILE);
        let lock = File::options()
            .create(true)
            .write(true)
            .truncate(false)
            .open(path.with_file_name("advanced.lock"))
            .map_err(|e| e.to_string())?;
        lock.try_lock()
            .map_err(|_| "History busy. Export the report to keep a copy.")?;
        let mut archive = Self::load()?;
        archive.runs.insert(0, r.clone());
        archive.runs.truncate(100);
        save(&path, &archive)?;
        Ok(archive)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn score_requires_every_relevant_test_and_uses_medians() {
        let mut run = Report {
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
        };
        run.validate().unwrap();
        assert_eq!(run.score(false), Some(1000));
        assert_eq!(run.total(), None);
        use crate::desktop::board::{BASE, Preset, Run};
        run.standard = Some(Run::new(
            "Computer".into(),
            "CPU".into(),
            "GPU".into(),
            32,
            Preset::Extreme,
            [true; 10],
            vec![BASE.map(|v| Some(v * 4.)); 3],
        ));
        run.validate().unwrap();
        assert_eq!(run.total(), Some(2000));
        let mut saved: Report = serde_json::from_slice(&serde_json::to_vec(&run).unwrap()).unwrap();
        saved.validate().unwrap();
        saved.standard.as_mut().unwrap().summarize();
        assert_eq!(saved.total(), Some(2000));
        saved.standard.as_mut().unwrap().passes.pop();
        assert!(saved.validate().is_err());
        run.rows.pop();
        assert_eq!(run.total(), None);
        assert_eq!(run.score(false), None);
        assert_eq!(run.score(true), Some(1000));
        run.rows[0].error = Some("unavailable".into());
        assert_eq!(run.score(true), None);
        run.rows.push(run.rows[1].clone());
        assert!(run.validate().is_err());
    }
}
