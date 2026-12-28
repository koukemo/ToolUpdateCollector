mod config;
mod privilege;
mod runner;
mod ssh;
mod tui;
mod update;

use anyhow::Result;
use clap::{Parser, Subcommand};
use config::{Config, Entry};
use std::path::{Path, PathBuf};

#[derive(Parser)]
#[command(
    name = "tuc",
    version,
    about = "Tool Update Collector - 登録したコマンドをまとめて実行"
)]
struct Cli {
    /// SSH 接続先の tuc を実行 (例: ホスト別名、user@host)
    #[arg(long, global = true, value_name = "HOST")]
    ssh: Option<String>,
    /// 設定ファイルのパス (省略時は既定の場所。環境変数 TUC_CONFIG でも指定可)
    #[arg(long, global = true, value_name = "PATH")]
    config: Option<PathBuf>,
    /// 対象のプロファイル (省略時は既定)
    #[arg(long, global = true, value_name = "NAME")]
    profile: Option<String>,
    /// 既定と全プロファイルを対象にする (tuc --all で TUI を開かずに全プロファイルを実行)
    #[arg(long, global = true, conflicts_with = "profile")]
    all: bool,
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// TUIを開かずに有効なコマンドをすべて実行
    Run {
        /// 終了前に Enter の入力を待つ (管理者ウィンドウで実行するときに使う)
        #[arg(long, hide = true)]
        pause: bool,
    },
    /// 登録済みコマンドの一覧を表示
    List,
    /// コマンドを登録
    Add {
        /// 実行するコマンド (例: "brew update && brew upgrade")
        command: String,
        #[arg(short, long, default_value = "")]
        name: String,
        /// コマンドを実行する作業フォルダー
        #[arg(long, value_name = "PATH")]
        cwd: Option<PathBuf>,
        /// コマンドを実行する SSH 接続先 (手元に登録し、実行時に接続する。--cwd は接続先のパス)
        #[arg(long, value_name = "HOST")]
        on: Option<String>,
        /// 対話モード (標準入力を受け付ける)
        #[arg(short, long)]
        interactive: bool,
        /// 最後に実行
        #[arg(short, long)]
        last: bool,
        /// root権限が必要 (未指定時は sudo を含むかで自動判定)
        #[arg(short, long)]
        root: bool,
        /// WSLで実行
        #[cfg(windows)]
        #[arg(short, long, conflicts_with = "on")]
        wsl: bool,
        /// WSL のシェル名または実行ファイルのパス (既定: bash)
        #[cfg(windows)]
        #[arg(long, requires = "wsl")]
        wsl_shell: Option<String>,
    },
    /// 設定ファイルのパスを表示
    ConfigPath,
    /// GitHub Releases から最新版に更新
    Update {
        /// 確認のみ
        #[arg(long)]
        check: bool,
    },
}

fn main() {
    if let Err(e) = real_main() {
        eprintln!("\x1b[31mエラー:\x1b[0m {e:#}");
        std::process::exit(1);
    }
}

