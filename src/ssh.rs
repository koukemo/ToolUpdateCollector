use crate::config::Entry;
use crate::{Cli, Cmd};
use anyhow::{ensure, Context, Result};
use std::io::{self, IsTerminal};
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn validate_host(host: &str) -> Result<()> {
    ensure!(
        !host.is_empty() && !host.starts_with('-') && !host.chars().any(char::is_whitespace),
        "SSH 接続先にはホスト名、別名、または user@host を指定してください"
    );
    Ok(())
}

/// ~/.ssh/config (Include 先を含む) の Host に書かれた名前を、記載順に重複なく返す。
/// `*` などのパターンと除外 (`!`) は接続先にならないので除く。
pub fn config_hosts() -> Vec<String> {
    // sudo tuc で起動されたときも、接続に使う元ユーザーの設定を読む
    let Some(home) = crate::privilege::sudo_user_home().or_else(dirs::home_dir) else {
        return Vec::new();
    };
    let mut hosts = Vec::new();
    collect_hosts(&home.join(".ssh/config"), &home, 0, &mut hosts);
    hosts
}

fn collect_hosts(path: &Path, home: &Path, depth: usize, hosts: &mut Vec<String>) {
    // OpenSSH と同じく Include の深さを制限し、循環でも止まるようにする
    if depth > 16 {
        return;
    }
    let Ok(bytes) = std::fs::read(path) else {
        return;
    };
    for line in String::from_utf8_lossy(&bytes).lines() {
        let (keyword, args) = config_line(line);
        if keyword.eq_ignore_ascii_case("host") {
            for host in args {
                if !host.contains(['*', '?', '!'])
                    && validate_host(&host).is_ok()
                    && !hosts.contains(&host)
                {
                    hosts.push(host);
                }
            }
        } else if keyword.eq_ignore_ascii_case("include") {
            for pattern in args {
                let pattern: PathBuf = match pattern.strip_prefix("~/") {
                    Some(rest) => home.join(rest),
                    // 相対パスは ~/.ssh が基準 (絶対パスなら join で置き換わる)
                    None => home.join(".ssh").join(pattern),
                };
                let Ok(files) = glob::glob(&pattern.to_string_lossy()) else {
                    continue;
                };
                for file in files.flatten() {
                    collect_hosts(&file, home, depth + 1, hosts);
                }
            }
        }
    }
}

/// ssh_config の1行をキーワードと引数に分ける (`Host a b`、`Host=a`、引用符、行末コメント)
fn config_line(line: &str) -> (&str, Vec<String>) {
    let line = line.trim();
    let end = line
        .find(|c: char| c.is_whitespace() || c == '=')
        .unwrap_or(line.len());
    let (keyword, rest) = line.split_at(end);
    let rest = rest.trim_start();
    let mut rest = rest.strip_prefix('=').unwrap_or(rest).trim_start();
    let mut args = Vec::new();
    while !rest.is_empty() && !rest.starts_with('#') {
        let (arg, next) = match rest.strip_prefix('"') {
            Some(quoted) => quoted.split_once('"').unwrap_or((quoted, "")),
            None => rest.split_once(char::is_whitespace).unwrap_or((rest, "")),
        };
        args.push(arg.to_owned());
        rest = next.trim_start();
    }
    (keyword, args)
}

/// 接続先で登録コマンドを実行するスクリプト ($1: 作業フォルダー、$2: コマンド)。
/// brew や nvm の PATH は ~/.bashrc の対話用の部分にあることが多いため、対話ログインシェルで設定を
/// 読み込み、環境変数だけを受け取る。コマンド本体は、対話用の別名 (rm -i など) が効かないよう
/// 通常のシェルで実行する。目印より前は設定ファイル自身の出力なので捨てる。
/// 目印がなければ (設定ファイルが別のシェルに切り替えるなど)、ログインシェルで実行する。
/// macOS の bash 3.2 は対話起動時に 3 番以降のファイル記述子を閉じるため、受け渡しには使えない。
const ENTRY_SCRIPT: &str = r#"case "$1" in
"") ;;
"~") cd ;;
"~/"*) cd -- "$HOME/${1#"~/"}" ;;
*) cd -- "$1" ;;
esac || exit 1
shell=${SHELL:-/bin/sh}
vars=$("$shell" -lic 'exec /bin/sh -c "echo __TUC_ENV__; export -p"' 2>/dev/null)
case "$vars" in
*__TUC_ENV__*) eval "${vars#*__TUC_ENV__}"; exec "$shell" -c "$2" ;;
*) exec "$shell" -lc "$2" ;;
esac"#;

/// 登録コマンドが端末からの入力を必要とするか (接続先の sudo のパスワード入力を含む)
pub fn needs_input(e: &Entry) -> bool {
    e.interactive || e.requires_root
}

/// 登録コマンドを SSH 接続先で実行する。接続先に tuc は不要。
pub fn entry_command(host: &str, e: &Entry) -> Result<Command> {
    validate_host(host)?;
    let terminal = io::stdin().is_terminal() && io::stdout().is_terminal();
    let tty = if needs_input(e) && terminal {
        "-t"
    } else {
        "-T"
    };
    let mut c = ssh_client();
    c.args([tty, "--", host]).arg(entry_script(e)?);
    Ok(c)
}

