use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::config::Entry;
#[cfg(windows)]
use crate::config::Runner;
use crate::{privilege, ssh};

pub struct Outcome {
    pub name: String,
    pub success: bool,
    pub detail: String,
}

/// 有効なコマンドを実行順に並べる (通常 → 最後に実行)
pub fn plan(entries: &[Entry]) -> Vec<Entry> {
    let enabled = entries.iter().filter(|e| e.enabled);
    let (last, normal): (Vec<_>, Vec<_>) = enabled.cloned().partition(|e| e.run_last);
    normal.into_iter().chain(last).collect()
}

/// Windows: 管理者権限が必要なコマンドがあるのに、昇格せずに起動しているか
#[cfg(windows)]
pub fn needs_elevation(entries: &[Entry]) -> bool {
    !privilege::is_root()
        && plan(entries)
            .iter()
            .any(|e| e.requires_root && e.ssh.is_none() && e.runner == Runner::Native)
}

pub fn run_all(entries: &[Entry]) -> Result<Vec<Outcome>> {
    let plan = plan(entries);
    if plan.is_empty() {
        println!("実行するコマンドがありません。");
        return Ok(vec![]);
    }

    let root = privilege::is_root();
    if root {
        println!(
            "\x1b[1;33m* {}権限で実行中: 対話なしで全コマンドを実行します\x1b[0m",
            privilege::ROOT_LABEL
        );
    } else if cfg!(unix) && plan.iter().any(|e| e.requires_root && e.ssh.is_none()) {
        // 先にsudoの認証を済ませ、途中でパスワード待ちにならないようにする
        println!("\x1b[1;33m* root権限が必要なコマンドがあります。sudo認証を行います\x1b[0m");
        let _ = Command::new("sudo").arg("-v").status();
    }

    let total = plan.len();
    let mut results = Vec::new();
    for (i, e) in plan.iter().enumerate() {
        println!(
            "\n\x1b[1;36m==> [{}/{}] {}\x1b[0m  \x1b[2m{}\x1b[0m",
            i + 1,
            total,
            e.name,
            e.command
        );
        if let Some(host) = &e.ssh {
            println!("SSH接続先 {host}");
        }
        if let Some(dir) = &e.cwd {
            println!("作業フォルダー {}", dir.display());
        }
        let (command, needs_input) = match &e.ssh {
            Some(host) => (ssh::entry_command(host, e), ssh::needs_input(e)),
            None => (build_command(e, root), e.interactive || root),
        };
        let status = command.and_then(|mut cmd| {
            // 対話モード以外は標準入力を閉じ、入力待ちで止まらないようにする
            cmd.stdin(if needs_input {
                Stdio::inherit()
            } else {
                Stdio::null()
            });
            Ok(cmd.status()?)
        });
        let outcome = match status {
            Ok(s) if s.success() => Outcome {
                name: e.name.clone(),
                success: true,
                detail: "OK".into(),
            },
            // 255 は ssh 自体のエラーか、接続先のコマンドがシグナル (Ctrl+C など) で終了したとき
            Ok(s) if e.ssh.is_some() && s.code() == Some(255) => Outcome {
                name: e.name.clone(),
                success: false,
                detail: "終了コード 255: SSH 接続の失敗、または接続先での中断".into(),
            },
            Ok(s) => Outcome {
                name: e.name.clone(),
                success: false,
                detail: s
                    .code()
                    .map(|c| format!("終了コード {c}"))
                    .unwrap_or("シグナルで終了".into()),
            },
            Err(err) => Outcome {
                name: e.name.clone(),
                success: false,
                detail: format!("起動失敗: {err:#}"),
            },
        };
        results.push(outcome);
    }
    Ok(results)
}

pub fn print_summary(results: &[Outcome]) {
    if results.is_empty() {
        return;
    }
    println!("\n\x1b[1m===== 実行結果 =====\x1b[0m");
    for r in results {
        let mark = if r.success {
            "\x1b[32m✔\x1b[0m"
        } else {
            "\x1b[31m✘\x1b[0m"
        };
        println!(" {mark} {}  ({})", r.name, r.detail);
    }
}

#[cfg(windows)]
fn build_command(e: &Entry, _root: bool) -> Result<Command> {
    use std::path::{Component, Prefix};

    match e.runner {
        Runner::Wsl => {
            let mut c = Command::new("wsl.exe");
            let shell = e.wsl_shell.as_deref().unwrap_or("bash");
            if let Some(dir) = &e.cwd {
                if let Ok(relative) = dir.strip_prefix("~") {
                    // WSL の --cd は移動に失敗しても実行を続けるため、Linux 側で確認する。
                    c.args(["--exec", "/bin/sh", "-c", WSL_HOME_SCRIPT, "tuc"])
                        .arg(relative)
                        .args([shell, &e.command]);
                    return Ok(c);
                }
                c.arg("--cd").arg(dir);
            }
            c.args(["--exec", shell, "-lc", &e.command]);
            Ok(c)
        }
        Runner::Native => {
            let mut c = Command::new("cmd");
            if let Some(dir) = &e.cwd {
                let dir = absolute_cwd(dir)?;
                // cmd.exe は UNC を作業フォルダーにすると Windows ディレクトリへ移動する。
                if let Some(Component::Prefix(prefix)) = dir.components().next() {
                    if matches!(prefix.kind(), Prefix::UNC(..) | Prefix::VerbatimUNC(..)) {
                        anyhow::bail!("ネットワーク共有はドライブに割り当てて指定してください");
                    }
                }
                c.arg("/D").current_dir(dir);
            }
            c.args(["/C", &e.command]);
            Ok(c)
        }
    }
}

