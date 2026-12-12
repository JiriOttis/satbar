use std::{fs, io, path::Path};

const MINUTE: u64 = 60;
const HOUR: u64 = 3600;
const DAY: u64 = 86400;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Period {
    pub label: &'static str,
    pub seconds: u64,
    pub step: u64,
}

impl Period {
    const fn new(label: &'static str, seconds: u64, step: u64) -> Self {
        Self {
            label,
            seconds,
            step,
        }
    }

    pub const DAY: Self = Self::new("24h", DAY, 15 * MINUTE);
    pub const ALL: [Self; 8] = [
        Self::new("15m", 15 * MINUTE, MINUTE),
        Self::new("1h", HOUR, MINUTE),
        Self::new("4h", 4 * HOUR, MINUTE),
        Self::DAY,
        Self::new("7d", 7 * DAY, HOUR),
        Self::new("30d", 30 * DAY, 6 * HOUR),
        Self::new("90d", 90 * DAY, DAY),
        Self::new("1y", 365 * DAY, DAY),
    ];

    pub fn adjacent(self, direction: isize) -> Self {
        let i = Self::ALL.iter().position(|&p| p == self).unwrap() as isize;
        Self::ALL[(i + direction).rem_euclid(Self::ALL.len() as isize) as usize]
    }

    pub fn load(path: &Path) -> Self {
        let selection = fs::read_to_string(path).unwrap_or_default();
        Self::ALL
            .into_iter()
            .find(|p| p.label == selection.trim())
            .unwrap_or_default()
    }

    pub fn save(self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(path, self.label)
    }
}

impl Default for Period {
    fn default() -> Self {
        Self::DAY
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn remembers_selection_and_recovers_invalid_settings() {
        let path = std::env::temp_dir().join(format!("satbar-test-{}.txt", std::process::id()));
        for p in Period::ALL {
            p.save(&path).unwrap();
            assert_eq!(Period::load(&path), p);
            assert_eq!(p.adjacent(-1).adjacent(1), p);
        }
        fs::write(&path, "bogus").unwrap();
        assert_eq!(Period::load(&path), Period::DAY);
        fs::remove_file(&path).unwrap();
        assert_eq!(Period::load(&path), Period::DAY);
    }
}
