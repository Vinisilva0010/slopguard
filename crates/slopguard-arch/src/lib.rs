pub mod detect;
pub mod graph;

pub use detect::detect_project_template;
pub use graph::{build_dependency_graph, DependencyEdge, DependencyGraph};

use regex::Regex;
use slopguard_core::{BannedPattern, BoundaryRule, CheckReport, Config, Diagnostic, Severity, Verdict};
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::{DirEntry, WalkDir};

const CODE_EXTENSIONS: &[&str] = &["rs", "ts", "tsx", "js", "jsx", "py", "go"];
const WORKAROUND_MARKERS: &[&str] = &[
    "workaround",
    "quick fix",
    "temporary fix",
    "hack",
    "gambiarra",
    "fixme",
    "todo",
];

#[must_use]
pub fn run_arch_checks(root: &Path, config: &Config) -> CheckReport {
    let mut diagnostics = Vec::new();
    let files = collect_files(root, &config.project.ignore_dirs);

    check_architecture(root, &files, &config.architecture.rules, &mut diagnostics);
    check_banned_patterns(root, &files, &config.slop.banned_patterns, &mut diagnostics);
    check_comment_slop(root, &files, config, &mut diagnostics);

    let verdict = if diagnostics.iter().any(|d| d.severity == Severity::Error) {
        Verdict::Fail
    } else {
        Verdict::Pass
    };

    CheckReport {
        suite: "architecture-and-slop".to_string(),
        verdict,
        diagnostics,
        evidence: Vec::new(),
    }
}

fn collect_files(root: &Path, ignore_dirs: &[String]) -> Vec<PathBuf> {
    let walker = WalkDir::new(root)
        .into_iter()
        .filter_entry(|entry| !is_ignored_dir(entry, ignore_dirs));

    let mut files = Vec::new();
    for entry in walker.flatten() {
        if entry.file_type().is_file() {
            files.push(entry.into_path());
        }
    }
    files
}

fn is_ignored_dir(entry: &DirEntry, ignore_dirs: &[String]) -> bool {
    if !entry.file_type().is_dir() {
        return false;
    }
    entry
        .file_name()
        .to_str()
        .is_some_and(|name| ignore_dirs.iter().any(|ignored| ignored == name))
}

fn relative_unix_path(root: &Path, file: &Path) -> String {
    file.strip_prefix(root)
        .unwrap_or(file)
        .to_string_lossy()
        .replace('\\', "/")
}

fn file_extension(path: &Path) -> Option<&str> {
    path.extension().and_then(|ext| ext.to_str())
}

fn is_code_file(path: &Path) -> bool {
    file_extension(path).is_some_and(|ext| CODE_EXTENSIONS.contains(&ext))
}

fn check_architecture(
    root: &Path,
    files: &[PathBuf],
    rules: &[BoundaryRule],
    diagnostics: &mut Vec<Diagnostic>,
) {
    for rule in rules {
        let from_prefix = rule.from.trim_end_matches('/');
        let rust_ident = rule.forbid_import.replace('-', "_");

        for file in files {
            let rel = relative_unix_path(root, file);
            if !rel.starts_with(from_prefix) {
                continue;
            }

            let is_cargo_toml = file.file_name().and_then(|n| n.to_str()) == Some("Cargo.toml");
            if !is_cargo_toml && !is_code_file(file) {
                continue;
            }

            let Ok(content) = fs::read_to_string(file) else {
                continue;
            };

            let ext = file_extension(file).unwrap_or("");
            for (idx, line) in content.lines().enumerate() {
                let trimmed = line.trim();
                let violates = if is_cargo_toml {
                    trimmed.starts_with(&rule.forbid_import)
                        && (trimmed.contains('=') || trimmed.contains(".workspace"))
                } else {
                    line_imports_target(trimmed, ext, &rule.forbid_import, &rust_ident)
                };

                if violates {
                    diagnostics.push(Diagnostic {
                        rule_id: rule.id.clone(),
                        severity: Severity::Error,
                        location: format!("{}:{}", rel, idx + 1),
                        message: format!(
                            "Fronteira arquitetural violada: '{}' nao pode importar '{}'.",
                            rule.from, rule.forbid_import
                        ),
                        fix_hint: rule.fix_hint.clone(),
                    });
                }
            }
        }
    }
}

