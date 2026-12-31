# Roadmap — sentinela

**Objetivo.** Consolidar `sentinela` (`1.0.0` publicado 2026-12-29) sobre **dos pilares de igual prioridad**:
1. **Acelerador del taller (velocidad diaria):** eliminar esperas largas al compilar, probar, levantar o correr cargas pesadas (`R:` local → 66 caliente → pool Colab CPU/GPU, Freestyle e Instabox sin colas muertas ni fugas de cuota), conservando `~/.config/sentinela/config.toml`.
2. **Gate anti-AI-slop y guardrail open-source (`MIT OR Apache-2.0`) integrado en `glory-harness`:** capa pública cero-config y sin hardcodeos, contrastada contra alternativas abiertas (`C1..C5`) y embebida configurable en `glory-harness` para terminar tareas más rápido y sin AI slop.

**Decisiones fijadas (2026-12-25):**
- **Producto open-source sin competir como SaaS genérico:** arquitectura en dos capas: **capa pública por defecto** (`sentinela-core` + `sentinela-alcance` + `guardia` portátil + CLI base usable por cualquiera sin config privada) y **capa `[taller]` opt-in** (todo lo actual sigue igual cuando `[taller]` está en `config.toml`).
- **Integración dual con `glory-harness`:** CLI/hooks universal (`PreToolUse`/`PostToolUse`/JSON compacto) para cualquier harness (Claude Code, Codex, OpenCode, Cursor) **y** crate `sentinela-core` (más `guardia` portátil) embebido en memoria (`< 5 ms`, sin subproceso), **100 % configurable** y con licencia `MIT OR Apache-2.0` (antes `GPL-3.0-only`).

**Orden.** 1) `V0` fijada en [`Agente/documentacion/bucle-sentinela-2026-12-25.md`](Agente/documentacion/bucle-sentinela-2026-12-25.md) (baseline del taller). 2) **Bucle de mejora continua (`V<N>`, dos velocidades, skill `bucle-mejora`)** rotando entre salud del taller, desacoplo open-source, benchmarks frente a competidores e integración en `glory-harness`, respaldado por `auditar-flujo-taller`, hasta cumplir los umbrales `v1.0`.

**Reglas de medida (todo medible, barato y verificado en binario real):**
- **Fuente única de verdad:** binario real instalado en portátil (`~/bin/sentinela.exe`) y en `dev66` (`~/.local/bin/sentinela`) vía `sentinela self-install` (sha256 verificado), más el perfil público ejecutado sin config de taller (`SENTINELA_CONFIG` vacío en repo temporal).
- **Invariante de no-rotura del taller:** ningún cambio de portabilidad, desacoplo o licencia puede romper `~/.config/sentinela/config.toml`, los subcomandos del taller (`up`, `stop`, `cargo`, `run`, `colab`, `ram`, `self-install`, `docs-sync`, `doctor`, `ruta`, `cola`) ni los hooks/guardia actuales.
- **`canario-v1` (tres niveles):**
  - *Nivel local — perfil taller (coste `0`, `<= 45 s`, obligatorio en toda vuelta de código):* `sentinela cargo test <filtro>` de lo tocado + `doctor` + `ruta` + `config doctor` + `problemas --proyecto sentinela` + `guardia comprobar` (bloqueos `75`, pasos `0`).
  - *Nivel local — perfil público cero-config (coste `0`, `<= 15 s`, obligatorio al tocar `core`/`alcance`/`cli`/`guardia`):* `sentinela check`, `reglas` y `guardia comprobar` sobre un repo temporal **sin** `config.toml` de taller, cero menciones a `dev66`/`cm-heavy`/`area-trabajo` y `RC` correcto.
  - *Nivel remoto (solo si toca `overflow`/`colab`/`run`/`up`, `<= 90 s`, `<= 0,1 CU`):* 1 smoke controlado en `colab-1` o `colab-gpu` con verificación `sha256`.
- **`bench-vK` + `bench-competidores` (versionado, hito cada 5–8 vueltas):** `bench-v1` (6 latencias `L1..L6` + 5 indicadores `T1..T5` + suite + `check --all` + `docs-sync`) y 5 comparativas congeladas (`C1..C5`) frente a `ast-grep`, `oxlint`/`biome`, `ruff`, `opengrep` y `CC Safety Net`/`agent-damage-control`, más A/B en `glory-harness` (ON vs OFF: éxito, slop, turnos, tokens). Casos congelados no se editan; al saturar se promueve `bench-v(K+1)` con poda.
- **Presupuesto y filtro anti-hinchazón:** coste `<= 0,2 CU` por vuelta corta; solo dependencias MIT/Apache-2.0/BSD/ISC; prohibido nuevos hardcodeos en `core`/`alcance`/`cli`, romper la config del taller, empeorar `> 10 %` latencia o tokens diarios, escribir en SSD fuera de `R:`/`C:\tmp`, falsos bloqueos en la guardia u ornamentación solo humana.

