#!/usr/bin/env bash
# Packs the program as an extension for the Claude desktop app.
# Usage: packaging/mcpb/pack.sh <path to balance-mcp or balance-mcp.exe> <output.mcpb>
# Needs Node.js.
set -euo pipefail

program=$1
output=$2
here=$(cd "$(dirname "$0")" && pwd)
root=$here/../..
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$root/Cargo.toml" | head -1)

case $program in
  *.exe) platform=win32 ;;
  *) platform=darwin ;;
esac

rm -rf "$root/target/mcpb"
mkdir -p "$root/target/mcpb/server"
cp "$program" "$root/target/mcpb/server/"
chmod +x "$root/target/mcpb/server/"*
cp "$here/icon.png" "$root/LICENSE-MIT" "$root/LICENSE-APACHE" "$root/THIRD-PARTY-LICENSES.md" "$root/target/mcpb/"
node -e '
  const fs = require("fs");
  const [from, to, version, platform] = process.argv.slice(1);
  const manifest = JSON.parse(fs.readFileSync(from, "utf8"));
  manifest.version = version;
  manifest.compatibility.platforms = [platform];
  fs.writeFileSync(to, JSON.stringify(manifest, null, 2) + "\n");
' "$here/manifest.json" "$root/target/mcpb/manifest.json" "$version" "$platform"
npx --yes @anthropic-ai/mcpb@2.1.2 pack "$root/target/mcpb" "$output"
