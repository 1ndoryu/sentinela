# Roadmap — sentinela

Binario único que sustituye a `workspace-manager` + `glory-sentinel` + `varsense`. Corte hecho
el 2026-12-14 por decisión de la usuaria («haz el corto»): `sentinela` es el gate oficial en
beta y Sentinel/VarSense son legacy sin uso (ver `AGENTS.md` §7 del área).

## Contexto

El plan `area-trabajo/Agente/planes/completados/plan-disco-cola-y-gate-taller-2026-12-02.md`
(`S0`–`S7`, `M1`) se cerró el 2026-12-15; la evidencia está en
`Agente/completados/tareas-2026-12-14.md` y `Agente/completados/tareas-2026-12-15.md`.
El host del taller es la VPS principal (66); la 89 está fuera de servicio.

**Estado del gate (2026-12-15, plan de consolidación cerrado):** `check --all` sobre `sentinela` exit 0
(`rs=168`), `clippy -D warnings` verde, `cargo test --workspace` 377 en verde, binarios instalados en 66 y portátil, `check --todos` 17 proyectos con hallazgos y 0 errores en 15,5 s, guard en `bloqueo`, hooks globales y `PreToolUse` activos. Beta: todo error o falso positivo en uso
real se corrige aquí en la misma tarea.

## Siguiente bloque

- (ninguno)

## Pendientes

- [ ] `SG-9` - **Detectar el front en `interfaz/package.json`: `Stack::detectar` (`stack.rs`) y `fronts()` solo miran `frontend/package.json` o la raiz, asi que un proyecto con el front en `interfaz/` (separador-vst, plugin-base) se clasifica `completo` en vez de `front-rapido` y `close` exige clippy + suite-completa por un cambio solo de TS/CSS.** Evidencia 2026-12-20 (separador-vst SV-19/SV-20): diff solo de interfaz (7 archivos) -> `close` responde `faltan completo -> clippy + suite-completa`. Hecho cuando una prueba de `Stack::detectar`/`fronts()` con `interfaz/package.json` lo marca front y `close` de un cambio solo-front pide solo `tsc`.

- [ ] `SG-6` - **Corregir `BloqueBuild` de `ficha.rs`: no lleva `rename_all = "camelCase"` y la config usa `construirFront`/`distFront`, asi que `build.construir_front` queda vacio y `sentinela up` falla con «modo build sin build.construirFront» en todo proyecto con bloque `build`.** Hecho cuando una prueba TOML con `construirFront` y `distFront` los lee en los campos del bloque y el binario instalado en la 66 y el portatil arranca `pulso-vst` en verde.
- [ ] `SG-3` — **Corregir el hueco de `sentinela close` tras un commit de docs: `cierre.rs` solo mira `HEAD~1..HEAD` cuando ya se hizo push en `main`, y si el último commit solo toca `.md` salta el sello del código.** Un `close` puede pasar en verde sin sello vigente de código aunque la tarea haya cambiado código. Hecho cuando `close` valide el sello vigente del árbol de código cuando hubo commits de código en la tarea, aunque el último commit sea de docs.
- [ ] `SG-1` — **Corregir `sentinela cargo` lanzado dentro de la propia 66: `mutagen::asegurar` busca `C:/Users/<usuario>/bin/mutagen/mutagen.exe` y falla con `os error 2`.** Desde el portátil funciona; en la 66 no debe intentar usar Mutagen. Hecho cuando `sentinela cargo check` ejecutado dentro de la 66 complete sin error.
- [ ] `SG-4` — **Corregir los falsos positivos de `privacidad` en rutas y versiones: la regla `ip` marca como IP una versión de varios números con puntos dentro de una ruta, y la de ruta de usuario no distingue un ejemplo de un dato real.** Evidencia (limpiador-pc, `19AA-6`, 2026-12-15): `data/decisiones.json` tenía una decisión por ruta `…\powershell\modules\sqlserver\<versión>\coreclr` (cuatro números con puntos) y `privacidad` la reportaba como `[ip]`; hubo que sustituirla por una decisión por nombre. Además `ruta-usuario-windows` bloquea datos versionados con la carpeta personal real del portátil (`C:\Users\<usuario>\…`), lo que obligó a inventar una marca propia (`%USERPROFILE%` en `src/reglas/perfil.rs` de limpiador-pc) para guardar rutas del perfil. Hecho cuando: (1) `ip` no marca un número con puntos que va pegado a un separador de ruta o a un prefijo de versión (`\`, `/`, `v`, `@`), con prueba de versión de ruta y de IP real que sigue marcándose; (2) el mensaje de `ruta-usuario-windows` nombra la alternativa (`%USERPROFILE%` o `privacidad:ignorar` en la línea) o existe una regla que admite la marca, documentada en el manual de `privacidad`; `sentinela check --all` en `sentinela` sigue en 0 y binario instalado en la 66 y el portátil.

- [ ] `SG-7` — **Aclarar y simplificar cómo se excluye algo del análisis: hoy hay cuatro vías y ninguna se entiende sola.** `sentinela ignore` + `ignorados.json` (proyecto entero, y de paso lo saca de la gestión), `[proyectos_ignorados]` en la config, `.sentinelaignore` por carpeta (rutas dentro del proyecto; vacío en la raíz no vale), `sentinela.toml` (callar reglas por archivo) y `sync.ignorar` (solo Mutagen). Evidencia (2026-12-16): al pedir «ignora RESTAURANTE para que no se vuelva a escanear» hubo que leer el código para saber cuál usar, y la elegida también lo saca de arrancar y parar. Hecho cuando: (1) `sentinela reglas` o `--help` enseña una tabla corta de las cuatro vías con qué excluye cada una; (2) existe una forma simple de sacar un proyecto solo del escaneo sin sacarlo de la gestión (campo de ficha, p. ej. `sinEscanear`, o marca en el `.sentinelaignore` de la raíz) con prueba; (3) el manual de `AGENTS-detalle.md` apunta a esa única fuente. · prioridad: media · urgencia: normal

- [ ] `SG-8` — **En proyectos Tauri, `sentinela test` y `close` no pueden pasar en la 66: `cargo check/clippy/test` sin `--target` fallan por `glib-2.0` (Linux) y `test` tras push no ve el alcance.** Evidencia (MN-Escritorio, `16CA-1`, 2026-12-16): `sentinela check --all` en 0 y `sentinela cargo xwin check --target x86_64-pc-windows-msvc` con `Finished`; `sentinela test` respondió «docs 6f21acc, nada que verificar» tras el push y `close` pidió «completo → clippy + suite-completa», que en Linux no compilan. La misma huella puede pasar con `xwin`. Segundo caso (separador-vst, `16CA-1`, 2026-12-16): sus `comandos.gate` de la ficha llevan `--no-default-features` (sin la feature `autonomo`, que en Linux pide `alsa`), pero `sentinela test` ejecuta `cargo clippy --all-targets` y `cargo test --workspace` fijos y falla por `alsa-sys`; `sentinela cargo check -p separador-vst --no-default-features --tests` y `sentinela cargo test -p separador-vst --no-default-features` pasan (37 pruebas). Hecho cuando `sentinela test`/`close` usen el comando de la ficha (gate, target o features) para proyectos Tauri o con features no compilables en Linux y el alcance de la tarea se recuerde tras el push, con prueba con MN-Escritorio y separador-vst.

## Bloqueos

- La VPS 89 está fuera de servicio desde el 2026-12-14; el taller vive en la principal (66).
  No se reabre sin decisión de la usuaria.
- El respaldo de datos de la 89 no se puede hacer (fuera de servicio).

## Planes activos

- (ninguno)

