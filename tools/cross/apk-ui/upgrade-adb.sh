#!/usr/bin/env bash
set -euo pipefail

apk=${1:?Path to the signed upgrade APK}
package=com.velnoxy.velnosubui
fixture="/sdcard/Android/data/$package/files/.velnosub-ci-upgrade"
marker="velnosub-upgrade-${GITHUB_RUN_ID:-local}"
installer_state() {
    adb shell dumpsys package "$package" | tr -d '\r' | awk '/firstInstallTime=/ && !found {print; found = 1}'
}

before=$(installer_state)
test -n "$before"
adb shell "run-as $package sh -c 'mkdir -p "${fixture%/*}" && echo "$marker" > "$fixture"'"
trap 'adb shell rm -f "$fixture" >/dev/null 2>&1 || true' EXIT

# smoke-adb installs with -r and waits for the new APK to reach the editor.
bash "$(dirname "$0")/smoke-adb.sh" "$apk"
test "$(installer_state)" = "$before"
test "$(adb shell cat "$fixture" | tr -d '\r')" = "$marker"
adb shell dumpsys package "$package" | awk '/versionCode=[0-9]+/ && !found {print; found = 1}'
echo "Release-mode update preserved installation and app-specific file."
