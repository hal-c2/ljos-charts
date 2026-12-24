#!/usr/bin/env bash
# web/prebuilt holds the faces that pages load without a Rust toolchain, built
# from crates/ and committed. `prebuilt.sh write` puts the ones web:faces built
# there, with a digest of the sources beside them; `prebuilt.sh check` fails
# when the sources or ljos-web's pin have changed since, so that a change to the
# core does not leave the pages on the old one.
set -euo pipefail
cd "$(dirname "$0")/.."
out=web/prebuilt

# The files' contents and not a commit: a rebase or a squash merge gives the
# same sources another commit. Tests and the desktop's programs are not in it.
sources() {
  git ls-files -z --cached --others --exclude-standard -- crates Cargo.toml Cargo.lock |
    grep -zvE '^crates/[^/]+/(tests|examples|src/bin)/|/properties\.(rs|json)$' |
    LC_ALL=C sort -z | xargs -0 sha256sum | sha256sum | cut -d' ' -f1
}
built() { sed -n "s/^ *\"$1\": \"\([^\"]*\)\".*/\1/p" "$out/BUILT.json"; }

case "${1:-}" in
write)
  pkg=crates/ljos_charts/pkg
  web="${LJOS_WEB_DIR:-.deps/ljos-web}"
  rm -rf "$out"
  mkdir -p "$out"
  cp "$pkg/ljos_charts.js" "$pkg/ljos_charts_bg.wasm" "$out/"
  cp -r "$pkg/faces" "$out/faces"
  printf '{\n  "ljos-charts": "%s",\n  "sources": "%s",\n  "ljos-web": "%s",\n  "features": ["workload"]\n}\n' \
    "$(git rev-parse HEAD)" "$(sources)" "$(git -C "$web" rev-parse HEAD)" >"$out/BUILT.json"
  ;;
check)
  why=
  [ "$(built sources)" = "$(sources)" ] || why="crates/ has changed since ${out}'s faces were built, at $(built ljos-charts)"
  case "$(built ljos-web)" in
  "${LJOS_WEB_REV:?}"*) ;;
  *) why="${why:+$why; }they were built with ljos-web $(built ljos-web), and mise.toml pins $LJOS_WEB_REV" ;;
  esac
  [ -z "$why" ] || {
    echo "stale: $why. Run \`mise run web:prebuilt\` and commit $out." >&2
    exit 1
  }
  ;;
*)
  echo "usage: web/prebuilt.sh write|check" >&2
  exit 2
  ;;
esac
