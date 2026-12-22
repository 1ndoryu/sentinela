# Roadmap — sentinela

Gate y mando del taller en un solo binario Rust (`beta 0.1.0`). Hace el corte L→R: `sentinela` es
el gate oficial desde el 2026-12-14; Sentinel, VarSense y `workspace-manager` son legacy sin uso
(§7 del área).

## Contexto

Flujo vigente (2026-12-22): `sentinela cargo` enruta solo el trabajo: `R:` local en RAM (`0,7 s`)
→ 66 caliente (`2–11 s`) → Colab Pro `colab-1` (`8 vCPU` / `50 GiB`, prioridad `0`, por delante de
`freestyle-1` e `instabox-1`) → cola 66 con `exit 76`; `--release`, `--ignored` (con
`--profile release-rapido`), targets fríos y `xwin` local van a `colab-1`. `sentinela run --colab`,
`sentinela colab up|status|stop`, `sentinela ruta [--vivo]`, `sentinela cola` y
`sentinela uso --motores` dan mando y telemetría. Sellos oficiales (`check`, `test`, `close`),
suites completas, BD PostgreSQL y `cm-heavy` siguen solo en la 66; la 89 está fuera de servicio.
Deploys Rust: `coolify-manager deploy-service --image` (Sengi + GHCR, pull `5 s` en la 66).

Planes archivados Pistas 1–5 (`SG-22`, `SG-23`, `SG-24`, `CM-BUILD-EFIMERO`); evidencia en
`Agente/completados/tareas-2026-12-21.md` y `Agente/completados/tareas-2026-12-22.md`. Estado del
gate (2026-12-22): `sentinela check` `0` hallazgos; binarios nuevos instalados en 66 (`self-install`)
y portátil (`build-exe.yml` run `51040811546`, sha256 `3c819418f4cf5fb8e0803616fc5e63b85af895c813f98208cac639295ff3f3c8`);
guard en `bloqueo`, hooks globales y `PreToolUse` activos. En OpenCode V2 el plugin local
`sentinela.guardia` (`~/.config/opencode/plugins/sentinela-guardia.js`, hooks `execute.before` y
`shell.create.before` → `sentinela guardia hook-claude`) bloquea `shell` directo, `tools.shell`
dentro de `execute` y el shell directo de la API/UI (`POST /api/session/{id}/shell`); se versiona
en `scripts/guardia-opencode.js` y se instala con `sentinela guardia instalar-opencode`.
Tareas de guard, cuota, `sentinela run`, RAM y skill cerradas; `doctor` añade `ram_disco` (avisó `FALLA` al medir 0.94 GB < umbral
de 1.0 GB; al cierre `OK`, 13 comprobaciones y 0 fallos). Beta: todo error o falso positivo en uso real se corrige aquí en la misma tarea.

## Siguiente bloque

- (ninguno)

## Pendientes

