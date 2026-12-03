use crate::{CheckReport, CoreError, EvidenceItem, Verdict};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidenceBundle {
    pub project: String,
    pub verdict: Verdict,
    pub generated_at_unix: u64,
    pub reports: Vec<CheckReport>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffReport {
    pub verdict: Verdict,
    pub regressions: Vec<String>,
    pub improvements: Vec<String>,
}

impl EvidenceBundle {
    pub fn load(path: &Path) -> Result<Self, CoreError> {
        let raw = fs::read_to_string(path).map_err(|source| CoreError::ReadConfig {
            path: path.display().to_string(),
            source,
        })?;
        let bundle: Self = serde_json::from_str(&raw)?;
        Ok(bundle)
    }

    #[must_use]
    pub fn from_reports(project: impl Into<String>, reports: Vec<CheckReport>) -> Self {
        let verdict = combine_verdicts(&reports);
        let generated_at_unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        Self {
            project: project.into(),
            verdict,
            generated_at_unix,
            reports,
        }
    }

    #[must_use]
    pub fn to_markdown(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "# Evidence Bundle — {}", self.project);
        let _ = writeln!(out);
        let _ = writeln!(out, "- **Veredito final:** `{:?}`", self.verdict);
        let _ = writeln!(out, "- **Timestamp (Unix):** `{}`", self.generated_at_unix);
        let _ = writeln!(out);

        for report in &self.reports {
            let _ = writeln!(out, "## Suite: `{}` (`{:?}`)", report.suite, report.verdict);
            let _ = writeln!(out);

            if !report.evidence.is_empty() {
                let _ = writeln!(out, "| ID | Feature | Tipo | Veredito | Duracao | Resumo |");
                let _ = writeln!(out, "| --- | --- | --- | --- | --- | --- |");
                for item in &report.evidence {
                    let _ = writeln!(
                        out,
                        "| `{}` | {} | `{}` | `{:?}` | {}ms | {} |",
                        item.id,
                        item.feature,
                        item.kind,
                        item.verdict,
                        item.duration_ms,
                        item.summary
                    );
                }
                let _ = writeln!(out);
            }

            if report.diagnostics.is_empty() {
                let _ = writeln!(out, "Nenhuma violacao encontrada.");
                let _ = writeln!(out);
            } else {
                let _ = writeln!(out, "### Diagnosticos");
                let _ = writeln!(out);
                for diag in &report.diagnostics {
                    let _ = writeln!(
                        out,
                        "- **`{}`** (`{}`) — {}",
                        diag.rule_id, diag.location, diag.message
                    );
                    let _ = writeln!(out, "  - **Como corrigir:** {}", diag.fix_hint);
                }
                let _ = writeln!(out);
            }
        }

        out
    }

    pub fn write_to_dir(&self, dir: &Path) -> Result<(PathBuf, PathBuf), CoreError> {
        fs::create_dir_all(dir).map_err(|source| CoreError::WriteEvidence {
            path: dir.display().to_string(),
            source,
        })?;

        let json_path = dir.join("evidence.json");
        let md_path = dir.join("evidence.md");

        let json = serde_json::to_string_pretty(self)?;
        fs::write(&json_path, json).map_err(|source| CoreError::WriteEvidence {
            path: json_path.display().to_string(),
            source,
        })?;

        let md = self.to_markdown();
        fs::write(&md_path, md).map_err(|source| CoreError::WriteEvidence {
            path: md_path.display().to_string(),
            source,
        })?;

        Ok((json_path, md_path))
    }
}

#[must_use]
pub fn diff_bundles(
    baseline: &EvidenceBundle,
    current: &EvidenceBundle,
    max_latency_increase_pct: u64,
) -> DiffReport {
    let mut regressions = Vec::new();
    let mut improvements = Vec::new();

    if verdict_rank(current.verdict) > verdict_rank(baseline.verdict) {
        regressions.push(format!(
            "Veredito geral regrediu: {:?} -> {:?}.",
            baseline.verdict, current.verdict
        ));
    } else if verdict_rank(current.verdict) < verdict_rank(baseline.verdict) {
        improvements.push(format!(
            "Veredito geral melhorou: {:?} -> {:?}.",
            baseline.verdict, current.verdict
        ));
    }

    let base_diags: usize = baseline.reports.iter().map(|r| r.diagnostics.len()).sum();
    let curr_diags: usize = current.reports.iter().map(|r| r.diagnostics.len()).sum();
    if curr_diags > base_diags {
        regressions.push(format!(
            "Numero de diagnosticos aumentou: {} -> {}.",
            base_diags, curr_diags
        ));
    } else if curr_diags < base_diags {
        improvements.push(format!(
            "Numero de diagnosticos reduziu: {} -> {}.",
            base_diags, curr_diags
        ));
    }

    let base_items = index_evidence(baseline);
    let curr_items = index_evidence(current);

    for (id, curr) in &curr_items {
        if let Some(base) = base_items.get(id) {
            if verdict_rank(curr.verdict) > verdict_rank(base.verdict) {
                regressions.push(format!(
                    "Invariante '{}' ({}) regrediu: {:?} -> {:?}.",
                    id, curr.feature, base.verdict, curr.verdict
                ));
            } else if verdict_rank(curr.verdict) < verdict_rank(base.verdict) {
                improvements.push(format!(
                    "Invariante '{}' ({}) melhorou: {:?} -> {:?}.",
                    id, curr.feature, base.verdict, curr.verdict
                ));
            }

            if base.duration_ms >= 100 {
                let threshold = base.duration_ms
                    .saturating_add(base.duration_ms.saturating_mul(max_latency_increase_pct) / 100);
                if curr.duration_ms > threshold {
                    regressions.push(format!(
                        "Regressao de latencia em '{}' ({}): {}ms -> {}ms (limite +{}%).",
                        id, curr.feature, base.duration_ms, curr.duration_ms, max_latency_increase_pct
                    ));
                }
            }
        }
    }

    let verdict = if regressions.is_empty() {
        Verdict::Pass
    } else {
        Verdict::Fail
    };

    DiffReport {
        verdict,
        regressions,
        improvements,
    }
}

fn index_evidence(bundle: &EvidenceBundle) -> BTreeMap<&str, &EvidenceItem> {
    let mut map = BTreeMap::new();
    for report in &bundle.reports {
        for item in &report.evidence {
            map.insert(item.id.as_str(), item);
        }
    }
    map
}

fn verdict_rank(v: Verdict) -> u8 {
    match v {
        Verdict::Pass => 0,
        Verdict::Blocked => 1,
        Verdict::Fail => 2,
    }
}

fn combine_verdicts(reports: &[CheckReport]) -> Verdict {
    if reports.iter().any(|r| r.verdict == Verdict::Fail) {
        Verdict::Fail
    } else if reports.iter().any(|r| r.verdict == Verdict::Blocked) {
        Verdict::Blocked
    } else {
        Verdict::Pass
    }
}
