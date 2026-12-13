# The steps of modmanager's in-game run, for amml's runner (docs/ingame.md in amml). The probe mod
# (@amml/managerprobe) drives the manager's services; the run then opens the panel, types, moves the cursor, clicks
# close and resizes the window. The logs are `modmanager` and `managerprobe`. The probe is idle until the run calls
# its MCP tool `probe_start` through the manager's hub, and the run calls `probe_stop` before the game closes.

joined_at=""

# Calls the probe's hub tool $1 for this run's instance and prints the reply. The hub port is `hub.port` of the
# manager's config.hcl when it is set, else 28250
probe_mcp() {
  local config="$instance/mods/amml/@amml/modmanager/config/config.hcl" port=""
  [ -f "$config" ] && port=$(awk '/^[[:space:]]*hub[[:space:]]*\{/ { in_hub = 1 } in_hub && /^[[:space:]]*port[[:space:]]*=/ { gsub(/[^0-9]/, ""); print; exit } /^[[:space:]]*\}/ { in_hub = 0 }' "$config")
  ps_run mcp-call.ps1 -Port "${port:-28250}" -Token "$(hub_token)" -Tool "$1" -ArgsJson "{\"instance\":\"$(basename "$instance")\"}" | tr -d '\r'
}

# The hub's agent token: AMML_HUB_TOKEN, else the bearer of the `amml` server in Claude's ~/.claude.json; empty when
# neither has one (the hub then answers 403)
hub_token() {
  if [ -n "${AMML_HUB_TOKEN:-}" ]; then printf '%s' "$AMML_HUB_TOKEN"; return 0; fi
  local claude_json
  claude_json="$(cygpath -w "$HOME/.claude.json" 2>/dev/null || echo "$HOME/.claude.json")"
  [ -f "$HOME/.claude.json" ] || return 0
  python -I -c 'import json, sys
s = json.load(open(sys.argv[1], encoding="utf-8")).get("mcpServers", {}).get("amml", {})
a = (s.get("headers") or {}).get("Authorization", "")
print(a[7:] if a.startswith("Bearer ") else a, end="")' "$claude_json" 2>/dev/null || true
}

ingame_play() {
  wait_line modmanager "manager enabled" 180 || true
  wait_line modmanager "overlay bound" 180 || true
  wait_line managerprobe "probe linked" 180 || true
  local try
  # F8 for the probe's key bind, posted again while no `probe keybind fired` came
  if alive; then
    for try in 1 2 3; do
      post_key 119
      wait_line managerprobe "probe keybind fired" 5 && break
    done
    echo "probe_start: $(probe_mcp probe_start)"
    wait_line managerprobe "probe started" 30 || true
  fi
  # the probe's key hold starts at the world join; its line is the sign of play
  if wait_line managerprobe "probe key hold done" 120; then joined_at=$(date +%s); fi
  [ -n "$joined_at" ] || return 0
  probe_steps
  focus_steps
  panel_steps
  window_steps
  stop_probe
}

# Stops the probe over MCP, so it lets go of W and every lease before the game closes
stop_probe() {
  alive || return 0
  echo "--- probe stop"
  echo "probe_stop: $(probe_mcp probe_stop)"
  wait_line managerprobe "probe stopped" 15 || true
}

# Up to 480 s after the world join for `probe ok`; once the mouse step is done (the FULL lease starts), mouse moves
# for the look block check
probe_steps() {
  alive || return 0
  echo "--- probe"
  local moved=""
  while alive; do
    [ "$(count_lines managerprobe "probe ok")" -gt 0 ] && break
    if [ $(( $(date +%s) - joined_at )) -ge 480 ]; then echo "no 'probe ok' within 480 s of the world join"; break; fi
    if [ -z "$moved" ] && [ "$(count_lines managerprobe "probe click seen|probe mouse waived")" -gt 0 ]; then
      post_mouse_move
      moved="yes"
    fi
    sleep 2
  done
}

# The focus loss releases the W the probe holds after `probe ok`; the probe holds it again after the release. The
# runner sets pause_menu_on_focus_lost:0, so the game stays in play for the panel steps
focus_steps() {
  alive || return 0
  echo "--- focus loss"
  sleep 2
  post_focus loss
  wait_line managerprobe "probe injected released reason=FocusLost" 15 || true
  sleep 2
}