fn line_imports_target(trimmed: &str, ext: &str, target: &str, rust_ident: &str) -> bool {
    match ext {
        "rs" => {
            (trimmed.starts_with("use ") || trimmed.starts_with("extern crate "))
                && (trimmed.contains(target) || trimmed.contains(rust_ident))
        }
        "ts" | "tsx" | "js" | "jsx" => {
            (trimmed.starts_with("import ") || trimmed.contains("require("))
                && trimmed.contains(target)
        }
        "py" => {
            (trimmed.starts_with("import ") || trimmed.starts_with("from "))
                && trimmed.contains(target)
        }
        "go" => trimmed.starts_with('"') && trimmed.contains(target),
        _ => false,
    }
}

fn check_banned_patterns(
    root: &Path,
    files: &[PathBuf],
    patterns: &[BannedPattern],
    diagnostics: &mut Vec<Diagnostic>,
) {
    for rule in patterns {
        let compiled_regex = if rule.is_regex {
            match Regex::new(&rule.pattern) {
                Ok(re) => Some(re),
                Err(err) => {
                    diagnostics.push(Diagnostic {
                        rule_id: rule.id.clone(),
                        severity: Severity::Error,
                        location: "slopguard.toml".to_string(),
                        message: format!("Regex invalida na regra '{}': {err}", rule.id),
                        fix_hint: "Corrija a expressao regular ou defina is_regex = false.".to_string(),
                    });
                    continue;
                }
            }
        } else {
            None
        };

        for file in files {
            if !is_code_file(file) {
                continue;
            }
            if !rule.include_extensions.is_empty() {
                let matches_ext = file_extension(file)
                    .is_some_and(|ext| rule.include_extensions.iter().any(|allowed| allowed == ext));
                if !matches_ext {
                    continue;
                }
            }

            let rel = relative_unix_path(root, file);
            if rule.exclude_files.contains(&rel) {
                continue;
            }

            let Ok(content) = fs::read_to_string(file) else {
                continue;
            };

            for (idx, line) in content.lines().enumerate() {
                let matched = match &compiled_regex {
                    Some(re) => re.is_match(line),
                    None => line.contains(&rule.pattern),
                };

                if matched {
                    diagnostics.push(Diagnostic {
                        rule_id: rule.id.clone(),
                        severity: Severity::Error,
                        location: format!("{}:{}", rel, idx + 1),
                        message: rule.message.clone(),
                        fix_hint: rule.fix_hint.clone(),
                    });
                }
            }
        }
    }
}

