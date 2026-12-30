#!/bin/bash
# The analysis program (weaver-web-Spec section 7.14), built from the commit
# this file pins and laid in the folder named: beside weaver-web in a release,
# or anywhere for the test suite. The commit is one of the main branch of
# WeaverAnalysis. A change of it is a change of this file, with the suite run
# against the program it names.
#
#     install/weaver-analysis.sh <folder>
#
# It needs git, the network and the Rust toolchain that the program's own
# sources pin. It is built from a clone and not from an archive, since the
# program names the commit of its build in each answer and reads it from git.
set -euo pipefail

REPOSITORY=https://github.com/toddwbucy/WeaverAnalysis.git
COMMIT=481937763af3f4cbf6eadd7a8670fec140f737a3

[ $# -eq 1 ] || { echo "usage: $0 <folder>" >&2; exit 2; }
folder=$(cd "$1" && pwd)
# Beside the program and not in a folder that every account writes: cargo
# reads its settings from each folder above the sources too.
work=$(mktemp -d "$folder/.weaver-analysis.XXXXXX")
trap 'rm -rf -- "$work"' EXIT

git -c init.defaultBranch=main init -q "$work/source"
cd "$work/source"
git fetch -q --depth 1 "$REPOSITORY" "$COMMIT"
git checkout -q --detach FETCH_HEAD
[ "$(git rev-parse HEAD)" = "$COMMIT" ] || { echo "$0: the clone stands at another commit" >&2; exit 1; }
CARGO_TARGET_DIR="$work/target" cargo build --quiet --release --locked --bin weaver-analysis

# The program says which commit it is of before anything takes its place.
said=$("$work/target/release/weaver-analysis" mark-kinds)
said=${said%%$'\n'*}
case $said in
  *"+${COMMIT:0:12}"*.changed*) echo "$0: the program was built from changed sources" >&2; exit 1 ;;
  *"+${COMMIT:0:12}"*) ;;
  *) echo "$0: the program does not name the commit it was built from" >&2; exit 1 ;;
esac
install -m 0755 "$work/target/release/weaver-analysis" "$folder/.weaver-analysis.new"
mv -f "$folder/.weaver-analysis.new" "$folder/weaver-analysis"
echo "commit $COMMIT"
sha256sum "$folder/weaver-analysis"
