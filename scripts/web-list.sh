#!/usr/bin/env bash
# Writes the list of game files (path and contents) into the page of a built site, see web/index.html.
set -euo pipefail
cd "${1:?which folder?}"
export LC_ALL=C
list=$(find pkg assets -type f | sort | xargs sha256sum | sed -E 's/^(.{16})[0-9a-f]* +(.*)$/"\2":"\1"/' | paste -sd, -)
size=$(wc -c < pkg/plumlings_bg.wasm | tr -d ' ')
id=$( (cat index.html; echo "$list") | sha256sum | cut -c1-16)
grep -q '^<!-- build -->$' index.html || { echo "index.html has no place for the list" >&2; exit 1; }
{
  sed '/^<!-- build -->$/,$d' index.html
  echo "<script>window.plumlingsBuild = {\"id\":\"build-$id\",\"size\":$size,\"files\":{$list}};</script>"
  sed '1,/^<!-- build -->$/d' index.html
} > index.new
mv index.new index.html
