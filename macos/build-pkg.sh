#!/bin/bash
# macOS 用の .pkg を作る: build-pkg.sh <version> <tuc の実行ファイル> <出力する .pkg>
# /usr/local/bin/tuc と /usr/local/share/doc/tuc/ に入れる（管理者権限が必要）。
# tuc update はパッケージ ID（io.github.koukemo.tuc）で .pkg 版かを判定するので、ID を変えない。
set -euo pipefail

ver="$1"
exe="$2"
out="$3"
id="io.github.koukemo.tuc"
here="$(cd "$(dirname "$0")" && pwd)"
repo="$(cd "$here/.." && pwd)"

work="$(mktemp -d -t tuc-pkg)"
trap 'rm -rf "$work"' EXIT

root="$work/root"
install -d "$root/usr/local/bin" "$root/usr/local/share/doc/tuc"
install -m 755 "$exe" "$root/usr/local/bin/tuc"
for f in README.md LICENSE THIRD_PARTY_LICENSES.txt; do
  install -m 644 "$repo/$f" "$root/usr/local/share/doc/tuc/$f"
done
# 拡張属性があると ._* ファイルが payload に混ざるので消す
xattr -cr "$root"

pkgbuild --root "$root" --identifier "$id" --version "$ver" \
  --install-location / --ownership recommended "$work/tuc.pkg"

sed -e "s/@VERSION@/$ver/g" -e "s/@ID@/$id/g" "$here/distribution.xml" > "$work/distribution.xml"
install -d "$work/resources"
install -m 644 "$repo/LICENSE" "$work/resources/LICENSE"
mkdir -p "$(dirname "$out")"
productbuild --distribution "$work/distribution.xml" --package-path "$work" \
  --resources "$work/resources" "$out"
