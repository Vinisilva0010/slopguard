use serde_json::Value;
use slopguard_core::{
    CheckReport, Config, Diagnostic, EvidenceItem, HttpInvariant, RuntimeInvariant, Severity,
    Verdict,
};
use std::env;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

enum ExecOutcome {
    Finished {
        code: i32,
        stdout: String,
        stderr: String,
    },
    TimedOut,
}

#[must_use]
pub fn run_runtime_checks(root: &Path, config: &Config) -> CheckReport {
    let mut diagnostics = Vec::new();
    let mut evidence = Vec::new();

    if config.runtime.checks.is_empty() && config.runtime.http_checks.is_empty() {
        diagnostics.push(Diagnostic {
            rule_id: "runtime-no-checks".to_string(),
            severity: Severity::Warning,
            location: "slopguard.toml".to_string(),
            message: "Nenhuma invariante de runtime configurada.".to_string(),
            fix_hint: "Adicione pelo menos um bloco [[runtime.checks]] ou [[runtime.http_checks]] no slopguard.toml.".to_string(),
        });
        return CheckReport {
            suite: "runtime-invariants".to_string(),
            verdict: Verdict::Blocked,
            diagnostics,
            evidence,
        };
    }

    let mut has_fail = false;
    let mut has_blocked = false;

    for check in &config.runtime.checks {
        let item = run_cli_invariant(root, check, &mut diagnostics);
        match item.verdict {
            Verdict::Fail => has_fail = true,
            Verdict::Blocked => has_blocked = true,
            Verdict::Pass => {}
        }
        evidence.push(item);
    }

    for check in &config.runtime.http_checks {
        let item = run_http_invariant(check, &mut diagnostics);
        match item.verdict {
            Verdict::Fail => has_fail = true,
            Verdict::Blocked => has_blocked = true,
            Verdict::Pass => {}
        }
        evidence.push(item);
    }

    let verdict = if has_fail {
        Verdict::Fail
    } else if has_blocked {
        Verdict::Blocked
    } else {
        Verdict::Pass
    };

    CheckReport {
        suite: "runtime-invariants".to_string(),
        verdict,
        diagnostics,
        evidence,
    }
}

