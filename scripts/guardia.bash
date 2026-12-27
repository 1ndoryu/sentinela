# Intercepto del guard de sentinela en bash interactivo y de login (Git Bash / Linux).
# Capy usa `bash -lc`; `scripts/guardia-capy.sh instalar` lo carga desde ~/.bash_profile.
# Silencioso al cargar. Con SENTINELA_PASAR=1 pasa siempre.

if type -P sentinela >/dev/null 2>&1 || type -P sentinela.exe >/dev/null 2>&1; then
  _snt_bin=$(type -P sentinela.exe 2>/dev/null || type -P sentinela 2>/dev/null || true)
  _snt_bin=${_snt_bin//\\//}
  [ -n "$_snt_bin" ] && for _snt_nombre in cargo rustc python python3 py pip pip3 uv poetry conda mamba npm npx pnpm yarn bun deno vitest tsc eslint vite ssh scp sftp colab freestyle docker docker-compose podman pkill taskkill taskkill.exe pytest cmake workspace-manager glory-sentinel varsense Arranque; do
    _snt_real=$(type -P "$_snt_nombre" 2>/dev/null || true)
    [ -n "$_snt_real" ] || continue
    eval "${_snt_nombre}() { if \"${_snt_bin}\" guardia comprobar -- '${_snt_nombre}' \"\$@\"; then \"${_snt_real}\" \"\$@\"; else return 75; fi; }"
  done
  # Si el shell ya trae un git() (Capy exporta el suyo con coautoría), no se pisa:
  # el wrapper ~/bin/git de guardia-capy.sh aplica la guardia por PATH.
  if ! declare -F git >/dev/null 2>&1; then
    _snt_git=$(type -P git 2>/dev/null || true)
    if [ -n "$_snt_git" ]; then
      eval "git() { case \"\${1:-}\" in push|commit|reset|clean|add|restore|checkout|switch|stash|branch|rebase) if \"${_snt_bin}\" guardia comprobar -- git \"\$@\"; then \"${_snt_git}\" \"\$@\"; else return 75; fi ;; *) \"${_snt_git}\" \"\$@\" ;; esac; }"
    fi
  fi
  unset _snt_nombre _snt_real _snt_git _snt_bin
fi