fn check_comment_slop(
    root: &Path,
    files: &[PathBuf],
    config: &Config,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let max_ratio = config.slop.max_comment_ratio;
    let check_workarounds = config.slop.forbid_workaround_comments;

    if max_ratio.is_none() && !check_workarounds {
        return;
    }

    for file in files {
        if !is_code_file(file) {
            continue;
        }
        let Ok(content) = fs::read_to_string(file) else {
            continue;
        };

        let rel = relative_unix_path(root, file);
        let ext = file_extension(file).unwrap_or("");
        let mut non_empty_lines: usize = 0;
        let mut comment_lines: usize = 0;

        for (idx, line) in content.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            non_empty_lines += 1;

            if is_regular_comment(trimmed, ext) {
                comment_lines += 1;

                if check_workarounds {
                    let lower = trimmed.to_lowercase();
                    if let Some(marker) = WORKAROUND_MARKERS.iter().find(|m| lower.contains(*m)) {
                        diagnostics.push(Diagnostic {
                            rule_id: "slop-workaround-comment".to_string(),
                            severity: Severity::Error,
                            location: format!("{}:{}", rel, idx + 1),
                            message: format!(
                                "Comentario de atalho detectado ('{marker}'): comentarios nao impedem bugs e sao copiados por agentes."
                            ),
                            fix_hint: "Remova o atalho e resolva a causa raiz em codigo, ou transforme a restricao em um tipo/lint deterministico.".to_string(),
                        });
                    }
                }
            }
        }

        if let Some(limit) = max_ratio {
            if non_empty_lines >= 10 {
                let ratio = (comment_lines as f32) / (non_empty_lines as f32);
                if ratio > limit {
                    diagnostics.push(Diagnostic {
                        rule_id: "slop-comment-ratio".to_string(),
                        severity: Severity::Error,
                        location: rel,
                        message: format!(
                            "Taxa de comentarios ({:.0}%) acima do limite configurado ({:.0}%).",
                            ratio * 100.0,
                            limit * 100.0
                        ),
                        fix_hint: "Remova comentarios narrativos que apenas repetem o codigo; deixe nomes claros e tipos falarem por si.".to_string(),
                    });
                }
            }
        }
    }
}

