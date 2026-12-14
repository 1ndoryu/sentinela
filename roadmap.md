# Roadmap — sentinela

Binario único que sustituye a `workspace-manager` + `glory-sentinel` + `varsense`. Construcción
aislada por el plan `02CA-1` (Bloque B); hasta el corte (`S7`) la autoridad es la de siempre.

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

- [ ] `S6` — **Piloto real, convivencia 48–72 h y Go/No-Go `v1.0.0`.** Criterio de hecho: cuatro
  tareas reales (Rust, fullstack, TS y solo-docs) cerradas con `sentinela check` + `close`, cero
  escapes críticos frente a `Arranque gate`, `self-install` y `hook` probados en real, y la puerta
  cuantitativa del plan en verde. Bloqueado por el calendario: necesita días de uso, no código.
  Piloto corto hecho el 2026-12-14 con `prueba-daw` (ver `Agente/completados/tareas-2026-12-14.md`):
  no sustituye a esta puerta ni autoriza el corte.
- [ ] `S4-resto` — **Cerrar los huecos que queden de `S4`.** Ya hecho (2026-12-14): `taller
  cambiar-host`, `config migrar --aplicar`, intercepto del guard (`guardia comprobar` +
  `scripts/guardia.bash`), primera línea `OK`/`FAIL`/`BLOQUEADO(75)`, resto de `close`, `app`
  CLI Windows y `ssh -G` en `host_permitido` (sin lista negra por IP; usuario efectivo
  `root` rechazado). Evidencia en `Agente/completados/tareas-2026-12-14.md`.
  Queda solo lo que `S6`/`S7` exigen en real. Dueño: este repo.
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

- [ ] `S7` — **Corte global a `sentinela`.** Bloqueado: necesita autorización explícita de la
  usuaria, una ventana sin otros agentes y el lote `root` (instalación de `cm-heavy`/`cm-sweep`,
  `tmpfiles.d`, crontab), que aplica ella. Prohibido por el plan antes del Go/No-Go de `S6`.
- [ ] `M1` — **Provisionar el taller aislado en la VPS principal (66).** El taller ya vive en
  la 66 como `dev` (alias `dev66`, `cohospedado`); falta el lote `root` de aislamiento
  (`taller.slice`, `tmpfiles.d`, cuotas de `cm-heavy`/`cm-sweep` solo-taller), que aplica la
  usuaria. `sentinela` ya rechaza entrar como `root` y acepta la dirección principal como
  usuario del taller; sin ese lote no se toca producción.

## Bloqueos

- `S6` no se puede adelantar: exige 48–72 h de convivencia con el gate viejo y 4 tareas reales.
- `S7` y `M1` dependen de una decisión de la usuaria (autorización + lote `root`); el resto de su
  trabajo ya está escrito y probado en este repo.
- `.exe` de Windows: **resuelto el 2026-12-14**; el taller tiene `cargo-xwin` y `lld-link`, y el
  `.exe` corre en el portátil. Lo que falta es solo el reemplazo atómico en vivo (`S6`).
- La VPS 89 está fuera de servicio desde el 2026-12-14; el taller vive en la principal (66).
  No se reabre sin decisión de la usuaria.
- `F2` (`replica-sonido`): **hecho el 2026-12-14** (commit `844744e`). Ese repo no tiene `origin`:
  el commit queda local y no se puede empujar.

## Planes activos

- `area-trabajo/Agente/planes/plan-disco-cola-y-gate-taller-2026-12-02.md` — etapas `S0`–`S7` y `M1`.
