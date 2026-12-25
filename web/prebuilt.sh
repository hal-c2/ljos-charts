#!/usr/bin/env bash
# web/prebuilt holds the faces that pages load without a Rust toolchain, built
# from crates/ and committed. `prebuilt.sh faces` builds them into pkg/ and
# says beside them what they were built from; `prebuilt.sh write` puts those in
# web/prebuilt; `prebuilt.sh check` fails when the sources or ljos-web's pin
# have changed since, or when the files are not the ones that were written, so
# that a change to the core does not leave the pages on the old one.
set -euo pipefail
cd "$(dirname "$0")/.."
out=web/prebuilt
pkg=crates/ljos_charts/pkg
# The one checkout there is to build with: `mise run setup` makes it, or links
# it to LJOS_WEB_DIR.
web=.deps/ljos-web

digest() { LC_ALL=C sort -z | xargs -0 sha256sum | sha256sum | cut -d' ' -f1; }
# The files' contents and not a commit: a rebase or a squash merge gives the
# same sources another commit. Tests and the desktop's programs are not in it.
sources() {
  git ls-files -z --cached --others --exclude-standard -- crates Cargo.toml Cargo.lock |
    grep -zvE '^crates/[^/]+/(tests|examples|src/bin)/|/properties\.(rs|json)$' | digest
}
# BUILT.json names ljos-web by its commit, so what that commit does not have
# is not to have a part in the faces.
as_committed() {
  [ -z "$(git -C "$web" status --porcelain --untracked-files=no)" ] || {
    echo "$web has changes of its own. Commit them or put them away, then run it again." >&2
    exit 1
  }
}
# What the pages load, by name and contents.
bundle() { (cd "$1" && find ljos_charts.js ljos_charts_bg.wasm faces -type f -print0 | digest); }
built() { sed -n "s/^ *\"$2\": \"\([^\"]*\)\".*/\1/p" "$1/BUILT.json"; }

case "${1:-}" in
faces)
  rm -f "$pkg/BUILT.json"
  as_committed
  before="$(sources)"
  WASM_BINDGEN="$(realpath "$("$web/mise-tasks/tool/wasm-bindgen")")" \
    node "$web/packages/runtime/bin/ljos-web.js" faces crates/ljos_charts --features workload
  [ "$before" = "$(sources)" ] || {
    echo "crates/ changed during the build: run it again." >&2
    exit 1
  }
  as_committed
  printf '{\n  "ljos-charts": "%s",\n  "sources": "%s",\n  "ljos-web": "%s",\n  "bundle": "%s",\n  "features": ["workload"]\n}\n' \
    "$(git rev-parse HEAD)" "$before" "$(git -C "$web" rev-parse HEAD)" "$(bundle "$pkg")" >"$pkg/BUILT.json"
  ;;
write)
  [ -f "$pkg/BUILT.json" ] && [ "$(built "$pkg" sources)" = "$(sources)" ] &&
    [ "$(built "$pkg" bundle)" = "$(bundle "$pkg")" ] || {
    echo "$pkg was not built from these sources. Run \`mise run web:prebuilt\`." >&2
    exit 1
  }
  rm -rf "$out"
  mkdir -p "$out"
  cp "$pkg/ljos_charts.js" "$pkg/ljos_charts_bg.wasm" "$pkg/BUILT.json" "$out/"
  cp -r "$pkg/faces" "$out/faces"
  ;;
check)
  why=
  [ "$(built "$out" sources)" = "$(sources)" ] || why="crates/ has changed since ${out}'s faces were built, at $(built "$out" ljos-charts)"
  [ "$(built "$out" bundle)" = "$(bundle "$out")" ] || why="${why:+$why; }its files are not the ones BUILT.json was written for"
  case "$(built "$out" ljos-web)" in
  "${LJOS_WEB_REV:?}"*) ;;
  *) why="${why:+$why; }they were built with ljos-web $(built "$out" ljos-web), and mise.toml pins $LJOS_WEB_REV" ;;
  esac
  [ -z "$why" ] || {
    echo "stale: $why. Run \`mise run web:prebuilt\` and commit $out." >&2
    exit 1
  }
  ;;
*)
  echo "usage: web/prebuilt.sh faces|write|check" >&2
  exit 2
  ;;
esac
