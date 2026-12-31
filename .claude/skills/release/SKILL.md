---
name: release
description: tuc（このリポジトリ）の変更をコミットしてPRを作り、rebase mergeでmainに取り込み、バージョンタグを打ってGitHub Releaseに.deb・Windows版zip/MSI・macOS版tar.gz/pkgを配置する。ユーザーが /release を実行したとき、または「リリースして」「PR作ってマージしてリリース」と頼んだときに使う。引数はバージョン指定（patch / minor / major / X.Y.Z）、省略時は patch。
---

# /release（tuc 用）

## Windows MSI

- workflow の `msi` ジョブが cargo-wix（WiX 3.14）で `tuc_<ver>_windows_x86_64.msi` を作り、Release に添付する。ユーザー単位のインストール（`%LOCALAPPDATA%\Programs\tuc`、ユーザーの PATH に追加、管理者権限不要）。定義は `wix/main.wxs`。
- 公開済みのリリースに MSI だけを足すときは `gh workflow run release.yml -f tag=vX.Y.Z`（タグのコードを、main の `wix/` でビルドする）。
- 最終確認では MSI も添付されていることを確認する。

## apt リポジトリ（GitHub Pages）

- `release.yml` の `apt` ジョブが `.github/workflows/apt-repo.yml` を呼ぶ。Release の `.deb` から署名つきの apt リポジトリを作り（`.github/scripts/build-apt-repo.sh`）、`https://koukemo.github.io/ToolUpdateCollector` に公開する。載せるのは最新の版だけ。
- 署名鍵は Secrets の `APT_GPG_PRIVATE_KEY`（パスフレーズがあれば `APT_GPG_PASSPHRASE`）。鍵を作り直すと、利用者は鍵の取り直しが必要になるので、勝手に作り直さない。
- 公開済みの版を載せ直すときは `gh workflow run apt-repo.yml -f tag=vX.Y.Z`（空欄なら最新のリリース）。
- 最終確認では `curl -fsS https://koukemo.github.io/ToolUpdateCollector/dists/stable/main/binary-amd64/Packages | grep ^Version` が新しい版になっていることも確認する。

## macOS 版（v0.2.1 以降）

- workflow は Apple Silicon（`macos-15` / `aarch64-apple-darwin`）と Intel（`macos-15-intel` / `x86_64-apple-darwin`）もテスト・ビルドする。
- `tuc_<ver>_macos_aarch64.tar.gz` と `tuc_<ver>_macos_x86_64.tar.gz` を Release に添付する。`tuc update` がこの名前を探すので形式を維持する。
- tar.gz には `tuc`、README、LICENSE、THIRD_PARTY_LICENSES.txt を含める。Developer ID 署名・公証は未対応。
- macOS ローカルでは `cargo fmt --check` / `cargo clippy --release --all-targets -- -D warnings` / `cargo test` / `cargo build --release` / ライセンス再生成を行う。`cargo deb` は Linux でのみ実行する。
- `macos-pkg` ジョブが2つの tar.gz のバイナリを lipo でまとめ、`macos/build-pkg.sh` で `tuc_<ver>_macos_universal.pkg`（`/usr/local/bin/tuc`、パッケージ ID `io.github.koukemo.tuc`）を作り、runner で試しにインストールしてから Release に添付する。.pkg 版の `tuc update` はこの名前を探すので形式を維持する。.pkg も署名・公証は未対応。
- macOS ローカルでは、`macos/build-pkg.sh <ver> target/release/tuc <scratchpad>/out/x.pkg` で .pkg が作れることも確認してよい（`sudo installer` で実際に入れるのは、ユーザーに確認してから）。
- PR 本文・最終確認では既存の Linux / Windows 成果物に加え、Mac 向け3点（tar.gz 2点と .pkg）も確認する。

commit → PR → rebase merge → タグ → GitHub Actions で `.deb`・Windows 版 zip / MSI・macOS 版 tar.gz / pkg をビルド → Release に添付、までを行う。
/release の実行そのものが、コミット・push・PR作成・マージ・タグ作成の許可になる。ただし「止まる」と書いた条件に当たったら、ユーザーに確認してから進める。