/// sudo tuc で起動されたときも、元ユーザーの鍵と ~/.ssh/config を使う
fn ssh_client() -> Command {
    #[cfg(unix)]
    if let Some(user) = crate::privilege::sudo_user() {
        let mut c = Command::new("sudo");
        c.args(["-H", "-u", &user, "ssh"]);
        return c;
    }
    Command::new("ssh")
}

fn entry_script(e: &Entry) -> Result<String> {
    let cwd = e.cwd.as_deref().map(path_arg).transpose()?.unwrap_or("");
    Ok(format!(
        "exec /bin/sh -c {} tuc {} {}",
        quote(ENTRY_SCRIPT),
        quote(cwd),
        quote(&e.command)
    ))
}

pub fn run(host: &str, cli: &Cli) -> Result<()> {
    validate_host(host)?;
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
            on,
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
            if let Some(host) = on {
                args.push(format!("--on={}", quote(host)));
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

    fn run_entry(command: &str, cwd: &str) -> std::process::Output {
        let mut e = Entry::new("", command);
        e.cwd = Some(cwd.into());
        script_command(&e, "/bin/sh").output().unwrap()
    }

    fn script_command(e: &Entry, shell: &str) -> Command {
        use std::os::unix::process::CommandExt;
        let mut c = Command::new("sh");
        c.args(["-c", &entry_script(e).unwrap()])
            .env("SHELL", shell)
            .stdin(std::process::Stdio::null());
        // 対話シェルがテストを実行した端末を操作しないよう、端末から切り離す
        unsafe {
            c.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
        c
    }

    #[test]
    fn entry_uses_the_interactive_environment_without_aliases_or_warnings() {
        let home = std::env::temp_dir().join(format!("tuc-ssh-env-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(home.join(".bash_profile"), ". ~/.bashrc\n").unwrap();
        std::fs::write(
            home.join(".bashrc"),
            "case $- in *i*) ;; *) return ;; esac\n\
             echo banner\nexport TUC_TEST=\"it's\n\\$HOME\"\nalias printf='echo alias'\n",
        )
        .unwrap();
        let e = Entry::new("", "printf '%s' \"$TUC_TEST\"; echo problem >&2; exit 3");
        let output = script_command(&e, "/bin/bash")
            .env("HOME", &home)
            .output()
            .unwrap();
        std::fs::remove_dir_all(&home).unwrap();
        assert_eq!(output.status.code(), Some(3));
        assert_eq!(String::from_utf8(output.stdout).unwrap(), "it's\n$HOME");
        assert_eq!(String::from_utf8(output.stderr).unwrap(), "problem\n");
    }

    #[test]
    fn entry_still_runs_when_the_interactive_shell_exits_early() {
        let home = std::env::temp_dir().join(format!("tuc-ssh-exit-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(
            home.join(".bash_profile"),
            "export TUC_TEST=login\ncase $- in *i*) exit 0 ;; esac\n",
        )
        .unwrap();
        let e = Entry::new("", "printf '%s' \"$TUC_TEST\"; exit 3");
        let output = script_command(&e, "/bin/bash")
            .env("HOME", &home)
            .output()
            .unwrap();
        std::fs::remove_dir_all(&home).unwrap();
        assert_eq!(output.status.code(), Some(3));
        assert_eq!(output.stdout, b"login");
    }

    #[test]
    fn entry_runs_in_the_remote_directory_with_quotes_preserved() {
        let home = dirs::home_dir().unwrap().canonicalize().unwrap();
        let output = run_entry(r#"cd -P . && printf '%s|%s' "it's" "$PWD""#, "~/.");
        assert!(output.status.success());
        assert_eq!(
            String::from_utf8(output.stdout).unwrap(),
            format!("it's|{}", home.display())
        );
    }

    #[test]
    fn entry_does_not_run_when_the_remote_directory_is_missing() {
        let output = run_entry("printf ran", "~/.tuc-missing-directory");
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
    }

    #[test]
    fn lists_config_hosts_including_included_files() {
        let home = std::env::temp_dir().join(format!("tuc-ssh-hosts-{}", std::process::id()));
        std::fs::create_dir_all(home.join(".ssh/conf.d")).unwrap();
        std::fs::write(
            home.join(".ssh/config"),
            "# Host commented\nInclude conf.d/*.conf\nInclude ~/.ssh/config\n\
             Host * !secret web-?\n  HostName ignored\n\
             host=alpha\nHOST beta \"gamma\" alpha # note\nMatch host delta\n",
        )
        .unwrap();
        std::fs::write(home.join(".ssh/conf.d/a.conf"), "Host included\n").unwrap();
        let mut hosts = Vec::new();
        collect_hosts(&home.join(".ssh/config"), &home, 0, &mut hosts);
        std::fs::remove_dir_all(&home).unwrap();
        assert_eq!(hosts, ["included", "alpha", "beta", "gamma"]);
    }

    #[test]
    fn rejects_hosts_that_ssh_would_misread() {
        assert!(validate_host("user@host").is_ok());
        for host in ["", "-oProxyCommand=x", "host command"] {
            assert!(validate_host(host).is_err());
        }
    }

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
