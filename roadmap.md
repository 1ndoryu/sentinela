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

- [ ] `SG-21` — **El sello de `close` no se emite para la huella actual cuando el ultimo cambio de codigo es clasificado como docs.** Evidencia (coolify-manager-rs, tarea CM-ARCHIVAR-ESPACIO, 2026-12-21): tras commitear cebf79f, `sentinela test archivar` y `sentinela check` salen OK pero solo sellan el alcance (rust-rapido 7ff95ff9ab8d) o declaran «docs bd84eb5aba39 nada que verificar»; `close` exige sello rust-rapido bd84eb5aba39 y nunca se emite, aunque codigo y docs estan verdes. El cambio de codigo posterior al check era un string de prueba en un modulo #[cfg(test)]. Hecho cuando `check`+`test` emitan el sello de la huella vigente del arbol (o `close` acepte el sello del alcance vigente) con prueba de regresion: cambio solo en tests tras un check verde no deja el close imposible.


- [ ] `SG-6` — **Corregir `BloqueBuild` de `ficha.rs`: no lleva `rename_all = "camelCase"` y la config usa `construirFront`/`distFront`, asi que `build.construir_front` queda vacio y `sentinela up` falla con «modo build sin build.construirFront» en todo proyecto con bloque `build`.** Hecho cuando una prueba TOML con `construirFront` y `distFront` los lee en los campos del bloque y el binario instalado en la 66 y el portatil arranca `pulso-vst` en verde.
- [ ] `SG-3` — **Corregir el hueco de `sentinela close` tras un commit de docs: `cierre.rs` solo mira `HEAD~1..HEAD` cuando ya se hizo push en `main`, y si el último commit solo toca `.md` salta el sello del código.** Un `close` puede pasar en verde sin sello vigente de código aunque la tarea haya cambiado código. Hecho cuando `close` valide el sello vigente del árbol de código cuando hubo commits de código en la tarea, aunque el último commit sea de docs.
- [ ] `SG-1` — **Corregir `sentinela cargo` lanzado dentro de la propia 66: `mutagen::asegurar` busca `C:/Users/<usuario>/bin/mutagen/mutagen.exe` y falla con `os error 2`.** Desde el portátil funciona; en la 66 no debe intentar usar Mutagen. Hecho cuando `sentinela cargo check` ejecutado dentro de la 66 complete sin error.
- [ ] `SG-4` — **Corregir los falsos positivos de `privacidad` en rutas y versiones: la regla `ip` marca como IP una versión de varios números con puntos dentro de una ruta, y la de ruta de usuario no distingue un ejemplo de un dato real.** Evidencia (limpiador-pc, `19AA-6`, 2026-12-15): `data/decisiones.json` tenía una decisión por ruta `…\powershell\modules\sqlserver\<versión>\coreclr` (cuatro números con puntos) y `privacidad` la reportaba como `[ip]`; hubo que sustituirla por una decisión por nombre. Además `ruta-usuario-windows` bloquea datos versionados con la carpeta personal real del portátil (`C:\Users\<usuario>\…`), lo que obligó a inventar una marca propia (`%USERPROFILE%` en `src/reglas/perfil.rs` de limpiador-pc) para guardar rutas del perfil. Hecho cuando: (1) `ip` no marca un número con puntos que va pegado a un separador de ruta o a un prefijo de versión (`\`, `/`, `v`, `@`), con prueba de versión de ruta y de IP real que sigue marcándose; (2) el mensaje de `ruta-usuario-windows` nombra la alternativa (`%USERPROFILE%` o `privacidad:ignorar` en la línea) o existe una regla que admite la marca, documentada en el manual de `privacidad`; `sentinela check --all` en `sentinela` sigue en 0 y binario instalado en la 66 y el portátil.

- [ ] `SG-7` — **Aclarar y simplificar cómo se excluye algo del análisis: hoy hay cuatro vías y ninguna se entiende sola.** `sentinela ignore` + `ignorados.json` (proyecto entero, y de paso lo saca de la gestión), `[proyectos_ignorados]` en la config, `.sentinelaignore` por carpeta (rutas dentro del proyecto; vacío en la raíz no vale), `sentinela.toml` (callar reglas por archivo) y `sync.ignorar` (solo Mutagen). Evidencia (2026-12-16): al pedir «ignora RESTAURANTE para que no se vuelva a escanear» hubo que leer el código para saber cuál usar, y la elegida también lo saca de arrancar y parar. Hecho cuando: (1) `sentinela reglas` o `--help` enseña una tabla corta de las cuatro vías con qué excluye cada una; (2) existe una forma simple de sacar un proyecto solo del escaneo sin sacarlo de la gestión (campo de ficha, p. ej. `sinEscanear`, o marca en el `.sentinelaignore` de la raíz) con prueba; (3) el manual de `AGENTS-detalle.md` apunta a esa única fuente. · prioridad: media · urgencia: normal

- [ ] `SG-8` — **En proyectos Tauri, `sentinela test` y `close` no pueden pasar en la 66: `cargo check/clippy/test` sin `--target` fallan por `glib-2.0` (Linux) y `test` tras push no ve el alcance.** Evidencia (MN-Escritorio, `16CA-1`, 2026-12-16): `sentinela check --all` en 0 y `sentinela cargo xwin check --target x86_64-pc-windows-msvc` con `Finished`; `sentinela test` respondió «docs 6f21acc, nada que verificar» tras el push y `close` pidió «completo → clippy + suite-completa», que en Linux no compilan. La misma huella puede pasar con `xwin`. Segundo caso (separador-vst, `16CA-1`, 2026-12-16): sus `comandos.gate` de la ficha llevan `--no-default-features` (sin la feature `autonomo`, que en Linux pide `alsa`), pero `sentinela test` ejecuta `cargo clippy --all-targets` y `cargo test --workspace` fijos y falla por `alsa-sys`; `sentinela cargo check -p separador-vst --no-default-features --tests` y `sentinela cargo test -p separador-vst --no-default-features` pasan (37 pruebas). Hecho cuando `sentinela test`/`close` usen el comando de la ficha (gate, target o features) para proyectos Tauri o con features no compilables en Linux y el alcance de la tarea se recuerde tras el push, con prueba con MN-Escritorio y separador-vst.

- [ ] `SG-20` — **`sentinela app` no soporta el standalone GUI de los plugins de la base.** La ficha de `separador-vst` no declara `appEscritorio` (la ruta Tauri exige `src-tauri/`, que un VST de `plugin-base` no tiene) y un `appCli` se prueba con `--version`, que un binario `windows_subsystem = "windows"` no contesta (y `probar` usa `output()` sin timeout: abriría la ventana y colgaría). Hoy el `.exe` se saca a mano con front + `sentinela cargo xwin build` y se trae por `sentinela run`. Hecho cuando `app` acepte una declaración para binario GUI (paquete + binario + instalado): compila en el taller con `cargo xwin` (front previo si el plugin empotra `dist`), verifica por tamaño/hash sin lanzar la ventana e instala atómico; `sentinela app separador-vst` deja el ejecutable listo sin pasos manuales.
- [ ] `SG-22` — **Acelerar el trabajo diario con CPU + RAM del portátil sin gastar el SSD (Pista 4 del plan maestro, fases `L0–L5`): `sentinela cargo` (`check`/`clippy`/`test` filtrado) en RAM-disk dinámico efímero `R:` con `CARGO_TARGET_DIR`/`TEMP`/`TMP` en `R:`, `lld-link`, guard anti-swap (`>= 6 GB` libres), `CARGO_BUILD_JOBS` dinámico y desmontaje garantizado.** Si hay `< 6 GB` libres (p. ej. Chrome abierto), delega al instante en la 66 / Freestyle; `sentinela guardia` sigue bloqueando `cargo` directo en disco; la 66 sigue oficial para sellos, suites, gates y Linux-only. Hecho cuando `L0–L5` en `Agente/planes/plan-trabajadores-efimeros-2026-12-21.md` demuestren `< 10 s` puerta a puerta, `< 5 MB` escritos reales al SSD `C:` en incremental y cero `target/` en disco.

- [ ] `SG-23` — **Trabajadores efímeros gratuitos para eliminar esperas largas en taller (`sentinela`, Pistas 1, 1.5, 3 y 5) y despliegues (`coolify-manager-rs`, Pista 2 / `CM-BUILD-EFIMERO`).** Pista 1 (F0–F7) terminada y activa (`activo=true`, Freestyle + Instabox, sin sellos desde efímeros, API keys fuera de `config.toml`). Pendiente sobre evidencia real de `esperas.log` (2026-12-21, builds/runs de 15–60 min): **Pista 1.5 (E0–E4)** — empaquetar `../plugin-base` para VSTs, sacar `tsc`/typecheck de `cm-heavy`, sonda en 0 s si el titular lleva `>= umbral`, arreglar pausa en concurrencia, resume real de Instabox, enrutar builds en frío/`--release` y timeout duro en `cm-heavy`; **Pista 2 (D0–D3)** — despliegues Rust/Docker en Sengi Basic + GHCR sin `ssh -A`; **Pista 3 (C0–C3)** — sacar cómputo DSP de `replica-sonido` (>6 h/día) y `cargo xwin build --release` (15–50 min) a Freestyle/Sengi Basic 8 + alertas de caducidad de 30 días y consumo mensual; **Pista 5 (G0–G3)** — autodiagnóstico en `sentinela doctor`/`problemas`/`ruta`, `alta` guiada para proyectos nuevos sin degradación silenciosa y actualización obligatoria de `AGENTS*.md` y skills. Hecho cuando Pistas 1.5, 2, 3 y 5 cumplan el DoD de `Agente/planes/plan-trabajadores-efimeros-2026-12-21.md`.


## Bloqueos

- La VPS 89 está fuera de servicio desde el 2026-12-14; el taller vive en la principal (66).
  No se reabre sin decisión de la usuaria.
- El respaldo de datos de la 89 no se puede hacer (fuera de servicio).

## Planes activos

- `Agente/planes/plan-trabajadores-efimeros-2026-12-21.md` — `SG-23`, `SG-22` — plan maestro contra esperas largas: Pista 1 activa (F0–F7), Pista 1.5 huecos reales (E0–E4), Pista 2 despliegues `coolify-manager-rs` (D0–D3), Pista 3 DSP/`cargo xwin` (C0–C3), Pista 4 CPU+RAM portátil cero-SSD (L0–L5) y Pista 5 autodiagnóstico/guía viva (G0–G3).


