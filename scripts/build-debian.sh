#!/usr/bin/env bash
# The two desktop applications, built for a Debian box and put in `dist/`: a tarball each, and a
# `.deb` each where `dpkg-deb` exists (CI, or any Debian machine; not this Arch laptop).
#
#   scripts/build-debian.sh          # → dist/arcons-cc-<version>-<arch>.tar.gz, dist/arcons-desk-…,
#                                    #   dist/arcons-cc_<version>_<debarch>.deb, …
#
# The wall's route, and nothing cheaper (#26, #93): **release**, `--features map`, MapLibre's C++ from
# upstream's prebuilt amalgam rather than from a local checkout, and `MLN_LOCAL_REPOSITORY` cleared —
# C++ compiled here at -O2 segfaults on the first map frame. The root `build.rs` refuses the other
# routes outright, so a wrong environment fails here instead of at 2 a.m. on the wall.
#
# The download of the amalgam is the caller's job in CI (`MLN_CORE_LIBRARY_PATH` +
# `MLN_CORE_LIBRARY_HEADERS_PATH`, cached by the core's revision — the `debian` job in
# `.github/workflows/ci.yml`); on a development machine `~/.cargo/config.toml` already points at one,
# which is what `scripts/build-wall.sh` uses too. See `docs/build-environment.md`.
#
# The phone is not here on purpose: `flutter build apk` and Xcode are the phone's jobs (ADR-0008,
# docs/verification.md), and a Debian package of an Android APK is a file with nowhere to go.
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
[ -n "$version" ] || {
  echo "build-debian: Cargo.toml has no package version to put in a package name" >&2
  exit 1
}

# The same two applications the workspace's `default-members` name: the wall and the desk (#276).
for package in arcons-cc desk; do
  MLN_LOCAL_REPOSITORY= MLN_PRECOMPILE=1 \
    cargo build --release --locked -p "$package" --features map
done

# Where cargo actually wrote them. The target directory is configured, not defaulted
# (`docs/build-environment.md`), so it is asked for rather than assumed.
target_dir=$(cargo metadata --format-version 1 --no-deps --offline |
  sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')
[ -d "$target_dir/release" ] || {
  echo "build-debian: cargo's target directory is $target_dir, which has no release/ directory" >&2
  exit 1
}

triple=$(rustc -vV | sed -n 's/^host: //p')
arch=$(uname -m)
debarch=$(case "$arch" in
  x86_64) echo amd64 ;;
  aarch64) echo arm64 ;;
  *) echo "$arch" ;;
esac)

dist="$PWD/dist"
rm -rf "$dist"
mkdir -p "$dist"

# **The packages a binary is linked against, from its own NEEDED entries** — the direct list, not
# `ldd`'s: `ldd` also names what libcurl itself depends on, and a Depends row that exists on the
# runner but not on the target release makes apt refuse the *whole* package for an edge nobody
# needs. Each soname is mapped to the package that owns it here (the names are Debian's, on both).
# `libvulkan1` is added by hand: MapLibre dlopens the loader at run time, so it is in no NEEDED
# entry, and without it the map does not draw.
#
# `libc6` carries a floor, because it is the one dependency whose *version* matters: the C symbols a
# binary asks for are the runner's, so `(>= 2.35)` on an `ubuntu-22.04` build turns "installs on
# Debian 11 and cannot start" into an apt refusal with a number in it.
depends_of() {
  local binary=$1 soname packages name floor
  local -a names=()
  while IFS= read -r soname; do
    # `sed -n` keeps only `package: /path` lines: `dpkg -S` also answers diversions ("diversion by
    # libc6 from: …"), and a dependency list is package names.
    packages=$(dpkg -S "$soname" 2>/dev/null |
      sed -n 's/^\([a-z0-9][a-z0-9.+-]*\)\(:[a-z0-9-]*\)\?: .*/\1/p' || true)
    if [ -z "$packages" ]; then
      echo "build-debian: no package on this machine owns $soname, which $binary needs" >&2
      continue
    fi
    while IFS= read -r name; do names+=("$name"); done <<<"$packages"
  done < <(objdump -p "$binary" | awk '/^ *NEEDED/ {print $2}')
  names+=(libvulkan1)

  floor=$(objdump -T "$binary" | grep -oE 'GLIBC_[0-9]+\.[0-9]+' | sed 's/GLIBC_//' |
    sort -V | tail -1)
  printf '%s\n' "${names[@]}" | sort -u | while IFS= read -r name; do
    if [ "$name" = libc6 ] && [ -n "$floor" ]; then
      echo "libc6 (>= $floor)"
    else
      echo "$name"
    fi
  done | paste -sd, - | sed 's/,/, /g'
}

