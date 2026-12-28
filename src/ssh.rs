use crate::{Cli, Cmd};
use anyhow::{ensure, Context, Result};
use std::io::{self, IsTerminal};
use std::path::Path;
use std::process::Command;

pub fn run(host: &str, cli: &Cli) -> Result<()> {
    ensure!(
        !host.is_empty() && !host.starts_with('-') && !host.chars().any(char::is_whitespace),
        "SSH 接続先にはホスト名、別名、または user@host を指定してください"
    );
    let interactive = matches!(cli.cmd, None | Some(Cmd::Run { .. }));
    let terminal = io::stdin().is_terminal() && io::stdout().is_terminal();
    ensure!(
        terminal || cli.cmd.is_some() || cli.all,
        "SSH 先で TUI を開くには端末が必要です。端末なしで実行する場合は run を指定してください"
    );
    let tty = if interactive && terminal { "-t" } else { "-T" };
    let status = Command::new("ssh")
        .args([tty, "--", host])
        .arg(remote_command(cli)?)
        .status()
        .context("ssh を起動できません。OpenSSH クライアントを確認してください")?;
    if !status.success() {
        if status.code() == Some(255) {
            eprintln!("SSH 接続に失敗しました: {host}");
        }
        std::process::exit(status.code().unwrap_or(1));
    }
    Ok(())
}

// OpenSSH は接続先のシェルにコマンド文字列を渡す。各引数を個別に引用する。
fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn path_arg(path: &Path) -> Result<&str> {
    path.to_str()
        .context("SSH 先のパスは UTF-8 で指定してください")
}

fn remote_command(cli: &Cli) -> Result<String> {
    let mut args = vec!["tuc".to_owned()];
    if let Some(path) = &cli.config {
        args.push(format!("--config={}", quote(path_arg(path)?)));
    }
    if let Some(profile) = &cli.profile {
        args.push(format!("--profile={}", quote(profile)));
    }
    if cli.all {
        args.push("--all".into());
    }
    match &cli.cmd {
        None => {}
        Some(Cmd::Run { pause }) => {
            args.push("run".into());
            if *pause {
                args.push("--pause".into());
            }
        }
        Some(Cmd::List) => args.push("list".into()),
        Some(Cmd::ConfigPath) => args.push("config-path".into()),
        Some(Cmd::Update { check }) => {
            args.push("update".into());
            if *check {
                args.push("--check".into());
            }
        }
        Some(Cmd::Add {
            command,
            name,
            cwd,
            interactive,
            last,
            root,
            #[cfg(windows)]
            wsl,
            #[cfg(windows)]
            wsl_shell,
        }) => {
            args.push("add".into());
            if !name.is_empty() {
                args.push(format!("--name={}", quote(name)));
            }
            if let Some(path) = cwd {
                args.push(format!("--cwd={}", quote(path_arg(path)?)));
            }
            if *interactive {
                args.push("--interactive".into());
            }
            if *last {
                args.push("--last".into());
            }
            if *root {
                args.push("--root".into());
            }
            #[cfg(windows)]
            if *wsl {
                args.push("--wsl".into());
                if let Some(shell) = wsl_shell {
                    args.push(format!("--wsl-shell={}", quote(shell)));
                }
            }
            args.push("--".into());
            args.push(quote(command));
        }
    }
    Ok(args.join(" "))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use clap::Parser;

    #[test]
    fn shell_preserves_remote_arguments_without_expansion() {
        let profile = "dev '$(echo expanded)'";
        let command = "printf '%s' \"$HOME\" && echo done";
        let cli = Cli::parse_from([
            "tuc",
            "--ssh",
            "box",
            "add",
            command,
            "--profile",
            profile,
            "--cwd",
            "~/my project",
        ]);
        let script = format!(
            "tuc() {{ printf '%s\\n' \"$@\"; }}; {}",
            remote_command(&cli).unwrap()
        );
        let output = Command::new("sh").args(["-c", &script]).output().unwrap();
        assert!(output.status.success());
        assert_eq!(
            String::from_utf8(output.stdout).unwrap(),
            format!("--profile={profile}\nadd\n--cwd=~/my project\n--\n{command}\n")
        );
    }
}