fn run_cli_invariant(
    root: &Path,
    check: &RuntimeInvariant,
    diagnostics: &mut Vec<Diagnostic>,
) -> EvidenceItem {
    for env_key in &check.require_env {
        if env::var(env_key).is_err() {
            diagnostics.push(Diagnostic {
                rule_id: check.id.clone(),
                severity: Severity::Warning,
                location: format!("feature:{}", check.feature),
                message: format!("Variavel de ambiente obrigatoria ausente: '{env_key}'."),
                fix_hint: format!("Exporte '{env_key}' no ambiente antes de rodar slopguard verify."),
            });
            return EvidenceItem {
                id: check.id.clone(),
                feature: check.feature.clone(),
                kind: "cli".to_string(),
                verdict: Verdict::Blocked,
                duration_ms: 0,
                summary: format!("Bloqueado: variavel '{env_key}' ausente."),
            };
        }
    }

    let started = Instant::now();
    let first = execute_shell_with_timeout(root, &check.command, check.timeout_ms);
    let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);

    let (code, stdout, stderr) = match first {
        Ok(ExecOutcome::Finished {
            code,
            stdout,
            stderr,
        }) => (code, stdout, stderr),
        Ok(ExecOutcome::TimedOut) => {
            diagnostics.push(Diagnostic {
                rule_id: check.id.clone(),
                severity: Severity::Error,
                location: format!("feature:{}", check.feature),
                message: format!(
                    "Comando excedeu o timeout de {}ms e foi encerrado.",
                    check.timeout_ms
                ),
                fix_hint: "Verifique loops infinitos, deadlocks ou I/O bloqueante no comando."
                    .to_string(),
            });
            return EvidenceItem {
                id: check.id.clone(),
                feature: check.feature.clone(),
                kind: "cli".to_string(),
                verdict: Verdict::Fail,
                duration_ms,
                summary: format!("Falhou: timeout ({}ms).", check.timeout_ms),
            };
        }
        Err(err) => {
            diagnostics.push(Diagnostic {
                rule_id: check.id.clone(),
                severity: Severity::Warning,
                location: format!("feature:{}", check.feature),
                message: format!("Nao foi possivel executar o comando '{}': {err}", check.command),
                fix_hint: "Verifique se o binario e o shell 'sh' estao disponiveis no PATH.".to_string(),
            });
            return EvidenceItem {
                id: check.id.clone(),
                feature: check.feature.clone(),
                kind: "cli".to_string(),
                verdict: Verdict::Blocked,
                duration_ms,
                summary: format!("Bloqueado: erro ao iniciar processo ({err})."),
            };
        }
    };

    let mut failed = false;

    if code != check.expect_exit_code {
        failed = true;
        diagnostics.push(Diagnostic {
            rule_id: check.id.clone(),
            severity: Severity::Error,
            location: format!("feature:{}", check.feature),
            message: format!(
                "Codigo de saida inesperado: obtido {code}, esperado {}.",
                check.expect_exit_code
            ),
            fix_hint: format!(
                "Rode '{}' manualmente e corrija o erro de execucao. stderr: {}",
                check.command,
                truncate(&stderr, 200)
            ),
        });
    }

    for expected in &check.expect_stdout_contains {
        if !stdout.contains(expected) {
            failed = true;
            diagnostics.push(Diagnostic {
                rule_id: check.id.clone(),
                severity: Severity::Error,
                location: format!("feature:{}", check.feature),
                message: format!("stdout nao contem o trecho esperado: '{expected}'."),
                fix_hint: "Verifique a saida do comando e alinhe o comportamento com o feature map.".to_string(),
            });
        }
    }

    for forbidden in &check.forbid_stderr_contains {
        if stderr.contains(forbidden) {
            failed = true;
            diagnostics.push(Diagnostic {
                rule_id: check.id.clone(),
                severity: Severity::Error,
                location: format!("feature:{}", check.feature),
                message: format!("stderr contem padrao proibido: '{forbidden}'."),
                fix_hint: "Elimine o erro ou panic registrado em stderr antes de aprovar a mudanca.".to_string(),
            });
        }
    }

    if !check.expect_json_keys.is_empty()
        && !validate_json_keys(
            &check.id,
            &check.feature,
            &stdout,
            &check.expect_json_keys,
            diagnostics,
        )
    {
        failed = true;
    }

    if let Some(limit) = check.max_duration_ms {
        if duration_ms > limit {
            failed = true;
            diagnostics.push(Diagnostic {
                rule_id: check.id.clone(),
                severity: Severity::Error,
                location: format!("feature:{}", check.feature),
                message: format!(
                    "Latencia acima do limite: {duration_ms}ms (maximo permitido: {limit}ms)."
                ),
                fix_hint: "Otimize o caminho critico do comando ou revise regressoes de performance.".to_string(),
            });
        }
    }

    if check.idempotent && !failed {
        match execute_shell_with_timeout(root, &check.command, check.timeout_ms) {
            Ok(ExecOutcome::Finished {
                code: code2,
                stdout: stdout2,
                ..
            }) => {
                if code2 != code || stdout2 != stdout {
                    failed = true;
                    diagnostics.push(Diagnostic {
                        rule_id: check.id.clone(),
                        severity: Severity::Error,
                        location: format!("feature:{}", check.feature),
                        message: "Invariante de idempotencia violada: duas execucoes consecutivas produziram resultados diferentes.".to_string(),
                        fix_hint: "Remova estado mutavel oculto ou dependencia de ordem/timestamp na saida do comando.".to_string(),
                    });
                }
            }
            Ok(ExecOutcome::TimedOut) => {
                failed = true;
                diagnostics.push(Diagnostic {
                    rule_id: check.id.clone(),
                    severity: Severity::Error,
                    location: format!("feature:{}", check.feature),
                    message: "Timeout na segunda execucao (teste de idempotencia).".to_string(),
                    fix_hint: "Investigue locks ou recursos nao liberados entre execucoes.".to_string(),
                });
            }
            Err(err) => {
                failed = true;
                diagnostics.push(Diagnostic {
                    rule_id: check.id.clone(),
                    severity: Severity::Error,
                    location: format!("feature:{}", check.feature),
                    message: format!("Falha na segunda execucao (teste de idempotencia): {err}"),
                    fix_hint: "Garanta que o comando possa ser reexecutado de forma deterministica.".to_string(),
                });
            }
        }
    }

    let verdict = if failed { Verdict::Fail } else { Verdict::Pass };
    let summary = if failed {
        format!("Falhou (exit={code}, {duration_ms}ms).")
    } else {
        format!("Passou (exit={code}, {duration_ms}ms).")
    };

    EvidenceItem {
        id: check.id.clone(),
        feature: check.feature.clone(),
        kind: "cli".to_string(),
        verdict,
        duration_ms,
        summary,
    }
}

