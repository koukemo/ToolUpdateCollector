use anyhow::{Context, Result};
#[cfg(not(windows))]
use std::path::Path;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use crate::config::Entry;
#[cfg(windows)]
use crate::config::Runner;
use crate::privilege;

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
            .any(|e| e.requires_root && e.runner == Runner::Native)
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
    } else if cfg!(unix) && plan.iter().any(|e| e.requires_root) {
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
        if let Some(dir) = &e.cwd {
            println!("作業フォルダー {}", dir.display());
        }
        let status = build_command(e, root).and_then(|mut cmd| {
            // 対話モード以外は標準入力を閉じ、入力待ちで止まらないようにする
            cmd.stdin(if e.interactive || root {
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
            if let Some(dir) = &e.cwd {
                c.arg("--cd").arg(dir);
            }
            c.args([
                "--exec",
                e.wsl_shell.as_deref().unwrap_or("bash"),
                "-lc",
                &e.command,
            ]);
            Ok(c)
        }
        Runner::Native => {
            let mut c = Command::new("cmd");
            if let Some(dir) = absolute_cwd(e)? {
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

fn absolute_cwd(e: &Entry) -> Result<Option<PathBuf>> {
    e.cwd
        .as_deref()
        .map(|dir| std::path::absolute(dir).context("作業フォルダーの絶対パスを取得できません"))
        .transpose()
}

#[cfg(not(windows))]
fn build_command(e: &Entry, root: bool) -> Result<Command> {
    let cwd = absolute_cwd(e)?;
    if root && !e.requires_root {
        // sudo tuc 時、root不要のコマンド (brew 等) は元ユーザーのログイン環境で実行
        if let Some(user) = privilege::sudo_user() {
            let mut c = Command::new("sudo");
            c.args(["-i", "-u", &user, "sh", "-c"]);
            match cwd {
                Some(dir) => c.arg(sudo_script_in_dir(&dir, &e.command)),
                None => c.arg(&e.command),
            };
            return Ok(c);
        }
    }
    let mut c = Command::new(if cwd.is_some() { "/bin/sh" } else { "sh" });
    if let Some(dir) = cwd {
        c.current_dir(dir);
    }
    c.args(["-c", &e.command]);
    Ok(c)
}

#[cfg(not(windows))]
fn sudo_script_in_dir(dir: &Path, command: &str) -> String {
    // sudo -i は引数をログインシェルで再解釈する。八進数で渡して sh の中で復元する。
    // 末尾の /. はコマンド置換がパス末尾の改行を落とさないために付ける。
    let path = shell_octal(dir.as_os_str().as_encoded_bytes());
    let command = shell_octal(command.as_bytes());
    format!(
        "cd -P \"`printf '%b' '{path}/.'`\" || exit 1; exec /bin/sh -c \"`printf '%b' '{command}'`\""
    )
}

#[cfg(not(windows))]
fn shell_octal(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("\\0{byte:03o}")).collect()
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn sudo_script_changes_directory_before_expanding_shell_variables() {
        let dir = std::env::temp_dir().canonicalize().unwrap();
        let script = sudo_script_in_dir(&dir, r#"printf '%s' "$PWD""#);
        let output = Command::new("/bin/sh")
            .args(["-c", &script])
            .output()
            .unwrap();
        assert!(output.status.success());
        assert_eq!(output.stdout, dir.as_os_str().as_encoded_bytes());
    }
}
