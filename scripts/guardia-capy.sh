#!/usr/bin/env bash
# Instala, verifica o desinstala la guardia de sentinela en shells de login (Capy usa bash -lc).
# Uso: scripts/guardia-capy.sh instalar|verificar|desinstalar
set -u

REPO=$(cd "$(dirname "$0")/.." && pwd)
PERFIL="${HOME}/.bash_profile"
BIN_GIT="${HOME}/bin/git"
MARCA_INI="# >>> sentinela guardia capy >>>"
MARCA_FIN="# <<< sentinela guardia capy <<<"
MARCA_GIT="sentinela-guardia-git"

quitar_bloque() {
  [ -f "$PERFIL" ] || return 0
  awk -v ini="$MARCA_INI" -v fin="$MARCA_FIN" '
    $0 == ini { dentro = 1; next }
    $0 == fin { dentro = 0; next }
    !dentro { print }
  ' "$PERFIL" > "${PERFIL}.tmp" && mv "${PERFIL}.tmp" "$PERFIL"
}

instalar() {
  mkdir -p "${HOME}/bin"
  if [ -f "$PERFIL" ] && [ ! -f "${PERFIL}.bak-guardia-capy" ]; then
    cp -p "$PERFIL" "${PERFIL}.bak-guardia-capy"
  fi
  quitar_bloque
  {
    echo "$MARCA_INI"
    echo "[ -f \"${REPO}/scripts/guardia.bash\" ] && source \"${REPO}/scripts/guardia.bash\""
    echo "$MARCA_FIN"
  } >> "$PERFIL"
  if [ -e "$BIN_GIT" ] && ! grep -q "$MARCA_GIT" "$BIN_GIT" 2>/dev/null; then
    echo "aviso: ${BIN_GIT} existe y no es de sentinela; no se sobrescribe" >&2
  else
    cp "${REPO}/scripts/guardia-git.sh" "$BIN_GIT" && chmod +x "$BIN_GIT"
  fi
  echo "guardia-capy: instalada en ${PERFIL} y ${BIN_GIT}"
  echo "siguiente: scripts/guardia-capy.sh verificar"
}

desinstalar() {
  quitar_bloque
  if [ -f "$BIN_GIT" ] && grep -q "$MARCA_GIT" "$BIN_GIT" 2>/dev/null; then
    rm -f "$BIN_GIT"
  fi
  echo "guardia-capy: desinstalada (backup en ${PERFIL}.bak-guardia-capy si existía)"
}

verificar() {
  local fallos=0
  if ! grep -q "$MARCA_INI" "$PERFIL" 2>/dev/null; then
    echo "FALLO: ${PERFIL} no tiene el bloque de guardia-capy"
    fallos=$((fallos + 1))
  fi
  if [ ! -x "$BIN_GIT" ] || ! grep -q "$MARCA_GIT" "$BIN_GIT" 2>/dev/null; then
    echo "FALLO: ${BIN_GIT} no es el wrapper de sentinela"
    fallos=$((fallos + 1))
  fi
  local tmp
  if [ -d "C:/tmp" ]; then
    tmp="C:/tmp/guardia-capy-$$"
    mkdir -p "$tmp/repo"
  else
    tmp=$(mktemp -d)
    mkdir -p "$tmp/repo"
  fi
  trap 'rm -rf "$tmp"' RETURN
  git init -q "$tmp/repo"
  git -C "$tmp/repo" config user.email t@t
  git -C "$tmp/repo" config user.name t
  echo base > "$tmp/repo/a.txt"
  git -C "$tmp/repo" add a.txt
  git -C "$tmp/repo" commit -qm base

  probar() {
    local esperado="$1" desc="$2" cmd="$3"
    ( cd "$tmp/repo" && bash -lc "$cmd" ) >/dev/null 2>&1
    local rc=$?
    if [ "$rc" -eq "$esperado" ]; then
      echo "OK (${rc}): ${desc}"
    else
      echo "FALLO (${rc}, esperado ${esperado}): ${desc}"
      fallos=$((fallos + 1))
    fi
  }

  probar 75 "ssh directo" "ssh no_existe.invalid echo hola"
  if command -v cargo >/dev/null 2>&1; then probar 75 "cargo build" "cargo build"; fi
  if command -v cargo >/dev/null 2>&1; then probar 75 "SENTINELA_PASAR=1 no salta disco" "SENTINELA_PASAR=1 cargo build"; fi
  if command -v npm >/dev/null 2>&1; then probar 75 "npm test" "npm test"; fi
  if command -v python >/dev/null 2>&1; then
    echo 'print(1)' > "$tmp/repo/script.py"
    probar 0 "python script.py (ligero)" "python script.py"
    probar 75 "python -c" "python -c 'print(1)'"
  fi
  if command -v pip >/dev/null 2>&1; then probar 75 "pip install" "pip install no_existe"; fi
  if command -v taskkill >/dev/null 2>&1; then probar 75 "taskkill" "taskkill /F /IM no_existe_guardia_capy.exe"; fi
  if command -v pkill >/dev/null 2>&1; then probar 75 "pkill" "pkill -f no_existe_guardia_capy"; fi
  probar 75 "git reset --hard (función)" "git reset --hard"
  probar 75 "git reset --hard (wrapper PATH)" "command git reset --hard"
  probar 75 "git push --force" "git push --force"
  probar 75 "git clean -f" "git clean -f"
  probar 75 "git switch -f" "git switch -f master"
  echo x > "$tmp/repo/untracked.txt"
  ( cd "$tmp/repo" && bash -lc "git clean -f" ) >/dev/null 2>&1
  if [ -f "$tmp/repo/untracked.txt" ]; then
    echo "OK: git clean -f no borró el archivo sin seguimiento"
  else
    echo "FALLO: git clean -f borró el archivo sin seguimiento"
    fallos=$((fallos + 1))
  fi
  probar 0 "echo inocuo" "echo hola"
  probar 0 "git status" "git status --short"
  probar 0 "git add de un archivo" "git add a.txt"
  if command -v node >/dev/null 2>&1; then probar 0 "node -e" "node -e 'console.log(1)'"; fi
  probar 0 "SENTINELA_PASAR=1" "SENTINELA_PASAR=1 git reset --hard"

  if [ "$fallos" -ne 0 ]; then
    echo "guardia-capy: ${fallos} fallo(s)"
    return 1
  fi
  echo "guardia-capy: verificación OK"
}

case "${1:-}" in
  instalar) instalar ;;
  verificar) verificar ;;
  desinstalar) desinstalar ;;
  *) echo "uso: $0 instalar|verificar|desinstalar" >&2; exit 2 ;;
esac
