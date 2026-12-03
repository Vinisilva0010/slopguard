use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use slopguard_core::{CheckReport, Config, Verdict};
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
    /// Cria um arquivo slopguard.toml pronto para uso no diretorio atual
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
            let content = Config::default_template(&dir_name);
            fs::write(target, content).context("falha ao gravar slopguard.toml")?;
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
