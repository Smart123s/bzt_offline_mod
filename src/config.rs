//! `bzt_offline.ini`, next to `BZ.exe`.

use std::path::Path;

const TEMPLATE: &str = "\
# Set unlock_all=true to unlock all cosmetics, 999,999 BZ coins, level 50, and all 80 Story Mode stages.\r
unlock_all=false\r
";

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Config {
    pub unlock_all: bool,
}

impl Config {
    pub fn parse(text: &str) -> Self {
        let mut c = Config::default();
        for line in text.trim_start_matches('\u{feff}').lines() {
            let line = line.trim();
            if line.starts_with(['#', ';', '[']) {
                continue;
            }
            if let Some((k, v)) = line.split_once('=')
                && k.trim().eq_ignore_ascii_case("unlock_all")
            {
                let v = v.trim().to_ascii_lowercase();
                c.unlock_all = matches!(v.as_str(), "true" | "1" | "yes" | "on");
            }
        }
        c
    }

    /// Reads the file, creating it with the defaults if it is missing.
    pub fn load(path: &Path) -> Self {
        match std::fs::read(path) {
            Ok(b) => Config::parse(&String::from_utf8_lossy(&b)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if let Err(e) = std::fs::write(path, TEMPLATE) {
                    crate::log!("config: could not create {}: {e}", path.display());
                }
                Config::default()
            }
            Err(e) => {
                crate::log!("config: could not read {}: {e}", path.display());
                Config::default()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses() {
        assert!(!Config::parse(TEMPLATE).unlock_all);
        assert!(Config::parse("\u{feff}# x\r\nUnlock_All = TRUE\r\n").unlock_all);
        assert!(!Config::parse("#unlock_all=true").unlock_all);
        assert!(!Config::parse("nonsense\n=\nunlock_all=maybe").unlock_all);
    }

    #[test]
    fn creates_missing_file_once() {
        let p = std::env::temp_dir().join(format!("bzt_cfg_{}.ini", crate::util::unix_nanos()));
        assert!(!Config::load(&p).unlock_all);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), TEMPLATE);
        std::fs::write(&p, "unlock_all=true").unwrap();
        assert!(Config::load(&p).unlock_all);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "unlock_all=true");
        let _ = std::fs::remove_file(&p);
    }
}