fn run_http_invariant(
    check: &HttpInvariant,
    diagnostics: &mut Vec<Diagnostic>,
) -> EvidenceItem {
    let started = Instant::now();
    let req = ureq::request(&check.method, &check.url)
        .timeout(Duration::from_millis(check.timeout_ms));

    let response = match req.call() {
        Ok(resp) => Ok((resp.status(), resp.into_string().unwrap_or_default())),
        Err(ureq::Error::Status(code, resp)) => {
            Ok((code, resp.into_string().unwrap_or_default()))
        }
        Err(ureq::Error::Transport(err)) => Err(err.to_string()),
    };

    let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);

    let (status, body) = match response {
        Ok(pair) => pair,
        Err(err) => {
            diagnostics.push(Diagnostic {
                rule_id: check.id.clone(),
                severity: Severity::Warning,
                location: check.url.clone(),
                message: format!("Servico indisponivel ou erro de transporte: {err}"),
                fix_hint: format!("Suba o servico em '{}' antes de rodar slopguard verify.", check.url),
            });
            return EvidenceItem {
                id: check.id.clone(),
                feature: check.feature.clone(),
                kind: "http".to_string(),
                verdict: Verdict::Blocked,
                duration_ms,
                summary: format!("Bloqueado: servico inacessivel ({duration_ms}ms)."),
            };
        }
    };

    let mut failed = false;

    if status != check.expect_status {
        failed = true;
        diagnostics.push(Diagnostic {
            rule_id: check.id.clone(),
            severity: Severity::Error,
            location: check.url.clone(),
            message: format!(
                "Status HTTP inesperado: obtido {status}, esperado {}.",
                check.expect_status
            ),
            fix_hint: format!("Inspecione os logs do servico para {} {}.", check.method, check.url),
        });
    }

    for expected in &check.expect_body_contains {
        if !body.contains(expected) {
            failed = true;
            diagnostics.push(Diagnostic {
                rule_id: check.id.clone(),
                severity: Severity::Error,
                location: check.url.clone(),
                message: format!("Corpo HTTP nao contem o trecho esperado: '{expected}'."),
                fix_hint: "Verifique o payload retornado pelo endpoint.".to_string(),
            });
        }
    }

    if !check.expect_json_keys.is_empty()
        && !validate_json_keys(
            &check.id,
            &check.feature,
            &body,
            &check.expect_json_keys,
            diagnostics,
        )
    {
        failed = true;
    }

    if let Some(limit) = check.max_duration_ms {
        if duration_ms > limit {
            failed = true;
            diagnostics.push(Diagnostic {
                rule_id: check.id.clone(),
                severity: Severity::Error,
                location: check.url.clone(),
                message: format!(
                    "Latencia HTTP acima do limite: {duration_ms}ms (maximo: {limit}ms)."
                ),
                fix_hint: "Investigue gargalos de banco, I/O ou serializacao no endpoint.".to_string(),
            });
        }
    }

    let verdict = if failed { Verdict::Fail } else { Verdict::Pass };
    let summary = if failed {
        format!("Falhou (HTTP {status}, {duration_ms}ms).")
    } else {
        format!("Passou (HTTP {status}, {duration_ms}ms).")
    };

    EvidenceItem {
        id: check.id.clone(),
        feature: check.feature.clone(),
        kind: "http".to_string(),
        verdict,
        duration_ms,
        summary,
    }
}