# Open with Ctrl+Shift+F10, screenshot, three characters, the cursor and mouse lines, then a click on the close button
panel_steps() {
  alive || return 0
  echo "--- panel steps"
  local close_rect shot_out client fractions ch
  post_chord "17,16,121"
  wait_line modmanager "panel opened by=keys" 15 || return 0
  wait_line modmanager "panel layout" 10 || true
  close_rect=$(run_lines modmanager | sed -n 's/.*panel layout close=\([-0-9.]*\),\([-0-9.]*\),\([-0-9.]*\),\([-0-9.]*\) .*/\1 \2 \3 \4/p' | head -n 1)
  sleep 1
  shot_out=$(ps_run capture-game-window.ps1 -ProcessId "$game_pid" -Out "$(cygpath -w "$out_dir/panel")" -ShotOnly | tr -d '\r') || echo "capturing the panel failed"
  echo "$shot_out"
  client=$(printf '%s\n' "$shot_out" | sed -n 's/^screenshot: .*\b\([0-9][0-9]*\)x\([0-9][0-9]*\) .*/\1 \2/p' | head -n 1)
  for ch in a b c; do post_char "$ch"; done
  wait_line modmanager "panel char received" 10 2 || true
  # posted mouse messages cause no WM_SETCURSOR, so the cursor message is posted too
  post_mouse_move
  ps_run post-set-cursor.ps1 -ProcessId "$game_pid" || echo "posting WM_SETCURSOR failed"
  wait_line modmanager "cursor shape" 10 || true
  wait_line modmanager "mouse captured value=false" 10 || true
  case "$client" in 0\ * | *\ 0) client="" ;; esac
  if [ -n "$close_rect" ] && [ -n "$client" ]; then
    fractions=$(echo "$close_rect $client" | awk '{ printf "%.5f %.5f", ($1 + $3 / 2) / $5, ($2 + $4 / 2) / $6 }') || true
    set -- $fractions
    post_click "$1" "$2"
  else
    echo "no close button rect (layout '$close_rect') or client size ('$client'); cannot click close"
  fi
  wait_line modmanager "panel action action=Close" 10 || true
  wait_line modmanager "mouse captured value=true" 10 || true
}

# Two resizes, a minimise and a restore, then the original size
window_steps() {
  alive || return 0
  echo "--- window steps"
  local n resize_out outer
  n=$(count_lines modmanager "resized ok=true")
  resize_out=$(ps_run resize-game-window.ps1 -ProcessId "$game_pid" -Width 1280 -Height 760) || echo "resizing failed"
  echo "$resize_out"
  outer=$(printf '%s\n' "$resize_out" | sed -n 's/.*client before=[^ ]* outer=\([0-9]*\)x\([0-9]*\) after=.*/\1 \2/p' | head -n 1)
  wait_line modmanager "resized ok=true" 15 "$n" || true
  n=$(count_lines modmanager "resized ok=true")
  ps_run resize-game-window.ps1 -ProcessId "$game_pid" -Width 1600 -Height 940 || echo "resizing failed"
  wait_line modmanager "resized ok=true" 15 "$n" || true
  ps_run resize-game-window.ps1 -ProcessId "$game_pid" -Minimise || echo "minimising failed"
  sleep 3
  ps_run resize-game-window.ps1 -ProcessId "$game_pid" -Restore || echo "restoring failed"
  sleep 3
  if [ -n "$outer" ]; then
    n=$(count_lines modmanager "resized ok=true")
    set -- $outer
    ps_run resize-game-window.ps1 -ProcessId "$game_pid" -Width "$1" -Height "$2" || echo "resizing back failed"
    wait_line modmanager "resized ok=true" 15 "$n" || true
  fi
}

