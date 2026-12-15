#!/bin/sh
# Install the Stone CLI (https://stonelang.org) on macOS or Linux:
#
#   curl -fsSL https://stonelang.org/install.sh | sh
#
# STONE_VERSION      release tag to install, like v0.1.0 (default: the latest release)
# STONE_INSTALL_DIR  folder for the `stone` binary (default: ~/.local/bin)
#
# Windows: irm https://stonelang.org/install.ps1 | iex
set -eu

REPO="remorses/stone-lang"

say() {
  printf '%s\n' "$*" >&2
}

fail() {
  say "error: $*"
  exit 1
}

download() {
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL --retry 3 -o "$2" "$1" || fail "could not download $1"
  elif command -v wget >/dev/null 2>&1; then
    wget -q -O "$2" "$1" || fail "could not download $1"
  else
    fail "install curl or wget first"
  fi
}

sha256() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | cut -d ' ' -f 1
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$1" | cut -d ' ' -f 1
  fi
}

detect_target() {
  os=$(uname -s)
  arch=$(uname -m)
  case "$os" in
    Darwin) os=apple-darwin ;;
    Linux)
      if ldd --version 2>&1 | grep -qi musl; then
        fail "Stone needs glibc 2.28 or newer; musl systems like Alpine are not supported"
      fi
      os=unknown-linux-gnu
      ;;
    MINGW* | MSYS* | CYGWIN*) fail "on Windows, run in PowerShell: irm https://stonelang.org/install.ps1 | iex" ;;
    *) fail "no Stone binary for $os; build it from source: https://github.com/$REPO" ;;
  esac
  case "$arch" in
    x86_64 | amd64) arch=x86_64 ;;
    arm64 | aarch64) arch=aarch64 ;;
    *) fail "no Stone binary for $arch; build it from source: https://github.com/$REPO" ;;
  esac
  # An x86_64 shell under Rosetta on Apple silicon still gets the native binary.
  if [ "$os" = apple-darwin ] && [ "$arch" = x86_64 ] && [ "$(sysctl -n sysctl.proc_translated 2>/dev/null)" = 1 ]; then
    arch=aarch64
  fi
  echo "$arch-$os"
}

main() {
  target=$(detect_target)
  version="${STONE_VERSION:-latest}"
  dir="${STONE_INSTALL_DIR:-$HOME/.local/bin}"
  if [ "$version" = latest ]; then
    base="https://github.com/$REPO/releases/latest/download"
  else
    base="https://github.com/$REPO/releases/download/$version"
  fi
  asset="stone-$target.tar.gz"

  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT

  say "downloading $asset ($version)"
  download "$base/$asset" "$tmp/$asset"
  download "$base/$asset.sha256" "$tmp/$asset.sha256"
  expected=$(cut -d ' ' -f 1 <"$tmp/$asset.sha256")
  actual=$(sha256 "$tmp/$asset")
  if [ -z "$actual" ]; then
    say "warning: no sha256sum or shasum found, skipping the checksum"
  elif [ "$actual" != "$expected" ]; then
    fail "checksum mismatch for $asset: expected $expected, got $actual"
  fi

  tar -xzf "$tmp/$asset" -C "$tmp"
  mkdir -p "$dir"
  # Move into place in one step, so a running `stone` is never half overwritten.
  mv "$tmp/stone" "$dir/stone.tmp"
  chmod 755 "$dir/stone.tmp"
  mv -f "$dir/stone.tmp" "$dir/stone"
  say "installed $("$dir/stone" --version) to $dir/stone"

  case ":$PATH:" in
    *":$dir:"*) ;;
    *)
      say ""
      say "$dir is not in your PATH. Add this line to your shell profile (~/.zshrc, ~/.bashrc):"
      say "  export PATH=\"$dir:\$PATH\""
      ;;
  esac
}

main "$@"