前提:
- リポジトリは `koukemo/ToolUpdateCollector`、既定ブランチは `main`。
- リリースのworkflowは `.github/workflows/release.yml`。`v*` タグのpushで、`cargo deb`（amd64 は ubuntu-latest、arm64 は glibc を古めに保つため ubuntu-22.04-arm）と `tuc.exe` の zip 化（windows）を行い、両方を Release に添付する。
- `tuc update` は最新 Release の `*_amd64.deb` / `*_arm64.deb`（Linux）と `*_windows_x86_64.zip`（Windows）を探す。なので、**成果物のファイル名は `tuc_<ver>-1_<arch>.deb` と `tuc_<ver>_windows_x86_64.zip` の形式を崩さない**。

## git / gh は Windows 側で実行する

GitHub の操作は Windows 側の `git` / `gh`（github.com の `koukemo` アカウント）で、PowerShell から直接行う。WSL の `gh` は別アカウント（`kou-agent`）なので使わない。

- `gh auth status` が github.com の `koukemo` でなければ止まって確認する。
- コミットの作者は、リポジトリの `.git/config` に設定した `user.name` / `user.email`（`koukemo`）を使う。`git config user.name` が `koukemo` でなければ止まって確認する。
- `cargo fmt --check` / `cargo clippy` / `cargo test` / `cargo build --release` / `cargo about` は Windows 側の `cargo` で行う。
- `cargo deb` だけは Linux 専用なので WSL で実行する。実行する内容を scratchpad の bash スクリプトに書き、PowerShell から `wsl.exe -- bash -l /mnt/c/<scratchpad の WSL パス>/step.sh` で呼ぶ（`bash -lic '...'` はクォートが崩れる。Git Bash から呼ぶとパスが書き換わる）。WSL の `cargo` には `CARGO_TARGET_DIR=$HOME/.cache/tuc-target` を付ける（`/mnt/x` 上の `target/` に Linux 版の成果物を混ぜない）。
- Linux / macOS 上で作業しているときは、全部そのまま実行してよい。

## 0. 事前確認

```bash
# Windows 上では PowerShell からそのまま
git status --short
git branch --show-current
git remote -v
git config user.name; git config user.email
gh auth status
gh repo view --json nameWithOwner,visibility,defaultBranchRef
```

- `gh` が未ログイン、または github.com の `koukemo` でない → 止まって伝える。
- GitHub にリポジトリがない → 公開か非公開かを確認してから、`gh repo create koukemo/ToolUpdateCollector --<public|private> --source . --remote origin` で作る。
  - 非公開だと、`tuc update` が認証なしで Release を取得できない。確認するときに、この点も伝える。
- コミットに入る差分（未追跡ファイルも含む）に、秘密鍵、トークン、`.env`、パスワードらしき文字列がないかを確認する。

## 1. ローカルでの検証

```bash
# Linux（Windows 上では cargo deb だけ WSL 経由、CARGO_TARGET_DIR=$HOME/.cache/tuc-target を付ける。ほかは Windows 側の cargo で）
cargo fmt --check
cargo clippy --release --all-targets -- -D warnings
cargo test
cargo about generate about.hbs -o THIRD_PARTY_LICENSES.txt   # 依存ライセンス一覧を再生成
cargo build --release
cargo deb

# Windows（Windows 上で作業しているときのみ。Windows 側の cargo で）
cargo clippy --release --all-targets -- -D warnings
cargo test
cargo build --release
```

- `cargo about` がない → `cargo install cargo-about --locked --features cli`。
- `cargo about` が「許可されていないライセンス」で失敗する → そのクレートとライセンスを報告して止まる。`about.toml` の `accepted` へ勝手に追加しない（特に GPL / AGPL / LGPL 系）。
- `THIRD_PARTY_LICENSES.txt` に差分が出たら、コミットに含める。