ingame_check() {
  local line area square cx cy layers path rgb magenta magenta_game_only="" magenta_with_overlays=""
  for line in "probe linked" "probe started" "probe layer drawn" "probe keybind fired" "probe settings changed" "probe hud lease granted" \
    "probe key hold done" "probe move seen" "probe turn seen"; do
    check managerprobe "$line" "$line"
  done
  if [ "$(count_lines managerprobe "probe mouse waived")" -gt 0 ]; then
    ok "probe mouse waived (counts for wheel and click)"
  else
    check managerprobe "probe wheel seen" "probe wheel seen"
    check managerprobe "probe click seen" "probe click seen"
  fi
  check managerprobe 'probe full lease gamepad_skipped=' "probe full lease"
  check managerprobe "probe full lease released" "probe full lease released"
  check managerprobe 'probe screenshot written layers=GameOnly' "probe screenshot written layers=GameOnly"
  check managerprobe 'probe screenshot written layers=WithOverlays' "probe screenshot written layers=WithOverlays"
  check managerprobe "probe ok" "probe ok"
  check managerprobe 'probe injected released reason=FocusLost' "probe injected released reason=FocusLost"
  check modmanager 'panel opened by=keys' "panel opened by=keys"
  check modmanager "panel layout" "panel layout"
  check modmanager "panel char received" "panel char received (three characters)" 3
  check modmanager "cursor shape" "cursor shape"
  check modmanager 'mouse captured value=false' "mouse captured value=false"
  check modmanager 'panel action action=Close' "panel action action=Close"
  check modmanager 'mouse captured value=true' "mouse captured value=true"
  check modmanager 'resized ok=true' "two resized ok=true" 2
  check managerprobe "probe stopped" "probe stopped"
  check managerprobe "probe provider gone" "probe provider gone"
  check managerprobe 'probe call after gone result=Gone' "probe call after gone result=Gone"
  # the adapter areas the two mods use
  for area in client.read client.top_screen client.hud client.mouse input.key_inject input.mouse_inject input.turn input.move; do
    check loader "area adapter \{\"area\":\"$area\"" "area adapter $area"
  done
  if [ "$(count_lines loader "key feed thread|key injection not available")" -gt 0 ]; then
    ok "$(run_lines loader | grep -m 1 -o -E "key feed thread[^{]*|key injection not available.*")"
  else
    fail "key feed thread" "no key feed thread or key injection not available line"
  fi
  info "key hold" "$(run_lines managerprobe | grep -m 1 -o -E "probe key hold done [^{]*" || echo none)"
  info "world leave and rejoin (checked by hand)" "$(count_lines managerprobe "probe world left") world left, $(count_lines managerprobe "probe world joined again") joined again"

  # the probe square's centre must be magenta in the WithOverlays screenshot and not in the GameOnly one
  square=$(run_lines managerprobe | sed -n 's/.*probe layer drawn .*square=\([0-9]*\),\([0-9]*\),\([0-9]*\).*/\1 \2 \3/p' | head -n 1)
  if [ -n "$square" ]; then
    set -- $square
    cx=$(( $1 + $3 / 2 ))
    cy=$(( $2 + $3 / 2 ))
    for layers in GameOnly WithOverlays; do
      path=$(run_lines managerprobe | sed -n "s/.*probe screenshot written layers=$layers ok=[a-z]* path=\(.*\) {\"module.*/\1/p" | head -n 1)
      if [ -z "$path" ] || [ ! -f "$(cygpath -u "$path")" ]; then echo "screenshot pixel layers=$layers: no file"; continue; fi
      rgb=$(ps_run png-pixel.ps1 -Path "$path" -X "$cx" -Y "$cy" | tr -d '\r')
      magenta="false"
      case "$rgb" in 25[0-5]\ [0-5]\ 25[0-5]) magenta="true" ;; esac
      echo "screenshot pixel layers=$layers x=$cx y=$cy rgb=$rgb magenta=$magenta file=$path"
      [ "$layers" = "GameOnly" ] && magenta_game_only="$magenta"
      [ "$layers" = "WithOverlays" ] && magenta_with_overlays="$magenta"
    done
  fi
  if [ "$magenta_with_overlays" = "true" ] && [ "$magenta_game_only" = "false" ]; then
    ok "screenshot check (WithOverlays magenta, GameOnly not)"
  else
    fail "screenshot check" "WithOverlays magenta=${magenta_with_overlays:-none}, GameOnly magenta=${magenta_game_only:-none}"
  fi
  info "panel screenshot" "$out_dir/panel.png"
}
