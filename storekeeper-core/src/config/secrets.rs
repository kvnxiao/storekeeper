//! Secrets configuration for sensitive credentials.

use crate::error::Error;
use crate::error::Result;
use camino::Utf8Path;
use camino::Utf8PathBuf;
use serde::Deserialize;
use serde::Serialize;

/// Secrets configuration loaded from `secrets.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretsConfig {
    /// `HoYoLab` authentication.
    #[serde(default)]
    pub hoyolab: HoyolabSecrets,

    /// Kuro Games authentication.
    #[serde(default)]
    pub kuro: KuroSecrets,
}

impl SecretsConfig {
    /// Loads secrets from the default secrets file location.
    ///
    /// # Errors
    ///
    /// Returns an error if the secrets file cannot be read or parsed.
    pub fn load() -> Result<Self> {
        let path = Self::secrets_path()?;
        Self::load_from_path(&path)
    }

    /// Loads secrets from a specific path.
    ///
    /// # Errors
    ///
    /// Returns an error if the secrets file cannot be read or parsed.
    pub fn load_from_path(path: &Utf8Path) -> Result<Self> {
        if !path.exists() {
            return Err(Error::ConfigNotFound {
                path: path.to_string(),
            });
        }

        let content = fs_err::read_to_string(path)?;
        let secrets: Self = toml::from_str(&content)?;
        Ok(secrets)
    }

    /// Returns the default secrets file path.
    ///
    /// # Errors
    ///
    /// Returns an error if the config directory cannot be determined or is not
    /// valid UTF-8.
    pub fn secrets_path() -> Result<Utf8PathBuf> {
        Ok(super::AppConfig::config_dir()?.join("secrets.toml"))
    }

    /// Saves the secrets to the default secrets file location.
    ///
    /// # Errors
    ///
    /// Returns an error if the secrets file cannot be written.
    pub fn save(&self) -> Result<()> {
        let path = Self::secrets_path()?;
        self.save_to_path(&path)
    }

    /// Saves the secrets to a specific path.
    ///
    /// # Errors
    ///
    /// Returns an error if the secrets file cannot be written.
    pub fn save_to_path(&self, path: &Utf8Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs_err::create_dir_all(parent)?;
        }

        let content = toml::to_string_pretty(self).map_err(|e| Error::ConfigParseFailed {
            message: format!("Failed to serialize secrets: {e}"),
        })?;
        fs_err::write(path, content)?;
        Ok(())
    }

    /// Creates an empty secrets file if it doesn't exist.
    ///
    /// Returns `true` if a new file was created, `false` if it already existed.
    ///
    /// # Errors
    ///
    /// Returns an error if the directory cannot be created or the file cannot
    /// be written.
    pub fn create_default_if_missing() -> Result<bool> {
        Self::create_default_if_missing_at(&Self::secrets_path()?)
    }

    fn create_default_if_missing_at(path: &Utf8Path) -> Result<bool> {
        if path.exists() {
            return Ok(false);
        }

        if let Some(parent) = path.parent() {
            fs_err::create_dir_all(parent)?;
        }

        let content = Self::default_secrets_content();
        fs_err::write(path, content)?;

        let _ = Self::load_from_path(path)?;

        tracing::info!("Created default secrets file at: {path}");
        Ok(true)
    }

    /// Returns the default secrets file content with helpful comments.
    fn default_secrets_content() -> &'static str {
        r#"# Storekeeper Secrets Configuration
# This file contains sensitive credentials. Keep it secure!
#
# WARNING: Never share this file or commit it to version control.

# =============================================================================
# HoYoLab Authentication (for Genshin Impact, HSR, ZZZ)
# =============================================================================
# Get these cookies from the HoYoLab website:
# 1. Go to https://www.hoyolab.com and log in
# 2. Open browser Developer Tools (F12) > Application > Cookies
# 3. Find cookies named "ltuid_v2", "ltoken_v2", and "ltmid_v2"

[hoyolab]
# Required: v2 authentication cookies
ltuid_v2 = ""
ltoken_v2 = ""
ltmid_v2 = ""

