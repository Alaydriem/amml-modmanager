# The body of the ingame mise task: packages modmanager and its probe mod (@amml/managerprobe), then runs them in game
# through amml's mod-neutral runner (`mise run ingame-run`, see docs/ingame.md in amml). The steps of the run are in
# scripts/ingame-steps.sh.
set -e
amml="${usage_amml:-${AMML_DIR:-../amml}}"
[ -f "$amml/scripts/ingame-run.sh" ] || { echo "no amml checkout at '$amml' (--amml, else AMML_DIR, else ../amml)"; exit 1; }
amml="$(cd "$amml" && pwd -P)"

mise run package
mise run package-probe
args=(--instance "${usage_instance:?--instance is required}"
  --mod "$PWD/dist/@amml/modmanager" --mod "$PWD/dist/@amml/managerprobe"
  --steps "$PWD/scripts/ingame-steps.sh" --name modmanager)
[ -z "${usage_world:-}" ] || args+=(--world "$usage_world")
mise --cd "$amml" run ingame-run -- "${args[@]}"
