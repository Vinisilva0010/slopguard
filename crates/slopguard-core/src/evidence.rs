use crate::{CheckReport, CoreError, Verdict};
use serde::{Deserialize, Serialize};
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

impl EvidenceBundle {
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

fn combine_verdicts(reports: &[CheckReport]) -> Verdict {
    if reports.iter().any(|r| r.verdict == Verdict::Fail) {
        Verdict::Fail
    } else if reports.iter().any(|r| r.verdict == Verdict::Blocked) {
        Verdict::Blocked
    } else {
        Verdict::Pass
    }
}