fn is_regular_comment(trimmed: &str, ext: &str) -> bool {
    match ext {
        "rs" => {
            (trimmed.starts_with("//") && !trimmed.starts_with("///") && !trimmed.starts_with("//!"))
                || trimmed.starts_with("/*")
        }
        "py" => trimmed.starts_with('#') && !trimmed.starts_with("#!"),
        _ => trimmed.starts_with("//") || trimmed.starts_with("/*"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slopguard_core::{ArchitectureConfig, ProjectConfig, SlopConfig};

    fn make_temp_dir(label: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!(
            "slopguard_arch_{}_{}",
            label,
            std::process::id()
        ));
        if dir.exists() {
            fs::remove_dir_all(&dir)?;
        }
        fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    #[test]
    fn detects_architecture_boundary_violation() -> Result<(), Box<dyn std::error::Error>> {
        let dir = make_temp_dir("boundary")?;
        let core_dir = dir.join("crates/core/src");
        fs::create_dir_all(&core_dir)?;
        fs::write(core_dir.join("lib.rs"), "use my_cli::Runner;\npub fn ok() {}\n")?;

        let cfg = Config {
            project: ProjectConfig::default(),
            architecture: ArchitectureConfig {
                rules: vec![BoundaryRule {
                    id: "no-cli-in-core".to_string(),
                    from: "crates/core".to_string(),
                    forbid_import: "my-cli".to_string(),
                    fix_hint: "Inverta a dependencia usando trait no core.".to_string(),
                }],
            },
            slop: SlopConfig::default(),
            runtime: Default::default(),
        };

        let report = run_arch_checks(&dir, &cfg);
        fs::remove_dir_all(&dir)?;

        assert_eq!(report.verdict, Verdict::Fail);
        assert_eq!(report.diagnostics.len(), 1);
        assert_eq!(report.diagnostics[0].rule_id, "no-cli-in-core");
        Ok(())
    }

    #[test]
    fn detects_banned_pattern_and_workaround_comment() -> Result<(), Box<dyn std::error::Error>> {
        let dir = make_temp_dir("slop")?;
        let src_dir = dir.join("src");
        fs::create_dir_all(&src_dir)?;
        fs::write(
            src_dir.join("main.rs"),
            "// quick fix para passar no teste\nfn main() { let _ = Some(1).unwrap(); }\n",
        )?;

        let cfg = Config {
            project: ProjectConfig::default(),
            architecture: ArchitectureConfig::default(),
            slop: SlopConfig {
                max_comment_ratio: Some(0.30),
                forbid_workaround_comments: true,
                banned_patterns: vec![BannedPattern {
                    id: "no-unwrap".to_string(),
                    pattern: ".unwrap()".to_string(),
                    is_regex: false,
                    include_extensions: vec!["rs".to_string()],
                    exclude_files: vec![],
                    message: "Sem unwrap em producao.".to_string(),
                    fix_hint: "Use '?' ou match.".to_string(),
                }],
            },
            runtime: Default::default(),
        };

        let report = run_arch_checks(&dir, &cfg);
        fs::remove_dir_all(&dir)?;

        assert_eq!(report.verdict, Verdict::Fail);
        assert_eq!(report.diagnostics.len(), 2);
        Ok(())
    }

    #[test]
    fn clean_repo_returns_pass() -> Result<(), Box<dyn std::error::Error>> {
        let dir = make_temp_dir("clean")?;
        let src_dir = dir.join("src");
        fs::create_dir_all(&src_dir)?;
        fs::write(src_dir.join("lib.rs"), "pub fn soma(a: i32, b: i32) -> i32 { a + b }\n")?;

        let cfg = Config::default();
        let report = run_arch_checks(&dir, &cfg);
        fs::remove_dir_all(&dir)?;

        assert_eq!(report.verdict, Verdict::Pass);
        assert!(report.diagnostics.is_empty());
        Ok(())
    }

    #[test]
    fn auto_detects_node_and_python_stacks() -> Result<(), Box<dyn std::error::Error>> {
        let node_dir = make_temp_dir("detect_node")?;
        fs::write(node_dir.join("package.json"), r#"{"name":"web","scripts":{"test":"vitest"}}"#)?;
        let (stack, toml_str) = detect_project_template(&node_dir, "web");
        fs::remove_dir_all(&node_dir)?;
        assert_eq!(stack, "Node / TypeScript");
        assert!(toml_str.contains("npm test"));

        let py_dir = make_temp_dir("detect_py")?;
        fs::write(py_dir.join("pyproject.toml"), "[project]\nname = \"pyapp\"\n")?;
        let (py_stack, py_toml) = detect_project_template(&py_dir, "pyapp");
        fs::remove_dir_all(&py_dir)?;
        assert_eq!(py_stack, "Python");
        assert!(py_toml.contains("no-bare-except"));
        Ok(())
    }

    #[test]
    fn builds_workspace_graph_and_marks_forbidden_edge() -> Result<(), Box<dyn std::error::Error>> {
        let dir = make_temp_dir("graph_ws")?;
        fs::create_dir_all(dir.join("crates/app-core"))?;
        fs::create_dir_all(dir.join("crates/app-cli"))?;
        fs::write(
            dir.join("crates/app-core/Cargo.toml"),
            "[package]\nname = \"app-core\"\n[dependencies]\napp-cli = { path = \"../app-cli\" }\n",
        )?;
        fs::write(
            dir.join("crates/app-cli/Cargo.toml"),
            "[package]\nname = \"app-cli\"\n[dependencies]\napp-core = { path = \"../app-core\" }\n",
        )?;

        let cfg = Config {
            project: ProjectConfig::default(),
            architecture: ArchitectureConfig {
                rules: vec![BoundaryRule {
                    id: "core-no-cli".to_string(),
                    from: "crates/app-core".to_string(),
                    forbid_import: "app-cli".to_string(),
                    fix_hint: "Remova dependencia.".to_string(),
                }],
            },
            slop: SlopConfig::default(),
            runtime: Default::default(),
        };

        let graph = build_dependency_graph(&dir, &cfg);
        fs::remove_dir_all(&dir)?;

        assert_eq!(graph.nodes, vec!["app-cli".to_string(), "app-core".to_string()]);
        assert_eq!(graph.edges.len(), 2);
        let mermaid = graph.to_mermaid();
        assert!(mermaid.contains("app_core -. FORBIDDEN .-> app_cli"));
        assert!(mermaid.contains("app_cli --> app_core"));
        Ok(())
    }
}
