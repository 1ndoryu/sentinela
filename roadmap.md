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
gate (2026-12-22): `sentinela check` `0` hallazgos; `sentinela test` oficial verde (clippy + 389
pruebas, sello `535cd68f7753`); binarios instalados en 66 y portátil; guard en `bloqueo`, hooks globales y `PreToolUse` activos. En OpenCode V2 el guard corre con el plugin local `sentinela.guardia` (`~/.config/opencode/plugins/sentinela-guardia.js`, hook `execute.before` → `sentinela guardia hook-claude`), activo el 2026-12-22; falta empaquetarlo y cubrir el shell directo de la API/UI (`SG-27`). Beta: todo error o falso positivo en uso real se corrige aquí en
la misma tarea.

## Siguiente bloque

- (ninguno)

## Pendientes

- [ ] `SG-4` — **Corregir los falsos positivos de `privacidad` en rutas y versiones: la regla `ip` marca como IP una versión de varios números con puntos dentro de una ruta, y la de ruta de usuario no distingue un ejemplo de un dato real.** Evidencia (limpiador-pc, `19AA-6`, 2026-12-15): `data/decisiones.json` tenía una decisión por ruta `…\powershell\modules\sqlserver\<versión>\coreclr` (cuatro números con puntos) y `privacidad` la reportaba como `[ip]`; hubo que sustituirla por una decisión por nombre. Además `ruta-usuario-windows` bloquea datos versionados con la carpeta personal real del portátil (`C:\Users\<usuario>\…`), lo que obligó a inventar una marca propia (`%USERPROFILE%` en `src/reglas/perfil.rs` de limpiador-pc) para guardar rutas del perfil. Hecho cuando: (1) `ip` no marca un número con puntos que va pegado a un separador de ruta o a un prefijo de versión (`\`, `/`, `v`, `@`), con prueba de versión de ruta y de IP real que sigue marcándose; (2) el mensaje de `ruta-usuario-windows` nombra la alternativa (`%USERPROFILE%` o `privacidad:ignorar` en la línea) o existe una regla que admite la marca, documentada en el manual de `privacidad`; `sentinela check --all` en `sentinela` sigue en 0 y binario instalado en la 66 y el portátil.

- [ ] `SG-25` — **Acelerar y medir `sentinela self-install` (`remoto.rs` y `build-exe.yml`):** `build-exe.yml` en Sengi Basic 8 ya compila `sentinela.exe` (Windows) en `44–64 s` y `colab-1` está medido, pero el binario Linux lo sigue compilando `remoto.rs` con `cargo build --release` (`lto = "thin"`) y `3` jobs dentro de `cm-heavy` de la `66`, en silencio total (`>/tmp/sentinela-self.log`, `~3–5 min` sin quedar en `motores.log`). Hecho cuando: (1) compile el binario Linux x86_64 fuera de la `66` (job paralelo en Sengi Basic 8 de `build-exe.yml` o en `colab-1` 8 vCPU con instalación atómica + `.prev`, manteniendo la `66` solo como respaldo); (2) imprima progreso/resumen (`[sentinela -> motor | self-install]`) y registre duración/motor en `motores.log`. · prioridad: media · urgencia: normal

- [ ] `SG-26` — **Que una lectura pura por `sentinela run -- bash -c "..."` no pague `cm-heavy`, `mutagen flush` ni registro pesado (`mando.rs`).** Hoy `es_ligero` (mando.rs:197) solo exime por primer token (`tail/head/cat/ls/stat/ps/pgrep/wc/du/df` directos; ni `grep`/`rg`/`test`/`md5sum`), asi que `bash -c "grep | tail -12"`, `test -f ... && echo ...` o `date; tmux ls; ps ...` entran pesados: `cm-heavy` (mando.rs:268), `mutagen flush` incondicional incluso en ligeros (mando.rs:255) y asiento en `motores.log` como motor `66` (mando.rs:272). Evidencia (replica-sonido, 2026-12-22): decenas de `run bash -c test -f /var/tmp/replica-v2/v22-all-done && echo` de 1-2 s en `motores.log`, cada una con SSH+flush+candado para un `test -f`. Hecho cuando: (1) `es_ligero` analice `bash -c/-lc` por segmentos (`;`, `&&`, `||`, `|`): ligero solo si todo segmento empieza por binario de lectura (`echo`, `grep`, `rg`, `tail`, `head`, `cat`, `ls`, `stat`, `ps`, `pgrep`, `wc`, `du`, `df`, `test`, `md5sum`, `jq`) y no hay redireccion de salida, `tee`, `sed -i`, `while`, `sleep`, `nohup`, `setsid`, sustitucion `$(...)` ni backticks; (2) en el portatil lo ligero se salte tambien el `mutagen flush` (una lectura en `/var/tmp` no depende del arbol sincronizado), ademas de `cm-heavy` y el registro en `motores.log`; (3) pruebas: `bash -c` con `grep | tail -12` ligero, con `while/sleep` no, con `>` no, `grep` directo ligero; (4) binario instalado en la 66 y el portatil y una lectura tipo replica ya no aparece en `motores.log` ni toma la cola. · prioridad: media · urgencia: normal

- [ ] `SG-27` — **Hacer permanente el guard de OpenCode V2 y cerrar el bypass del shell directo de la API/UI.** Evidencia (2026-12-22, sesión `REPLICA`, `ses_d6fec768bffdxGRT2WxBX60lHR`): 106 usos de `$env:SENTINELA_PASAR='1'` inline sin una sola entrada en `~/.local/share/sentinela/guardia-bypass.log`; el perfil real de PowerShell 5.1 (`OneDrive/Documentos/WindowsPowerShell/Microsoft.PowerShell_profile.ps1`) no cargaba `guardia.ps1` y opencode no tenía plugin ni hook. Fix local ya activo: plugin `~/.config/opencode/plugins/sentinela-guardia.js` (`sentinela.guardia`, hook `execute.before` → `sentinela guardia hook-claude`) bloquea `shell` directo y `tools.shell` dentro de `execute` (probado en sesiones de prueba con `ssh dev66 true` y `$env:SENTINELA_PASAR='1'; ssh dev66 true`: `executed=false`, error `guardia: ssh directo está bloqueado`, sin `guardia-bypass.log`); el perfil PS5 ya hace dot-source de `guardia.ps1` (`Get-Command ssh` = `Function`). Falta: (1) versionar el plugin en `sentinela/scripts/` e instalarlo/verificarlo desde `guardia` o `self-install`; (2) `POST /api/session/{id}/shell` no dispara `tool.execute.before` y ejecutó `echo hola-guard`, `ssh dev66 true` y el inline con `exit 0` (decidir hook `shell.create.before` o documentarlo como shell humano); (3) nota en README/manual y prueba de humo. · prioridad: media · urgencia: normal

- [ ] `SG-28` — **Quitar el falso positivo de `cuota-agotada` en `colab-1` (`overflow.rs`).** Evidencia (2026-12-22 05:23:03): `motores.log` línea 27 registra `colab-1 replica-sonido build --profile release-rapido cuota-agotada 63 0 0 0.0045`, mientras `sentinela doctor` veía `570,51 CU` y `Active assignments: 1`; la pausa de 2 h (hasta ~07:23) mandó el build a `freestyle-1` (186 s, ok). Causa: `es_cuota_agotada` (`overflow.rs:107-111`) busca `insufficient`, `quota`, `compute units`, `billing`, `limit exceeded` o `usage limit` como subcadena en cualquier salida y `colab.rs:47-54` la convierte en `Clase::CuotaAgotada`. Hecho cuando: (1) capturar la salida completa que disparó el falso positivo y guardarla como fixture; (2) exigir una marca real de cuota agotada de Colab (error específico de cuota/créditos o código de salida) y no `compute units`/`billing` sueltos; (3) prueba en `overflow` con el fixture (CuotaAgotada solo con la marca real; Código/Infra con la salida de 05:23); (4) el cooldown de 2 h solo se anota con cuota real; (5) binario instalado en 66 y portátil. · prioridad: alta · urgencia: normal

- [ ] `SG-29` — **Impedir que `sentinela run -- bash -c "… cargo …"` se salte el enrutado de `sentinela cargo`.** Evidencia (2026-12-22 05:25:40): el agente ejecutó `sentinela run -- bash -c 'grep -c dentro_de_cota_local …; cd /home/dev/taller/replica-sonido && … cargo build --profile release-rapido …'` y `motores.log:31` (`1797931669`) lo registra como `66 replica-sonido run bash -c grep … cargo build …` (127 s), sin pasar por `R:`/`colab-1`; `sentinela guardia hook-claude` devuelve 0 para `sentinela run -- bash -c "cargo test x"` porque solo mira el primer token. Hecho cuando: (1) `guardia`/`hook_claude` o `mando::run` inspeccione el payload de `sentinela run` (incluidos `bash -c/-lc`); (2) un `cargo` pesado dentro de `run` se rechace con la sugerencia `sentinela cargo …` (o se reenrute) y no cree entrada `66 … run … cargo`; (3) pruebas: `sentinela run -- bash -c "cargo test x"` bloqueado/reenrutado, `sentinela run -- bash -c "test -f …"` permitido (SG-26), `sentinela run -- ssh dev66` bloqueado; (4) binario en 66 y portátil. · prioridad: media · urgencia: normal

- [ ] `SG-30` — **Evitar que `R:` se llene y se pierda el carril local (`0,7 s`).** Evidencia (2026-12-22): `sentinela ruta` muestra `R:` con `1,1 GB` libres frente al umbral guard de `4 GB` (hoy `df`/`Get-PSDrive R`: `1,4 GB`/`1,32 GB` libres de `3,0 GB`) y los tests de `replica-sonido` caen a la 66. Hecho cuando: (1) `sentinela ram status`/limpieza rote o borre targets/perfiles viejos de `R:` con umbral configurable y sin tocar la sesión activa, dejando al menos el mínimo guard; (2) `sentinela doctor` avise cuando `R:` quede bajo el umbral; (3) `sentinela cargo`/`test` muestren el motivo (`R: sin espacio: X GB < 4 GB`) cuando caigan a la 66; (4) prueba de limpieza/umbral y binario instalado. · prioridad: media · urgencia: normal

- [ ] `SG-31` — **Corregir `historial.py` de la skill `auditar-flujo-taller`: `--sesion` exige el prefijo `ses_` y devuelve 0 en silencio si falta.** Evidencia (2026-12-22): `~/.agents/skills/auditar-flujo-taller/scripts/historial.py:104-106` añade `f"{sesion}%"` al filtro; el ejemplo de la skill usa el id sin `ses_`; `--sesion d6fec768…` devolvió 0 comandos sin aviso y `--sesion ses_d6fec768…` dio 350 comandos en 2 días. Hecho cuando: (1) normalice el id con o sin prefijo `ses_`, o falle con mensaje claro y código distinto de 0 cuando no haya coincidencias; (2) el ejemplo de `SKILL.md`/`historial.md` coincida con el comportamiento; (3) probar con una sesión existente y con una inventada. · prioridad: baja · urgencia: normal

## Bloqueos

- La VPS 89 está fuera de servicio desde el 2026-12-14; el taller vive en la principal (66).
  No se reabre sin decisión de la usuaria.
- El respaldo de datos de la 89 no se puede hacer (fuera de servicio).

## Planes activos

- (ninguno)
