use slopguard_core::{CheckReport, Config, Diagnostic, Severity, Verdict};
use std::path::Path;

#[must_use]
pub fn run_runtime_checks(_root: &Path, _config: &Config) -> CheckReport {
    CheckReport {
        suite: "runtime-invariants".to_string(),
        verdict: Verdict::Blocked,
        diagnostics: vec![Diagnostic {
            rule_id: "runtime-engine-pending".to_string(),
            severity: Severity::Warning,
            location: "slopguard-runtime".to_string(),
            message: "Motor de invariantes em runtime ainda nao implementado.".to_string(),
            fix_hint: "Avance para a Etapa 3 para executar os checks de CLI/HTTP.".to_string(),
        }],
    }
}