**Bucle de trabajo (dos velocidades, skill `bucle-mejora` + `bucles-paralelos`).** Vueltas acotadas registradas en [`Agente/documentacion/bucle-sentinela-2026-12-25.md`](Agente/documentacion/bucle-sentinela-2026-12-25.md), sin backlog inflado; cada vuelta de código cierra con commit, `push`, `self-install` (si aplica) y `sentinela close "sentinela" --tarea V<N>`. **WIP autónomo:** `roadmap.md`/`Agente/**` sucios no bloquean (se absorben y commitean por archivo); WIP de código `> 2 h` se adopta o pasa a `rescate/<tema>`; WIP `< 2 h` se resuelve con `git worktree` en `C:\tmp\wt-*` o rotando de eje:
- **Vuelta corta (`V<N>`, 1 foco, 1–2 cambios acotados):**
  1. **Decidir eje (árbol `bucle-mejora` + mandato de `## Pendientes` + balance de pilares):** bloqueos/esperas críticas del taller, bugs de corrupción o fuga de cuota → anti-monocultivo (máx. 2 vueltas seguidas en el mismo eje) → **tareas accionables de `## Pendientes` (sin bloqueo externo/humano) por delante de §4**, cerrando su ID en la misma vuelta (o por fases) → **balance cada 4 vueltas** (1 de taller y 1 de portabilidad/competidores/`glory-harness`) → rotar entre los 6 ejes de §2 de la bitácora.
  2. **Hipótesis y filtro anti-hinchazón:** fijar evidencia (`archivo:línea`, log o cifra de competidor), delta esperado, comprobación de no-rotura del taller y criterio de reversión antes de editar.
  3. **Implementar y pasar `canario-v1`:** test reproductor + `sentinela check` solo sobre lo tocado + canario local (perfil taller + perfil público si aplica; remoto solo si toca transporte/pool).
  4. **Verificar impacto:** re-medir antes → después; si no mejora, rompe el taller o degrada otro eje, revertir o ajustar antes de cerrar.
  5. **Cerrar y afinar:** registrar commit y deltas en la bitácora (compactando al superar ~35 vueltas), empujar a `origin/main` y añadir a `bench-v(K+1)` cualquier fallo real no cubierto.
- **Hito de contraste (cada 5–8 vueltas acumuladas; vencido → obligatorio; último: H159 en V159):** 1) `bench-vK` + `bench-competidores` (`C1..C5`) + `auditar-flujo-taller` + muestreo de AI slop (latencias y tokens propios y frente a alternativas abiertas, A/B `glory-harness` ON vs OFF, logs del taller y auditoría de commits recientes); 2) evolución del examen (`bench-v(K+1)`): técnicas/herramientas abiertas con licencia compatible (parsing rápido, reglas AST/léxicas anti-slop, hooks `PreToolUse`/`PostToolUse`, caching Rust, transporte `zstd`/SSH) y podar casos saturados; 3) revisión estructural: suite completa, `sentinela check --all`, `sentinela problemas --proyecto sentinela`, hardcodeos en capa pública, `Cargo.lock` y sincronía portátil ↔ `dev66`; 4) contraste de madurez `v1.0`: actualizar la tabla de umbrales en la bitácora.

**Contexto técnico.** Binario único Rust (`crates/sentinela-{core,alcance,infra,taller,cli}`); `sentinela-core` (0 hardcodeos, `MIT OR Apache-2.0`) y `sentinela-alcance` son la base pura embebida en `glory-harness` (`vendor/sentinela-core`); `sentinela-taller`/`infra`/`cli` concentran lo de taller (capa opcional) sin romper `~/.config/sentinela/config.toml`. Enrutado: `R:` local → 66 → Colab Pro (`colab-1..6`, tope `max_activas` 2; GPU opt-in) → `freestyle-1` → `instabox-1`. Historial en `Agente/documentacion/auditorias/` y `Agente/completados/`.

## Siguiente bloque

