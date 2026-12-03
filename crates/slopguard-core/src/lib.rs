pub mod evidence;

pub use evidence::{diff_bundles, DiffReport, EvidenceBundle};

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Verdict {
    Pass,
    Fail,
    Blocked,
}

impl Verdict {
    #[must_use]
    pub fn exit_code(self) -> u8 {
        match self {
            Self::Pass => 0,
            Self::Fail => 1,
            Self::Blocked => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub rule_id: String,
    pub severity: Severity,
    pub location: String,
    pub message: String,
    pub fix_hint: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidenceItem {
    pub id: String,
    pub feature: String,
    pub kind: String,
    pub verdict: Verdict,
    pub duration_ms: u64,
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckReport {
    pub suite: String,
    pub verdict: Verdict,
    pub diagnostics: Vec<Diagnostic>,
    #[serde(default)]
    pub evidence: Vec<EvidenceItem>,
}

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("nao foi possivel ler o arquivo '{path}': {source}")]
    ReadConfig {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("slopguard.toml invalido: {0}")]
    ParseConfig(#[from] toml::de::Error),
    #[error("nao foi possivel gravar evidencia em '{path}': {source}")]
    WriteEvidence {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("erro ao serializar/ler evidencia em JSON: {0}")]
    SerializeEvidence(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub project: ProjectConfig,
    #[serde(default)]
    pub architecture: ArchitectureConfig,
    #[serde(default)]
    pub slop: SlopConfig,
    #[serde(default)]
    pub runtime: RuntimeConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectConfig {
    #[serde(default = "default_project_name")]
    pub name: String,
    #[serde(default = "default_ignore_dirs")]
    pub ignore_dirs: Vec<String>,
}

impl Default for ProjectConfig {
    fn default() -> Self {
        Self {
            name: default_project_name(),
            ignore_dirs: default_ignore_dirs(),
        }
    }
}

fn default_project_name() -> String {
    "meu-projeto".to_string()
}

fn default_ignore_dirs() -> Vec<String> {
    vec![
        ".git".to_string(),
        "target".to_string(),
        "node_modules".to_string(),
        "dist".to_string(),
        ".slopguard".to_string(),
    ]
}

fn default_true() -> bool {
    true
}

fn default_cli_timeout_ms() -> u64 {
    30_000
}

fn default_http_method() -> String {
    "GET".to_string()
}

fn default_http_status() -> u16 {
    200
}

fn default_http_timeout_ms() -> u64 {
    5000
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ArchitectureConfig {
    #[serde(default)]
    pub rules: Vec<BoundaryRule>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoundaryRule {
    pub id: String,
    pub from: String,
    pub forbid_import: String,
    pub fix_hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlopConfig {
    #[serde(default)]
    pub max_comment_ratio: Option<f32>,
    #[serde(default = "default_true")]
    pub forbid_workaround_comments: bool,
    #[serde(default)]
    pub banned_patterns: Vec<BannedPattern>,
}

impl Default for SlopConfig {
    fn default() -> Self {
        Self {
            max_comment_ratio: None,
            forbid_workaround_comments: true,
            banned_patterns: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BannedPattern {
    pub id: String,
    pub pattern: String,
    #[serde(default)]
    pub is_regex: bool,
    #[serde(default)]
    pub include_extensions: Vec<String>,
    #[serde(default)]
    pub exclude_files: Vec<String>,
    pub message: String,
    pub fix_hint: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RuntimeConfig {
    #[serde(default)]
    pub checks: Vec<RuntimeInvariant>,
    #[serde(default)]
    pub http_checks: Vec<HttpInvariant>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeInvariant {
    pub id: String,
    pub feature: String,
    pub command: String,
    #[serde(default)]
    pub require_env: Vec<String>,
    #[serde(default)]
    pub expect_exit_code: i32,
    #[serde(default)]
    pub expect_stdout_contains: Vec<String>,
    #[serde(default)]
    pub forbid_stderr_contains: Vec<String>,
    #[serde(default)]
    pub expect_json_keys: Vec<String>,
    #[serde(default)]
    pub max_duration_ms: Option<u64>,
    #[serde(default = "default_cli_timeout_ms")]
    pub timeout_ms: u64,
    #[serde(default)]
    pub idempotent: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HttpInvariant {
    pub id: String,
    pub feature: String,
    pub url: String,
    #[serde(default = "default_http_method")]
    pub method: String,
    #[serde(default = "default_http_status")]
    pub expect_status: u16,
    #[serde(default)]
    pub expect_body_contains: Vec<String>,
    #[serde(default)]
    pub expect_json_keys: Vec<String>,
    #[serde(default)]
    pub max_duration_ms: Option<u64>,
    #[serde(default = "default_http_timeout_ms")]
    pub timeout_ms: u64,
}

impl Config {
    pub fn load(path: &Path) -> Result<Self, CoreError> {
        let raw = fs::read_to_string(path).map_err(|source| CoreError::ReadConfig {
            path: path.display().to_string(),
            source,
        })?;
        let parsed: Self = toml::from_str(&raw)?;
        Ok(parsed)
    }

    #[must_use]
    pub fn default_template(project_name: &str) -> String {
        format!(
            r#"[project]
name = "{project_name}"
ignore_dirs = [".git", "target", "node_modules", "dist", ".slopguard"]

[[architecture.rules]]
id = "arch-core-no-cli"
from = "crates/slopguard-core"
forbid_import = "slopguard-cli"
fix_hint = "Mova tipos compartilhados para slopguard-core; o core nao pode depender da camada de CLI."

[[architecture.rules]]
id = "arch-arch-no-runtime"
from = "crates/slopguard-arch"
forbid_import = "slopguard-runtime"
fix_hint = "Mantenha analise estatica e verificacao em runtime desacopladas; compartilhe contratos via slopguard-core."

[[architecture.rules]]
id = "arch-runtime-no-arch"
from = "crates/slopguard-runtime"
forbid_import = "slopguard-arch"
fix_hint = "Mantenha verificacao em runtime independente do motor estatico; compartilhe contratos via slopguard-core."

[slop]
max_comment_ratio = 0.25
forbid_workaround_comments = true

[[slop.banned_patterns]]
id = "no-unwrap-in-prod"
pattern = ".unwrap()"
include_extensions = ["rs"]
exclude_files = ["crates/slopguard-core/src/lib.rs", "crates/slopguard-arch/src/lib.rs", "crates/slopguard-arch/src/detect.rs"]
message = "Uso de .unwrap() proibido em codigo de producao."
fix_hint = "Propague o erro com '?' ou trate explicitamente com match / ok_or."

[[runtime.checks]]
id = "cli-help-works"
feature = "CLI Help"
command = "cargo run --quiet -- --help"
expect_exit_code = 0
expect_stdout_contains = ["slopguard"]
max_duration_ms = 15000
timeout_ms = 30000
idempotent = true

[[runtime.checks]]
id = "arch-check-json-contract"
feature = "Contrato JSON do check arquitetural"
command = "cargo run --quiet -- check --json"
expect_exit_code = 0
expect_json_keys = ["suite", "verdict", "diagnostics", "evidence"]
max_duration_ms = 15000
timeout_ms = 30000

[[runtime.checks]]
id = "feature-map-works"
feature = "Mapa de Arquitetura e Features"
command = "cargo run --quiet -- map"
expect_exit_code = 0
expect_stdout_contains = ["Feature Map"]
max_duration_ms = 15000
timeout_ms = 30000
idempotent = true
"#
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_template_is_valid_toml() -> Result<(), Box<dyn std::error::Error>> {
        let content = Config::default_template("demo");
        let parsed: Config = toml::from_str(&content)?;
        assert_eq!(parsed.project.name, "demo");
        assert_eq!(parsed.architecture.rules.len(), 3);
        assert!(parsed.slop.forbid_workaround_comments);
        assert_eq!(parsed.slop.banned_patterns.len(), 1);
        assert_eq!(parsed.runtime.checks.len(), 3);
        Ok(())
    }

    #[test]
    fn verdict_exit_codes_are_deterministic() {
        assert_eq!(Verdict::Pass.exit_code(), 0);
        assert_eq!(Verdict::Fail.exit_code(), 1);
        assert_eq!(Verdict::Blocked.exit_code(), 2);
    }

    #[test]
    fn evidence_bundle_precedence_and_markdown() {
        let pass_report = CheckReport {
            suite: "architecture-and-slop".to_string(),
            verdict: Verdict::Pass,
            diagnostics: vec![],
            evidence: vec![],
        };
        let blocked_report = CheckReport {
            suite: "runtime-invariants".to_string(),
            verdict: Verdict::Blocked,
            diagnostics: vec![Diagnostic {
                rule_id: "db-check".to_string(),
                severity: Severity::Warning,
                location: "feature:DB".to_string(),
                message: "DATABASE_URL ausente.".to_string(),
                fix_hint: "Exporte DATABASE_URL.".to_string(),
            }],
            evidence: vec![EvidenceItem {
                id: "db-check".to_string(),
                feature: "DB".to_string(),
                kind: "cli".to_string(),
                verdict: Verdict::Blocked,
                duration_ms: 0,
                summary: "Bloqueado.".to_string(),
            }],
        };

        let bundle = EvidenceBundle::from_reports("demo", vec![pass_report, blocked_report]);
        assert_eq!(bundle.verdict, Verdict::Blocked);

        let md = bundle.to_markdown();
        assert!(md.contains("# Evidence Bundle — demo"));
        assert!(md.contains("Exporte DATABASE_URL."));
        assert!(md.contains("| `db-check` | DB |"));
    }

    #[test]
    fn evidence_diff_detects_verdict_and_latency_regressions() {
        let baseline = EvidenceBundle::from_reports(
            "demo",
            vec![CheckReport {
                suite: "runtime-invariants".to_string(),
                verdict: Verdict::Pass,
                diagnostics: vec![],
                evidence: vec![EvidenceItem {
                    id: "api-status".to_string(),
                    feature: "Status".to_string(),
                    kind: "http".to_string(),
                    verdict: Verdict::Pass,
                    duration_ms: 200,
                    summary: "Passou.".to_string(),
                }],
            }],
        );

        let current = EvidenceBundle::from_reports(
            "demo",
            vec![CheckReport {
                suite: "runtime-invariants".to_string(),
                verdict: Verdict::Fail,
                diagnostics: vec![Diagnostic {
                    rule_id: "api-status".to_string(),
                    severity: Severity::Error,
                    location: "http://localhost".to_string(),
                    message: "HTTP 500".to_string(),
                    fix_hint: "Corrija handler.".to_string(),
                }],
                evidence: vec![EvidenceItem {
                    id: "api-status".to_string(),
                    feature: "Status".to_string(),
                    kind: "http".to_string(),
                    verdict: Verdict::Fail,
                    duration_ms: 500,
                    summary: "Falhou.".to_string(),
                }],
            }],
        );

        let diff = diff_bundles(&baseline, &current, 50);
        assert_eq!(diff.verdict, Verdict::Fail);
        assert!(diff.regressions.len() >= 3);
    }
}
