# Intercepto del guard de sentinela en bash interactivo (Git Bash / Linux).
# Silencioso al cargar. Con SENTINELA_PASAR=1 pasa siempre.

if command -v sentinela >/dev/null 2>&1 || command -v sentinela.exe >/dev/null 2>&1; then
  _snt_bin=$(command -v sentinela.exe 2>/dev/null || command -v sentinela)
  _snt_bin=${_snt_bin//\\//}
  [ -n "$_snt_bin" ] && for _snt_nombre in cargo rustc npm npx pnpm yarn bun deno vitest tsc eslint vite ssh scp sftp colab freestyle docker docker-compose podman pkill pytest cmake workspace-manager glory-sentinel varsense Arranque; do
    _snt_real=$(command -v "$_snt_nombre" 2>/dev/null || true)
    [ -n "$_snt_real" ] || continue
    eval "${_snt_nombre}() { if \"${_snt_bin}\" guardia comprobar -- '${_snt_nombre}' \"\$@\"; then \"${_snt_real}\" \"\$@\"; else return 75; fi; }"
  done
  _snt_git=$(command -v git 2>/dev/null || true)
  if [ -n "$_snt_git" ]; then
    eval "git() { case \"\${1:-}\" in push|commit|reset|clean|add|restore|checkout|stash|branch|rebase) if \"${_snt_bin}\" guardia comprobar -- git \"\$@\"; then \"${_snt_git}\" \"\$@\"; else return 75; fi ;; *) \"${_snt_git}\" \"\$@\" ;; esac; }"
  fi
  unset _snt_nombre _snt_real _snt_git _snt_bin
fi
