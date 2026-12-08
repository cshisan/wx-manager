use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Accent {
    #[default]
    Violet,
    Blue,
    Green,
    Rose,
}
impl Accent {
    pub const ALL: [Self; 4] = [Self::Violet, Self::Blue, Self::Green, Self::Rose];
    pub const LABELS: [&str; 4] = ["紫罗兰", "蓝色", "翡翠绿", "玫瑰红"];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CloseBehavior {
    #[default]
    Exit,
    Tray,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Config {
    pub launch_count: u8,
    pub wechat_path: Option<PathBuf>,
    pub theme: Theme,
    pub accent: Accent,
    pub close_behavior: CloseBehavior,
    // Accept older portable configurations; embedding now always hides the titlebar.
    pub hide_wechat_titlebar: bool,
    pub containers: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            launch_count: 2,
            wechat_path: None,
            theme: Theme::System,
            accent: Accent::default(),
            close_behavior: CloseBehavior::default(),
            hide_wechat_titlebar: true,
            containers: vec!["窗口 1".into()],
        }
    }
}

impl Config {
    pub fn validate(&self) -> Result<()> {
        if !(1..=9).contains(&self.launch_count) {
            return Err(Error::Invalid("启动数量必须为 1～9 的整数".into()));
        }
        if self.containers.len() > 50
            || self
                .containers
                .iter()
                .any(|name| name.trim().is_empty() || name.chars().count() > 40)
        {
            return Err(Error::Invalid(
                "容器最多 50 个，名称需为 1～40 个字符".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ConfigStore {
    path: PathBuf,
}

impl ConfigStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn beside_executable() -> Result<Self> {
        Ok(Self::new(
            std::env::current_exe()?.with_file_name("config.toml"),
        ))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load(&self, legacy_paths: &[PathBuf]) -> Result<Config> {
        match fs::read_to_string(&self.path) {
            Ok(text) => {
                let config: Config = toml::from_str(&text)?;
                config.validate()?;
                // Preserve the original schema so users can restore it before running an older binary.
                if !toml::from_str::<toml::Table>(&text)?.contains_key("hide_wechat_titlebar") {
                    let backup = self.path.with_file_name("config.before-ui-redesign.toml");
                    match fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(backup)
                    {
                        Ok(mut file) => {
                            file.write_all(text.as_bytes())?;
                            file.sync_all()?;
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                        Err(error) => return Err(error.into()),
                    }
                }
                return Ok(config);
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        for path in legacy_paths {
            let text = match fs::read_to_string(path) {
                Ok(text) => text,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error.into()),
            };
            let config = if path
                .extension()
                .is_some_and(|extension| extension == "toml")
            {
                let config: Config = toml::from_str(&text)?;
                config.validate()?;
                config
            } else {
                Config {
                    launch_count: legacy_count(&text)?,
                    ..Config::default()
                }
            };
            self.save(&config)?;
            return Ok(config);
        }
        Ok(Config::default())
    }

    pub fn save(&self, config: &Config) -> Result<()> {
        config.validate()?;
        let parent = self
            .path
            .parent()
            .ok_or_else(|| Error::Invalid("配置路径缺少父目录".into()))?;
        fs::create_dir_all(parent)?;
        let text = toml::to_string_pretty(config)?;
        let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
        temporary.write_all(text.as_bytes())?;
        temporary.as_file().sync_all()?;
        for attempt in 0..5 {
            match temporary.persist(&self.path) {
                Ok(_) => return Ok(()),
                Err(error) => {
                    // Windows scanners can briefly hold a file without delete sharing during replacement.
                    if attempt == 4 || !matches!(error.error.raw_os_error(), Some(5 | 32 | 33)) {
                        return Err(error.error.into());
                    }
                    temporary = error.file;
                    std::thread::sleep(std::time::Duration::from_millis(20 * (attempt + 1)));
                }
            }
        }
        unreachable!()
    }
}

fn legacy_count(text: &str) -> Result<u8> {
    let mut in_property = false;
    let mut count = None;
    for line in text.trim_start_matches('\u{feff}').lines().map(str::trim) {
        if line.starts_with('[') && line.ends_with(']') {
            in_property = line == "[Property]";
        } else if in_property
            && let Some((key, value)) = line.split_once('=')
            && key.trim() == "mopen_num"
        {
            if count.is_some() {
                return Err(Error::Invalid(
                    "旧配置中 mopen_num 重复，原文件已保留".into(),
                ));
            }
            count = Some(
                value
                    .trim()
                    .parse::<u8>()
                    .map_err(|_| Error::Invalid("旧配置的启动数量无效，原文件已保留".into()))?,
            );
        }
    }
    let count = count.unwrap_or(2);
    Config {
        launch_count: count,
        ..Config::default()
    }
    .validate()?;
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_range_are_validated() {
        assert!(Config::default().validate().is_ok());
        for count in [0, 10, 255] {
            assert!(
                Config {
                    launch_count: count,
                    ..Config::default()
                }
                .validate()
                .is_err()
            );
        }
    }

    #[test]
    fn appearance_and_close_preferences_round_trip_and_old_configs_keep_defaults() {
        let old: Config = toml::from_str("theme = 'light'").unwrap();
        assert_eq!(old.accent, Accent::Violet);
        assert_eq!(old.close_behavior, CloseBehavior::Exit);
        for accent in Accent::ALL {
            for close_behavior in [CloseBehavior::Exit, CloseBehavior::Tray] {
                let config = Config {
                    accent,
                    close_behavior,
                    ..Config::default()
                };
                let encoded = toml::to_string(&config).unwrap();
                assert_eq!(toml::from_str::<Config>(&encoded).unwrap(), config);
            }
        }
        assert!(toml::from_str::<Config>("accent = 'unknown'").is_err());
        assert!(toml::from_str::<Config>("close_behavior = 'unknown'").is_err());
    }

    #[test]
    fn previous_rust_config_is_imported_once_and_source_is_preserved() {
        let directory = tempfile::tempdir().unwrap();
        let previous = directory.path().join("previous.toml");
        let original = "launch_count = 4\ntheme = 'dark'\ncontainers = ['工作微信', '个人微信']\nwechat_path = 'C:\\微信\\Weixin.exe'\n";
        fs::write(&previous, original).unwrap();
        let store = ConfigStore::new(directory.path().join("application/config.toml"));
        let imported = store.load(std::slice::from_ref(&previous)).unwrap();
        assert_eq!(imported.launch_count, 4);
        assert_eq!(imported.containers, ["工作微信", "个人微信"]);
        assert_eq!(imported.theme, Theme::Dark);
        assert!(imported.hide_wechat_titlebar);
        assert_eq!(fs::read_to_string(&previous).unwrap(), original);
        let updated = Config {
            launch_count: 3,
            ..imported
        };
        store.save(&updated).unwrap();
        fs::write(&previous, "broken [").unwrap();
        assert_eq!(
            store.load(std::slice::from_ref(&previous)).unwrap(),
            updated
        );
        let empty = ConfigStore::new(directory.path().join("other/config.toml"));
        assert!(empty.load(&[previous]).is_err());
        assert!(!empty.path().exists());
    }

    #[test]
    fn legacy_import_is_scoped_and_validated() {
        assert_eq!(
            legacy_count("[Other]\nmopen_num=8\n[Property]\nmopen_num=3").unwrap(),
            3
        );
        assert_eq!(legacy_count("[Property]\nother=1").unwrap(), 2);
        for input in [
            "mopen_num=0",
            "mopen_num=x",
            "mopen_num=10",
            "mopen_num=2\nmopen_num=3",
        ] {
            assert!(legacy_count(&format!("[Property]\n{input}")).is_err());
        }
    }

    #[test]
    fn saving_replaces_existing_config_and_preserves_invalid_input() {
        let directory = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(directory.path().join("config.toml"));
        store.save(&Config::default()).unwrap();
        let config = Config {
            launch_count: 4,
            ..Config::default()
        };
        store.save(&config).unwrap();
        assert_eq!(store.load(&[]).unwrap(), config);
        let before = fs::read(store.path()).unwrap();
        assert!(
            store
                .save(&Config {
                    launch_count: 0,
                    ..config
                })
                .is_err()
        );
        assert_eq!(fs::read(store.path()).unwrap(), before);
    }

    #[test]
    fn corrupt_file_is_not_overwritten_and_legacy_source_is_kept() {
        let directory = tempfile::tempdir().unwrap();
        let legacy = directory.path().join("setting.ini");
        fs::write(&legacy, "[Property]\nmopen_num=5").unwrap();
        let store = ConfigStore::new(directory.path().join("config.toml"));
        assert_eq!(
            store
                .load(std::slice::from_ref(&legacy))
                .unwrap()
                .launch_count,
            5
        );
        assert!(legacy.exists());
        fs::write(store.path(), "invalid [").unwrap();
        assert!(store.load(&[legacy]).is_err());
        assert_eq!(fs::read_to_string(store.path()).unwrap(), "invalid [");
    }

    #[test]
    fn old_ui_config_keeps_names_preferences_and_original_backup() {
        let directory = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(directory.path().join("config.toml"));
        let original = "launch_count = 4\ntheme = 'dark'\ncontainers = ['工作微信', '个人微信']\n";
        fs::write(store.path(), original).unwrap();
        let mut config = store.load(&[]).unwrap();
        assert!(config.hide_wechat_titlebar);
        assert_eq!(config.launch_count, 4);
        assert_eq!(config.theme, Theme::Dark);
        assert_eq!(config.containers, ["工作微信", "个人微信"]);
        config.hide_wechat_titlebar = false;
        store.save(&config).unwrap();
        assert_eq!(store.load(&[]).unwrap(), config);
        assert_eq!(
            fs::read_to_string(directory.path().join("config.before-ui-redesign.toml")).unwrap(),
            original
        );
    }

    #[test]
    fn replacement_retries_short_locks_and_preserves_data_on_persistent_locks() {
        use std::os::windows::fs::OpenOptionsExt;
        let directory = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(directory.path().join("config.toml"));
        let original = Config::default();
        store.save(&original).unwrap();
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(store.path())
            .unwrap();
        let updated = Config {
            launch_count: 4,
            ..original.clone()
        };
        assert!(store.save(&updated).is_err());
        assert_eq!(store.load(&[]).unwrap(), original);
        drop(lock);
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(store.path())
            .unwrap();
        let release = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(70));
            drop(lock);
        });
        store.save(&updated).unwrap();
        release.join().unwrap();
        assert_eq!(store.load(&[]).unwrap(), updated);
    }
}
