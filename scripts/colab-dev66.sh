set -e; set -o pipefail; %%ENV_COLAB%%; \
         command -v colab >/dev/null 2>&1 || { echo 'falta colab CLI en dev66'; exit 125; }; \
         test -f "$HOME/.local/share/python_keyring/keyring_pass.cfg" || { echo 'colab sin OAuth en dev66'; exit 125; }; \
         BASE="$HOME/.local/share/sentinela"; mkdir -p "$BASE/colab-trabajos"; \
         MARCA="$BASE/colab-trabajos/job_$$"; date +%s > "$MARCA"; \
         TAR="/tmp/sentinela-colab-%%id_s%%_$$.tar.gz"; SCR="/tmp/sentinela-colab-%%id_s%%_$$.sh"; \
         LOG="/tmp/sentinela-colab-%%id_s%%_$$.log"; LOG_ERR="$LOG.err"; LOG_DL="$LOG.dl"; LOG_RC="$LOG.rc"; \
         trap 'rm -f "$MARCA" "$TAR" "$SCR" "$LOG" "$LOG_ERR" "$LOG_DL" "$LOG_RC"; date +%s > "$BASE/colab-actividad-%%ses_lock%%.ts"; date +%s > "$BASE/colab-actividad.ts"' EXIT; \
         crear_tar() { tar -c --sort=name%%excl%% -C %%DIR_REMOTO%% %%tops_txt%% | gzip -n > "$TAR"; }; \
         if ! crear_tar; then echo 'tar: reintento tras fallo de empaquetado' >&2; sleep 1; crear_tar; fi; \
         BYTES=$(wc -c < "$TAR" | tr -d ' '); echo "__SENTINELA_COLAB_BYTES__=$BYTES"; \
         SHA=$(sha256sum "$TAR" | cut -d' ' -f1); echo "__SENTINELA_COLAB_SHA__=$SHA"; \
         B0=$(date +%s); \
         ACTF="$BASE/colab-actividad-%%ses_lock%%.ts"; ACT=$(cat "$ACTF" 2>/dev/null || cat "$BASE/colab-actividad.ts" 2>/dev/null || echo 0); date +%s > "$ACTF"; date +%s > "$BASE/colab-actividad.ts"; \
         crear() { ( if command -v flock >/dev/null 2>&1; then flock 9; fi; \
           (! colab status -s %%ses%% 2>&1 | grep -qiE 'not found|error' || colab new -s %%ses%% %%crear_flags%%) ) 9>"$BASE/colab-crear-%%ses_lock%%.lock"; }; \
         if [ $(($(date +%s) - ACT)) -ge 300 ]; then rm -f "$BASE/colab-src-%%ses_lock%%.sha" "$BASE/colab-ref-%%ses_lock%%.sha"; fi; \
         echo "__SENTINELA_COLAB_BOOT__=$(($(date +%s)-B0))"; \
         SUBE=1; U0=$(date +%s); if [ -f "$BASE/colab-src-%%ses_lock%%.sha" ] && [ "$(cat "$BASE/colab-src-%%ses_lock%%.sha")" = "$SHA" ] && [ "$BYTES" -ge 5242880 ]; then printf "!bash -lc 'test -f /content/src.tar.gz && test -f /content/.sentinela-src-%s.ok && echo SENTINELA_SRC_OK'
