use slopguard_core::Config;
use std::fs;
use std::path::Path;

#[must_use]
pub fn detect_project_template(root: &Path, project_name: &str) -> (&'static str, String) {
    let cargo_toml = root.join("Cargo.toml");
    if cargo_toml.exists() {
        let content = fs::read_to_string(&cargo_toml).unwrap_or_default();
        if content.contains("[workspace]") {
            return ("Rust Workspace", rust_workspace_template(root, project_name));
        }
        return ("Rust Crate", rust_crate_template(project_name));
    }

    let package_json = root.join("package.json");
    if package_json.exists() {
        let content = fs::read_to_string(&package_json).unwrap_or_default();
        return ("Node / TypeScript", node_template(project_name, &content));
    }

    if root.join("pyproject.toml").exists() || root.join("requirements.txt").exists() {
        return ("Python", python_template(project_name));
    }

    ("Generico", Config::default_template(project_name))
}

fn rust_workspace_template(root: &Path, project_name: &str) -> String {
    let mut rules_block = String::new();
    let crates_dir = root.join("crates");
    let mut crate_names = Vec::new();

    if let Ok(entries) = fs::read_dir(&crates_dir) {
        for entry in entries.flatten() {
            if entry.path().is_dir() {
                if let Some(name) = entry.file_name().to_str() {
                    crate_names.push(name.to_string());
                }
            }
        }
    }
    crate_names.sort();

    let core_crate = crate_names.iter().find(|n| n.ends_with("-core") || *n == "core");
    let cli_crate = crate_names.iter().find(|n| n.ends_with("-cli") || *n == "cli");

    if let (Some(core), Some(cli)) = (core_crate, cli_crate) {
        rules_block.push_str(&format!(
            r#"
[[architecture.rules]]
id = "arch-core-no-cli"
from = "crates/{core}"
forbid_import = "{cli}"
fix_hint = "Mova tipos compartilhados para {core}; o core nao pode depender da camada de CLI."
"#
        ));
    }

    format!(
        r#"[project]
name = "{project_name}"
ignore_dirs = [".git", "target", "node_modules", "dist", ".slopguard"]
{rules_block}
[slop]
max_comment_ratio = 0.25
forbid_workaround_comments = true

[[slop.banned_patterns]]
id = "no-unwrap-in-prod"
pattern = ".unwrap()"
include_extensions = ["rs"]
message = "Uso de .unwrap() proibido em codigo de producao."
fix_hint = "Propague o erro com '?' ou trate explicitamente com match / ok_or."

[[runtime.checks]]
id = "cargo-test-passes"
feature = "Suite de testes do workspace"
command = "cargo test --workspace --quiet"
expect_exit_code = 0
max_duration_ms = 60000
"#
    )
}

fn rust_crate_template(project_name: &str) -> String {
    format!(
        r#"[project]
name = "{project_name}"
ignore_dirs = [".git", "target", ".slopguard"]

[slop]
max_comment_ratio = 0.25
forbid_workaround_comments = true

[[slop.banned_patterns]]
id = "no-unwrap-in-prod"
pattern = ".unwrap()"
include_extensions = ["rs"]
message = "Uso de .unwrap() proibido em codigo de producao."
fix_hint = "Propague o erro com '?' ou trate explicitamente com match / ok_or."

[[slop.banned_patterns]]
id = "no-dbg-macro"
pattern = "dbg!("
include_extensions = ["rs"]
message = "Macro de debug dbg!() deixada no codigo."
fix_hint = "Remova dbg!() ou substitua por logging estruturado."

[[runtime.checks]]
id = "cargo-test-passes"
feature = "Testes automatizados"
command = "cargo test --quiet"
expect_exit_code = 0
max_duration_ms = 60000
"#
    )
}

fn node_template(project_name: &str, package_json: &str) -> String {
    let runtime_cmd = if package_json.contains("\"test\"") {
        "npm test"
    } else {
        "node --version"
    };

    format!(
        r#"[project]
name = "{project_name}"
ignore_dirs = [".git", "node_modules", "dist", "build", ".next", ".slopguard"]

[[architecture.rules]]
id = "domain-no-ui"
from = "src/domain"
forbid_import = "components"
fix_hint = "Mantenha a camada de dominio independente de componentes de UI."

[slop]
max_comment_ratio = 0.25
forbid_workaround_comments = true

[[slop.banned_patterns]]
id = "no-settimeout-hack"
pattern = "setTimeout("
include_extensions = ["ts", "tsx", "js", "jsx"]
message = "Uso de setTimeout() como atalho imperativo."
fix_hint = "Resolva a sincronizacao de estado pela causa raiz em vez de adiar com timers."

[[runtime.checks]]
id = "node-test-suite"
feature = "Execucao principal de testes"
command = "{runtime_cmd}"
expect_exit_code = 0
max_duration_ms = 60000
"#
    )
}

fn python_template(project_name: &str) -> String {
    format!(
        r#"[project]
name = "{project_name}"
ignore_dirs = [".git", ".venv", "venv", "__pycache__", "dist", ".slopguard"]

[slop]
max_comment_ratio = 0.25
forbid_workaround_comments = true

[[slop.banned_patterns]]
id = "no-bare-except"
pattern = "^\\s*except\\s*:"
is_regex = true
include_extensions = ["py"]
message = "Bloco except generico engole erros silenciosamente."
fix_hint = "Capture excecoes especificas (ex: except ValueError:) e trate ou propague o erro."

[[runtime.checks]]
id = "python-runtime-check"
feature = "Ambiente Python"
command = "python3 --version"
expect_exit_code = 0
expect_stdout_contains = ["Python"]
max_duration_ms = 5000
idempotent = true
"#
    )
}
