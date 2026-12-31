#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
export LC_ALL=C
umask 022
target=apps/desktop/target
binary=$target/release/ritmera
version=$(awk -F '"' '/^version = /{print $2; exit}' apps/desktop/Cargo.toml)
: "${version:?Missing desktop version}"

if ! readelf -h "$binary" | grep -q 'Machine:.*X86-64'; then
    echo "Expected an x86-64 Linux executable at $binary" >&2
    exit 1
fi

stage=$(mktemp -d "$target/.linux.XXXXXX")
trap 'rm -rf "$stage"' EXIT
sed 's|^ExecStart=%h/.local/bin/|ExecStart=/usr/bin/|' \
    apps/desktop/assets/ritmera-background.service > "$stage/ritmera-background.service"
grep -qx 'ExecStart=/usr/bin/ritmera --background' "$stage/ritmera-background.service"

glibc=$(readelf -V "$binary" | sed -n 's/.*Name: GLIBC_\([0-9.]*\) .*/\1/p' | sort -V | tail -1)
crypto=$(readelf -d "$binary" | sed -n 's/.*NEEDED.*\[libcrypto\.so\.\([0-9]*\)\].*/\1/p')
: "${glibc:?Missing glibc version}" "${crypto:?Missing libcrypto version}"
sed -e "s|@stage@|$stage|g" -e "s|@version@|$version|g" \
    -e "s|@glibc@|$glibc|g" -e "s|@crypto@|$crypto|g" \
    packaging/linux/nfpm.yaml > "$stage/nfpm.yaml"

for format in deb rpm archlinux; do
    nfpm package -f "$stage/nfpm.yaml" -p "$format" -t "$stage/"
done
mv "$stage"/*.deb "$stage"/*.rpm "$stage"/*.pkg.tar.zst "$target/"
