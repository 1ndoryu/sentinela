#!/usr/bin/env bash
# sentinela-guardia-git: guardia para git cuando el shell define su propio git() (SG-186).
# Copia este archivo a ~/bin/git con `scripts/guardia-capy.sh instalar`.
# Solo consulta a la guardia en subcomandos que pueden bloquearse; el resto pasa directo.
shim_dir="${0%/*}"
real=""
IFS=: read -r -a path_parts <<<"$PATH"
for part in "${path_parts[@]}"; do
  if [ -n "$part" ] && [ "$part" != "$shim_dir" ] && [ ! "$part/git" -ef "$0" ] && [ -x "$part/git" ] && [ ! -d "$part/git" ]; then
    real="$part/git"
    break
  fi
done
if [ -z "$real" ]; then
  echo "git: command not found" >&2
  exit 127
fi
args=("$@")
i=0
while [ $i -lt ${#args[@]} ]; do
  case "${args[$i]}" in
    -C|-c|--git-dir|--work-tree|--namespace|--super-prefix|--config-env) i=$((i + 2)) ;;
    -*) i=$((i + 1)) ;;
    *) break ;;
  esac
done
sub="${args[$i]:-}"
case "$sub" in
  push|commit|reset|clean|add|restore|checkout|switch|stash|branch|rebase)
    snt=$(command -v sentinela.exe 2>/dev/null || command -v sentinela 2>/dev/null || true)
    if [ -n "$snt" ]; then
      "$snt" guardia comprobar -- git "$@"
      rc=$?
      if [ "$rc" -ne 0 ]; then exit "$rc"; fi
    fi
    ;;
esac
exec "$real" "$@"