- 失敗したら直してから進める。直した内容もコミットに含める。
- 実際の更新コマンド（`tuc run` や、TUIでの実行）は**動かさない**。ユーザーの環境のパッケージが実際に更新されてしまう。動作確認には `TUC_CONFIG=<scratchpad>/x.toml` を指定し、`echo` などの無害なコマンドだけを使う。

## 2. バージョンを決める

- 現在の版は `Cargo.toml` の `[package] version` から読む。
- 引数（patch / minor / major / `X.Y.Z`）から次の版を決める。省略時は patch。
  - 初回のリリース（まだタグがないとき）で、引数を省略した場合は、`Cargo.toml` の版をそのまま使う。
- `vX.Y.Z` のタグがすでにある（`git tag -l` / `git ls-remote --tags origin`）→ 止まって確認する。
- `Cargo.toml` の version を書き換えてから `cargo update -p tuc --offline`（失敗したら `cargo build`）を実行し、`Cargo.lock` も合わせる。
- 版を上げたら `cargo about generate about.hbs -o THIRD_PARTY_LICENSES.txt` をもう一度実行する（一覧に tuc 自身の版も載るため）。

## 3. ブランチ・コミット・PR

- `main` にまだ1つもコミットがない場合: `.gitignore` だけの initial commit を `main` に作って push する（PRのベースにするため）。
- いまのブランチが `main` なら、`release/vX.Y.Z` を切る。それ以外のブランチなら、そのまま使う。
- 変更をまとまりごとにコミットする（例: 機能の変更 / CI / バージョン更新 `chore: release vX.Y.Z`）。メッセージは日本語でも英語でもよい。末尾にはattributionを付ける。
- `git push -u origin <branch>`
- `gh pr create --base main --title "Release vX.Y.Z" --body ...`
  - 本文には、変更の要約、成果物（`tuc_X.Y.Z-1_amd64.deb` / `tuc_X.Y.Z-1_arm64.deb` / `tuc_X.Y.Z_windows_x86_64.zip`）、ローカルで検証した内容を書く。

## 4. rebase merge

```bash
gh pr checks <PR> --watch        # PR向けのCIがなければ、すぐに戻る
gh pr merge <PR> --rebase --delete-branch
```

- チェックが失敗 → マージしない。直せるものは直して push し直す。
- リポジトリの設定で rebase merge が無効 → 止まって伝える。他の方式で勝手にマージしない。
- コンフリクト → `git fetch origin && git rebase origin/main` で解消して push する。解消に判断が要るときは確認する。

## 5. タグ → リリース

```bash
git switch main && git pull --ff-only
grep -m1 '^version' Cargo.toml   # タグと一致しているかを確認
git tag -a vX.Y.Z -m "vX.Y.Z"
git push origin vX.Y.Z
gh run list --workflow release.yml --limit 1
gh run watch <run-id> --exit-status
```

- 失敗したら `gh run view <id> --log-failed` で原因を見る。直したら、修正を同じ手順（PR → rebase merge）で取り込む。
- まだ成果物のない、または draft のリリースなら、タグを付け直してよい: `gh release delete vX.Y.Z -y; git push --delete origin vX.Y.Z; git tag -d vX.Y.Z` してから付け直す。
- 成果物つきで公開済みのリリースのタグは動かさず、patch を上げて出し直す。

## 6. 確認と報告

```bash
gh release view vX.Y.Z --json url,isDraft,assets --jq '{url, isDraft, assets: [.assets[].name]}'
cargo build --release -q && ./target/release/tuc update --check   # 公開リポジトリのみ
```

- `tuc_X.Y.Z-1_amd64.deb`・`tuc_X.Y.Z-1_arm64.deb`・`tuc_X.Y.Z_windows_x86_64.zip` が添付され、`isDraft: false` になっていることを確認する。
- `tuc update --check` で新しい版が見えることを確認する。ローカルの版と同じなら「最新版です」と出るのが正しい。
- 報告すること: PRのURL、マージしたcommit、リリースのURL、成果物の一覧。失敗したことや、やっていないことがあれば、それもはっきり書く。
