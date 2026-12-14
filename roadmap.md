# Roadmap — sentinela

Binario único que sustituye a `workspace-manager` + `glory-sentinel` + `varsense`. Construcción
aislada por el plan `02CA-1` (Bloque B); hasta el corte (`S7`) la autoridad es la de siempre.

## Contexto

Las etapas `S0`–`S7` del plan `area-trabajo/Agente/planes/plan-disco-cola-y-gate-taller-2026-12-02.md`
se ejecutan aquí, en orden, con autovigilancia obligatoria (`sentinela check --all` en 0) desde
`S1a`. Todo el cómputo va a la VPS 89 con `scripts/run-cargo.mjs`.

**Estado del gate (2026-12-14, árbol `main` empujado):** `cargo test` **300 tests en verde**,
`clippy --all-targets -D warnings` limpio, `check --all` sobre `sentinela` **exit 0**
(`escaneados: rs=158 ts=0 js=2 css=0`), barrido del taller **23 de 23 proyectos con `rc=1`** (hay
hallazgos, ninguno falló) y códigos `0/1/2/75` confirmados contra el binario instalado. El barrido
completo de los 23 proyectos da **6 541 hallazgos, todos de código propio, en 9,8 s** (antes 20 218
en 24,8 s: 13 540 eran copias de terceros). Medición de falsos positivos: **2 de 60 = 3,3 %**.
Evidencia en `Agente/completados/validacion-sombra-2026-12-13.md` (§7 muestra, §9 batería, §10
mutación, §11 filtro y tiempos).

## Siguiente bloque ejecutable

- [ ] `S6` — **Piloto real, convivencia 48–72 h y Go/No-Go `v1.0.0`.** Criterio de hecho: cuatro
  tareas reales (Rust, fullstack, TS y solo-docs) cerradas con `sentinela check` + `close`, cero
  escapes críticos frente a `Arranque gate`, `self-install` y `hook` probados en real, y la puerta
  cuantitativa del plan en verde. Bloqueado por el calendario: necesita días de uso, no código.
- [ ] `S4-resto` — **Cerrar los huecos de `S4`.** Criterio de hecho: `.exe` de Windows
  (`self-install` y `app` con `--target x86_64-pc-windows-msvc`), `sentinela taller cambiar-host`,
  `config migrar --aplicar`, `run`/`guardia`, primera línea estándar `OK`/`FAIL`/`BLOQUEADO(75)` y
  el resto de `close` (privacidad `--staged`, supresiones del diff, ramas sueltas, procesos
  propios). Dueño: este repo. Límite actual: sin toolchain MSVC en el portátil (ver «Bloqueos»).
- [ ] `S0-auto-sync` — **Sincronizar `~/.config/sentinela/config.toml` portátil → 89 por hash.**
  Criterio de hecho: cambiar la config en el portátil y que la 89 reciba la copia (`0600`) antes del
  siguiente comando remoto. Dueño: `sentinela-taller` (`sincronizar_config` ya existe, falta
  invocarlo al arrancar los comandos remotos).

## Pendientes

- [ ] `S7` — **Corte global a `sentinela`.** Bloqueado: necesita autorización explícita de la
  usuaria, una ventana sin otros agentes y el lote `root` (instalación de `cm-heavy`/`cm-sweep`,
  `tmpfiles.d`, crontab), que aplica ella. Prohibido por el plan antes del Go/No-Go de `S6`.
- [ ] `M1` — **Mudar el taller de la 89 a la VPS 66 u otra.** Bloqueado: es una decisión de la
  usuaria sobre dónde vive el taller. La medición inicial ya está tomada (4 vCPU, 5 843 MB libres,
  162 GB); falta su OK para el lote `root` de provisionamiento aislado.

## Bloqueos

- `S6` no se puede adelantar: exige 48–72 h de convivencia con el gate viejo y 4 tareas reales.
- `S7` y `M1` dependen de una decisión de la usuaria (autorización + lote `root`); el resto de su
  trabajo ya está escrito y probado en este repo.
- `.exe` de Windows: este entorno no tiene toolchain MSVC ni `cargo-xwin` utilizable; sin eso no se
  puede compilar ni probar el binario de Windows desde aquí. `scripts/build-release.mjs` ya pide
  `--target x86_64-pc-windows-msvc` y falla si el `.exe` no aparece.
- `F2` (`replica-sonido`): su árbol tenía cambios ajenos sin commitear; el `[profile.dev]` se añade
  cuando esté limpio.

## Planes activos

- `area-trabajo/Agente/planes/plan-disco-cola-y-gate-taller-2026-12-02.md` — etapas `S0`–`S7` y `M1`.
