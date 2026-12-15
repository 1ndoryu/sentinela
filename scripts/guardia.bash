# Intercepto del guard de sentinela en bash interactivo (Git Bash / Linux).
#
# Instalacion (una vez): anade al final de ~/.bashrc
#   source "/ruta/al/area/sentinela/scripts/guardia.bash"
# y abre una shell nueva. Desinstalar: quita esa linea.
# Silencioso al cargar. Con SENTINELA_PASAR=1 pasa siempre.
#
# Para git solo pregunta en push/reset/clean/add: las lecturas (status, diff, log,
# branch, rev-parse, show) y commit van directas al binario real, con 0 ms de sobrecoste.
#
# [por que cada funcion se basta sola] Claude Code guarda en su snapshot solo las funciones
# que tapan un binario del PATH, no las auxiliares (`_sentinela_bin`, `_snt_git`): si las
# funciones dependen de ellas, en una sesion nueva la primera llamada falla. Por eso cada
# wrapper lleva dentro las rutas literales y llama al binario real con `command`.

if command -v sentinela >/dev/null 2>&1 || command -v sentinela.exe >/dev/null 2>&1; then
  _snt_bin=$(command -v sentinela.exe 2>/dev/null || command -v sentinela)
  _snt_bin=${_snt_bin//\\//}
  [ -n "$_snt_bin" ] && for _snt_nombre in cargo rustc npm npx pnpm yarn vitest tsc eslint vite ssh scp sftp workspace-manager glory-sentinel varsense Arranque; do
    _snt_real=$(command -v "$_snt_nombre" 2>/dev/null || true)
    [ -n "$_snt_real" ] || continue
    eval "${_snt_nombre}() { if \"${_snt_bin}\" guardia comprobar -- '${_snt_nombre}' \"\$@\"; then \"${_snt_real}\" \"\$@\"; else return 75; fi; }"
  done
  _snt_git=$(command -v git 2>/dev/null || true)
  if [ -n "$_snt_git" ]; then
    eval "git() { case \"\${1:-}\" in push|reset|clean|add) if \"${_snt_bin}\" guardia comprobar -- git \"\$@\"; then \"${_snt_git}\" \"\$@\"; else return 75; fi ;; *) \"${_snt_git}\" \"\$@\" ;; esac; }"
  fi
  unset _snt_nombre _snt_real _snt_git _snt_bin
fi