- [ ] `SG-4` — **Corregir los falsos positivos de `privacidad` en rutas y versiones: la regla `ip` marca como IP una versión de varios números con puntos dentro de una ruta, y la de ruta de usuario no distingue un ejemplo de un dato real.** Evidencia (limpiador-pc, `19AA-6`, 2026-12-15): `data/decisiones.json` tenía una decisión por ruta `…\powershell\modules\sqlserver\<versión>\coreclr` (cuatro números con puntos) y `privacidad` la reportaba como `[ip]`; hubo que sustituirla por una decisión por nombre. Además `ruta-usuario-windows` bloquea datos versionados con la carpeta personal real del portátil (`C:\Users\<usuario>\…`), lo que obligó a inventar una marca propia (`%USERPROFILE%` en `src/reglas/perfil.rs` de limpiador-pc) para guardar rutas del perfil. Hecho cuando: (1) `ip` no marca un número con puntos que va pegado a un separador de ruta o a un prefijo de versión (`\`, `/`, `v`, `@`), con prueba de versión de ruta y de IP real que sigue marcándose; (2) el mensaje de `ruta-usuario-windows` nombra la alternativa (`%USERPROFILE%` o `privacidad:ignorar` en la línea) o existe una regla que admite la marca, documentada en el manual de `privacidad`; `sentinela check --all` en `sentinela` sigue en 0 y binario instalado en la 66 y el portátil.

- [ ] `SG-25` — **Acelerar y medir `sentinela self-install` (`remoto.rs` y `build-exe.yml`):** `build-exe.yml` en Sengi Basic 8 ya compila `sentinela.exe` (Windows) en `44–64 s` y `colab-1` está medido, pero el binario Linux lo sigue compilando `remoto.rs` con `cargo build --release` (`lto = "thin"`) y `3` jobs dentro de `cm-heavy` de la `66`, en silencio total (`>/tmp/sentinela-self.log`, `~3–5 min` sin quedar en `motores.log`). Hecho cuando: (1) compile el binario Linux x86_64 fuera de la `66` (job paralelo en Sengi Basic 8 de `build-exe.yml` o en `colab-1` 8 vCPU con instalación atómica + `.prev`, manteniendo la `66` solo como respaldo); (2) imprima progreso/resumen (`[sentinela -> motor | self-install]`) y registre duración/motor en `motores.log`. · prioridad: media · urgencia: normal

- [ ] `SG-26` — **Que una lectura pura por `sentinela run -- bash -c "..."` no pague `cm-heavy`, `mutagen flush` ni registro pesado (`mando.rs`).** Hoy `es_ligero` (mando.rs:197) solo exime por primer token (`tail/head/cat/ls/stat/ps/pgrep/wc/du/df` directos; ni `grep`/`rg`/`test`/`md5sum`), asi que `bash -c "grep | tail -12"`, `test -f ... && echo ...` o `date; tmux ls; ps ...` entran pesados: `cm-heavy` (mando.rs:268), `mutagen flush` incondicional incluso en ligeros (mando.rs:255) y asiento en `motores.log` como motor `66` (mando.rs:272). Evidencia (replica-sonido, 2026-12-22): decenas de `run bash -c test -f /var/tmp/replica-v2/v22-all-done && echo` de 1-2 s en `motores.log`, cada una con SSH+flush+candado para un `test -f`. Hecho cuando: (1) `es_ligero` analice `bash -c/-lc` por segmentos (`;`, `&&`, `||`, `|`): ligero solo si todo segmento empieza por binario de lectura (`echo`, `grep`, `rg`, `tail`, `head`, `cat`, `ls`, `stat`, `ps`, `pgrep`, `wc`, `du`, `df`, `test`, `md5sum`, `jq`) y no hay redireccion de salida, `tee`, `sed -i`, `while`, `sleep`, `nohup`, `setsid`, sustitucion `$(...)` ni backticks; (2) en el portatil lo ligero se salte tambien el `mutagen flush` (una lectura en `/var/tmp` no depende del arbol sincronizado), ademas de `cm-heavy` y el registro en `motores.log`; (3) pruebas: `bash -c` con `grep | tail -12` ligero, con `while/sleep` no, con `>` no, `grep` directo ligero; (4) binario instalado en la 66 y el portatil y una lectura tipo replica ya no aparece en `motores.log` ni toma la cola. · prioridad: media · urgencia: normal

- [ ] `SG-32` — **Bloquear `sleep` suelto, `tmux new-session` y scripts en base64 dentro de `sentinela run` (`mando.rs`, `guardia/hook.rs`).** Evidencia (auditoría 2026-12-22): 65 `sentinela run -- bash -c "sleep N; tail …"` ocuparon `cm-heavy` 9.497 s y 30 `tmux new-session -d` (con `cargo` entre comillas o en base64) corrieron builds, tests y corridas en la 66 fuera de `sentinela cargo`. Hecho cuando `guardia::bloqueo_en_run` devuelva `75` para `sleep`/`Start-Sleep`, `tmux new-session`/`new` y `base64 -d`, permita `tmux ls` y lecturas puras, con pruebas en `guardia/pruebas.rs` y `mando.rs`, y el mensaje indique `sentinela cargo`/`sentinela run --colab`. · prioridad: alta · urgencia: alta

- [ ] `SG-33` — **Limpiar el aviso caducado de `colab-1` y re-verificar el overflow tras SG-28 (`overflow/creditos.rs`, `overflow/estado.rs`).** Hoy `overflow-estado.tsv` queda `colab-1 3 <hasta vencido>` y `sentinela ruta` muestra `[aviso 3f]` para siempre; una pausa vencida no reinicia el contador de fallos. Hecho cuando una pausa vencida muestre `disponible`, la siguiente falla empiece en 1 (pruebas unitarias) y una corrida `release-rapido` o `--release` real entre por `colab-1` sin `cuota-agotada` falso con línea `ok` en `motores.log`. · prioridad: alta · urgencia: normal

## Bloqueos

- La VPS 89 está fuera de servicio desde el 2026-12-14; el taller vive en la principal (66).
  No se reabre sin decisión de la usuaria.
- El respaldo de datos de la 89 no se puede hacer (fuera de servicio).

## Planes activos

- `Agente/planes/plan-auditoria-flujo-2026-12-22.md` — `SG-26`, `SG-32`, `SG-33` — lecturas puras sin candado, barreras de `sentinela run` y aviso caducado de Colab.
