#!/usr/bin/env bash
set -euo pipefail
git fetch --no-tags origin "refs/tags/$TAG"
test "$(git rev-parse 'FETCH_HEAD^{commit}')" = "$COMMIT"
if gh release view "$TAG" >/dev/null 2>&1; then
  echo "::error::Release or draft already exists; refusing to change it."
  exit 1
fi
(cd release-final && sha256sum --check SHA256SUMS.txt)
notes=$(mktemp)
trap 'rm -f "$notes"' EXIT
node scripts/release/common/release-notes.mjs release-final/release-manifest.json > "$notes"
flags=()
if [[ "$TAG" == *-* ]]; then flags+=(--prerelease); fi
gh release create "$TAG" --draft --verify-tag --title "Dosend $TAG" \
  --notes-file "$notes" --generate-notes "${flags[@]}"
gh release upload "$TAG" release-final/*
gh release edit "$TAG" --draft=false
