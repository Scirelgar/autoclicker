use crate::settings::Settings;
use serde_json::{Value, json};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

pub fn settings_path() -> io::Result<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|home| home.join("AppData").join("Local")))
        .ok_or_else(|| io::Error::other("Could not find the local application data directory."))?;
    Ok(base.join("Autoclicker").join("settings.json"))
}

pub fn load_settings(path: &Path) -> io::Result<Option<Settings>> {
    let content = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let data: Value = serde_json::from_str(&content)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    let object = data.as_object().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "The settings file must contain a JSON object.",
        )
    })?;

    let shortcut = |field| {
        object
            .get(field)
            .and_then(Value::as_str)
            .unwrap_or_default()
    };
    let interval = match object.get("interval_ms") {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) if number.is_u64() => number.to_string(),
        _ => String::new(),
    };
    Settings::validate(shortcut("activation"), shortcut("failsafe"), &interval)
        .map(Some)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

pub fn save_settings(path: &Path, settings: Settings) -> io::Result<()> {
    let data = json!({
        "activation": settings.activation.label(),
        "failsafe": settings.failsafe.label(),
        "interval_ms": settings.interval_ms,
    });
    let mut document = serde_json::to_vec_pretty(&data).map_err(io::Error::other)?;
    document.push(b'\n');

    let directory = path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(directory)?;
    let mut file = NamedTempFile::new_in(directory)?;
    file.write_all(&document)?;
    file.as_file().sync_all()?;
    file.persist(path).map_err(|error| error.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_python_settings_and_accepts_string_intervals() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let fixture = include_str!("../tests/fixtures/python_settings.json");
        let expected = Settings::validate("Ctrl+Alt+F8", "Shift+Esc", "250").unwrap();
        for source in [fixture.to_owned(), fixture.replace("250", "\" 250 \"")] {
            fs::write(&path, source).unwrap();
            assert_eq!(load_settings(&path).unwrap(), Some(expected));
        }
    }

    #[test]
    fn missing_file_is_normal_and_saved_settings_are_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Autoclicker").join("settings.json");
        assert_eq!(load_settings(&path).unwrap(), None);
        for settings in [
            Settings::validate("Ctrl+F8", "Ctrl+F9", "100").unwrap(),
            Settings::validate("Shift+F10", "Shift+F11", "500").unwrap(),
        ] {
            save_settings(&path, settings).unwrap();
            assert_eq!(load_settings(&path).unwrap(), Some(settings));
        }
        let document: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(
            document,
            serde_json::json!({"activation": "Shift+F10", "failsafe": "Shift+F11", "interval_ms": 500})
        );
    }

    #[test]
    fn rejects_corrupt_incomplete_and_mistyped_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        for content in [
            "{",
            "[]",
            "{}",
            "null",
            r#"{"activation":"Ctrl+F8","failsafe":"Ctrl+F9","interval_ms":true}"#,
            r#"{"activation":"Ctrl+F8","failsafe":"Ctrl+F9","interval_ms":100.0}"#,
            r#"{"activation":"Ctrl+F8","failsafe":"Ctrl+F9","interval_ms":-100}"#,
        ] {
            fs::write(&path, content).unwrap();
            assert_eq!(
                load_settings(&path).unwrap_err().kind(),
                io::ErrorKind::InvalidData,
                "{content}"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn failed_replacement_keeps_the_previous_file_and_cleans_up() {
        use std::os::windows::fs::OpenOptionsExt;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(
            &path,
            include_str!("../tests/fixtures/python_settings.json"),
        )
        .unwrap();
        let lock = fs::File::options()
            .read(true)
            .share_mode(0)
            .open(&path)
            .unwrap();
        let updated = Settings::validate("Shift+F8", "Shift+F9", "500").unwrap();
        assert!(save_settings(&path, updated).is_err());
        drop(lock);

        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            include_str!("../tests/fixtures/python_settings.json")
        );
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
