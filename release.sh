#!/usr/bin/env bash
# Cuts a release from main: sets today's CalVer version (YY.M.D) in Cargo.toml, runs
# `cargo update --workspace`, regenerates the third-party licenses, turns CHANGELOG.md's
# "## Unreleased" section into the version's section with the gitmoji commits since the last
# tag below it, commits "🔖 release YY.M.D" and tags vYY.M.D-<short commit>. It never pushes:
# it prints the push command. Pushing main and the tag together starts
# .github/workflows/release.yml, which waits for CI on the release commit and publishes the DMG,
# the Linux tarballs and the AppImages.
#
#   ./release.sh                     release, after a confirmation
#   ./release.sh highlights.md       add a hand-written summary above the commit list
#   ./release.sh --dry-run           print the version, section and tag and what would stop
#                                    the release, change nothing
#   ./release.sh --yes               skip the confirmation
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"

CHANGELOG=CHANGELOG.md
RELEASE_FILES=(Cargo.toml Cargo.lock "$CHANGELOG" THIRD-PARTY-LICENSES.md)
REPOSITORY=https://github.com/coderscantina/namechanger

fail() {
  echo "release: $*" >&2
  exit 1
}

usage() {
  sed -n '2,/^set -euo/p' "$0" | sed '$d; s/^# \{0,1\}//'
}

dry_run=false
assume_yes=false
highlights=""
for arg in "$@"; do
  case "$arg" in
    --dry-run) dry_run=true ;;
    --yes | -y) assume_yes=true ;;
    -h | --help) usage; exit 0 ;;
    -*) fail "unknown option $arg. See ./release.sh --help." ;;
    *)
      [ -z "$highlights" ] || fail "only one highlights file, got $highlights and $arg"
      [ -f "$arg" ] || fail "no such highlights file: $arg"
      highlights="$arg"
      ;;
  esac
done

# A failed check stops a release; a dry run lists it and goes on.
problems=0
check() {
  if $dry_run; then
    echo "release would stop: $*"
    problems=$((problems + 1))
  else
    fail "$@"
  fi
}

# ─── Version and changelog section ───────────────────────────────────────────

# A second release on the same day is YY.M.D.2, then .3. Cargo takes only semver, so the crate
# version spells it YY.M.D-2.
day=$(date +%y.%-m.%-d)
earlier=$(git tag -l "v$day-*" "v$day.*-*" | wc -l | tr -d ' ')
if [ "$earlier" -eq 0 ]; then
  version=$day
  crate_version=$day
else
  version="$day.$((earlier + 1))"
  crate_version="$day-$((earlier + 1))"
fi
last_tag=$(git describe --tags --abbrev=0 --match 'v[0-9]*.[0-9]*.[0-9]*-*' 2>/dev/null || true)
# Oldest first, without merges and earlier release commits.
subjects=$(git log --no-merges --reverse --format='%s' ${last_tag:+"$last_tag"..HEAD} | grep -v '^🔖' || true)
[ -n "$subjects" ] || fail "nothing to release since ${last_tag:-the first commit}"

# The hand-written "## Unreleased" section, without its heading and surrounding blank lines.
unreleased=""
if [ -f "$CHANGELOG" ]; then
  unreleased=$(awk '/^## Unreleased[[:space:]]*$/ { found = 1; next } found && /^## / { exit } found' "$CHANGELOG" |
    sed '/./,$!d')
fi

features='✨|🎉'
fixes='🐛|🚑|🩹'
performance='⚡'
security='🔒|🔐|🛂'
interface='💄|♿|🌐|💬|🚸'

# Prints a changelog group: the subjects whose gitmoji matches the pattern.
group() {
  local lines
  lines=$(printf '%s\n' "$subjects" | grep -E "^($2)" || true)
  if [ -n "$lines" ]; then
    printf '### %s\n\n%s\n\n' "$1" "$(printf '%s\n' "$lines" | sed 's/^/- /')"
  fi
}

section=$(
  printf '## %s\n\n' "$version"
  if [ -n "$unreleased" ]; then printf '%s\n\n' "$unreleased"; fi
  if [ -n "$highlights" ]; then printf '%s\n\n' "$(cat "$highlights")"; fi
  group Features "$features"
  group Fixes "$fixes"
  group Performance "$performance"
  group Security "$security"
  group Interface "$interface"
  others=$(printf '%s\n' "$subjects" | grep -vE "^($features|$fixes|$performance|$security|$interface)" || true)
  if [ -n "$others" ]; then
    printf '### Other changes\n\n%s\n' "$(printf '%s\n' "$others" | sed 's/^/- /')"
  fi
)
count=$(printf '%s\n' "$subjects" | wc -l | tr -d ' ')
commits="$count commits"
[ "$count" != 1 ] || commits="1 commit"

# ─── Checks ──────────────────────────────────────────────────────────────────

[ "$(git branch --show-current)" = main ] || check "releases are cut from main, this is $(git branch --show-current || echo 'a detached HEAD')"
[ -z "$(git status --porcelain --untracked-files=no)" ] || check "the working tree has uncommitted changes"
for tool in cargo perl jq; do
  command -v "$tool" >/dev/null || check "$tool is not installed"
