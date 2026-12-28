#!/bin/bash
# Removes the Mac app: moves it and its settings to the Trash, and deletes what
# install.sh built in this folder. Your database stays where it is. Give the
# folder of the app as an argument if it isn't in Applications.
set -euo pipefail
apps=${1:-/Applications}
if [[ -d $apps ]]; then
  apps=$(cd "$apps" && pwd)
fi
cd "$(dirname "$0")"

app="$apps/Aura.app"
id=com.jyunneng.aura
settings="$HOME/Library/Application Support/$id"
built=(client/node_modules client/dist client/.angular desktop/target desktop/gen server/target)

if [[ $(uname) != Darwin ]]; then
  echo "This removes the Mac app, and this isn't a Mac." >&2
  exit 1
fi
if pgrep -f "/Aura.app/Contents/MacOS/aura" >/dev/null; then
  echo "AURA is open. Quit it, then run this script again." >&2
  exit 1
fi
# A new database can be saved in any folder, so also in one that goes away.
found=$(find "$settings" "${built[@]}" -name '*.db' \
  ! -path '*/example/*' ! -path 'client/.angular/*' ! -path 'client/node_modules/*' 2>/dev/null) || true
if [[ -n $found ]]; then
  echo "This would remove a database. Move it to another folder first:" >&2
  echo "$found" >&2
  exit 1
fi

to_trash() {
  [[ -e $1 ]] || return 0
  # A name that is free: the Trash can hold an earlier one.
  mv "$1" "$HOME/.Trash/$(basename "$1") $(date +%Y-%m-%d-%H%M%S)-$RANDOM"
  echo "Moved to the Trash: $1"
}

if [[ ! -e $app ]]; then
  echo "AURA isn't in $apps"
elif [[ $(plutil -extract CFBundleIdentifier raw "$app/Contents/Info.plist" 2>/dev/null) == "$id" ]]; then
  to_trash "$app"
else
  echo "Left alone, because it's a different app: $app"
fi

database=$(grep '^database:' "$settings/config.yaml" 2>/dev/null) || true
to_trash "$settings"
to_trash "$HOME/Library/WebKit/$id"
to_trash "$HOME/Library/Caches/$id"
to_trash "$HOME/Library/Preferences/$id.plist"

rm -rf "${built[@]}"
echo "Deleted what was built in $PWD"

echo
echo "Done."
if [[ -n $database ]]; then
  echo "Your database is still here: ${database#database: }"
fi
