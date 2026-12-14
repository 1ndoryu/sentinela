# Roadmap — sentinela

Binario único que sustituye a `workspace-manager` + `glory-sentinel` + `varsense`. Corte hecho
el 2026-12-14 por decisión de la usuaria («haz el corto»): `sentinela` es el gate oficial en
beta y Sentinel/VarSense son legacy sin uso (ver `AGENTS.md` §7 del área).

## Contexto

Las etapas `S0`–`S7` del plan `area-trabajo/Agente/planes/plan-disco-cola-y-gate-taller-2026-12-02.md`
se ejecutan aquí, en orden, con autovigilancia obligatoria (`sentinela check --all` en 0) desde
`S1a`. Todo el cómputo va a la VPS principal con `scripts/run-cargo.mjs`.

**Estado del gate (2026-12-14, árbol `main` empujado):** `cargo test` **306 tests en verde**,
`clippy --all-targets -D warnings` limpio, `check --all` sobre `sentinela` **exit 0**
(`escaneados: rs=159 ts=0 js=2 css=0`), barrido del taller **23 de 23 proyectos con `rc=1`** (hay
hallazgos, ninguno falló) y códigos `0/1/2/75` confirmados contra el binario instalado. El barrido
completo de los 23 proyectos da **6 539 hallazgos, todos de código propio, en 8,3 s** (antes 20 218
en 24,8 s: 13 540 eran copias de terceros). Medición de falsos positivos: **2 de 60 = 3,3 %**.
El `.exe` de Windows ya se construye (`cargo xwin` en el taller) y corre en el portátil:
`sentinela.exe check --all` delega al taller, y `run`/`guardia` funcionan desde Windows.
Evidencia en `Agente/completados/validacion-sombra-2026-12-13.md` (§7 muestra, §9 batería, §10
mutación, §11 filtro y tiempos).

## Siguiente bloque ejecutable

- [x] `S6/S7-corto` — **Corte corto a `sentinela` en beta (2026-12-14).** Hecho: la usuaria
  ordenó «haz el corto», sin convivencia de 48–72 h ni puerta `v1.0.0`. `sentinela` es el gate
  oficial; Sentinel/VarSense son legacy. Piloto corto con `prueba-daw` (ver
  `Agente/completados/tareas-2026-12-14.md`). Beta: todo error o falso positivo en uso real se
  corrige aquí en la misma tarea o se anota abajo con evidencia.
- [ ] `S4-resto` — **Cerrar los huecos que queden de `S4`.** Ya hecho (2026-12-14): `taller
  cambiar-host`, `config migrar --aplicar`, intercepto del guard (`guardia comprobar` +
  `scripts/guardia.bash`), primera línea `OK`/`FAIL`/`BLOQUEADO(75)`, resto de `close`, `app`
  CLI Windows y `ssh -G` en `host_permitido` (sin lista negra por IP; usuario efectivo
  `root` rechazado). Evidencia en `Agente/completados/tareas-2026-12-14.md`.
  Queda solo deuda beta que aparezca en uso real. Dueño: este repo.
- [x] `S0-auto-sync` — **Sincronizar `~/.config/sentinela/config.toml` portátil → taller por hash.**
  Hecho el 2026-12-14: `transporte::sincronizar_config_si_cambio` corre al principio de `correr` y
  antes de delegar `check`; la marca `config-sync.hash` evita la sesión cuando no cambió nada.
- [x] `run`/`guardia` (2026-12-14): `sentinela run -- <cmd>` (flush de Mutagen + `cm-heavy` en el
  taller) y `sentinela guardia on|off|estado|comprobar` con `[guardia]` en la config y marca
  para los wrappers.
- [x] `.exe` de Windows (2026-12-14): `cargo xwin` en el taller, instalado en
  `%USERPROFILE%\bin\sentinela.exe` y probado (`--version`, `explicar`, `config doctor`, `run`,
  `guardia`, `check --all` delegando).

## Pendientes

- [ ] `S7` — **Corte global a `sentinela`.** Hecho en protocolo el 2026-12-14 (ver `S6/S7-corto`
  arriba): `sentinela` beta es el gate oficial y Sentinel/VarSense son legacy. Queda fuera de este
  repo el lote `root` de la 66 (`M1`).
- [ ] `M1` — **Provisionar el taller aislado en la VPS principal (66).** El taller ya vive en
  la 66 como `dev` (alias `dev66`, `cohospedado`); falta el lote `root` de aislamiento
  (`taller.slice`, `tmpfiles.d`, cuotas de `cm-heavy`/`cm-sweep` solo-taller), que aplica la
  usuaria. `sentinela` ya rechaza entrar como `root` y acepta la dirección principal como
  usuario del taller; sin ese lote no se toca producción.

## Bloqueos

- El lote `root` de aislamiento en la 66 (`cm-sweep`, `taller.slice`, `tmpfiles.d`) lo aplica la
  usuaria; sin él no se toca producción. `cm-heavy` ya corre en la 66.
- `.exe` de Windows: el binario viejo (`0.1.0`, 2026-12-13) corre en el portátil. El nuevo no se
  pudo construir en la 66 el 2026-12-14: no hay `cargo-xwin`, `clang` ni `lld-link` (verificado).
- La VPS 89 está fuera de servicio desde el 2026-12-14; el taller vive en la principal (66).
  No se reabre sin decisión de la usuaria.
- `F2` (`replica-sonido`): **hecho el 2026-12-14** (commit `844744e`). Ese repo no tiene `origin`:
  el commit queda local y no se puede empujar.

## Planes activos

- `area-trabajo/Agente/planes/plan-disco-cola-y-gate-taller-2026-12-02.md` — etapas `S0`–`S7` y `M1`.
