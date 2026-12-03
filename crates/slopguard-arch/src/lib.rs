use slopguard_core::{CheckReport, Config, Diagnostic, Severity, Verdict};
use std::path::Path;

#[must_use]
pub fn run_arch_checks(_root: &Path, _config: &Config) -> CheckReport {
    CheckReport {
        suite: "architecture-and-slop".to_string(),
        verdict: Verdict::Blocked,
        diagnostics: vec![Diagnostic {
            rule_id: "arch-engine-pending".to_string(),
            severity: Severity::Warning,
            location: "slopguard-arch".to_string(),
            message: "Motor arquitetural ainda nao implementado.".to_string(),
            fix_hint: "Avance para a Etapa 2 para ativar o grafo de dependencias e detector de slop.".to_string(),
        }],
    }
}