fn real_main() -> Result<()> {
    let cli = Cli::parse();
    if let Some(host) = &cli.ssh {
        return ssh::run(host, &cli);
    }
    #[cfg(windows)]
    update::cleanup_old_exe();
    let path = match cli.config {
        Some(p) => p,
        None => config::config_path()?,
    };
    let mut cfg = Config::load(&path)?;

    let profile = cli.profile.as_deref();
    if cli.all && matches!(&cli.cmd, Some(Cmd::Add { .. })) {
        anyhow::bail!("--all は add と一緒に使えません。--profile で登録先を指定してください");
    }
    if let Some(name) = profile {
        Config::validate_profile_name(name)?;
        if matches!(&cli.cmd, Some(Cmd::Add { .. })) {
            cfg.profiles.entry(name.to_string()).or_default();
        } else if matches!(&cli.cmd, None | Some(Cmd::Run { .. } | Cmd::List)) {
            anyhow::ensure!(
                cfg.profiles.contains_key(name),
                "プロファイルが見つかりません: {name}"
            );
        }
    }

    match cli.cmd {
        None if cli.all => run_and_exit(&cfg, &path, Target::All, false),
        None => match tui::run(&mut cfg, &path, cli.profile)? {
            tui::Action::Run(profile) => {
                run_and_exit(&cfg, &path, Target::Profile(profile.as_deref()), false)
            }
            tui::Action::Quit => Ok(()),
        },
        Some(Cmd::Run { pause }) => {
            let target = if cli.all {
                Target::All
            } else {
                Target::Profile(profile)
            };
            run_and_exit(&cfg, &path, target, pause)
        }
        Some(Cmd::List) if cli.all => {
            println!("== 既定 ==");
            print_list(&cfg.commands);
            for (name, p) in &cfg.profiles {
                println!("\n== {name} ==");
                print_list(&p.commands);
            }
            Ok(())
        }
        Some(Cmd::List) => {
            print_list(cfg.commands(profile));
            Ok(())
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
            if let Some(host) = &on {
                ssh::validate_host(host)?;
            }
            let mut e = Entry::new(name, command);
            e.ssh = on;
            e.cwd = cwd;
            e.interactive = interactive;
            e.run_last = last;
            e.requires_root |= root;
            #[cfg(windows)]
            if wsl {
                e.runner = config::Runner::Wsl;
                e.wsl_shell = wsl_shell
                    .map(|shell| shell.trim().to_owned())
                    .filter(|shell| !shell.is_empty());
            }
            println!("登録しました: {}", e.name);
            cfg.commands_mut(profile).push(e);
            cfg.save(&path)
        }
        Some(Cmd::ConfigPath) => {
            println!("{}", path.display());
            Ok(())
        }
        Some(Cmd::Update { check }) => update::run(check),
    }
}

fn print_list(entries: &[Entry]) {
    for (i, e) in entries.iter().enumerate() {
        let on = if e.enabled { "x" } else { " " };
        let cwd = e
            .cwd
            .as_ref()
            .map(|path| format!("  [{}]", path.display()))
            .unwrap_or_default();
        println!(
            "{:>2}. [{on}] {:<16} {}  {}{cwd}",
            i + 1,
            e.name,
            e.command,
            e.tags().join(",")
        );
    }
}

/// 実行対象: 1つのプロファイル (None は既定) か、既定と全プロファイル
#[derive(Clone, Copy)]
enum Target<'a> {
    Profile(Option<&'a str>),
    All,
}

fn run_and_exit(cfg: &Config, path: &Path, target: Target, pause: bool) -> Result<()> {
    let commands = match target {
        Target::Profile(profile) => cfg.commands(profile).to_vec(),
        Target::All => cfg.all_commands(),
    };
    #[cfg(windows)]
    if runner::needs_elevation(&commands) {
        return run_elevated(path, target);
    }
    #[cfg(not(windows))]
    let _ = path;

    let results = runner::run_all(&commands);
    if let Ok(results) = &results {
        runner::print_summary(results);
    }
    let failed = results
        .as_ref()
        .map_or(true, |r| r.iter().any(|r| !r.success));
    if pause {
        if let Err(e) = &results {
            eprintln!("\x1b[31mエラー:\x1b[0m {e:#}");
        }
        println!("\nEnter キーで閉じます");
        let _ = std::io::stdin().read_line(&mut String::new());
    }
    results?;
    if failed {
        std::process::exit(1);
    }
    Ok(())
}

/// 管理者権限が必要なコマンドがあるとき、UAC で昇格した tuc に実行させる
#[cfg(windows)]
fn run_elevated(path: &Path, target: Target) -> Result<()> {
    println!(
        "\x1b[1;33m* 管理者権限が必要なコマンドがあります。UAC で昇格した別ウィンドウで実行します\x1b[0m"
    );
    let mut args = vec![
        "--config".to_string(),
        path.to_string_lossy().into_owned(),
        "run".to_string(),
        "--pause".to_string(),
    ];
    match target {
        Target::Profile(Some(name)) => args.push(format!("--profile={name}")),
        Target::Profile(None) => {}
        Target::All => args.push("--all".to_string()),
    }
    match privilege::run_self_elevated(&args)? {
        Some(code) => {
            println!("管理者ウィンドウでの実行が終わりました (終了コード {code})");
            if code != 0 {
                std::process::exit(code);
            }
            Ok(())
        }
        None => anyhow::bail!("UAC で昇格がキャンセルされたため、実行を中止しました"),
    }
}