#[cfg(any(windows, test))]
const WSL_HOME_SCRIPT: &str = r#"cd -P "${HOME:?}/$1" || exit 1; exec "$2" -lc "$3""#;

fn absolute_cwd(dir: &Path) -> Result<PathBuf> {
    if let Ok(relative) = dir.strip_prefix("~") {
        let home = dirs::home_dir().context("ホームディレクトリが見つかりません")?;
        return Ok(home.join(relative));
    }
    std::path::absolute(dir).context("作業フォルダーの絶対パスを取得できません")
}

#[cfg(not(windows))]
fn build_command(e: &Entry, root: bool) -> Result<Command> {
    if root && !e.requires_root {
        // sudo tuc 時、root不要のコマンド (brew 等) は元ユーザーのログイン環境で実行
        if let Some(user) = privilege::sudo_user() {
            let mut c = Command::new("sudo");
            c.args(["-i", "-u", &user, "sh", "-c"]);
            match &e.cwd {
                Some(dir) => c.arg(sudo_script_in_dir(dir, &e.command)?),
                None => c.arg(&e.command),
            };
            return Ok(c);
        }
    }
    let mut c = Command::new(if e.cwd.is_some() { "/bin/sh" } else { "sh" });
    if let Some(dir) = &e.cwd {
        c.current_dir(absolute_cwd(dir)?);
    }
    c.args(["-c", &e.command]);
    Ok(c)
}

#[cfg(not(windows))]
fn sudo_script_in_dir(dir: &Path, command: &str) -> Result<String> {
    // sudo -i は引数をログインシェルで再解釈する。八進数で渡して sh の中で復元する。
    // 末尾の /. はコマンド置換がパス末尾の改行を落とさないために付ける。
    let cd = if let Ok(relative) = dir.strip_prefix("~") {
        let path = shell_octal(relative.as_os_str().as_encoded_bytes());
        format!("cd -P ~ || exit 1; cd -P \"./`printf '%b' '{path}/.'`\"")
    } else {
        let path = shell_octal(absolute_cwd(dir)?.as_os_str().as_encoded_bytes());
        format!("cd -P \"`printf '%b' '{path}/.'`\"")
    };
    let command = shell_octal(command.as_bytes());
    Ok(format!(
        "{cd} || exit 1; exec /bin/sh -c \"`printf '%b' '{command}'`\""
    ))
}

#[cfg(not(windows))]
fn shell_octal(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("\\0{byte:03o}")).collect()
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn expands_only_a_leading_tilde_component() {
        let home = dirs::home_dir().unwrap();
        assert_eq!(absolute_cwd(Path::new("~")).unwrap(), home);
        assert_eq!(
            absolute_cwd(Path::new("~/ABC/DEF")).unwrap(),
            home.join("ABC/DEF")
        );
        let relative = Path::new("~project/ABC");
        assert_eq!(
            absolute_cwd(relative).unwrap(),
            std::path::absolute(relative).unwrap()
        );
    }

    #[test]
    fn sudo_script_changes_directory_before_expanding_shell_variables() {
        let dir = std::env::temp_dir().canonicalize().unwrap();
        let script = sudo_script_in_dir(&dir, r#"printf '%s' "$PWD""#).unwrap();
        let output = Command::new("/bin/sh")
            .args(["-c", &script])
            .output()
            .unwrap();
        assert!(output.status.success());
        assert_eq!(output.stdout, dir.as_os_str().as_encoded_bytes());
    }

    #[test]
    fn sudo_script_can_change_to_the_execution_users_home() {
        let home = dirs::home_dir().unwrap().canonicalize().unwrap();
        let script = sudo_script_in_dir(Path::new("~/./"), r#"printf '%s' "$PWD""#).unwrap();
        let output = Command::new("/bin/sh")
            .args(["-c", &script])
            .output()
            .unwrap();
        assert!(output.status.success());
        assert_eq!(output.stdout, home.as_os_str().as_encoded_bytes());
    }

    #[test]
    fn wsl_home_script_stops_when_it_cannot_change_directory() {
        let output = Command::new("/bin/sh")
            .args([
                "-c",
                WSL_HOME_SCRIPT,
                "tuc",
                &format!(".tuc-missing-{}", std::process::id()),
                "/bin/sh",
                "printf ran",
            ])
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
    }
}
