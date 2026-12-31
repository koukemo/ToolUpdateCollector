# tuc — Tool Update Collector

`apt` / `brew` / `claude` などの更新コマンドを登録しておき、TUIからまとめて実行するツール。

## インストール

[Releases](https://github.com/koukemo/ToolUpdateCollector/releases) から取得する。

### Linux（Debian / Ubuntu）

**apt リポジトリ（おすすめ）**: 一度登録すれば、`sudo apt upgrade` で他のパッケージと一緒に更新される。amd64 と arm64（Debian 12 以降）に対応。

```sh
sudo curl -fsSLo /usr/share/keyrings/tuc-archive-keyring.gpg https://koukemo.github.io/ToolUpdateCollector/tuc-archive-keyring.gpg
sudo curl -fsSLo /etc/apt/sources.list.d/tuc.sources https://koukemo.github.io/ToolUpdateCollector/tuc.sources
sudo apt update
sudo apt install tuc
```

リポジトリは GitHub Pages に置いていて、パッケージの一覧に GPG で署名している。署名鍵の指紋は [リポジトリのページ](https://koukemo.github.io/ToolUpdateCollector/) で確認できる。

**.deb を直接入れる**: Releases から取得してインストールする。

```sh
sudo apt install ./tuc_<version>-1_amd64.deb   # x86_64
sudo apt install ./tuc_<version>-1_arm64.deb   # Raspberry Pi などの arm64（Debian 12 以降）
```

### macOS（Apple Silicon / Intel）

**.pkg（おすすめ）**: `tuc_<version>_macos_universal.pkg` を開いてインストールする（Apple Silicon / Intel 共通）。`/usr/local/bin/tuc` に入るので、PATH の設定は不要（管理者のパスワードが必要）。

```sh
sudo installer -pkg tuc_<version>_macos_universal.pkg -target /   # ターミナルから入れる場合
tuc --version
```

`tuc update` は .pkg 版を検出し、新しい .pkg を `sudo installer` で入れ直す。アンインストール:

```sh
sudo rm /usr/local/bin/tuc && sudo rm -r /usr/local/share/doc/tuc
sudo pkgutil --forget io.github.koukemo.tuc
```

**tar.gz（管理者権限なし）**: Apple Silicon は `tuc_<version>_macos_aarch64.tar.gz`、Intel は `tuc_<version>_macos_x86_64.tar.gz` を取得する。

```sh
tar -xzf tuc_<version>_macos_aarch64.tar.gz
mkdir -p "$HOME/.local/bin"
install -m 755 tuc "$HOME/.local/bin/tuc"
export PATH="$HOME/.local/bin:$PATH"
tuc --version
```

Intel の場合は展開するファイル名を置き換える。PATH の設定は `~/.zshrc` などにも追加する。
`tuc update` で実行ファイルを更新できる。書き込み権限のあるフォルダにインストールする。

Mac版（.pkg / tar.gz とも）は Developer ID 署名・公証を行っていない。macOS がブロックした場合は、取得元を確認して「システム設定 → プライバシーとセキュリティ」の「このまま開く」から許可する。

### Windows

**MSI（おすすめ）**: `tuc_<version>_windows_x86_64.msi` を実行する。`%LOCALAPPDATA%\Programs\tuc` に入り、ユーザーの PATH に追加される（管理者権限は不要）。

**zip**: `tuc_<version>_windows_x86_64.zip` を展開し、`tuc.exe` を PATH の通ったフォルダ（例: `%USERPROFILE%\.local\bin`）に置く。

```powershell
tar -xf tuc_<version>_windows_x86_64.zip -C $env:USERPROFILE\.local\bin
```

MSI と `tuc.exe` には自己署名の証明書で署名しているが、この証明書は一般には信頼されていない。そのため、初回の実行時に「Windows によって PC が保護されました」（SmartScreen）と表示されることがある。その場合は **「詳細情報」→「実行」** を押すと実行できる。zip の場合は、展開する前にファイルのプロパティで「許可する」にチェックを入れても警告を避けられる。

## 使い方

```sh
tuc              # TUIを起動
sudo tuc         # root で起動。sudo のパスワード入力なしで全コマンドを実行
tuc run          # TUIを開かずに実行
tuc --all        # 既定と全プロファイルをTUIを開かずに実行 (tuc run --all と同じ)
tuc list         # 一覧表示
tuc add "brew update && brew upgrade" -n brew
tuc add "npm update" -n npm --cwd "/path/to/my project"
tuc update       # 最新版に更新 (--check で確認のみ)
tuc config-path  # 設定ファイルの場所
tuc --config <path> ...  # 設定ファイルを指定 (環境変数 TUC_CONFIG でも可)
```

### SSH 接続先のコマンドを登録し、まとめて実行する

TUI の追加・編集画面の「SSH接続先」にホストを入力すると、そのコマンドは実行時に SSH で接続して実行します。空欄なら手元で実行します。CLI では `--on` で指定します。

```sh
tuc add "brew update && brew upgrade" --on auster
tuc add "sudo apt update && sudo apt upgrade -y" --on user@host
tuc        # TUI から手元と接続先のコマンドを実行
tuc --all  # 全プロファイルの手元と接続先のコマンドを実行
```

- 登録は手元の設定ファイルに保存します。接続先に `tuc` は不要ですが、手元に OpenSSH クライアント（`ssh`）が必要です。
- 「SSH接続先」欄で `Space` を押すと、`~/.ssh/config`（`Include` 先を含む）の `Host` から選べます。`*` などのパターンは候補に出ません。一覧にないホストは直接入力します。
- ホストには `~/.ssh/config` の別名も使えます。接続先は POSIX 互換のシェルを使う Linux・macOS を想定し、コマンドは接続先のログインシェル（`$SHELL`）で実行します。`~/.bashrc` や `~/.zshrc` など対話用の設定も読み込むので、そこで設定した brew や nvm の PATH も使えます（別名とシェル関数は使えません）。
- 作業フォルダーは接続先のパスです。相対パスは接続先のホームが基準になります。
- 「対話」または「root権限が必要」がオンなら接続先の端末を使い、sudo のパスワードを実行中に入力できます。
- `ssh` の項目に対応していない 0.2.10 以前の `tuc` で同じ設定ファイルを使うと、コマンドが手元で実行されます。設定を共有する端末はすべて更新してください。

### 接続先の tuc を操作する

接続先に登録済みのコマンドを扱うには `--ssh` を使います。`tuc --ssh auster add` は接続先の設定に、`tuc add --on auster` は手元の設定に登録します。

手元に OpenSSH クライアント（`ssh`）、接続先に `tuc` をインストールします。
接続先は POSIX 互換のシェルを使う Linux・macOS を想定しています。`ssh auster 'tuc --version'` で、SSH 経由で起動できることを確認してください。

```sh
tuc --ssh auster                         # 接続先の TUI を開く
tuc --ssh user@host run                  # 接続先の既定プロファイルを実行
tuc --ssh auster --profile dev run       # 接続先の dev プロファイルを実行
tuc --ssh auster --all                   # 接続先の全プロファイルを実行
tuc --ssh auster list                    # 登録済みコマンドを確認
tuc --ssh auster config-path             # 接続先の設定ファイルの場所を確認
tuc --ssh auster --config /tmp/test.toml list
```

`--ssh` には `~/.ssh/config` のホスト別名も指定できます。ポートや鍵は SSH の設定を使います。
設定ファイル、`--config`、`--cwd` はすべて接続先のパスです。`add` は接続先に登録し、`update` は接続先の `tuc` を更新します。
端末から TUI や `run` を起動すると SSH の仮想端末を使い、接続先で sudo のパスワード入力や対話操作ができます。

### TUIのキー操作

| キー | 操作 |
|---|---|
| Tab / Shift+Tab | 一覧 → [実行] → [キャンセル] とフォーカス移動 |
| `[` / `]` または ← / →（一覧にフォーカス中） | 前 / 次のプロファイルに切り替え |
| p | プロファイルを作成 |
| Enter | フォーカスしているボタンを押す / 一覧では編集 |
| ↑↓ / j k | 選択 |
| Space | 有効/無効の切り替え |
| a / e / d | 追加 / 編集 / 削除 |
| J K / Shift+↑↓ | 並べ替え |
| r | すぐに実行 |
| q / Esc | 終了 |

### コマンドごとのオプション

- **作業フォルダー**は TUI の追加・編集画面か `tuc add --cwd <path>` で指定できます。設定ファイルではコマンドごとの `cwd` に保存され、すべてのプロファイルで設定できます。空欄なら実行先は従来どおりです。
- `~/ABC/DEF` は実行ユーザーのホームフォルダーを基準に解決します。WSL では Linux 側のホームを使います。CLI では `tuc add "npm update" --cwd '~/ABC/DEF'` と指定すると、`~` を設定に保存できます。
- `project/ABC` のような相対パスは `tuc` を起動したフォルダーが基準になります。Windows のネットワーク共有はドライブに割り当てて指定してください。WSL では `/home/user/project` のような WSL 内の絶対パスも指定できます。
- **対話**: 標準入力をつなぐ。オフのときは標準入力を閉じるので、入力待ちで止まらない
- **最後に実行**: 他のコマンドがすべて終わった後に実行
- **root権限が必要**: `sudo` を含むと自動でオンになる。通常起動のときは、最初に `sudo -v` でまとめて認証する
- **WSLで実行**（Windows版のみ）: WSL 上で実行する。**WSLシェル**欄には `zsh` や `/usr/bin/fish` など、WSL にインストール済みで `-lc` に対応するシェルを指定できる。空欄は `bash`。

WSL の zsh は `-lc` で非対話起動するため、対話シェル用の `~/.zshrc` は読み込まれません。Homebrew の PATH を `~/.zshrc` で設定している場合は、TUC の「WSLシェル」を `zsh` にして、次のコマンドを登録できます。Homebrew を別の場所にインストールした場合は `brew` の絶対パスを置き換えてください。

```zsh
eval "$(/home/linuxbrew/.linuxbrew/bin/brew shellenv zsh)" && brew update && brew upgrade
```

`sudo tuc` で起動すると、root不要のコマンド（brewなど）は `sudo -i -u $SUDO_USER` で元のユーザーとして実行する。設定ファイルも元のユーザーのものを使う。

### プロファイル

既存の登録コマンドは「既定」タブに表示されます。TUI で `p` を押してプロファイルを作成できます。`[` で前、`]` で次のタブに切り替えます。一覧にフォーカスがある間は `←` / `→` でも切り替えられます。`a` は選択中のタブにコマンドを登録し、`r` はそのタブの有効なコマンドを実行します。

```powershell
tuc --profile Git add "git -C ~/src/project pull --ff-only" --wsl --wsl-shell zsh
tuc --profile Git list
tuc --profile Git run
```

CLI の `add` は指定したプロファイルがなければ作成します。`--profile` を省略すると「既定」が対象になります。

`tuc --all`（または `tuc run --all`）は、既定と全プロファイルの有効なコマンドをまとめて実行します。実行順は既定 → 各プロファイル（名前順）で、「最後に実行」のコマンドは全プロファイルの最後に回します。結果には `[プロファイル名]` が付きます。`tuc list --all` で全プロファイルの一覧を表示できます。

### Windows の管理者権限

Windows 版では「root権限が必要」が **管理者権限が必要** になる（`sudo` を含むと自動でオンになるのは同じ）。

- **管理者として実行したターミナル**で `tuc` を起動すると、タイトルに `[管理者: 対話なしで実行]` と出て、全コマンドを管理者権限で実行する。
- 通常のターミナルで起動して、管理者権限が必要なコマンドが有効になっていると、実行時に UAC の確認が1回出る。許可すると、管理者として起動した別ウィンドウの tuc が全コマンドを実行する。終わると結果を表示して Enter 待ちになり、元のターミナルには終了コードが返る。UAC を拒否すると、何も実行せずに中止する。
- 「WSLで実行」のコマンドは Windows の管理者権限とは関係なく、WSL の既定ユーザーで実行する（WSL 内の `sudo` は WSL 側のパスワードを求める）。
- `tuc update` は `tuc.exe` を置き換える。`Program Files` など書き込みに管理者権限が要る場所に置いた場合は、管理者として実行したターミナルで `tuc update` を実行する。

設定ファイル: `~/.config/tuc/config.toml`（Windows は `%APPDATA%\tuc\config.toml`）

## リリース

`v*` タグをpushすると、GitHub Actionsが `.deb`（Linux）、`tuc_<version>_windows_x86_64.zip` / `.msi`（Windows）、`tuc_<version>_macos_<arch>.tar.gz`（macOS: `aarch64` / `x86_64`）と `tuc_<version>_macos_universal.pkg`をビルドしてReleaseに添付する。

## ライセンス

[MIT License](LICENSE)

依存しているクレートのライセンスは [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt) にまとめ、`.deb`（`/usr/share/doc/tuc/`）、Windows 版の zip、macOS 版の tar.gz / .pkg（`/usr/local/share/doc/tuc/`）にも同梱している。依存を変えたら、次のコマンドで作り直す:

```sh
cargo install cargo-about --locked --features cli
cargo about generate about.hbs -o THIRD_PARTY_LICENSES.txt
```
