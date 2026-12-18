use std::fs;
use std::io;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const KEEP: usize = 90;
const SPACING: Duration = Duration::from_secs(20 * 3_600);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sample {
    pub at: SystemTime,
    pub used: u64,
}

pub fn parse(text: &str) -> Vec<Sample> {
    let mut samples: Vec<Sample> = text
        .lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace().map(str::parse::<u64>);
            let (Some(Ok(secs)), Some(Ok(used))) = (parts.next(), parts.next()) else {
                return None;
            };
            Some(Sample {
                at: UNIX_EPOCH + Duration::from_secs(secs),
                used,
            })
        })
        .collect();
    samples.sort_by_key(|s| s.at);
    let extra = samples.len().saturating_sub(KEEP);
    samples.drain(..extra);
    samples
}

pub fn to_text(samples: &[Sample]) -> String {
    samples
        .iter()
        .map(|s| {
            let secs =
                s.at.duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs();
            format!("{secs} {}\n", s.used)
        })
        .collect()
}

pub fn load_from(path: &Path) -> Vec<Sample> {
    fs::read_to_string(path)
        .map(|t| parse(&t))
        .unwrap_or_default()
}

pub fn add(samples: &mut Vec<Sample>, sample: Sample) -> bool {
    let recent = samples
        .last()
        .and_then(|last| sample.at.duration_since(last.at).ok())
        .is_some_and(|gap| gap < SPACING);
    if recent {
        if let Some(last) = samples.last_mut() {
            last.used = sample.used;
        }
        return false;
    }
    samples.push(sample);
    let extra = samples.len().saturating_sub(KEEP);
    samples.drain(..extra);
    true
}

pub fn record(path: &Path, samples: &mut Vec<Sample>, sample: Sample) -> io::Result<()> {
    add(samples, sample);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(path, to_text(samples))
}

pub fn within(samples: &[Sample], now: SystemTime, span: Duration) -> &[Sample] {
    let start = samples
        .iter()
        .position(|s| now.duration_since(s.at).map_or(true, |age| age <= span))
        .unwrap_or(samples.len());
    &samples[start..]
}

pub fn change(samples: &[Sample]) -> Option<i64> {
    let (first, last) = (samples.first()?, samples.last()?);
    if samples.len() < 2 {
        return None;
    }
    Some(last.used as i64 - first.used as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(hours: u64, used: u64) -> Sample {
        Sample {
            at: UNIX_EPOCH + Duration::from_secs(hours * 3_600),
            used,
        }
    }

    #[test]
    fn one_sample_a_day_and_change_over_span() {
        let mut samples = Vec::new();
        assert!(add(&mut samples, at(0, 100)));
        assert!(!add(&mut samples, at(5, 120)));
        assert!(add(&mut samples, at(30, 150)));
        assert_eq!(samples, [at(5, 120).with_at(0), at(30, 150)]);
        assert_eq!(change(&samples), Some(30));
        let now = UNIX_EPOCH + Duration::from_secs(31 * 3_600);
        assert_eq!(
            within(&samples, now, Duration::from_secs(10 * 3_600)).len(),
            1
        );
    }

    #[test]
    fn round_trips_and_skips_bad_lines() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x/usage.txt");
        let mut samples = load_from(&path);
        record(&path, &mut samples, at(0, 7)).unwrap();
        record(&path, &mut samples, at(48, 9)).unwrap();
        fs::write(
            &path,
            format!("junk\n{}", fs::read_to_string(&path).unwrap()),
        )
        .unwrap();
        assert_eq!(load_from(&path), [at(0, 7), at(48, 9)]);
    }

    impl Sample {
        fn with_at(self, hours: u64) -> Self {
            Sample {
                at: UNIX_EPOCH + Duration::from_secs(hours * 3_600),
                ..self
            }
        }
    }
}
