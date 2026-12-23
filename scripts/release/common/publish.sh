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
keydir=$(mktemp -d)
chmod 700 "$keydir"
trap 'rm -f "$notes"; rm -rf "$keydir"' EXIT
node scripts/release/common/release-notes.mjs release-final/release-manifest.json > "$notes"
gh api "repos/{owner}/{repo}/releases/generate-notes" -f "tag_name=$TAG" --jq .body >> "$notes"
: "${DOSEND_UPDATE_SIGNING_KEY:?Configure the DOSEND_UPDATE_SIGNING_KEY repository secret}"
umask 077
printf '%s' "$DOSEND_UPDATE_SIGNING_KEY" > "$keydir/update.secret"
unset DOSEND_UPDATE_SIGNING_KEY
node scripts/release/prepare-updates.mjs prepare "${TAG#v}" release-final
archives=(release-final/Dosend-"${TAG#v}"-*.zip release-final/Dosend-"${TAG#v}"-*.tar.gz)
nsh update-manifest --entry . --key "$keydir/update.secret" --notes "$notes" --out release-final "${archives[@]}"
node scripts/release/prepare-updates.mjs verify "${TAG#v}" release-final
(cd release-final && sha256sum Dosend-"${TAG#v}"-* latest.json latest.json.sig >> SHA256SUMS.txt)
flags=()
if [[ "$TAG" == *-* ]]; then flags+=(--prerelease); fi
gh release create "$TAG" --draft --verify-tag --title "Dosend $TAG" \
  --notes-file "$notes" "${flags[@]}"
gh release upload "$TAG" release-final/*
gh release edit "$TAG" --draft=false
