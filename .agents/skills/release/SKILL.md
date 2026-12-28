---
name: release
description: ToolUpdateCollector（tuc）の変更をコミットし、GitHub PR を作成して main に rebase merge し、実行 OS 向けのパッケージを作り、新バージョンを GitHub Release に公開する。$release または tuc のリリースを依頼されたときに使う。引数は patch、minor、major、X.Y.Z のいずれか。省略時は patch。
---

# tuc のリリース

このスキルの実行依頼で、バージョン更新、コミット、push、PR 作成、rebase merge、実行 OS 向けのパッケージ作成、タグの push、GitHub Release への公開と検証まで進める。インストールは別途依頼された場合だけ行う。

## 1. 対象と環境を確認する

- リポジトリ直下で `git status --short --branch`、`git diff`、`git diff --cached`、未追跡ファイルと `git remote -v` を確認する。対象のパスを特定し、無関係な変更や秘密情報を含めない。
- `gh auth status`、`gh repo view --json nameWithOwner,defaultBranchRef`、`git config user.name` で、GitHub の接続先が `koukemo/ToolUpdateCollector`、ベースが `main`、アカウントと作者が `koukemo` であることを確認する。別アカウントなら確認を求める。
- 実行中の OS と `rustc -vV` の host を確認する。Windows の PowerShell は Windows、WSL の Linux シェルは Linux として扱う。下記の該当 OS のビルドツールをマージ前に確認する。
- `git fetch origin main` で最新のベースを確認する。main 上では対象変更を保持したまま新しい作業ブランチを切る。対象の未マージの作業ブランチと PR があれば再利用する。現在のブランチがマージ済みなら、最新の origin/main から新しいブランチを切り、未反映の対象変更だけを引き継ぐ。対象外のコミットが混ざる場合は、origin/main から別ブランチを作って対象だけを移す。

## 2. 新しいバージョンを決めてコミットする

- `Cargo.toml` の `[package].version`、`git tag --list 'v*'`、`git ls-remote --tags --refs origin 'refs/tags/v*'` と `gh release list` を照合する。既に準備したリリースの再開なら、その版と PR を使って未完了の工程から続ける。
- 新規リリースでは指定された桁を 1 つ上げるか、指定された X.Y.Z を使う。省略時は patch を上げる（例: 0.2.9 → 0.2.10）。minor は patch を、major は minor と patch を 0 に戻す。数値で比較し、公開済みの最新版より新しい `X.Y.Z` を選ぶ。指定した版が既存のタグやリリースと重複する場合は確認を求める。
- `Cargo.toml` の版を更新し、`cargo update -p tuc --offline` で `Cargo.lock` の tuc の版を揃える。`cargo about generate about.hbs -o THIRD_PARTY_LICENSES.txt` でライセンス一覧を再生成する。意図しない依存の変更がないか確認する。
- `cargo fmt --check`、`cargo test --locked`、`cargo build --release --locked` を実行する。動作確認には一時設定を使い、登録済みの更新コマンドを実行しない。
- 対象ファイルを明示してステージし、`git diff --cached --check` と差分を確認してコミットする。既に対象がコミット済みならそのコミットを使う。バージョン更新は `chore: release vX.Y.Z` としてコミットする。無関係なステージ済み変更は保持する。
- `git push -u origin <branch>` で作業ブランチを送る。PR がなければ `gh pr create --base main --head <branch> --title "Release vX.Y.Z" --body-file <一時ファイル>` で作成する。本文に前回の公開タグからの変更内容と検証結果を書く。

## 3. rebase merge する

- `gh pr view <PR> --json state,baseRefName,headRefOid,mergeStateStatus` で対象を確認する。チェックがある場合は `gh pr checks <PR> --watch` で結果を待つ。失敗や競合は修正して再検証する。承認待ちや rebase が無効な場合は阻害要因を報告する。
- 検証済みのブランチ先端 SHA を指定し、`gh pr merge <PR> --rebase --match-head-commit <SHA>` を実行する。キューに入った場合も実際にマージされるまで待つ。
- `gh pr view <PR> --json state,mergeCommit,url` で `MERGED` と `mergeCommit.oid` を確認する。rebase 後は SHA が変わるので、PR の元の HEAD ではなくこの SHA を使う。
- `git fetch origin main` 後、`git merge-base --is-ancestor <mergeCommit.oid> origin/main` を確認する。元の作業ツリーを保ち、`git worktree add --detach <一時作業先> <mergeCommit.oid>` でビルドする。マージ後の `Cargo.toml` と `Cargo.lock` の版が今回のリリースと一致することを確認する。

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

不足するツールはプロジェクトの `.github/workflows/release.yml` を参照して準備する。対応外の OS やアーキテクチャでは別 OS の成果物で代用しない。検証後、成果物を保存してから作成した一時 worktree を削除する。

## 5. タグを push して GitHub Release を公開する

- `<tag>` は `vX.Y.Z`、`<sha>` は手順 3 で確認した `mergeCommit.oid`。マージ済みコミットの `.github/workflows/release.yml` を確認する。通常の公開は `v*` タグの push が起点で、`workflow_dispatch` は公開済みリリースへの MSI 追加専用。
- タグ作成直前に `git tag -l <tag>` と `git ls-remote --tags origin refs/tags/<tag>` で重複を確認する。新しいタグを `git tag -a <tag> <sha> -m "<tag>"` で作り、`git rev-parse <tag>^{commit}` が `<sha>` と一致したら `git push origin refs/tags/<tag>` を実行する。再開時は `git ls-remote --tags origin 'refs/tags/<tag>*'` でリモートのタグが指すコミット（注釈付きなら `^{}` の行）も確認する。ローカルだけに同じタグがあれば push し、リモートに同じコミットのタグがあれば既存の実行を追跡する。別のコミットのタグは移動・削除しない。
- `gh run list --workflow release.yml --event push --commit <sha> --json databaseId,headBranch,headSha,status,conclusion,url` で、`headBranch` が `<tag>`、`headSha` が `<sha>` の実行を特定する。反映に時間がかかる場合は待って再照会する。`gh run watch <run-id> --exit-status` で完了まで待つ。
- 失敗時は `gh run view <run-id> --log-failed` と公開状態を確認する。公開前の一時的な失敗は同じ実行の失敗ジョブを `gh run rerun <run-id> --failed` で再実行する。ソース修正が必要なら原因と公開状態を報告し、公開済みのタグや成果物を上書きしない。

## 6. 公開を確認する

`gh release view <tag> --json tagName,url,isDraft,isPrerelease,publishedAt,assets` で対象タグの公開日時があり、`isDraft` と `isPrerelease` がともに false であることを確認する。次の7ファイルが揃い、各サイズが 0 より大きいことを確認する。欠落があれば公開済みの URL と不足ファイルを報告する。

- Linux — `tuc_<ver>-1_amd64.deb`、`tuc_<ver>-1_arm64.deb`
- Windows — `tuc_<ver>_windows_x86_64.zip`、`tuc_<ver>_windows_x86_64.msi`
- macOS — `tuc_<ver>_macos_aarch64.tar.gz`、`tuc_<ver>_macos_x86_64.tar.gz`、`tuc_<ver>_macos_universal.pkg`

`gh api repos/koukemo/ToolUpdateCollector/releases/latest --jq .tag_name` で `tuc update` が参照する最新版が `<tag>` と一致することを確認する。PR の URL、マージ後の SHA、ローカル成果物の絶対パス、公開したバージョンと GitHub Release の URL、検証結果を報告する。途中で止まった場合は完了済みの工程と再開地点を明示する。
