#!/usr/bin/env bash
#
# Checks that Tauri's crates and their npm packages are at the same major and minor version, in
# what Cargo.lock and pnpm-lock.yaml pin: `tauri` with `@tauri-apps/api`, and each
# `tauri-plugin-<name>` with `@tauri-apps/plugin-<name>`. `tauri build` refuses to start on a pair
# that differs. No check of a pull request runs it, so such a pair would first be noticed when a
# release is built.
#
#   scripts/check-tauri-versions.sh [<folder>]
#
# <folder> holds the two lock files: by default the repository's root. It asks for no more than
# `tauri build` does: the patch versions may differ, and what is there on one side only is not
# compared, as a plugin whose npm package nothing here uses.

set -euo pipefail

# sort and join have to agree on the order of the names.
export LC_ALL=C

fail() {
    echo "FAIL: $*" >&2
    exit 1
}

if [ "$#" -gt 1 ]; then
    echo "usage: scripts/check-tauri-versions.sh [<folder>]" >&2
    exit 2
fi
folder="${1:-$(dirname "$0")/..}"
for file in Cargo.lock pnpm-lock.yaml; do
    [ -f "${folder}/${file}" ] || fail "no ${folder}/${file} to check"
done

# Both of these print a line for each side of a pair, "<crate> <version>", sorted. An npm package
# goes by its crate's name there, so that the two lists can be joined.
crates() {
    tr -d '"' <"${folder}/Cargo.lock" | awk '
        $1 == "name" { name = $3 }
        $1 == "version" && name ~ /^tauri(-plugin-.+)?$/ { print name, $3 }
    ' | sort
}

# Only `importers:` lists what package.json asks for, which is all that `tauri build` looks at. A
# catalog, in `catalogs:` before it, lists packages in the same form, whether or not they are used.
# Behind a version can stand, in brackets, the packages it was resolved with.
packages() {
    tr -d "\"'" <"${folder}/pnpm-lock.yaml" | awk '
        /^[^ ]/ { direct = ($1 == "importers:") }
        NF == 1 { name = $1; sub(/:$/, "", name) }
        direct && $1 == "version:" && name ~ /^@tauri-apps\/(api|plugin-.+)$/ {
            sub(/^@tauri-apps\/api$/, "tauri", name)
            sub(/^@tauri-apps\//, "tauri-", name)
            sub(/\(.*/, "", $2)
            print name, $2
        }
    ' | sort
}

major_and_minor() {
    cut -d. -f1,2 <<<"$1"
}

crates="$(crates)"
packages="$(packages)"

# Without these two there is nothing to compare, and the check would pass whatever the versions are.
grep -q '^tauri ' <<<"${crates}" ||
    fail "found no crate tauri in ${folder}/Cargo.lock: if the file's format changed, this script has to follow"
grep -q '^tauri ' <<<"${packages}" ||
    fail "found no @tauri-apps/api among the direct dependencies in ${folder}/pnpm-lock.yaml: if the file's format changed, this script has to follow"

pairs="$(join <(echo "${crates}") <(echo "${packages}"))"
agree=""
differ=""
while read -r crate crate_version package_version; do
    case "${crate}" in
    tauri) package="@tauri-apps/api" ;;
    *) package="@tauri-apps/${crate#tauri-}" ;;
    esac
    pair="${crate} ${crate_version} and ${package} ${package_version}"
    if [ "$(major_and_minor "${crate_version}")" = "$(major_and_minor "${package_version}")" ]; then
        agree="${agree:+${agree}, }${pair}"
    else
        differ="${differ}  ${pair}"$'\n'
    fi
done <<<"${pairs}"

[ -z "${differ}" ] || fail "tauri build refuses a crate and an npm package whose major or minor versions differ:
${differ}Move the side that stayed behind, or take the other back."

echo "Tauri's crates and npm packages agree: ${agree}"
