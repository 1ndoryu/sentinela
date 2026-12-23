# Roadmap — sentinela

Gate y mando del taller en un solo binario Rust (`beta 0.1.0`). Hace el corte L→R: `sentinela` es
el gate oficial desde el 2026-12-14; Sentinel, VarSense y `workspace-manager` son legacy sin uso
(§7 del área).

## Contexto

Flujo vigente (2026-12-22): `sentinela cargo` enruta solo el trabajo: `R:` local en RAM (`0,7 s`)
→ 66 caliente (`2–11 s`) → Colab Pro pool `colab-1..2` en config (código hasta 6 sesiones
`taller-cpu`..`taller-cpu-6`, SG-47; `8 vCPU` / `50 GiB` c/u, prioridades `0-1`, por delante de
`freestyle-1` e `instabox-1`) → cola 66 con `exit 76`; `--release`, `--ignored` (con
`--profile release-rapido`), targets fríos y `xwin` local van al pool. `sentinela run --colab`,
`sentinela colab up|status|stop|limpiar`, `sentinela ruta [--vivo]`, `sentinela cola` y
`sentinela uso --motores` dan mando y telemetría. Sellos oficiales (`check`, `test`, `close`),
suites completas, BD PostgreSQL y `cm-heavy` siguen solo en la 66; la 89 está fuera de servicio.
Deploys Rust: `coolify-manager deploy-service --image` (Sengi + GHCR, pull `5 s` en la 66).

Planes archivados Pistas 1–5 (`SG-22`, `SG-23`, `SG-24`, `CM-BUILD-EFIMERO`); evidencia en
`Agente/completados/tareas-2026-12-21.md` y `Agente/completados/tareas-2026-12-22.md`. Estado del
gate (2026-12-22): `sentinela check` `0` hallazgos; binarios nuevos instalados en 66 (`self-install`)
y portátil (`build-exe.yml` run `51251853699`, sha256 `a89025049cdd17ecbed86acf54aefd3897345f2052d23305178d98df0999a47a`);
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

- [ ] `SG-39` — **Cerrar SG-39: falta sellar `cargo-check` y `tests-crate` (`rust-rapido`) para la huella `ab673fc65d55`.** El código (`cff064e`) y los docs (`419cfbe`) ya están en `main`; `sentinela check --all` rc=0 (`rs=183`) y `sentinela cargo check` rc=0. `sentinela test --alcance` con los 2 módulos quedó en la cola de la 66 (holder `replica-sonido`); el `close` aislado pide `completo` por mirar 10 commits, y por §8 no se corre suite completa. Hecho cuando `sentinela test` selle esas 2 etapas y `sentinela close sentinela --tarea SG-39` dé rc=0.