# =============================================================================
# Kuro Games Authentication (for Wuthering Waves)
# =============================================================================
# AUTOMATIC: The oauth_code is automatically loaded from the Kuro SDK cache:
#   %APPDATA%\KR_G153\A1730\KRSDKUserLauncherCache.json
#
# You typically don't need to set anything here - just enable Wuthering Waves
# in config.toml and credentials will be loaded automatically.
#
# OPTIONAL OVERRIDE: Set oauth_code below to override automatic detection.

[kuro]
# Optional: uncomment and set to override automatic detection
# oauth_code = ""
"#
    }
}

/// `HoYoLab` authentication secrets.
///
/// Uses the v2 cookie format which is the current standard on HoYoLab.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HoyolabSecrets {
    /// `HoYoLab` account ID v2 (`ltuid_v2` cookie).
    #[serde(default, rename = "ltuid_v2")]
    pub ltuid: String,

    /// `HoYoLab` token v2 (`ltoken_v2` cookie).
    #[serde(default, rename = "ltoken_v2")]
    pub ltoken: String,

    /// `HoYoLab` mid token v2 (`ltmid_v2` cookie).
    #[serde(default, rename = "ltmid_v2")]
    pub ltmid: String,
}

impl HoyolabSecrets {
    /// Checks if the required authentication fields are set.
    #[must_use]
    pub fn is_configured(&self) -> bool {
        !self.ltuid.is_empty() && !self.ltoken.is_empty()
    }
}

/// Kuro Games authentication secrets.
///
/// The `oauth_code` field is optional - if not provided in `secrets.toml`,
/// the application will attempt to load it automatically from the Kuro SDK
/// launcher cache at `%APPDATA%/KR_G153/A1730/KRSDKUserLauncherCache.json`.
///
/// If set in `secrets.toml`, it acts as an override for the cached value.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KuroSecrets {
    /// OAuth code (XOR-5 decoded) from launcher cache.
    /// Optional: if not provided, will be loaded from the Kuro SDK cache.
    #[serde(default)]
    pub oauth_code: String,
}

impl KuroSecrets {
    /// Checks if an OAuth code override is set in secrets.
    #[must_use]
    pub fn has_override(&self) -> bool {
        !self.oauth_code.is_empty()
    }

