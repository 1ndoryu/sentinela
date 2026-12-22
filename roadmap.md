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

- [ ] `SG-39` — **Cerrar SG-39: falta sellar `cargo-check` y `tests-crate` (`rust-rapido`) para la huella `ab673fc65d55`.** El código (`cff064e`) y los docs (`419cfbe`) ya están en `main`; `sentinela check --all` rc=0 (`rs=183`) y `sentinela cargo check` rc=0. `sentinela test --alcance` con los 2 módulos quedó en la cola de la 66 (holder `replica-sonido`); el `close` aislado pide `completo` por mirar 10 commits, y por §8 no se corre suite completa. Hecho cuando `sentinela test` selle esas 2 etapas y `sentinela close sentinela --tarea SG-39` dé rc=0.

- [ ] `SG-4` — **Corregir los falsos positivos de `privacidad` en rutas y versiones: la regla `ip` marca como IP una versión de varios números con puntos dentro de una ruta, y la de ruta de usuario no distingue un ejemplo de un dato real.** Evidencia (limpiador-pc, `19AA-6`, 2026-12-15): `data/decisiones.json` tenía una decisión por ruta `…\powershell\modules\sqlserver\<versión>\coreclr` (cuatro números con puntos) y `privacidad` la reportaba como `[ip]`; hubo que sustituirla por una decisión por nombre. Además `ruta-usuario-windows` bloquea datos versionados con la carpeta personal real del portátil (`C:\Users\<usuario>\…`), lo que obligó a inventar una marca propia (`%USERPROFILE%` en `src/reglas/perfil.rs` de limpiador-pc) para guardar rutas del perfil. Hecho cuando: (1) `ip` no marca un número con puntos que va pegado a un separador de ruta o a un prefijo de versión (`\`, `/`, `v`, `@`), con prueba de versión de ruta y de IP real que sigue marcándose; (2) el mensaje de `ruta-usuario-windows` nombra la alternativa (`%USERPROFILE%` o `privacidad:ignorar` en la línea) o existe una regla que admite la marca, documentada en el manual de `privacidad`; `sentinela check --all` en `sentinela` sigue en 0 y binario instalado en la 66 y el portátil. Avance 2026-12-22 (limpiador-pc): la regla `ip` aun marca jdk 25.x en rutas de decisiones (version pegada con guion a una palabra, no tras separador); recomendacion concreta: eximir tambien el caso `letra-guion-digito` en `ips()` con su prueba, junto al resto de SG-4.

- [ ] `SG-25` — **Acelerar y medir `sentinela self-install` (`remoto.rs` y `build-exe.yml`):** `build-exe.yml` en Sengi Basic 8 ya compila `sentinela.exe` (Windows) en `44–64 s` y `colab-1` está medido, pero el binario Linux lo sigue compilando `remoto.rs` con `cargo build --release` (`lto = "thin"`) y `3` jobs dentro de `cm-heavy` de la `66`, en silencio total (`>/tmp/sentinela-self.log`, `~3–5 min` sin quedar en `motores.log`). Hecho cuando: (1) compile el binario Linux x86_64 fuera de la `66` (job paralelo en Sengi Basic 8 de `build-exe.yml` o en `colab-1` 8 vCPU con instalación atómica + `.prev`, manteniendo la `66` solo como respaldo); (2) imprima progreso/resumen (`[sentinela -> motor | self-install]`) y registre duración/motor en `motores.log`. · prioridad: media · urgencia: normal

- [ ] `SG-44` — **Cerrar los bypasses de SG-40 en `sentinela run` y corregir la promesa de la skill.** Evidencia: `scripts.rs:8-15` solo acepta `bash`/`sh` como primer token y `:31-37` no desenvuelve prefijos ni asignaciones; `source`/`.`/`<` no se inspeccionan; `SKILL.md:51` afirma que los prefijos neutros ya están cubiertos. Hecho cuando `env X=1 bash s.sh`, `timeout 5 bash s.sh`, `bash -c 'source s.sh'`, `bash < s.sh` y `./s.sh` con `cargo`/`rustc` devuelvan 75 con la sugerencia, con pruebas unitarias y binarios instalados en 66 y portátil; y la skill diga exactamente qué formas cubre. · prioridad: alta · urgencia: normal
- [ ] `SG-45` — **Arreglar `cargo clippy` en `colab-1`: instalar el componente `clippy` o no enrutar clippy a Colab.** Evidencia: `clippy-20ca14d.log` 18:35:40 (`'cargo-clippy' is not installed`), `motores.log:611/615` `colab-1 limpiador-pc clippy … error:1`; Limpiador reintentó 4-5 veces y solo pasó al caer en la 66 (15,6 s). Hecho cuando `sentinela cargo clippy --all-targets -- -D warnings` enrutado a `colab-1` termine `ok` y quede en `motores.log`/`overflow.log`, con prueba del enrutado y binarios instalados. · prioridad: media · urgencia: normal
- [ ] `SG-46` — **Avisar/redirigir a `--colab` los scripts CPU no-`cargo` en `sentinela run`.** Evidencia: `ic09c-sweep.sh` (4 renders+auditorías) retuvo 400 s de `cm-heavy` (`motores.log:645`), bloqueó 3:04 el `npm build` de `sentinela app separador-vst` (`esperas.log` 00:08:27) y el mismo ciclo por `--colab` (`ic09-colab.sh`) tardó 79 s y 0,0057 CU. Hecho cuando `run -- bash <script>` con binarios de trabajo (`render`, `auditar`, `npm`, `vite`, `pytest`) sin `--colab` avise o devuelva 75 con el comando `--colab` sugerido, con prueba unitaria y la skill/README actualizados. · prioridad: media · urgencia: normal

## Bloqueos

- La VPS 89 está fuera de servicio desde el 2026-12-14; el taller vive en la principal (66).
  No se reabre sin decisión de la usuaria.
- El respaldo de datos de la 89 no se puede hacer (fuera de servicio).

## Planes activos

- (ninguno)
