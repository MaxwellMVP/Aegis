use std::fs;
use std::io::Write;
use std::path::Path;

use serde::{Deserialize, Serialize};

const ALLOWED_IDLE: [u64; 5] = [60, 180, 300, 900, 1800];
const ALLOWED_CLIPBOARD: [u64; 4] = [10, 20, 30, 60];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub idle_seconds: u64,
    pub clipboard_seconds: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            idle_seconds: 300,
            clipboard_seconds: 20,
        }
    }
}

impl Settings {
    pub fn validate(&mut self) {
        if !ALLOWED_IDLE.contains(&self.idle_seconds) {
            self.idle_seconds = 300;
        }
        if !ALLOWED_CLIPBOARD.contains(&self.clipboard_seconds) {
            self.clipboard_seconds = 20;
        }
    }

    pub fn load(folder: &Path) -> Self {
        let path = folder.join("settings.json");
        let Ok(bytes) = fs::read(path) else {
            return Self::default();
        };
        let Ok(mut settings) = serde_json::from_slice::<Self>(&bytes) else {
            return Self::default();
        };
        settings.validate();
        settings
    }

    pub fn save(&mut self, folder: &Path) -> Result<(), &'static str> {
        self.validate();
        fs::create_dir_all(folder).map_err(|_| "Не вдалося зберегти налаштування.")?;
        let json =
            serde_json::to_vec_pretty(self).map_err(|_| "Не вдалося серіалізувати налаштування.")?;
        let mut file = tempfile::NamedTempFile::new_in(folder)
            .map_err(|_| "Не вдалося створити файл налаштувань.")?;
        file.write_all(&json)
            .map_err(|_| "Не вдалося записати налаштування.")?;
        file.as_file()
            .sync_all()
            .map_err(|_| "Не вдалося синхронізувати налаштування.")?;
        file.persist(folder.join("settings.json"))
            .map_err(|_| "Не вдалося зберегти файл налаштувань.")?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_roundtrip_and_clamp_invalid_values() {
        let folder = tempfile::tempdir().unwrap();
        let mut settings = Settings {
            idle_seconds: 0,
            clipboard_seconds: 999,
        };
        settings.save(folder.path()).unwrap();
        assert_eq!(settings.idle_seconds, 300);
        assert_eq!(settings.clipboard_seconds, 20);

        let mut custom = Settings {
            idle_seconds: 900,
            clipboard_seconds: 10,
        };
        custom.save(folder.path()).unwrap();
        let loaded = Settings::load(folder.path());
        assert_eq!(loaded, custom);
    }
}