fn execute_shell_with_timeout(
    root: &Path,
    command: &str,
    timeout_ms: u64,
) -> Result<ExecOutcome, std::io::Error> {
    let mut child = Command::new("sh")
        .arg("-c")
        .arg(command)
        .current_dir(root)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    let stdout_handle = child.stdout.take().map(|mut reader| {
        thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = reader.read_to_end(&mut buf);
            String::from_utf8_lossy(&buf).into_owned()
        })
    });

    let stderr_handle = child.stderr.take().map(|mut reader| {
        thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = reader.read_to_end(&mut buf);
            String::from_utf8_lossy(&buf).into_owned()
        })
    });

    let started = Instant::now();
    let deadline = Duration::from_millis(timeout_ms);

    loop {
        if let Some(status) = child.try_wait()? {
            let stdout = stdout_handle
                .and_then(|h| h.join().ok())
                .unwrap_or_default();
            let stderr = stderr_handle
                .and_then(|h| h.join().ok())
                .unwrap_or_default();
            return Ok(ExecOutcome::Finished {
                code: status.code().unwrap_or(-1),
                stdout,
                stderr,
            });
        }

        if started.elapsed() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(ExecOutcome::TimedOut);
        }

        thread::sleep(Duration::from_millis(20));
    }
}

fn validate_json_keys(
    rule_id: &str,
    feature: &str,
    raw: &str,
    keys: &[String],
    diagnostics: &mut Vec<Diagnostic>,
) -> bool {
    let parsed: Value = match serde_json::from_str(raw) {
        Ok(val) => val,
        Err(err) => {
            diagnostics.push(Diagnostic {
                rule_id: rule_id.to_string(),
                severity: Severity::Error,
                location: format!("feature:{feature}"),
                message: format!("Saida nao e um JSON valido: {err}"),
                fix_hint: "Garanta que o comando/endpoint emita JSON valido sem texto extra misturado.".to_string(),
            });
            return false;
        }
    };

    let mut ok = true;
    for key in keys {
        if parsed.get(key).is_none() {
            ok = false;
            diagnostics.push(Diagnostic {
                rule_id: rule_id.to_string(),
                severity: Severity::Error,
                location: format!("feature:{feature}"),
                message: format!("Chave JSON obrigatoria ausente: '{key}'."),
                fix_hint: format!("Inclua o campo '{key}' no contrato JSON retornado."),
            });
        }
    }
    ok
}

