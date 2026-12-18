#!/bin/sh
# Install research-worker: the `research-worker` binary (Rust -> ~/.local/bin) and its agent
# skill (-> ~/.agents/skills/research/free-research-loop). Safe to run again; PREFIX overrides
# ~/.local, SKILLS_DIR overrides the skill directory.
#
# With Rust (cargo) it builds from this checkout. When cargo is missing or the build fails, it
# downloads the prebuilt Linux x86_64 binary of this version from the GitHub release and checks
# it against the release's SHA256SUMS before installing it.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
prefix=${PREFIX:-$HOME/.local}
skills_dir=${SKILLS_DIR:-$HOME/.agents/skills/research/free-research-loop}
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$here/Cargo.toml" | head -n 1)

prebuilt() {
  [ "$(uname -s)-$(uname -m)" = Linux-x86_64 ] || {
    echo "no prebuilt binary for $(uname -sm): install Rust (rustup.rs) and run again" >&2
    exit 1
  }
  command -v curl >/dev/null || { echo "missing: curl (or install Rust to build instead)" >&2; exit 1; }
  url="https://github.com/hunterlaidlawwork/researcher-loop-rs/releases/download/v$version"
  dir=$(mktemp -d)
  trap 'rm -rf "$dir"' EXIT
  curl -fsSL -o "$dir/research-worker-x86_64-linux" "$url/research-worker-v$version-x86_64-linux"
  curl -fsSL -o "$dir/SHA256SUMS.txt" "$url/SHA256SUMS.txt"
  (cd "$dir" && grep ' research-worker-v.*-x86_64-linux$' SHA256SUMS.txt | sha256sum -c -) >/dev/null || {
    echo "checksum mismatch: not installing" >&2
    exit 1
  }
  chmod 755 "$dir/research-worker-x86_64-linux"
  bin="$dir/research-worker-x86_64-linux"
}

if command -v cargo >/dev/null 2>&1; then
  if cargo build --release --locked --manifest-path "$here/Cargo.toml" --bin research-worker; then
    bin="$here/target/release/research-worker"
    [ -x "$bin" ] || bin="$(cargo metadata --format-version 1 --no-deps --manifest-path "$here/Cargo.toml" \
      | sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')/release/research-worker"
  elif [ "$(uname -s)-$(uname -m)" = Linux-x86_64 ] && command -v curl >/dev/null; then
    echo "the build failed: using the prebuilt binary of this version instead" >&2
    prebuilt
  else
    exit 1
  fi
else
  prebuilt
fi

mkdir -p "$prefix/bin" "$(dirname "$skills_dir")"
cp "$bin" "$prefix/bin/research-worker"
chmod 755 "$prefix/bin/research-worker"
rm -rf "$skills_dir"
cp -R "$here/skills/research/free-research-loop" "$skills_dir"
echo "installed: $prefix/bin/research-worker ($version)"
echo "installed: $skills_dir"
