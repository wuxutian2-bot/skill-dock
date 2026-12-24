#!/usr/bin/env bash
set -eu
skill-island &
pid=$!
trap 'kill "$pid" 2>/dev/null || true' EXIT
window=$(timeout 30 xdotool search --sync --onlyvisible --pid "$pid" --name 'Skill' | head -1)
test -n "$window"
sleep 3
kill -0 "$pid"
xdotool getwindowgeometry "$window" | tee /dev/stderr | grep '276x44'
xdotool key alt+s
sleep 2
xdotool getwindowgeometry "$window" | tee /dev/stderr | grep '920x590'
xdotool key alt+s
sleep 2
xdotool getwindowgeometry "$window" | tee /dev/stderr | grep '276x44'
