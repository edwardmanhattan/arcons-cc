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
#
# `MAINTAINER='Name <address>'` overrides the control file's `Maintainer:`; the default is a
# placeholder at `.invalid`, which is the TLD reserved for exactly that, so no real address is invented.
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

# **The sonames these binaries can need, and the Debian 13 package that carries each.** A table and
# not `dpkg -S <soname>`: that query is a substring match over every path on the runner, so on a
# multiarch image it answers `lib32gcc-s1`, `libc6-i386` and `lib32stdc++6` for one 64-bit binary — a
# Depends list for a machine nobody installs — and it would follow whatever libc layout the runner
# happens to have. Measured: the first `.deb` this job produced depended on all three.
#
# The five rows are the whole link line: MapLibre's amalgam asks for curl, Rune's window for XKB
# (dlopened, so it is in no NEEDED entry), and the rest is the C and C++ runtime. A soname with no
# row is a **red build** naming it, not a package that installs and cannot start.
dependency_packages() {
  case "$1" in
    # The loader is a NEEDED entry on some links and is libc's either way.
    libc.so.6 | libm.so.6 | ld-linux-x86-64.so.2) echo libc6 ;;
    libgcc_s.so.1) echo libgcc-s1 ;;
    libstdc++.so.6) echo libstdc++6 ;;
    libcurl.so.4) echo libcurl4t64 ;;
    *) return 1 ;;
  esac
}

# The `Depends:` line: the table's answer for each NEEDED entry, plus `libvulkan1`, which MapLibre
# dlopens at run time (no NEEDED entry) and without which the map does not draw.
#
# `libc6` carries a **floor**, because it is the one dependency whose version matters and the one an
# old machine can satisfy on paper: the symbols the binary asks its C library for are the build
# runner's (glibc 2.38 from MapLibre's core), so `(>= 2.38)` turns "installs on Debian 12 and cannot
# start" into an apt refusal with a number in it.
depends_of() {
  local binary=$1 soname package floor names=
  while IFS= read -r soname; do
    package=$(dependency_packages "$soname") || {
      echo "build-debian: $binary needs $soname, which has no row in dependency_packages()." >&2
      echo "  Add the Debian 13 package that carries it, or the .deb installs where it cannot start." >&2
      return 1
    }
    case ",$names," in
      *",$package,"*) ;;
      *) names="${names:+$names,}$package" ;;
    esac
  done < <(objdump -p "$binary" | awk '/^ *NEEDED/ {print $2}')

  case ",$names," in
    *,libc6,*) ;;
    *)
      echo "build-debian: no NEEDED entry of $binary resolved to libc6 (got '$names')" >&2
      return 1
      ;;
  esac

  floor=$(objdump -T "$binary" | grep -oE 'GLIBC_[0-9]+\.[0-9]+' | sed 's/GLIBC_//' |
    sort -V | tail -1)
  names=$(printf '%s' "$names" | tr ',' '\n' | grep -vx libc6 | sort | paste -sd, - |
    sed 's/,/, /g')
  echo "libc6 (>= $floor)${names:+, $names}, libvulkan1"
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

# What each binary resolves *here*, for the log: `Depends:` is the table above, and this is what it
# was derived from — a machine missing one of these lines is what `ldd` on the wall will print.
for binary in arcons-cc desk; do
  echo
  echo "== $binary =="
  ldd "$target_dir/release/$binary" | sed 's/^/  /'
done