- **Siguiente (`V161+`):** `V160` cerrada (`OVFAIL-2026-12-31`: el precompilar frío clasifica el fallo del pool y no reintenta en la 66 un error de compilación; `642bd0a`, sello `9d676bb7c27b`, `self-install` run 52955804039) y plan de auditoría de taller completa (`AUDTALLER-2026-12-31`, `Agente/planes/plan-auditoria-taller-2026-12-31.md`). Después: `COLABGLIBC-2026-12-31` (glibc de la VM Colab), `check --fix` opt-in seguro (H159 (1)), nivel `--fix-inseguro` (H159 (2)), campo `seguridad` por hallazgo en `--json` (H159 (3)); hipótesis `H153` (1)-(3) y `V158` (1)-(2); `DEPUP-2026-12-31` la lleva la sesión concurrente (plan en `Agente/planes/plan-dependencias-up-2026-12-31.md`); `SG-211` P2 espera a que Wan añada el plugin Capy y lo pruebe en un hilo nuevo.
- **Pendiente de Wan (`SG-211` P2):** añadir el plugin Capy `sentinela-guardia` (revisión `/settings/mcp/add/01MB2NYSHHKH0AHWPAH2C0QEJK`, «Only me») y probar el bloqueo en un hilo nuevo; el código, tests y smoke local ya están en `a77f128` + `c39af96`.

## Pendientes

- [ ] `UISELECT-CRUDO-2026-12-31` — **El gate `ui-primitiva-cruda` no detecta `<select>` nativo.** El selector de Configuración para enviar un reporte es un `<select>` primitivo del navegador y no un componente propio, y `sentinela check` no lo marca porque la regla no cubre `<select>`/`createEl('select')`. Hecho cuando `ui-primitiva-cruda` detecte `<select>` y `createEl('select')` fuera de la primitiva centralizada (con test y regla publicada) y el control de reportes use el componente propio del proyecto. · prioridad: media · urgencia: normal
- [ ] `COLABGLIBC-2026-12-31` — **El salto a Colab del precompilar frío nunca se dispara.** preparar.rs solo compila en Colab si overflow.log registra la glibc de la VM (glibc_vm_permite), pero ese log no existe en el portátil y la denegación es silenciosa: todo precompilar frío cae a la 66 con cm-heavy (caso PROYECTO TASKS, >10 min). Hecho cuando la glibc de la VM se registre al arrancar/sesión Colab o se sondee en el momento, la denegación se avise en la salida del up, y un target frío de prueba compile en Colab y publique en la 66. · prioridad: media · urgencia: normal

- [ ] `DEPUP-2026-12-31` — **Dependencias de proyecto al hacer up.** WANDORI-OS /task quedó en blanco porque PROYECTO TASKS (su iframe en dev, puerto 14190) estaba parado y nada lo levanta con el host; plan en Agente/planes/plan-dependencias-up-2026-12-31.md. Hecho cuando sentinela up --dev de un host con depende_de levante antes sus dependencias paradas (adoptando las vivas, con probe y aviso visible si fallan; en build no levanta ninguna), WANDORI-OS declare PROYECTO TASKS y se verifique el arranque automático tras stop de la dependencia. · prioridad: alta · urgencia: alta




- [ ] `AUDTALLER-2026-12-31` — **Auditoría de taller completa.** Pedido de Wan (2026-12-31): revisar de punta a punta el taller (66, Colab, Freestyle, Instabox, `R:`, overflow y `motores`/`esperas`, `up`/`stop`/`status`/`doctor`, guardia y hooks, agentes reales, `bench-v1` y competidores, costes y deuda) en solo lectura, con evidencia de logs y mediciones frescas; plan en `Agente/planes/plan-auditoria-taller-2026-12-31.md`; informe en `Agente/documentacion/auditorias/auditoria-taller-2026-12-31.md` con hallazgos P1–P3 y tareas `SG-xxx` derivadas. Hecho cuando el informe esté publicado, enlazado en la bitácora y sus tareas entren al roadmap. · prioridad: alta · urgencia: normal

## Bloqueos

- Retiro de `roadmap.md` del árbol e historial de los repos públicos (como `SG-194`/`SG-195`): requiere respaldo verificado y autorización explícita para `--force-with-lease`.

## Planes activos

- Bucle continuo general en [`Agente/documentacion/bucle-sentinela-2026-12-25.md`](Agente/documentacion/bucle-sentinela-2026-12-25.md) bajo la skill `bucle-mejora`.
- Frente de investigación en [`Agente/documentacion/investigacion/`](Agente/documentacion/investigacion/README.md) — 1 vuelta cada 8 vueltas y en cada hito de contraste.