# One package, two shapes: a tarball an operator can unpack anywhere, and a `.deb` where dpkg exists.
package() {
  local package=$1 binary=$2 summary=$3
  local bin="$target_dir/release/$binary"
  [ -x "$bin" ] || {
    echo "build-debian: $package built no $bin" >&2
    exit 1
  }

  local stage="$dist/$package-$version-$arch"
  install -D -m 0755 "$bin" "$stage/$binary"
  tar -C "$dist" -czf "$dist/$package-$version-$arch.tar.gz" "$package-$version-$arch"
  echo "dist/$package-$version-$arch.tar.gz"

  command -v dpkg-deb >/dev/null || {
    echo "build-debian: no dpkg-deb here, so $package is a tarball only (this is not a Debian machine)"
    return 0
  }

  local depends
  depends=$(depends_of "$bin")
  case "$depends" in
    *libc6*) ;;
    *)
      echo "build-debian: could not derive Depends for $package (got '$depends')" >&2
      exit 1
      ;;
  esac

  local root="$dist/deb/$package"
  install -D -m 0755 "$bin" "$root/usr/bin/$binary"
  install -D -m 0644 THIRD-PARTY-NOTICES.md "$root/usr/share/doc/$package/THIRD-PARTY-NOTICES.md"
  install -D -m 0644 /dev/stdin "$root/usr/share/doc/$package/copyright" <<EOF
$package $version

Proprietary. This package is not free software and carries no licence grant; it is installed on the
walls and desks of the organisation that built it. The dependencies' notices — MIT, Apache-2.0 and
the rest — are in THIRD-PARTY-NOTICES.md beside this file.
EOF

  mkdir -p "$root/DEBIAN"
  cat >"$root/DEBIAN/control" <<EOF
Package: $package
Version: $version
Architecture: $debarch
Maintainer: ${MAINTAINER:-Arcons Command Center <ops@arcons.invalid>}
Installed-Size: $(du -sk "$root" | cut -f1)
Section: graphics
Priority: optional
Depends: $depends
Recommends: mesa-vulkan-drivers
Description: $summary
 Built from the same commit as the wall and the desk, with the map engine's prebuilt core. The
 Vulkan driver itself is a Recommends: a machine without one installs the package and reports
 what is missing in --self-check rather than refusing to start.
EOF
  dpkg-deb --root-owner-group -Zxz --build "$root" "$dist/${package}_${version}_${debarch}.deb" >/dev/null
  echo "dist/${package}_${version}_${debarch}.deb"
}

package arcons-cc arcons-cc "Arcons Command Center — the live maritime picture on a wall"
package arcons-desk desk "Arcons Desk — the shore client that writes the Minos live feed"

# `dist/` is the artefact directory, not a tree to walk: the unpacked stages were only the way to
# build the two files each package is.
rm -rf "$dist"/deb "$dist"/arcons-cc-"$version"-"$arch" "$dist"/arcons-desk-"$version"-"$arch"
ls -l "$dist"

# What an operator has to install, so a machine without dpkg gets the answer too and not only a .deb.
for binary in arcons-cc desk; do
  echo
  echo "== $binary =="
  ldd "$target_dir/release/$binary" | sed 's/^/  /'
done