    /// Returns the OAuth code override if set.
    #[must_use]
    pub fn oauth_code_override(&self) -> Option<&str> {
        if self.oauth_code.is_empty() {
            None
        } else {
            Some(&self.oauth_code)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::test_support::TempDir;
    use std::collections::BTreeSet;

    fn filled_secrets() -> SecretsConfig {
        SecretsConfig {
            hoyolab: HoyolabSecrets {
                ltuid: "12345".to_string(),
                ltoken: "v2_token".to_string(),
                ltmid: "mid_value".to_string(),
            },
            kuro: KuroSecrets {
                oauth_code: "oauth".to_string(),
            },
        }
    }

    #[test]
    fn reads_the_hoyolab_cookie_names_and_the_kuro_override() {
        let secrets: SecretsConfig = toml::from_str(
            r#"
                [hoyolab]
                ltuid_v2 = "12345"
                ltoken_v2 = "v2_token"
                ltmid_v2 = "mid_value"

                [kuro]
                oauth_code = "oauth"
            "#,
        )
        .expect("fixture should parse");

        assert_eq!(secrets, filled_secrets());
    }

    #[test]
    fn missing_sections_and_fields_read_as_empty() {
        let secrets: SecretsConfig = toml::from_str(
            r#"
                [hoyolab]
                ltuid_v2 = "12345"
            "#,
        )
        .expect("fixture should parse");

        let expected = SecretsConfig {
            hoyolab: HoyolabSecrets {
                ltuid: "12345".to_string(),
                ..HoyolabSecrets::default()
            },
            kuro: KuroSecrets::default(),
        };
        assert_eq!(secrets, expected);
    }

    #[test]
    fn save_creates_missing_directories_and_load_reads_the_file_back() {
        let dir = TempDir::new("secrets-roundtrip");
        let path = dir.path().join("nested").join("secrets.toml");

        filled_secrets()
            .save_to_path(&path)
            .expect("secrets should save into a new directory");
        let loaded = SecretsConfig::load_from_path(&path).expect("saved secrets should load");

        assert_eq!(loaded, filled_secrets());
    }

    #[test]
    fn loading_a_missing_file_reports_config_not_found() {
        let dir = TempDir::new("secrets-missing");

        let result = SecretsConfig::load_from_path(&dir.path().join("secrets.toml"));

        assert!(
            matches!(result, Err(Error::ConfigNotFound { .. })),
            "expected ConfigNotFound, got {result:?}"
        );
    }

    #[test]
    fn loading_malformed_toml_reports_a_parse_error() {
        let dir = TempDir::new("secrets-malformed");
        let path = dir.path().join("secrets.toml");
        fs_err::create_dir_all(dir.path()).expect("temp dir should be creatable");
        fs_err::write(&path, "[hoyolab\nltuid_v2 = ").expect("fixture should be writable");

        let result = SecretsConfig::load_from_path(&path);

        assert!(
            matches!(result, Err(Error::TomlDeserialize(_))),
            "expected TomlDeserialize, got {result:?}"
        );
    }

    #[test]
    fn secrets_file_sits_next_to_the_config_file() {
        let secrets_path = SecretsConfig::secrets_path().expect("secrets path should resolve");
        let config_path =
            crate::config::AppConfig::config_path().expect("config path should resolve");

        assert_eq!(secrets_path.file_name(), Some("secrets.toml"));
        assert_eq!(secrets_path.parent(), config_path.parent());
    }

    #[test]
    fn first_run_writes_the_commented_template() {
        let dir = TempDir::new("secrets-template");
        let path = dir.path().join("secrets.toml");

        let created =
            SecretsConfig::create_default_if_missing_at(&path).expect("template should be written");

        assert!(created, "a missing file should be created");
        let content = fs_err::read_to_string(&path).expect("template should be readable");
        assert_eq!(content, SecretsConfig::default_secrets_content());
        let loaded = SecretsConfig::load_from_path(&path).expect("template should load");
        assert_eq!(loaded, SecretsConfig::default());
    }

    #[test]
    fn first_run_does_not_overwrite_existing_secrets() {
        let dir = TempDir::new("secrets-existing");
        let path = dir.path().join("secrets.toml");
        filled_secrets()
            .save_to_path(&path)
            .expect("fixture should save");

        let created = SecretsConfig::create_default_if_missing_at(&path)
            .expect("existing file should be kept");

        assert!(!created, "an existing file should be reported as kept");
        let loaded = SecretsConfig::load_from_path(&path).expect("existing secrets should load");
        assert_eq!(loaded, filled_secrets());
    }

    fn section_keys(table: &toml::Table, section: &str) -> BTreeSet<String> {
        table
            .get(section)
            .and_then(toml::Value::as_table)
            .unwrap_or_else(|| panic!("table should have a [{section}] section"))
            .keys()
            .cloned()
            .collect()
    }

    #[test]
    fn template_lists_every_hoyolab_cookie_and_leaves_the_kuro_override_unset() {
        let template: toml::Table = toml::from_str(SecretsConfig::default_secrets_content())
            .expect("template should parse");
        let saved =
            toml::Table::try_from(SecretsConfig::default()).expect("secrets should serialize");

        assert_eq!(
            section_keys(&template, "hoyolab"),
            section_keys(&saved, "hoyolab")
        );
        assert!(
            section_keys(&template, "kuro").is_empty(),
            "the oauth_code override should stay commented out"
        );
    }

    #[test]
    fn hoyolab_is_configured_once_ltuid_and_ltoken_are_set() {
        let mut secrets = HoyolabSecrets::default();
        assert!(!secrets.is_configured());

        secrets.ltuid = "12345".to_string();
        assert!(!secrets.is_configured(), "ltoken is still empty");

        secrets.ltoken = "v2_token".to_string();
        assert!(secrets.is_configured(), "ltmid is optional");
    }

    #[test]
    fn kuro_override_applies_only_when_oauth_code_is_set() {
        let unset = KuroSecrets::default();
        assert!(!unset.has_override());
        assert_eq!(unset.oauth_code_override(), None);

        let set = KuroSecrets {
            oauth_code: "oauth".to_string(),
        };
        assert!(set.has_override());
        assert_eq!(set.oauth_code_override(), Some("oauth"));
    }
}
