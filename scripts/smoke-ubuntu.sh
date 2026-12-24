#!/usr/bin/env bash
set -eu
openbox &
wm=$!
sleep 1
skill-island &
pid=$!
trap 'kill "$pid" "$wm" 2>/dev/null || true' EXIT
window=$(timeout 30 xdotool search --sync --onlyvisible --pid "$pid" --name 'Skill' | head -1)
test -n "$window"
sleep 3
kill -0 "$pid"
xdotool getwindowgeometry "$window" | tee /dev/stderr | grep '276x44'
xdotool keydown Alt_L key s keyup Alt_L
sleep 2
xdotool getwindowgeometry "$window" | tee /dev/stderr | grep '920x590'
xdotool keydown Alt_L key s keyup Alt_L
sleep 2
xdotool getwindowgeometry "$window" | tee /dev/stderr | grep '276x44'
