//! Timeout-guarded local Python 3 and bash command runner for the integrated terminal.

use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct CmdOutput {
    pub command: String,
    pub stdout: String,
    pub stderr: String,
    pub exit_code: Option<i32>,
    pub elapsed_ms: u128,
}

/// Runs a Python 3 snippet locally with a timeout so infinite loops never hang ADI Code.
pub fn run_python_code(code: &str, label: &str) -> CmdOutput {
    let started = Instant::now();
    let mut cmd = Command::new("python3");
    cmd.arg("-u")
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            return CmdOutput {
                command: label.to_string(),
                stdout: String::new(),
                stderr: format!("Failed to start python3: {e}"),
                exit_code: None,
                elapsed_ms: started.elapsed().as_millis(),
            };
        }
    };

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(code.as_bytes());
    }

    wait_with_timeout(child, label, started, Duration::from_secs(8))
}

/// Runs a shell command inside the integrated terminal tab with a timeout.
pub fn run_shell_command(command: &str) -> CmdOutput {
    let started = Instant::now();
    let child = match Command::new("bash")
        .arg("-lc")
        .arg(command)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            return CmdOutput {
                command: command.to_string(),
                stdout: String::new(),
                stderr: format!("Failed to start shell: {e}"),
                exit_code: None,
                elapsed_ms: started.elapsed().as_millis(),
            };
        }
    };

    wait_with_timeout(child, command, started, Duration::from_secs(10))
}

fn wait_with_timeout(
    mut child: std::process::Child,
    label: &str,
    started: Instant,
    timeout: Duration,
) -> CmdOutput {
    loop {
        match child.try_wait() {
            Ok(Some(_)) => match child.wait_with_output() {
                Ok(out) => {
                    return CmdOutput {
                        command: label.to_string(),
                        stdout: String::from_utf8_lossy(&out.stdout).to_string(),
                        stderr: String::from_utf8_lossy(&out.stderr).to_string(),
                        exit_code: out.status.code(),
                        elapsed_ms: started.elapsed().as_millis(),
                    };
                }
                Err(e) => {
                    return CmdOutput {
                        command: label.to_string(),
                        stdout: String::new(),
                        stderr: format!("Error reading output: {e}"),
                        exit_code: None,
                        elapsed_ms: started.elapsed().as_millis(),
                    };
                }
            },
            Ok(None) => {
                if started.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return CmdOutput {
                        command: label.to_string(),
                        stdout: String::new(),
                        stderr: format!(
                            "Process killed after {:.0}s timeout.",
                            timeout.as_secs_f32()
                        ),
                        exit_code: Some(-1),
                        elapsed_ms: started.elapsed().as_millis(),
                    };
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(e) => {
                return CmdOutput {
                    command: label.to_string(),
                    stdout: String::new(),
                    stderr: format!("Process wait error: {e}"),
                    exit_code: None,
                    elapsed_ms: started.elapsed().as_millis(),
                };
            }
        }
    }
}

/// Launches an external Omarchy terminal running python3 REPL (for full PTY needs).
pub fn pop_out_external_terminal() -> Result<(), String> {
    let candidates = [
        std::env::var("TERMINAL").unwrap_or_default(),
        "foot".to_string(),
        "kitty".to_string(),
        "alacritty".to_string(),
        "ghostty".to_string(),
    ];

    for term in candidates {
        if term.trim().is_empty() {
            continue;
        }
        if Command::new(&term)
            .arg("python3")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .is_ok()
        {
            return Ok(());
        }
    }
    Err("Could not find a terminal emulator (tried $TERMINAL, foot, kitty, alacritty, ghostty).".to_string())
}