- [ ] `SG-4` — **Corregir los falsos positivos de `privacidad` en rutas y versiones: la regla `ip` marca como IP una versión de varios números con puntos dentro de una ruta, y la de ruta de usuario no distingue un ejemplo de un dato real.** Evidencia (limpiador-pc, `19AA-6`, 2026-12-15): `data/decisiones.json` tenía una decisión por ruta `…\powershell\modules\sqlserver\<versión>\coreclr` (cuatro números con puntos) y `privacidad` la reportaba como `[ip]`; hubo que sustituirla por una decisión por nombre. Además `ruta-usuario-windows` bloquea datos versionados con la carpeta personal real del portátil (`C:\Users\<usuario>\…`), lo que obligó a inventar una marca propia (`%USERPROFILE%` en `src/reglas/perfil.rs` de limpiador-pc) para guardar rutas del perfil. Hecho cuando: (1) `ip` no marca un número con puntos que va pegado a un separador de ruta o a un prefijo de versión (`\`, `/`, `v`, `@`), con prueba de versión de ruta y de IP real que sigue marcándose; (2) el mensaje de `ruta-usuario-windows` nombra la alternativa (`%USERPROFILE%` o `privacidad:ignorar` en la línea) o existe una regla que admite la marca, documentada en el manual de `privacidad`; `sentinela check --all` en `sentinela` sigue en 0 y binario instalado en la 66 y el portátil. Avance 2026-12-22 (limpiador-pc): la regla `ip` aun marca jdk 25.x en rutas de decisiones (version pegada con guion a una palabra, no tras separador); recomendacion concreta: eximir tambien el caso `letra-guion-digito` en `ips()` con su prueba, junto al resto de SG-4.

- [ ] `SG-25` — **Acelerar y medir `sentinela self-install` (`remoto.rs` y `build-exe.yml`):** `build-exe.yml` en Sengi Basic 8 ya compila `sentinela.exe` (Windows) en `44–64 s` y `colab-1` está medido, pero el binario Linux lo sigue compilando `remoto.rs` con `cargo build --release` (`lto = "thin"`) y `3` jobs dentro de `cm-heavy` de la `66`, en silencio total (`>/tmp/sentinela-self.log`, `~3–5 min` sin quedar en `motores.log`). Hecho cuando: (1) compile el binario Linux x86_64 fuera de la `66` (job paralelo en Sengi Basic 8 de `build-exe.yml` o en `colab-1` 8 vCPU con instalación atómica + `.prev`, manteniendo la `66` solo como respaldo); (2) imprima progreso/resumen (`[sentinela -> motor | self-install]`) y registre duración/motor en `motores.log`. · prioridad: media · urgencia: normal

- [ ] `SG-53` — **Exec de Colab sin latido: una celda atascada consume hasta 2×`timeout_s` (2400 s) sin salida local ni fila en `overflow.log`.** Evidencia (2026-12-23 00:41-00:58): `check --profile release` de `replica-sonido` en `colab-2` con el registry apartado; dos intentos rc=101 en ~20 s y el tercero colgado >13 min (procesos locales desde 00:41:35 y 00:43:59 con CPU ≈0 aún vivos a las 00:57:24; sin fila de cierre en `overflow.log` desde `1798001035`); hubo que cancelar a mano. Causa en código: `correr_celda` (`overflow/colab.rs`) corre `timeout {timeout_s} colab exec` (1200 en config) y si la salida no trae `__SENTINELA_COLAB_RC__=` reintenta la celda entera en silencio; el cliente local no tiene latido para distinguir compilación larga de stall (la sesión `colab-2` además venía recreada esa noche: `CACHE_S=221` en la corrida de renombrado). Hecho cuando: (1) una celda sin salida durante un umbral configurable se marca stall, se mata y se registra en `overflow.log` sin reintento a ciegas; (2) el cliente local muestra el progreso del LOG de la 66 mientras espera; (3) una prueba demuestra que un exec mudo agota en el umbral y no en 2×`timeout_s`.

- [ ] `SG-54` — **Autodescubrimiento de primitivas UI (`ui-primitiva-cruda` y `ui-primitiva-duplicada`) y refuerzo de reglas CSS en `sentinela`.** Plan en `Agente/planes/plan-coherencia-ui-primitivas-2026-12-23.md`. Hecho cuando: (1) `proveedores::sumar` corra en todo análisis CSS aunque no haya `var()`, `css-valor-hardcoded` detecte colores literales en shorthands/mixtos (más `font-family`/`border-radius` y Tailwind arbitrario) y `sentinela reglas` liste `DE_ARBOL`; (2) `sentinela-core` exija siempre las 8 primitivas estándar (`boton`, `dialogo`, `selector`, `entrada`, `area-texto`, `casilla`, `tabla`, `menu`) incluso antes de que exista wrapper (pidiendo centralizar o señalando el dueño autodescubierto del proyecto/proveedor, con invariante de dueño único y sin bypass inline) y reporte `ui-primitiva-duplicada`, calibrado tras medición real sobre los 17 proyectos; (3) `sentinela check --all` en `sentinela/` dé `0` y ambos binarios (66 y portátil) estén instalados. · prioridad: alta · urgencia: normal

## Bloqueos

- La VPS 89 está fuera de servicio desde el 2026-12-14; el taller vive en la principal (66).
  No se reabre sin decisión de la usuaria.
- El respaldo de datos de la 89 no se puede hacer (fuera de servicio).

## Planes activos

- `Agente/planes/plan-colab-cache-2026-12-22.md` — `SG-52` — caché persistente de Colab desde la 66 (rediseñada tras medición) y aceleración del flujo a $0.
- `Agente/planes/plan-coherencia-ui-primitivas-2026-12-23.md` — `SG-54` — autodescubrimiento cero-config de primitivas UI y refuerzo de reglas CSS en `sentinela`.
