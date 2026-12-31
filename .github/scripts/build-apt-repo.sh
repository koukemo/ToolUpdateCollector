#!/usr/bin/env bash
# Release の .deb から、署名つきの apt リポジトリ（GitHub Pages に置くもの）を作る
#
# 使い方: build-apt-repo.sh <.deb のあるフォルダ> <出力フォルダ>
# 環境変数:
#   APT_KEY_ID          署名に使う鍵の指紋（鍵はあらかじめ gpg に取り込んでおく）
#   APT_GPG_PASSPHRASE  鍵のパスフレーズ（なければ空）
#   APT_BASE_URL        公開先の URL（既定: https://koukemo.github.io/ToolUpdateCollector）
set -euo pipefail

debs=${1:?.deb のあるフォルダを指定してください}
out=${2:?出力フォルダを指定してください}
: "${APT_KEY_ID:?APT_KEY_ID（署名に使う鍵の指紋）を指定してください}"
base_url=${APT_BASE_URL:-https://koukemo.github.io/ToolUpdateCollector}
suite=stable
component=main
archs="amd64 arm64"
keyring=tuc-archive-keyring.gpg

debs=$(cd "$debs" && pwd)
rm -rf "$out"
mkdir -p "$out/pool/$component/t/tuc"
cp "$debs"/*.deb "$out/pool/$component/t/tuc/"
cd "$out"

for arch in $archs; do
  dir=dists/$suite/$component/binary-$arch
  mkdir -p "$dir"
  apt-ftparchive --arch "$arch" packages "pool/$component" > "$dir/Packages"
  if ! grep -q '^Package: tuc$' "$dir/Packages"; then
    echo "$arch 向けの .deb がありません" >&2
    exit 1
  fi
  gzip -9nk "$dir/Packages"
done

# Release 自身を一覧に含めないよう、いったん外に書き出してから移す
apt-ftparchive \
  -o APT::FTPArchive::Release::Origin=tuc \
  -o APT::FTPArchive::Release::Label=tuc \
  -o APT::FTPArchive::Release::Suite=$suite \
  -o APT::FTPArchive::Release::Codename=$suite \
  -o APT::FTPArchive::Release::Architectures="$archs" \
  -o APT::FTPArchive::Release::Components=$component \
  -o "APT::FTPArchive::Release::Description=tuc (Tool Update Collector)" \
  release "dists/$suite" > Release.tmp
mv Release.tmp "dists/$suite/Release"

gpg_opts=(--batch --yes --local-user "$APT_KEY_ID" --digest-algo SHA512)
if [ -n "${APT_GPG_PASSPHRASE:-}" ]; then
  gpg_opts+=(--pinentry-mode loopback --passphrase-fd 3)
fi
gpg "${gpg_opts[@]}" --clearsign -o "dists/$suite/InRelease" "dists/$suite/Release" 3<<<"${APT_GPG_PASSPHRASE:-}"
gpg "${gpg_opts[@]}" --armor --detach-sign -o "dists/$suite/Release.gpg" "dists/$suite/Release" 3<<<"${APT_GPG_PASSPHRASE:-}"

gpg --export "$APT_KEY_ID" > "$keyring"
gpg --armor --export "$APT_KEY_ID" > "${keyring%.gpg}.asc"

cat > tuc.sources <<EOF
Types: deb
URIs: $base_url
Suites: $suite
Components: $component
Signed-By: /usr/share/keyrings/$keyring
EOF

version=$(grep -m1 '^Version:' "dists/$suite/$component/binary-amd64/Packages" | cut -d' ' -f2)
fingerprint=$(gpg --with-colons --fingerprint "$APT_KEY_ID" | awk -F: '$1=="fpr"{print $10; exit}')
cat > index.html <<EOF
<!doctype html>
<html lang="ja">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>tuc の apt リポジトリ</title>
<style>body{font-family:sans-serif;max-width:46rem;margin:2rem auto;padding:0 1rem;line-height:1.6}pre{background:#f4f4f4;padding:.8rem;overflow-x:auto}</style>
<h1>tuc の apt リポジトリ</h1>
<p>公開中の版: $version（amd64 / arm64）</p>
<pre>sudo curl -fsSLo /usr/share/keyrings/$keyring $base_url/$keyring
sudo curl -fsSLo /etc/apt/sources.list.d/tuc.sources $base_url/tuc.sources
sudo apt update
sudo apt install tuc</pre>
<p>署名鍵の指紋: <code>$fingerprint</code></p>
<p><a href="https://github.com/koukemo/ToolUpdateCollector">GitHub</a></p>
</html>
EOF
