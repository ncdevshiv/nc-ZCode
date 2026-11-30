//! Personal provider config file codec + repository.
//!
//! Mirrors `packages/provider-node/src/provider-config-file-codec.ts` and the
//! persistence/transaction subset of `personal-provider-config-repository.ts`:
//! strict top-level schema, provider/model record shape, canonical encoding,
//! revision CAS and atomic writes. The TypeScript TUI still uses its own copy
//! until the deferred TUI port; the Rust host and parity tool use this module.

use std::fmt;
use std::path::{Path, PathBuf};

use fs2::FileExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

pub const PERSONAL_PROVIDER_CONFIG_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq)]
pub enum PersonalConfigError {
    UnsupportedVersion(String),
    Invalid(String),
    Io(String),
}

impl fmt::Display for PersonalConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedVersion(message) | Self::Invalid(message) | Self::Io(message) => {
                write!(f, "{message}")
            }
        }
    }
}

impl std::error::Error for PersonalConfigError {}

impl From<std::io::Error> for PersonalConfigError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error.to_string())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PersonalConfigFile {
    pub schema_version: u32,
    pub config: PersonalConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PersonalConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_order: Option<Vec<String>>,
    pub provider_config_rules: ProviderConfigRules,
    pub model_config_rules: ModelConfigRules,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_model_selection: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProviderConfigRules {
    pub provider_rules: Vec<ProviderRule>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProviderRule {
    pub provider_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_id: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    pub config: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ModelConfigRules {
    #[serde(default)]
    pub provider_model_rules: Vec<ModelRule>,
    #[serde(default)]
    pub manual_provider_model_rules: Vec<ModelRule>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ModelRule {
    pub provider_id: String,
    pub model_id: String,
    pub config: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PersonalConfigSnapshot {
    pub revision: String,
    pub file: PersonalConfigFile,
}

pub fn decode(input: &Value) -> Result<PersonalConfigFile, PersonalConfigError> {
    let object = input
        .as_object()
        .ok_or_else(|| PersonalConfigError::Invalid("Provider Config must be an object".into()))?;
    reject_unknown_keys(object, &["schemaVersion", "config"], "Provider Config")?;
    let version = object
        .get("schemaVersion")
        .ok_or_else(|| {
            PersonalConfigError::UnsupportedVersion(
                "Provider Config is missing schemaVersion".into(),
            )
        })?
        .as_u64()
        .ok_or_else(|| {
            PersonalConfigError::UnsupportedVersion(
                "Provider Config schemaVersion must be a non-negative integer".into(),
            )
        })?;
    if version > u64::from(PERSONAL_PROVIDER_CONFIG_SCHEMA_VERSION) {
        return Err(PersonalConfigError::UnsupportedVersion(format!(
            "Provider Config schemaVersion {version} is newer than {}",
            PERSONAL_PROVIDER_CONFIG_SCHEMA_VERSION
        )));
    }
    if version < u64::from(PERSONAL_PROVIDER_CONFIG_SCHEMA_VERSION) {
        return Err(PersonalConfigError::UnsupportedVersion(format!(
            "Provider Config schemaVersion {version} has no migration path to {}",
            PERSONAL_PROVIDER_CONFIG_SCHEMA_VERSION
        )));
    }
    let config = object.get("config").ok_or_else(|| {
        PersonalConfigError::Invalid("Provider Config has no config object".into())
    })?;
    let parsed: PersonalConfig = serde_json::from_value(config.clone()).map_err(|error| {
        PersonalConfigError::Invalid(format!("Provider Config is invalid: {error}"))
    })?;
    validate(&parsed)?;
    Ok(PersonalConfigFile {
        schema_version: PERSONAL_PROVIDER_CONFIG_SCHEMA_VERSION,
        config: parsed,
    })
}

pub fn encode(file: &PersonalConfigFile) -> Value {
    let mut config = Map::new();
    if let Some(order) = &file.config.provider_order {
        config.insert("providerOrder".into(), json!(order));
    }
    config.insert(
        "providerConfigRules".into(),
        serde_json::to_value(&file.config.provider_config_rules).unwrap_or(Value::Null),
    );
    config.insert(
        "modelConfigRules".into(),
        serde_json::to_value(&file.config.model_config_rules).unwrap_or(Value::Null),
    );
    if let Some(selection) = &file.config.default_model_selection {
        config.insert("defaultModelSelection".into(), selection.clone());
    }
    json!({
        "schemaVersion": PERSONAL_PROVIDER_CONFIG_SCHEMA_VERSION,
        "config": Value::Object(config),
    })
}

pub fn canonicalize(input: &Value) -> Result<Value, PersonalConfigError> {
    Ok(encode(&decode(input)?))
}

pub fn revision(file: &PersonalConfigFile) -> Result<String, PersonalConfigError> {
    let bytes = serde_json::to_vec(&encode(file)).map_err(|error| {
        PersonalConfigError::Invalid(format!("cannot serialize Provider Config: {error}"))
    })?;
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

#[derive(Debug, Clone)]
pub struct PersonalConfigRepository {
    path: PathBuf,
}

impl PersonalConfigRepository {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Read and validate the file. Missing file returns `None` (the caller may
    /// import a legacy source and then write).
    pub fn read(&self) -> Result<Option<PersonalConfigSnapshot>, PersonalConfigError> {
        let _lock = self.lock_shared()?;
        self.read_unlocked()
    }

    /// Write a canonical file only when the current revision matches. `None`
    /// expects the file to be absent. Returns the new snapshot.
    pub fn write(
        &self,
        expected_revision: Option<&str>,
        file: &PersonalConfigFile,
    ) -> Result<PersonalConfigSnapshot, PersonalConfigError> {
        let _lock = self.lock_exclusive()?;
        let current = self.read_unlocked()?;
        let current_revision = current.as_ref().map(|snapshot| snapshot.revision.as_str());
        if current_revision != expected_revision {
            return Err(PersonalConfigError::Invalid(format!(
                "Provider Config revision conflict: expected {}, received {}",
                expected_revision.unwrap_or("<missing>"),
                current_revision.unwrap_or("<missing>")
            )));
        }
        validate(&file.config)?;
        let canonical = decode(&encode(file))?;
        let text = serde_json::to_string_pretty(&encode(&canonical)).map_err(|error| {
            PersonalConfigError::Invalid(format!("cannot serialize Provider Config: {error}"))
        })?;
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        atomic_write(&self.path, &text)?;
        let revision = revision(&canonical)?;
        Ok(PersonalConfigSnapshot {
            revision,
            file: canonical,
        })
    }

    pub fn update<F>(&self, mutate: F) -> Result<PersonalConfigSnapshot, PersonalConfigError>
    where
        F: FnOnce(&mut PersonalConfigFile) -> Result<(), PersonalConfigError>,
    {
        let _lock = self.lock_exclusive()?;
        let mut file = match self.read_unlocked()? {
            Some(snapshot) => snapshot.file,
            None => PersonalConfigFile {
                schema_version: PERSONAL_PROVIDER_CONFIG_SCHEMA_VERSION,
                config: PersonalConfig {
                    provider_order: None,
                    provider_config_rules: ProviderConfigRules {
                        provider_rules: Vec::new(),
                    },
                    model_config_rules: ModelConfigRules {
                        provider_model_rules: Vec::new(),
                        manual_provider_model_rules: Vec::new(),
                    },
                    default_model_selection: None,
                },
            },
        };
        mutate(&mut file)?;
        validate(&file.config)?;
        let canonical = decode(&encode(&file))?;
        let text = serde_json::to_string_pretty(&encode(&canonical)).map_err(|error| {
            PersonalConfigError::Invalid(format!("cannot serialize Provider Config: {error}"))
        })?;
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        atomic_write(&self.path, &text)?;
        Ok(PersonalConfigSnapshot {
            revision: revision(&canonical)?,
            file: canonical,
        })
    }

    fn read_unlocked(&self) -> Result<Option<PersonalConfigSnapshot>, PersonalConfigError> {
        let text = match std::fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        let value: Value = serde_json::from_str(&text).map_err(|error| {
            PersonalConfigError::Invalid(format!("Provider Config is invalid: {error}"))
        })?;
        let file = decode(&value)?;
        let revision = revision(&file)?;
        Ok(Some(PersonalConfigSnapshot { revision, file }))
    }

    fn lock_shared(&self) -> Result<std::fs::File, PersonalConfigError> {
        let lock = self.lock_file()?;
        lock.lock_shared()?;
        Ok(lock)
    }

    fn lock_exclusive(&self) -> Result<std::fs::File, PersonalConfigError> {
        let lock = self.lock_file()?;
        lock.lock_exclusive()?;
        Ok(lock)
    }

    fn lock_file(&self) -> Result<std::fs::File, PersonalConfigError> {
        let path = self.path.with_extension("json.lock");
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        Ok(std::fs::OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            // 锁文件只要求「存在」，绝不能截断已有内容（clippy truncate_not_defined）
            .truncate(false)
            .open(path)?)
    }
}

fn atomic_write(path: &Path, contents: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temporary = path.with_file_name(format!(
        "{}.{}.tmp",
        path.file_name().unwrap_or_default().to_string_lossy(),
        std::process::id()
    ));
    std::fs::write(&temporary, contents)?;
    let mut attempts = 0;
    loop {
        match std::fs::rename(&temporary, path) {
            Ok(()) => return Ok(()),
            Err(error) if attempts < 6 && matches!(error.raw_os_error(), Some(5) | Some(32)) => {
                attempts += 1;
                std::thread::sleep(std::time::Duration::from_millis(50 * attempts));
            }
            Err(error) => {
                let _ = std::fs::remove_file(&temporary);
                return Err(error);
            }
        }
    }
}

fn validate(config: &PersonalConfig) -> Result<(), PersonalConfigError> {
    if let Some(order) = &config.provider_order {
        if order.iter().any(|id| id.trim().is_empty()) {
            return Err(PersonalConfigError::Invalid(
                "providerOrder entries must be non-empty".into(),
            ));
        }
    }
    let mut provider_ids = std::collections::HashSet::new();
    for rule in &config.provider_config_rules.provider_rules {
        if rule.provider_id.trim().is_empty() {
            return Err(PersonalConfigError::Invalid(
                "providerRules[].providerId must be non-empty".into(),
            ));
        }
        if !provider_ids.insert(rule.provider_id.as_str()) {
            return Err(PersonalConfigError::Invalid(format!(
                "duplicate providerId: {}",
                rule.provider_id
            )));
        }
        if let Some(template) = &rule.template_id {
            if !template.is_null()
                && !template
                    .as_str()
                    .is_some_and(|value| !value.trim().is_empty())
            {
                return Err(PersonalConfigError::Invalid(
                    "providerRules[].templateId must be a non-empty string or null".into(),
                ));
            }
        }
        validate_provider_config(&rule.config)?;
    }
    for rule in config
        .model_config_rules
        .provider_model_rules
        .iter()
        .chain(config.model_config_rules.manual_provider_model_rules.iter())
    {
        if rule.provider_id.trim().is_empty() || rule.model_id.trim().is_empty() {
            return Err(PersonalConfigError::Invalid(
                "model rules require non-empty providerId and modelId".into(),
            ));
        }
        if !rule.config.is_object() {
            return Err(PersonalConfigError::Invalid(
                "model rules[].config must be an object".into(),
            ));
        }
    }
    if let Some(selection) = &config.default_model_selection {
        let object = selection.as_object().ok_or_else(|| {
            PersonalConfigError::Invalid("defaultModelSelection must be an object".into())
        })?;
        for key in ["providerId", "modelId"] {
            if !object
                .get(key)
                .and_then(Value::as_str)
                .is_some_and(|value| !value.trim().is_empty())
            {
                return Err(PersonalConfigError::Invalid(format!(
                    "defaultModelSelection.{key} must be non-empty"
                )));
            }
        }
    }
    Ok(())
}

fn validate_provider_config(config: &Value) -> Result<(), PersonalConfigError> {
    let object = config.as_object().ok_or_else(|| {
        PersonalConfigError::Invalid("providerRules[].config must be an object".into())
    })?;
    for key in ["personalModelIds", "modelOrder"] {
        if let Some(value) = object.get(key) {
            let array = value.as_array().ok_or_else(|| {
                PersonalConfigError::Invalid(format!(
                    "providerRules[].config.{key} must be an array"
                ))
            })?;
            if array
                .iter()
                .any(|item| !item.as_str().is_some_and(|value| !value.trim().is_empty()))
            {
                return Err(PersonalConfigError::Invalid(format!(
                    "providerRules[].config.{key} entries must be non-empty strings"
                )));
            }
        }
    }
    for key in ["api", "access"] {
        if let Some(value) = object.get(key) {
            if !value.is_null() && !value.is_object() {
                return Err(PersonalConfigError::Invalid(format!(
                    "providerRules[].config.{key} must be an object"
                )));
            }
        }
    }
    Ok(())
}

fn reject_unknown_keys(
    object: &Map<String, Value>,
    allowed: &[&str],
    context: &str,
) -> Result<(), PersonalConfigError> {
    if let Some(key) = object.keys().find(|key| !allowed.contains(&key.as_str())) {
        return Err(PersonalConfigError::Invalid(format!(
            "{context} contains unknown key: {key}"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fixture() -> Value {
        serde_json::from_str(include_str!(
            "../../nc-code-host/tests/fixtures/provider-config-parity.json"
        ))
        .expect("fixture JSON")
    }

    fn temp_path(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "nc-provider-config-{}-{tag}.json",
            std::process::id()
        ))
    }

    #[test]
    fn decodes_and_encodes_the_shared_fixture() {
        let value = fixture();
        let decoded = decode(&value).expect("decode");
        assert_eq!(decoded.config.provider_config_rules.provider_rules.len(), 1);
        assert_eq!(
            decoded.config.provider_config_rules.provider_rules[0].provider_id,
            "parity-provider"
        );
        assert_eq!(
            decoded.config.model_config_rules.provider_model_rules.len(),
            1
        );
        let canonical = canonicalize(&value).expect("canonicalize");
        assert_eq!(canonical["schemaVersion"], 1);
        assert_eq!(canonicalize(&canonical).expect("idempotent"), canonical);
    }

    #[test]
    fn rejects_missing_and_future_versions() {
        let mut value = fixture();
        value.as_object_mut().unwrap().remove("schemaVersion");
        assert!(matches!(
            decode(&value),
            Err(PersonalConfigError::UnsupportedVersion(_))
        ));
        let mut future = fixture();
        future["schemaVersion"] = json!(2);
        assert!(matches!(
            decode(&future),
            Err(PersonalConfigError::UnsupportedVersion(_))
        ));
    }

    #[test]
    fn rejects_unknown_top_level_and_bad_provider_rules() {
        let mut value = fixture();
        value["extra"] = json!(true);
        assert!(matches!(
            decode(&value),
            Err(PersonalConfigError::Invalid(_))
        ));
        let mut bad = fixture();
        bad["config"]["providerConfigRules"]["providerRules"][0]["providerId"] = json!("");
        assert!(matches!(decode(&bad), Err(PersonalConfigError::Invalid(_))));
    }

    #[test]
    fn repository_round_trips_and_enforces_revision_cas() {
        let path = temp_path("repo");
        let _ = std::fs::remove_file(&path);
        let repo = PersonalConfigRepository::new(&path);
        assert!(repo.read().expect("read missing").is_none());
        let file = decode(&fixture()).expect("decode");
        let first = repo.write(None, &file).expect("write");
        assert_eq!(
            repo.read().expect("read").expect("present").revision,
            first.revision
        );
        assert!(
            repo.write(None, &file).is_err(),
            "missing CAS must fail after write"
        );
        let second = repo
            .update(|current| {
                current.config.provider_order =
                    Some(vec!["parity-provider".into(), "second-provider".into()]);
                Ok(())
            })
            .expect("update");
        assert_ne!(first.revision, second.revision);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("json.lock"));
    }
}
