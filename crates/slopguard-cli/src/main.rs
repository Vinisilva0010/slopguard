use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use slopguard_core::{diff_bundles, CheckReport, Config, EvidenceBundle, Verdict};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "slopguard",
    version,
    about = "Verificacao deterministica, grafo arquitetural e invariantes em runtime para repositorios operados por agentes"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Detecta a stack do repositorio e cria um slopguard.toml pronto para uso
    Init {
        /// Sobrescreve slopguard.toml se ja existir
        #[arg(long)]
        force: bool,
    },
    /// Executa checagens de fronteira arquitetural e detector de slop
    Check {
        #[arg(short, long, default_value = "slopguard.toml")]
        config: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Executa checagens de invariantes em runtime (CLIs e servicos HTTP)
    Verify {
        #[arg(short, long, default_value = "slopguard.toml")]
        config: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Executa todas as suites (check + verify) e gera Evidence Bundle em JSON e Markdown
    All {
        #[arg(short, long, default_value = "slopguard.toml")]
        config: PathBuf,
        #[arg(long, default_value = ".slopguard/evidence")]
        evidence_dir: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Exibe o Mapa de Arquitetura e Feature Map enxuto para humanos e agentes
    Map {
        #[arg(short, long, default_value = "slopguard.toml")]
        config: PathBuf,
    },
    /// Gera o grafo real de dependencias entre crates ou camadas (ASCII, Mermaid ou JSON)
    Graph {
        #[arg(short, long, default_value = "slopguard.toml")]
        config: PathBuf,
        #[arg(long)]
        mermaid: bool,
        #[arg(long)]
        json: bool,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Compara dois Evidence Bundles (baseline vs atual) para detectar regressoes
    Diff {
        baseline: PathBuf,
        current: PathBuf,
        #[arg(long, default_value_t = 50)]
        max_latency_increase_pct: u64,
        #[arg(long)]
        json: bool,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(verdict) => ExitCode::from(verdict.exit_code()),
        Err(err) => {
            eprintln!("Erro: {err:#}");
            ExitCode::from(1)
        }
    }
}

fn run(cli: Cli) -> Result<Verdict> {
    match cli.command {
        Commands::Init { force } => {
            let target = Path::new("slopguard.toml");
            if target.exists() && !force {
                bail!("slopguard.toml ja existe. Use --force para sobrescrever.");
            }
            let dir_name = std::env::current_dir()
                .ok()
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                .unwrap_or_else(|| "meu-projeto".to_string());
            let (stack, content) = slopguard_arch::detect_project_template(Path::new("."), &dir_name);
            fs::write(target, content).context("falha ao gravar slopguard.toml")?;
            println!("Stack detectada: {stack}");
            println!("slopguard.toml criado com sucesso para '{dir_name}'.");
            Ok(Verdict::Pass)
        }
        Commands::Check { config, json } => {
            let cfg = Config::load(&config)?;
            let report = slopguard_arch::run_arch_checks(Path::new("."), &cfg);
            print_report(&report, json)?;
            Ok(report.verdict)
        }
        Commands::Verify { config, json } => {
            let cfg = Config::load(&config)?;
            let report = slopguard_runtime::run_runtime_checks(Path::new("."), &cfg);
            print_report(&report, json)?;
            Ok(report.verdict)
        }
        Commands::All {
            config,
            evidence_dir,
            json,
        } => {
            let cfg = Config::load(&config)?;
            let root = Path::new(".");
            let arch_report = slopguard_arch::run_arch_checks(root, &cfg);
            let runtime_report = slopguard_runtime::run_runtime_checks(root, &cfg);
            let bundle = EvidenceBundle::from_reports(
                cfg.project.name.clone(),
                vec![arch_report, runtime_report],
            );
            let (json_path, md_path) = bundle.write_to_dir(&evidence_dir)?;

            if json {
                println!("{}", serde_json::to_string_pretty(&bundle)?);
            } else {
                println!(
                    "[FINAL: {:?}] projeto: {}",
                    bundle.verdict, bundle.project
                );
                for report in &bundle.reports {
                    print_report(report, false)?;
                }
                println!("Evidencias geradas:");
                println!("  - JSON: {}", json_path.display());
                println!("  - Markdown (PR): {}", md_path.display());
            }
            Ok(bundle.verdict)
        }
        Commands::Map { config } => {
            let cfg = Config::load(&config)?;
            print_feature_map(&cfg);
            Ok(Verdict::Pass)
        }
        Commands::Graph {
            config,
            mermaid,
            json,
            out,
        } => {
            let cfg = Config::load(&config)?;
            let graph = slopguard_arch::build_dependency_graph(Path::new("."), &cfg);
            let output = if json {
                serde_json::to_string_pretty(&graph)?
            } else if mermaid {
                graph.to_mermaid()
            } else {
                graph.to_ascii()
            };

            if let Some(path) = out {
                fs::write(&path, &output)
                    .with_context(|| format!("falha ao gravar grafo em '{}'", path.display()))?;
                println!("Grafo salvo em {}", path.display());
            } else {
                print!("{output}");
            }

            let has_forbidden = graph.edges.iter().any(|e| e.forbidden);
            Ok(if has_forbidden {
                Verdict::Fail
            } else {
                Verdict::Pass
            })
        }
        Commands::Diff {
            baseline,
            current,
            max_latency_increase_pct,
            json,
        } => {
            let base = EvidenceBundle::load(&baseline)?;
            let curr = EvidenceBundle::load(&current)?;
            let diff = diff_bundles(&base, &curr, max_latency_increase_pct);

            if json {
                println!("{}", serde_json::to_string_pretty(&diff)?);
            } else {
                println!("[DIFF: {:?}]", diff.verdict);
                if diff.regressions.is_empty() {
                    println!("  Nenhuma regressao detectada.");
                } else {
                    println!("  Regressoes:");
                    for r in &diff.regressions {
                        println!("    - {r}");
                    }
                }
                if !diff.improvements.is_empty() {
                    println!("  Melhorias:");
                    for imp in &diff.improvements {
                        println!("    + {imp}");
                    }
                }
            }
            Ok(diff.verdict)
        }
    }
}

fn print_report(report: &CheckReport, as_json: bool) -> Result<()> {
    if as_json {
        println!("{}", serde_json::to_string_pretty(report)?);
        return Ok(());
    }

    println!("[{:?}] suite: {}", report.verdict, report.suite);
    for item in &report.evidence {
        println!(
            "  * [{:?}] {} ({}) - {}",
            item.verdict, item.feature, item.kind, item.summary
        );
    }
    for diag in &report.diagnostics {
        println!("  - ({}) [{}]: {}", diag.rule_id, diag.location, diag.message);
        println!("    como corrigir: {}", diag.fix_hint);
    }
    Ok(())
}

fn print_feature_map(cfg: &Config) {
    println!("=== Feature Map & Arquitetura: {} ===", cfg.project.name);
    println!("\nFronteiras arquiteturais ({}):", cfg.architecture.rules.len());
    for rule in &cfg.architecture.rules {
        println!(
            "  - [{}] '{}' NAO pode importar '{}'",
            rule.id, rule.from, rule.forbid_import
        );
    }
    println!("\nPadroes banidos ({}):", cfg.slop.banned_patterns.len());
    for pat in &cfg.slop.banned_patterns {
        println!("  - [{}] '{}' -> {}", pat.id, pat.pattern, pat.message);
    }
    println!("\nInvariantes de CLI ({}):", cfg.runtime.checks.len());
    for check in &cfg.runtime.checks {
        println!("  - [{}] {} -> `{}`", check.id, check.feature, check.command);
    }
    println!("\nInvariantes HTTP ({}):", cfg.runtime.http_checks.len());
    for check in &cfg.runtime.http_checks {
        println!(
            "  - [{}] {} -> {} {} (esperado {})",
            check.id, check.feature, check.method, check.url, check.expect_status
        );
    }
}
