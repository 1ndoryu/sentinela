# Intercepto del guard de sentinela en la shell del portatil (bash interactivo).
#
# Instalacion (una vez, a mano): anade al final de ~/.bashrc
#   source "/ruta/al/area/sentinela/scripts/guardia.bash"
# y abre una shell nueva. Desinstalar: quita esa linea.
#
# Como funciona: define funciones cargo/npm/npx que preguntan a
# `sentinela guardia comprobar -- <orden>` antes de lanzar el binario real.
# En modo bloqueo la orden no se lanza (75) y se imprime el comando exacto de sentinela.
# En modo aviso se lanza, con aviso por stderr. Con SENTINELA_PASAR=1 pasa siempre.
# Sin sentinela en el PATH no hay guard que preguntar: las funciones no se definen.

if command -v sentinela >/dev/null 2>&1 || command -v sentinela.exe >/dev/null 2>&1; then
  _sentinela_bin() {
    if command -v sentinela.exe >/dev/null 2>&1; then printf '%s' sentinela.exe;
    else printf '%s' sentinela; fi
  }
  _sentinela_pasa() {
    "$(_sentinela_bin)" guardia comprobar -- "$@" >/dev/null 2>&1
  }
  for _snt_nombre in cargo npm npx; do
    _snt_real=$(command -v "$_snt_nombre" 2>/dev/null || true)
    [ -n "$_snt_real" ] || continue
    eval "_sentinela_real_$_snt_nombre() { \"$_snt_real\" \"\$@\"; }"
    eval "$_snt_nombre() {
      if _sentinela_pasa \"$_snt_nombre\" \"\$@\"; then
        \"_sentinela_real_$_snt_nombre\" \"\$@\"
      else
        \"$(_sentinela_bin)\" guardia comprobar -- \"$_snt_nombre\" \"\$@\"
        return 75
      fi
    }"
  done
  unset _snt_nombre _snt_real
fi
