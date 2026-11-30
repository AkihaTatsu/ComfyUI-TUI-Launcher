//! Prepare one validated ComfyUI argument vector, using its installed parser.
use super::{
    config::Config,
    i18n,
    schema::{FieldType, Schema},
};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};
use toml::Value;

const PROBE: &str = include_str!("../../assets/python/comfyui_cli_probe.py");

#[derive(Clone, Debug, Deserialize)]
pub struct FieldStatus {
    pub kind: String,
    pub detail: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct PreparedLaunch {
    pub argv: Vec<String>,
    pub omitted: Vec<String>,
    pub fields: BTreeMap<String, FieldStatus>,
    pub errors: Vec<String>,
}

impl PreparedLaunch {
    pub fn field_text(&self, key: &str) -> String {
        self.fields
            .get(key)
            .map(|status| {
                let label = i18n::t(&format!("cli_status_{}", status.kind));
                if status.detail.is_empty() {
                    label
                } else {
                    format!("{label}: {}", status.detail)
                }
            })
            .unwrap_or_default()
    }
    pub fn diagnostic(&self) -> String {
        self.errors.join("\n\n")
    }
}

#[derive(Debug, Serialize)]
struct ArgumentGroup {
    keys: Vec<String>,
    argv: Vec<String>,
}

#[derive(Serialize)]
struct Request {
    root: String,
    fields: BTreeMap<String, Vec<String>>,
    groups: Vec<ArgumentGroup>,
    extra: Vec<String>,
}

fn words(text: &str) -> Result<Vec<String>> {
    shlex::split(text).context(i18n::t("cli_invalid_quotes"))
}

fn scalar(value: &Value) -> Result<String> {
    match value {
        Value::String(s) => Ok(s.clone()),
        Value::Integer(v) => Ok(v.to_string()),
        Value::Float(v) => Ok(v.to_string()),
        _ => bail!("{}", i18n::t("cli_invalid_value")),
    }
}

fn request(schema: &Schema, cfg: &Config) -> Result<Request> {
    let mut request = Request {
        root: std::path::absolute(&cfg.general.comfyui_dir)?
            .to_string_lossy()
            .into_owned(),
        fields: BTreeMap::new(),
        groups: vec![],
        extra: vec![],
    };
    for field in schema.tabs.iter().flat_map(|tab| &tab.fields) {
        let value = cfg.comfy_settings.get(&field.key).unwrap_or(&field.default);
        let flags = match &field.ty {
            FieldType::Choice { options } if field.cli == "--{value}" => options
                .iter()
                .filter(|option| !option.value.is_empty())
                .map(|option| format!("--{}", option.value))
                .collect(),
            FieldType::GpuChoice => {
                vec!["--cuda-device".into(), "--cpu".into(), "--directml".into()]
            }
            _ => field
                .cli
                .split_whitespace()
                .next()
                .filter(|flag| flag.starts_with("--"))
                .map(|flag| vec![flag.to_string()])
                .unwrap_or_default(),
        };
        request.fields.insert(
            field.key.clone(),
            if field.key == "disable_api_nodes" {
                vec!["--offline".into(), "--disable-api-nodes".into()]
            } else {
                flags
            },
        );
        if value == &field.default || field.key == "fast_features" {
            continue;
        }
        let make = || -> Result<Vec<Vec<String>>> {
            if let FieldType::Toggle = field.ty {
                let enabled = value.as_bool().context(i18n::t("cli_invalid_value"))?;
                if !enabled {
                    return Ok(vec![]);
                }
                let mut args: Vec<String> =
                    field.cli.split_whitespace().map(str::to_string).collect();
                if field.key == "fast" {
                    if let Some(features) = cfg.get_comfy("fast_features") {
                        let values = words(&scalar(features)?)?;
                        for value in &values {
                            if ![
                                "fp16_accumulation",
                                "fp8_matrix_mult",
                                "cublas_ops",
                                "autotune",
                            ]
                            .contains(&value.as_str())
                            {
                                bail!("{}: {value}", i18n::t("cli_invalid_value"));
                            }
                        }
                        args.extend(values);
                    }
                }
                return Ok(vec![args]);
            }
            let text = scalar(value)?;
            if text.is_empty() {
                return Ok(vec![]);
            }
            if let FieldType::GpuChoice = field.ty {
                let args = super::gpu::config_value_to_cli_args(&text);
                if args.is_empty() && !text.starts_with("mps:") {
                    bail!("{}: {text}", i18n::t("cli_invalid_value"));
                }
                return Ok(if args.is_empty() { vec![] } else { vec![args] });
            }
            if let FieldType::Choice { options } = &field.ty {
                if !options.iter().any(|option| option.value == text) {
                    bail!("{}: {text}", i18n::t("cli_invalid_value"));
                }
            }
            let values =
                if ["list", "repeat", "pairs", "raw"].contains(&field.argument_mode.as_str()) {
                    words(&text)?
                } else {
                    vec![text.clone()]
                };
            for value in &values {
                match field.value_type.as_str() {
                    "int" => {
                        value.parse::<i64>().with_context(|| {
                            format!("{}: {value}", i18n::t("cli_invalid_value"))
                        })?;
                    }
                    "float" => {
                        value.parse::<f64>().with_context(|| {
                            format!("{}: {value}", i18n::t("cli_invalid_value"))
                        })?;
                    }
                    _ => {}
                }
            }
            if field.key == "cache_ram" && values.len() > 2 {
                bail!("{}", i18n::t("cli_cache_values"));
            }
            let flag = field.cli.split_whitespace().next().unwrap_or("");
            match field.argument_mode.as_str() {
                "raw" => Ok(vec![values]),
                "repeat" => Ok(values
                    .into_iter()
                    .map(|value| vec![flag.into(), value])
                    .collect()),
                "pairs" => {
                    if values.len() % 2 != 0 {
                        bail!("{}", i18n::t("cli_log_pairs"));
                    }
                    values
                        .chunks(2)
                        .map(|pair| {
                            if !["DEBUG", "DETAIL", "INFO", "WARNING", "ERROR", "CRITICAL"]
                                .contains(&pair[0].as_str())
                            {
                                bail!("{}: {}", i18n::t("cli_invalid_value"), pair[0]);
                            }
                            Ok(vec![flag.into(), pair[0].clone(), pair[1].clone()])
                        })
                        .collect()
                }
                "list" => Ok(vec![std::iter::once(flag.into()).chain(values).collect()]),
                _ => Ok(vec![field
                    .cli
                    .split_whitespace()
                    .map(|part| part.replace("{value}", &text))
                    .collect()]),
            }
        };
        let groups = make().with_context(|| i18n::t(&field.name))?;
        for argv in groups {
            if argv.is_empty() {
                continue;
            }
            if field.key == "extra_args" {
                request.extra.extend(argv);
            } else {
                let mut keys = vec![field.key.clone()];
                if field.key == "fast" {
                    keys.push("fast_features".into());
                }
                request.groups.push(ArgumentGroup { keys, argv });
            }
        }
    }
    Ok(request)
}

/// Run against the configured interpreter, preserving the launcher's cwd.
pub fn prepare(schema: &Schema, cfg: &Config) -> Result<PreparedLaunch> {
    let request = request(schema, cfg)?;
    let mut child = Command::new(&cfg.general.python)
        .args(["-B", "-c", PROBE])
        .envs(super::env::build(&cfg.network))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context(i18n::t("cli_probe_failed"))?;
    let mut stdin = child.stdin.take().context("probe stdin")?;
    stdin.write_all(&serde_json::to_vec(&request)?)?;
    drop(stdin);
    let output = child.wait_with_output()?;
    if !output.status.success() {
        bail!(
            "{}: {}",
            i18n::t("cli_probe_failed"),
            String::from_utf8_lossy(&output.stderr)
        );
    }
    serde_json::from_slice(&output.stdout).context(i18n::t("cli_probe_failed"))
}

pub fn command_text(cfg: &Config, prepared: &PreparedLaunch) -> String {
    let main = Path::new(&cfg.general.comfyui_dir).join("main.py");
    let mut parts = vec![quote(&cfg.general.python), quote(&main.to_string_lossy())];
    parts.extend(prepared.argv.iter().map(|arg| quote(arg)));
    let text = parts.join(" ");
    if cfg!(windows) {
        format!("& {text}")
    } else {
        text
    }
}

fn quote(value: &str) -> String {
    if cfg!(windows) {
        format!("'{}'", value.replace('\'', "''"))
    } else {
        format!("'{}'", value.replace('\'', "'\\''"))
    }
}

/// One background preparation slot shared by settings, preview and launch.
#[derive(Default)]
pub struct State {
    key: String,
    generation: u64,
    rx: Option<std::sync::mpsc::Receiver<(String, PreparedLaunch)>>,
    pub result: Option<PreparedLaunch>,
    pub launch_requested: bool,
}

impl State {
    pub fn invalidate(&mut self) {
        self.generation += 1;
        self.result = None;
    }
    pub fn request_launch(&mut self) {
        if !self.launch_requested {
            self.invalidate();
            self.launch_requested = true;
        }
    }
    pub fn tick(&mut self, cfg: &Config, schema: &Schema) -> bool {
        let wanted = format!(
            "{}:{:?}:{:?}:{:?}",
            self.generation, cfg.general, cfg.network, cfg.comfy_settings
        );
        let mut changed = false;
        if wanted != self.key {
            self.key = wanted.clone();
            self.result = None;
            changed = true;
        }
        if let Some(rx) = self.rx.take() {
            match rx.try_recv() {
                Ok((key, result)) => {
                    if key == wanted {
                        self.result = Some(result);
                        changed = true;
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => self.rx = Some(rx),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.result = Some(PreparedLaunch {
                        errors: vec![i18n::t("cli_probe_failed")],
                        ..Default::default()
                    });
                    changed = true;
                }
            }
        }
        if self.rx.is_none()
            && self.result.is_none()
            && !cfg.general.python.is_empty()
            && !cfg.general.comfyui_dir.is_empty()
        {
            let (tx, rx) = std::sync::mpsc::channel();
            self.rx = Some(rx);
            let cfg = cfg.clone();
            let schema = schema.clone();
            std::thread::spawn(move || {
                super::gpu::detect();
                let result = prepare(&schema, &cfg).unwrap_or_else(|error| PreparedLaunch {
                    errors: vec![format!("{error:#}")],
                    ..Default::default()
                });
                let _ = tx.send((wanted, result));
            });
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn configured(values: &[(&str, Value)]) -> (Schema, Config) {
        let schema = toml::from_str(super::super::schema::DEFAULT_SCHEMA).unwrap();
        let mut cfg = Config::default();
        cfg.general.comfyui_dir = ".".into();
        cfg.comfy_settings.extend(
            values
                .iter()
                .map(|(key, value)| (key.to_string(), value.clone())),
        );
        (schema, cfg)
    }
    fn args(values: &[(&str, Value)]) -> Vec<String> {
        let (schema, cfg) = configured(values);
        let request = request(&schema, &cfg).unwrap();
        request
            .groups
            .into_iter()
            .flat_map(|group| group.argv)
            .chain(request.extra)
            .collect()
    }
    #[test]
    fn scalar_paths_and_urls_keep_argument_boundaries() {
        for value in [
            "/tmp/输出 images/o'brien",
            r"C:\Users\Me\output images",
            "sqlite:///a database.db",
        ] {
            assert_eq!(
                args(&[("output_directory", Value::String(value.into()))]),
                vec!["--output-directory", value]
            );
        }
    }
    #[test]
    fn list_and_repeat_modes_handle_quoted_values() {
        assert_eq!(
            args(&[(
                "extra_model_paths_config",
                Value::String(r#""a path.yaml" 'C:\model files\paths.yaml'"#.into())
            )]),
            vec![
                "--extra-model-paths-config",
                "a path.yaml",
                r"C:\model files\paths.yaml"
            ]
        );
        assert_eq!(
            args(&[(
                "feature_flags",
                Value::String("first=true 'second=two words'".into())
            )]),
            vec![
                "--feature-flag",
                "first=true",
                "--feature-flag",
                "second=two words"
            ]
        );
        assert_eq!(
            args(&[(
                "verbose_files",
                Value::String("DEBUG 'a log.txt' INFO other.log".into())
            )]),
            vec![
                "--verbose",
                "DEBUG",
                "a log.txt",
                "--verbose",
                "INFO",
                "other.log"
            ]
        );
    }
    #[test]
    fn invalid_values_are_reported_before_version_filtering() {
        for (key, value) in [
            ("port", "abc"),
            ("cache_ram", "1 2 3"),
            ("cache_ram", "1 invalid"),
            ("verbose_files", "DEBUG"),
            ("verbose_files", "UNKNOWN file"),
            ("extra_args", "'unclosed"),
            ("verbose", "NOLEVEL"),
        ] {
            let (schema, cfg) = configured(&[(key, Value::String(value.into()))]);
            assert!(request(&schema, &cfg).is_err(), "{key}: {value}");
        }
    }
    #[test]
    fn fast_switch_preserves_old_boolean_and_selected_features() {
        let features = (
            "fast_features",
            Value::String("fp16_accumulation autotune".into()),
        );
        assert!(args(std::slice::from_ref(&features)).is_empty());
        assert_eq!(args(&[("fast", Value::Boolean(true))]), vec!["--fast"]);
        assert_eq!(
            args(&[("fast", Value::Boolean(true)), features]),
            vec!["--fast", "fp16_accumulation", "autotune"]
        );
    }
    #[test]
    fn native_conflicts_are_not_silently_resolved_by_builder() {
        assert_eq!(
            args(&[
                ("cuda_malloc", Value::Boolean(true)),
                ("disable_cuda_malloc", Value::Boolean(true))
            ]),
            vec!["--cuda-malloc", "--disable-cuda-malloc"]
        );
        assert_eq!(
            args(&[("gpu", Value::String("cuda:0,1".into()))]),
            vec!["--cuda-device", "0,1"]
        );
    }
    #[test]
    fn all_defaults_delegate_to_comfyui() {
        assert!(args(&[]).is_empty());
    }
    #[test]
    fn stale_background_result_cannot_launch_changed_configuration() {
        let mut state = State::default();
        let (tx, rx) = std::sync::mpsc::channel();
        state.rx = Some(rx);
        tx.send((
            "old configuration".into(),
            PreparedLaunch {
                argv: vec!["--cpu".into()],
                ..Default::default()
            },
        ))
        .unwrap();
        state.tick(&Config::default(), &Schema::default());
        assert!(state.result.is_none());
    }
    #[cfg(unix)]
    #[test]
    fn copied_command_round_trips_shell_special_characters() {
        let values = ["a path", "中文", "o'brien", r"C:\a b", "$HOME", "$(false)"];
        let command = format!(
            "printf '%s\\n' {}",
            values
                .iter()
                .map(|value| quote(value))
                .collect::<Vec<_>>()
                .join(" ")
        );
        let output = Command::new("sh").args(["-c", &command]).output().unwrap();
        assert!(output.status.success());
        assert_eq!(
            String::from_utf8(output.stdout)
                .unwrap()
                .lines()
                .collect::<Vec<_>>(),
            values
        );
    }
    #[test]
    fn full_preparation_against_selected_installation() {
        let Ok(root) = std::env::var("COMFYUI_CLI_TEST_ROOT") else {
            return;
        };
        let (schema, mut cfg) = configured(&[
            ("output_directory", Value::String("a 中文 path".into())),
            ("gpu", Value::String("cuda:0,1".into())),
            ("verbose", Value::String("DETAIL".into())),
        ]);
        cfg.general.comfyui_dir = root;
        cfg.general.python = std::env::var("COMFYUI_CLI_TEST_PYTHON").unwrap();
        let prepared = prepare(&schema, &cfg).unwrap();
        assert!(prepared.errors.is_empty(), "{:?}", prepared.errors);
        assert!(prepared.omitted.is_empty());
        assert!(prepared.argv.iter().any(|value| value == "a 中文 path"));
    }
}