fn truncate(s: &str, max_chars: usize) -> String {
    let trimmed = s.trim();
    if trimmed.chars().count() <= max_chars {
        trimmed.to_string()
    } else {
        let cut: String = trimmed.chars().take(max_chars).collect();
        format!("{cut}...")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slopguard_core::RuntimeConfig;
    use std::io::Write;
    use std::net::TcpListener;

    #[test]
    fn cli_check_passes_with_json_and_idempotency() {
        let cfg = Config {
            runtime: RuntimeConfig {
                checks: vec![RuntimeInvariant {
                    id: "json-ok".to_string(),
                    feature: "JSON CLI".to_string(),
                    command: r#"printf '{"status":"ok","version":1}'"#.to_string(),
                    require_env: vec![],
                    expect_exit_code: 0,
                    expect_stdout_contains: vec!["ok".to_string()],
                    forbid_stderr_contains: vec!["panic".to_string()],
                    expect_json_keys: vec!["status".to_string(), "version".to_string()],
                    max_duration_ms: Some(5000),
                    timeout_ms: 5000,
                    idempotent: true,
                }],
                http_checks: vec![],
            },
            ..Config::default()
        };

        let report = run_runtime_checks(Path::new("."), &cfg);
        assert_eq!(report.verdict, Verdict::Pass);
        assert_eq!(report.evidence.len(), 1);
    }

    #[test]
    fn cli_check_returns_blocked_when_env_missing() {
        let cfg = Config {
            runtime: RuntimeConfig {
                checks: vec![RuntimeInvariant {
                    id: "needs-env".to_string(),
                    feature: "DB Sync".to_string(),
                    command: "echo ok".to_string(),
                    require_env: vec!["SLOPGUARD_MISSING_ENV_TEST_999".to_string()],
                    expect_exit_code: 0,
                    expect_stdout_contains: vec![],
                    forbid_stderr_contains: vec![],
                    expect_json_keys: vec![],
                    max_duration_ms: None,
                    timeout_ms: 5000,
                    idempotent: false,
                }],
                http_checks: vec![],
            },
            ..Config::default()
        };

        let report = run_runtime_checks(Path::new("."), &cfg);
        assert_eq!(report.verdict, Verdict::Blocked);
    }

    #[test]
    fn cli_check_detects_failure() {
        let cfg = Config {
            runtime: RuntimeConfig {
                checks: vec![RuntimeInvariant {
                    id: "must-fail".to_string(),
                    feature: "Exit Code".to_string(),
                    command: "echo erro && exit 1".to_string(),
                    require_env: vec![],
                    expect_exit_code: 0,
                    expect_stdout_contains: vec!["sucesso".to_string()],
                    forbid_stderr_contains: vec![],
                    expect_json_keys: vec![],
                    max_duration_ms: None,
                    timeout_ms: 5000,
                    idempotent: false,
                }],
                http_checks: vec![],
            },
            ..Config::default()
        };

        let report = run_runtime_checks(Path::new("."), &cfg);
        assert_eq!(report.verdict, Verdict::Fail);
        assert_eq!(report.diagnostics.len(), 2);
    }

    #[test]
    fn cli_check_kills_hung_command_on_timeout() {
        let cfg = Config {
            runtime: RuntimeConfig {
                checks: vec![RuntimeInvariant {
                    id: "hung-cmd".to_string(),
                    feature: "Timeout Guard".to_string(),
                    command: "exec sleep 5".to_string(),
                    require_env: vec![],
                    expect_exit_code: 0,
                    expect_stdout_contains: vec![],
                    forbid_stderr_contains: vec![],
                    expect_json_keys: vec![],
                    max_duration_ms: None,
                    timeout_ms: 150,
                    idempotent: false,
                }],
                http_checks: vec![],
            },
            ..Config::default()
        };

        let started = Instant::now();
        let report = run_runtime_checks(Path::new("."), &cfg);
        assert_eq!(report.verdict, Verdict::Fail);
        assert!(started.elapsed() < Duration::from_secs(2));
        assert!(report.diagnostics[0].message.contains("timeout"));
    }

    #[test]
    fn http_check_validates_live_local_server() -> Result<(), Box<dyn std::error::Error>> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let addr = listener.local_addr()?;

        let handle = thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 512];
                let _ = stream.read(&mut buf);
                let body = r#"{"healthy":true}"#;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });

        let cfg = Config {
            runtime: RuntimeConfig {
                checks: vec![],
                http_checks: vec![HttpInvariant {
                    id: "health-endpoint".to_string(),
                    feature: "Healthcheck HTTP".to_string(),
                    url: format!("http://{addr}/health"),
                    method: "GET".to_string(),
                    expect_status: 200,
                    expect_body_contains: vec!["healthy".to_string()],
                    expect_json_keys: vec!["healthy".to_string()],
                    max_duration_ms: Some(3000),
                    timeout_ms: 3000,
                }],
            },
            ..Config::default()
        };

        let report = run_runtime_checks(Path::new("."), &cfg);
        let _ = handle.join();

        assert_eq!(report.verdict, Verdict::Pass);
        assert_eq!(report.evidence.len(), 1);
        Ok(())
    }
}