done
cargo about --version >/dev/null 2>&1 || check "cargo-about is not installed. Run: cargo install cargo-about --version 0.9.3 --locked --features cli"

if git remote get-url origin >/dev/null 2>&1; then
  git fetch --quiet --tags origin main
  if git rev-parse --verify --quiet origin/main >/dev/null; then
    head=$(git rev-parse HEAD)
    remote=$(git rev-parse origin/main)
    base=$(git merge-base HEAD origin/main)
    if [ "$head" != "$remote" ]; then
      [ "$head" != "$base" ] || check "main is behind origin/main. Pull first."
      [ "$remote" = "$base" ] || check "main has diverged from origin/main. Rebase or merge first."
      echo "main is $(git rev-list --count origin/main..HEAD) commits ahead of origin/main; the push sends them with the release."
    fi
  fi
else
  echo "No origin remote yet. Add it before pushing: git remote add origin $REPOSITORY"
fi

# CI on HEAD, when it has run. A red run stops the release here instead of in the workflow.
if command -v gh >/dev/null && gh auth status >/dev/null 2>&1 && git remote get-url origin >/dev/null 2>&1; then
  ci=$(gh run list --workflow ci.yml --commit "$(git rev-parse HEAD)" --limit 1 \
    --json status,conclusion --jq '.[0] | "\(.status) \(.conclusion)"' 2>/dev/null || true)
  case "$ci" in
    "completed success" | "") ;;
    completed*) check "CI failed on $(git rev-parse --short HEAD) ($ci). Fix main first." ;;
    *) echo "CI is still running on $(git rev-parse --short HEAD); the release workflow waits for the release commit's run." ;;
  esac
fi

if $dry_run; then
  echo
  echo "Would release $version (crate version $crate_version) with $commits since ${last_tag:-the first commit}."
  echo "The tag would be v$version-<short sha of the release commit>, the release commit's parent is $(git rev-parse --short HEAD)."
  [ "$problems" -eq 0 ] || echo "$problems check(s) above would stop the release."
  echo
  printf '%s\n' "$section"
  exit 0
fi

# ─── Confirm ─────────────────────────────────────────────────────────────────

printf '%s\n\n' "$section"
echo "Release $version with $commits since ${last_tag:-the first commit}: commit and tag locally."
if ! $assume_yes; then
  [ -t 0 ] || fail "no terminal to confirm. Pass --yes to release without asking."
  read -r -p "Release? (y/n) " reply
  [[ $reply =~ ^[Yy]$ ]] || exit 1
fi

# ─── Release ─────────────────────────────────────────────────────────────────

# Until the tag exists, a failure leaves only local changes; say how to drop them.
start=$(git rev-parse HEAD)
tag=""
on_exit() {
  if [ $? -ne 0 ]; then
    echo "release: stopped. Undo the local changes with:" >&2
    echo "  git reset --hard $start${tag:+ && git tag -d $tag}" >&2
  fi
}
trap on_exit EXIT

perl -0pi -e "s/(\[workspace\.package\]\nversion = )\"[^\"]*\"/\${1}\"$crate_version\"/" Cargo.toml
grep -q "^version = \"$crate_version\"" Cargo.toml || fail "could not set the version in Cargo.toml"
cargo update --workspace --quiet
scripts/licenses.sh

# The new section replaces "## Unreleased", or goes above the newest section, below the file's
# introduction. The backticks in the new file's introduction are Markdown.
# shellcheck disable=SC2016
[ -f "$CHANGELOG" ] || printf '# Changelog\n\nAll notable changes to NameChanger are documented here.\nCommits follow the [Gitmoji](https://gitmoji.dev/) convention, releases use CalVer `YY.M.D`.\n' > "$CHANGELOG"
section_file=$(mktemp)
printf '%s\n\n' "$section" > "$section_file"
awk 'FNR == NR { section = section $0 "\n"; next }
     skipping && /^## / { skipping = 0 }
     skipping { next }
     !done && /^## / {
       printf "%s", section
       done = 1
       if ($0 ~ /^## Unreleased[[:space:]]*$/) { skipping = 1; next }
     }
     { print }
     END { if (!done) printf "\n%s", section }' "$section_file" "$CHANGELOG" > "$CHANGELOG.next"
mv "$CHANGELOG.next" "$CHANGELOG"
rm "$section_file"

git add -- "${RELEASE_FILES[@]}"
unexpected=$(git status --porcelain --untracked-files=no | grep -v '^M  \|^A  ' || true)
[ -z "$unexpected" ] || fail "the release changed files it does not commit:
$unexpected"
git commit --quiet -m "🔖 release $version"
tag="v$version-$(git rev-parse --short HEAD)"
git rev-parse --verify --quiet "refs/tags/$tag" >/dev/null && fail "tag $tag already exists"
git tag -a "$tag" -m "$tag"

echo "Tagged $tag. Push main and the tag together, so the tag never reaches origin without its commit:"
echo "  git push --atomic origin HEAD:main refs/tags/$tag"
echo "Then follow the release build with:"
echo "  gh run watch \$(gh run list --workflow release.yml --limit 1 --json databaseId --jq '.[0].databaseId')"
