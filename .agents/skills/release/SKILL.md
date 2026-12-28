---
name: release
description: ToolUpdateCollector（tuc）の変更をコミットし、GitHub PR を作成して main に rebase merge し、実行 OS 向けの MSI・deb・pkg をローカルで作る。$release またはこの一連の作業を依頼されたときに使う。
---

# tuc のリリース

このスキルを実行する依頼で、対象変更のコミット・push・PR 作成・rebase merge・ローカルパッケージ作成まで進める。バージョン変更、タグ、GitHub Release 公開、インストールは明示された場合だけ行う。既定では Cargo.toml の `[package].version` を使う。

## 1. 対象と環境を確認する

- リポジトリ直下で `git status --short --branch`、`git diff`、`git diff --cached`、未追跡ファイルと `git remote -v` を確認する。対象のパスを特定し、無関係な変更や秘密情報を含めない。
- `gh auth status`、`gh repo view --json nameWithOwner,defaultBranchRef`、`git config user.name` で、GitHub の接続先が `koukemo/ToolUpdateCollector`、ベースが `main`、アカウントと作者が `koukemo` であることを確認する。別アカウントなら確認を求める。
- 実行中の OS と `rustc -vV` の host を確認する。Windows の PowerShell は Windows、WSL の Linux シェルは Linux として扱う。下記の該当 OS のビルドツールをマージ前に確認する。
- `git fetch origin main` で最新のベースを確認する。main 上では対象変更を保持したまま新しい作業ブランチを切る。既存の作業ブランチと PR があれば再利用する。対象外のコミットが混ざる場合は、origin/main から別ブランチを作って対象だけを移す。

## 2. 検証してコミットする

- 版の変更を指定された場合だけ Cargo.toml と Cargo.lock の tuc の版を揃える。依存や版が変わった場合は `cargo about generate about.hbs -o THIRD_PARTY_LICENSES.txt` でライセンス一覧を更新する。
- `cargo fmt --check`、`cargo test --locked`、`cargo build --release --locked` を実行する。動作確認には一時設定を使い、登録済みの更新コマンドを実行しない。
- 対象ファイルを明示してステージし、`git diff --cached --check` と差分を確認してコミットする。既に対象がコミット済みならそのコミットを使う。無関係なステージ済み変更は保持する。
- `git push -u origin <branch>` で作業ブランチを送る。PR がなければ `gh pr create --base main --head <branch> --title "<変更の要約>" --body-file <一時ファイル>` で作成する。本文に変更内容と検証結果を書く。

## 3. rebase merge する

- `gh pr view <PR> --json state,baseRefName,headRefOid,mergeStateStatus` で対象を確認する。チェックがある場合は `gh pr checks <PR> --watch` で結果を待つ。失敗や競合は修正して再検証する。承認待ちや rebase が無効な場合は阻害要因を報告する。
- 検証済みのブランチ先端 SHA を指定し、`gh pr merge <PR> --rebase --match-head-commit <SHA>` を実行する。キューに入った場合も実際にマージされるまで待つ。
- `gh pr view <PR> --json state,mergeCommit,url` で `MERGED` と `mergeCommit.oid` を確認する。rebase 後は SHA が変わるので、PR の元の HEAD ではなくこの SHA を使う。
- `git fetch origin main` 後、`git merge-base --is-ancestor <mergeCommit.oid> origin/main` を確認する。元の作業ツリーを保ち、`git worktree add --detach <一時作業先> <mergeCommit.oid>` でビルドする。再開時はマージ済み PR からここに戻り、重複した PR を作らない。

## 4. 実行 OS のパッケージを作る

一時作業先で `cargo test --locked` と `cargo build --release --locked` を実行する。以下の `<ver>` はマージ後の Cargo.toml の版。出力は元のリポジトリの `target/packages/<mergeCommit.oid>/` に保存する。既存の成果物を上書きせず、今回作ったファイルを検証する。

- **Linux** — cargo-deb と dpkg-deb を使う。`cargo deb --locked` で作成し、`target/debian/tuc_<ver>-1_<arch>.deb` を選ぶ。x86_64 は amd64、aarch64 は arm64。 `dpkg-deb -f <deb> Package Version Architecture` と `dpkg-deb -c <deb>` で版、アーキテクチャ、`usr/bin/tuc` を確認する。
- **Windows x86_64** — cargo-wix と WiX 3.14 の candle.exe・light.exe を使う。PowerShell から `cargo wix --no-build --nocapture -b "<WiXのbin>" -o "<出力先>/tuc_<ver>_windows_x86_64.msi"` を実行する。定義は `wix/main.wxs`。MSI の ProductVersion と対象プラットフォームを確認する。CI の署名はローカルでは付かない。
- **macOS** — Rust の `aarch64-apple-darwin` と `x86_64-apple-darwin` ターゲット、lipo、pkgbuild、productbuild を使う。各ターゲットで `cargo build --release --locked --target <target>` を実行し、次の手順で universal pkg を作る。

```sh
lipo -create -output target/tuc-universal target/aarch64-apple-darwin/release/tuc target/x86_64-apple-darwin/release/tuc
lipo -verify_arch arm64 x86_64 target/tuc-universal
macos/build-pkg.sh <ver> target/tuc-universal <出力先>/tuc_<ver>_macos_universal.pkg
pkgutil --payload-files <出力先>/tuc_<ver>_macos_universal.pkg
```

不足するツールはプロジェクトの `.github/workflows/release.yml` を参照して準備する。対応外の OS やアーキテクチャでは別 OS の成果物で代用しない。検証後、成果物を保存してから作成した一時 worktree を削除する。PR の URL、マージ後の SHA、成果物の絶対パス、検証結果を報告する。途中で止まった場合は完了済みの工程と再開地点を明示する。