" "$SHA" | timeout -k 5 120 colab exec -s %%ses%% --timeout 0 2>/dev/null | grep -q SENTINELA_SRC_OK && SUBE=0; fi; if [ "$BYTES" -lt 5242880 ]; then SUBE=1; fi; \
         if [ "$SUBE" = 1 ]; then if ! colab upload -s %%ses%% "$TAR" /content/src.tar.gz >/dev/null 2>&1; then \
           crear && colab upload -s %%ses%% "$TAR" /content/src.tar.gz >/dev/null 2>&1; \
         fi; fi; BYTES_SUBIDOS=0; if [ "$SUBE" = 1 ]; then BYTES_SUBIDOS=$BYTES; fi; echo "__SENTINELA_COLAB_BYTES_SUBIDOS__=$BYTES_SUBIDOS"; echo "__SENTINELA_COLAB_UPLOAD_S__=$(( $(date +%s) - U0 ))"; echo "$SHA" > "$BASE/colab-src-%%ses_lock%%.sha"; \
         %%capa_ref%%\
         %%capa_dist%%\
         rm -f "$TAR"; \
         printf '%s' %%b64%% | base64 -d > "$SCR"; crear; \
         correr_celda() { cat "$SCR" | PYTHONUNBUFFERED=1 stdbuf -oL -eL timeout -k 10 %%timeout_s%% colab exec -s %%ses%% --timeout 0; }; \
         STALL_S=${SENTINELA_COLAB_STALL_S:-240}; : > "$LOG"; : > "$LOG_ERR"; correr_celda > "$LOG" 2> "$LOG_ERR" & PID_CELDA=$!; ULT=$(date +%s); TAM=0; INI=$ULT; EMIT=0; \
         while kill -0 $PID_CELDA 2>/dev/null; do sleep 2; TAM_N=$(wc -c < "$LOG" 2>/dev/null || echo 0); TAM_E=$(wc -c < "$LOG_ERR" 2>/dev/null || echo 0); TAM_T=$((TAM_N + TAM_E)); if [ "$TAM_T" != "$TAM" ]; then TAM=$TAM_T; ULT=$(date +%s); fi; if [ "$TAM_N" -gt "$EMIT" ]; then tail -c +$((EMIT+1)) "$LOG" 2>/dev/null | head -c $((TAM_N - EMIT)) || true; EMIT=$TAM_N; fi; SIN=$(( $(date +%s) - ULT )); if [ $SIN -ge $STALL_S ]; then echo "__SENTINELA_COLAB_STALL__=1 sin salida en ${SIN}s" >> "$LOG_ERR"; kill $PID_CELDA 2>/dev/null; sleep 2; kill -9 $PID_CELDA 2>/dev/null; break; fi; if [ $((SIN % 60)) -lt 4 ]; then echo "[colab] celda en curso en %%ses%%: ${SIN}s sin salida nueva" >&2; fi; done; \
         RC_CELDA=0; wait $PID_CELDA 2>/dev/null || RC_CELDA=$?; FINT=$(wc -c < "$LOG" 2>/dev/null || echo 0); if [ "$FINT" -gt "$EMIT" ]; then tail -c +$((EMIT+1)) "$LOG" 2>/dev/null | head -c $((FINT - EMIT)) || true; EMIT=$FINT; fi; \
         if grep -q '__SENTINELA_COLAB_STALL__=1' "$LOG_ERR"; then echo 'colab: celda muda cortada por stall (SG-53); sin reintento a ciegas' >&2; \
         elif [ "$RC_CELDA" = 124 ] || [ "$RC_CELDA" = 137 ]; then echo "colab: tiempo agotado tras %%timeout_s%%s (sin reintento)" >&2; echo "__SENTINELA_COLAB_TIMEOUT__=1"; echo "__SENTINELA_COLAB_RC__=124"; \
         elif ! grep -q '__SENTINELA_COLAB_RC__=' "$LOG_ERR"; then \
           if colab download -s %%ses%% /tmp/sentinela-rc "$LOG_RC" >/dev/null 2>&1; then RC_REM=$(tr -dc '0-9' < "$LOG_RC" 2>/dev/null | head -c 3 || true); if [ -n "$RC_REM" ]; then echo "__SENTINELA_COLAB_RC__=$RC_REM" >> "$LOG_ERR"; fi; fi; \
           if colab download -s %%ses%% /tmp/sentinela-out "$LOG_DL" >/dev/null 2>&1; then \
             FINT=$(wc -c < "$LOG_DL" 2>/dev/null || echo 0); if [ "$FINT" -gt "$EMIT" ]; then tail -c +$((EMIT+1)) "$LOG_DL" 2>/dev/null | head -c $((FINT - EMIT)) || true; EMIT=$FINT; fi; \
           fi; \
           if ! grep -q '__SENTINELA_COLAB_RC__=' "$LOG_ERR"; then \
             if ! colab status -s %%ses%% 2>&1 | grep -qiE 'not found|error'; then \
               echo 'colab: reconectando websocket (reintento 1/1)...' >&2; \
               correr_celda > "$LOG" 2> "$LOG_ERR" || true; \
               FINT=$(wc -c < "$LOG" 2>/dev/null || echo 0); if [ "$FINT" -gt "$EMIT" ]; then tail -c +$((EMIT+1)) "$LOG" 2>/dev/null | head -c $((FINT - EMIT)) || true; EMIT=$FINT; fi; \
               if ! grep -q '__SENTINELA_COLAB_RC__=' "$LOG_ERR"; then echo 'colab: error: sin RC tras reconexión de websocket' >&2; fi; \
             else echo 'colab: error: sesión caída sin RC' >&2; fi; \
           fi; \
         fi; \
         grep -hE '__SENTINELA_COLAB_(GLIBC|SRC_CACHE|REF_EXTRACT|RC|STALL)__=' "$LOG_ERR" "$LOG" 2>/dev/null >&2 || true
