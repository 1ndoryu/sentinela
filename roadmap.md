# Roadmap — sentinela

**Objetivo.** Consolidar `sentinela` (`beta 0.1.0` → `1.0`) sobre **dos pilares de igual prioridad**:
1. **Acelerador del taller (velocidad diaria):** eliminar esperas largas al compilar, probar, levantar o correr cargas pesadas (`R:` local → 66 caliente → pool Colab CPU/GPU, Freestyle e Instabox sin colas muertas ni fugas de cuota), conservando 100 % operativa `~/.config/sentinela/config.toml`.
2. **Gate anti-AI-slop y guardrail open-source (`MIT OR Apache-2.0`) integrado en `glory-harness`:** capa pública cero-config y sin hardcodeos usable por cualquiera, contrastada contra alternativas abiertas (`C1..C5`) y embebida de forma configurable en `glory-harness` para terminar tareas más rápido y sin AI slop.

**Decisiones fijadas (2026-12-25):**
- **Producto open-source sin competir como SaaS genérico:** arquitectura en dos capas: **capa pública por defecto** (`sentinela-core` + `sentinela-alcance` + `guardia` portátil + CLI base usable por cualquiera sin config privada) y **capa `[taller]` opt-in** (todo lo actual sigue igual cuando `[taller]` está en `config.toml`).
- **Integración dual con `glory-harness`:** CLI/hooks universal (`PreToolUse`/`PostToolUse`/JSON compacto) para cualquier harness (Claude Code, Codex, OpenCode, Cursor) **y** crate `sentinela-core` (más `guardia` portátil) embebido en memoria en `glory-harness-core` (`< 5 ms`, sin overhead de subproceso), **100 % configurable desde `glory-harness`** y con cambio de licencia de `GPL-3.0-only` a `MIT OR Apache-2.0`.

**Orden.** 1) `V0` ya fijada en [`Agente/documentacion/bucle-sentinela-2026-12-25.md`](Agente/documentacion/bucle-sentinela-2026-12-25.md) (baseline del taller). 2) **Bucle de mejora continua (`V<N>`, dos velocidades, skill `bucle-mejora`)** rotando entre salud del taller, desacoplo open-source sin romper config actual, benchmarks frente a competidores e integración configurable en `glory-harness`, respaldado en hitos por `auditar-flujo-taller`, hasta cumplir los umbrales `v1.0`.

**Reglas de medida (todo medible, barato y verificado en binario real):**
- **Fuente única de verdad:** binario real instalado en portátil (`~/bin/sentinela.exe`) y en `dev66` (`~/.local/bin/sentinela`) vía `sentinela self-install` (sha256 verificado), más el perfil público ejecutado sin config de taller (`SENTINELA_CONFIG` vacío en repo temporal).
- **Invariante de no-rotura del taller:** ningún cambio de portabilidad, desacoplo o licencia puede romper `~/.config/sentinela/config.toml`, los subcomandos del taller (`up`, `stop`, `cargo`, `run`, `colab`, `ram`, `self-install`, `docs-sync`, `doctor`, `ruta`, `cola`) ni los hooks/guardia actuales.
- **`canario-v1` (tres niveles):**
  - *Nivel local — perfil taller (coste `0`, `<= 45 s`, obligatorio en toda vuelta de código):* `sentinela cargo test <filtro>` de lo tocado + `sentinela doctor` + `sentinela ruta` + `sentinela config doctor` + `sentinela problemas --proyecto sentinela` + batería fija de `sentinela guardia comprobar` (bloqueos `75` y pasos `0`).
  - *Nivel local — perfil público cero-config (coste `0`, `<= 15 s`, obligatorio al tocar `core`/`alcance`/`cli`/`guardia`):* ejecutar `sentinela check`, `sentinela reglas` y `sentinela guardia comprobar` sobre un repo temporal **sin** `config.toml` de taller verificando cero menciones a `dev66`/`cm-heavy`/`area-trabajo` y `RC` correcto.
  - *Nivel remoto (solo si toca `overflow`/`colab`/`run`/`up`, `<= 90 s`, `<= 0,1 CU`):* 1 smoke controlado en `colab-1` o `colab-gpu` con verificación `sha256`.
- **`bench-vK` + `bench-competidores` (versionado, hito cada 5–8 vueltas):** conserva `bench-v1` (6 latencias `L1..L6` + 5 indicadores reales `T1..T5` + suite completa + `check --all` + `docs-sync`) y suma 5 comparativas externas congeladas (`C1..C5`) frente a **`ast-grep`**, **`oxlint`/`biome`**, **`ruff`**, **`opengrep`** y **`CC Safety Net`/`agent-damage-control`**, más **prueba A/B en `glory-harness`** (`sentinela` ON vs OFF en éxito, AI slop residual, turnos y tokens). Nunca se editan casos congelados; al saturar se promueve `bench-v(K+1)` con regla de poda («entra un caso más discriminante, sale uno saturado»).
- **Presupuesto y filtro anti-hinchazón:** coste `<= 0,2 CU` por vuelta corta; solo dependencias MIT/Apache-2.0/BSD/ISC; prohibido introducir nuevos hardcodeos de máquina/proyecto en `core`/`alcance`/`cli`, romper la configuración vigente del taller, empeorar `> 10 %` latencia o verbosidad en tokens de comandos diarios, escribir en SSD del portátil fuera de `R:`/`C:\tmp`, introducir falsos bloqueos en la guardia o añadir ornamentación pensada solo para humanos.

**Bucle de trabajo (dos velocidades, skill `bucle-mejora`).** Avanza por vueltas acotadas registradas en [`Agente/documentacion/bucle-sentinela-2026-12-25.md`](Agente/documentacion/bucle-sentinela-2026-12-25.md), sin backlog inflado; cada vuelta de código cierra con commit, `push`, `self-install` (si afecta operación diaria) y `sentinela close "sentinela" --tarea V<N>`:
- **Vuelta corta (`V<N>`, 1 foco, 1–2 cambios acotados):**
  1. **Decidir eje (árbol `bucle-mejora` + balance de pilares):** prioridad a bloqueos/esperas críticas del taller, bugs de corrupción o fuga de cuota → regla anti-monocultivo (máx. 2 vueltas seguidas en el mismo eje) → **balance obligatorio cada 4 vueltas** (al menos 1 vuelta de aceleración/fiabilidad del taller y al menos 1 vuelta de portabilidad open-source / competidores / `glory-harness`) → rotar entre los 6 ejes: `taller-y-rendimiento`, `fiabilidad-transporte`, `guardia-y-anti-slop`, `portabilidad-open-source`, `integracion-glory-harness` y `competencia-y-benchmarks`.
  2. **Hipótesis y filtro anti-hinchazón:** fijar evidencia (`archivo:línea`, log o cifra de competidor), delta esperado, comprobación de no-rotura del taller y criterio de reversión antes de editar.
  3. **Implementar y pasar `canario-v1`:** test reproductor + `sentinela check` solo sobre lo tocado + canario local (perfil taller + perfil público si aplica; remoto solo si toca transporte/pool).
  4. **Verificar impacto:** re-medir antes → después; si no mejora, rompe el taller o degrada otro eje, revertir o ajustar antes de cerrar.
  5. **Cerrar y afinar:** registrar commit y deltas en la bitácora (compactando al superar ~35 vueltas), empujar a `origin/main` y añadir a `bench-v(K+1)` cualquier fallo real no cubierto.
- **Hito de contraste (cada 5–8 vueltas acumuladas; vencido tras 15 vueltas desde `V9` → obligatorio justo tras `SG-177`):**
  1. **Correr `bench-vK` + `bench-competidores` (`C1..C5`) + `auditar-flujo-taller` + muestreo de AI slop:** medir latencias y tokens propios y frente a alternativas abiertas (`ast-grep`, `oxlint`/`biome`, `ruff`, `CC Safety Net`), evaluar A/B `glory-harness` (ON vs OFF cuando esté conectado), cruzar logs del taller y auditar commits recientes para cazar slop escapado.
  2. **Investigación y evolución del examen (`bench-v(K+1)`):** revisar técnicas/herramientas abiertas con licencia compatible (parsing rápido, reglas AST/léxicas anti-slop, hooks `PreToolUse`/`PostToolUse`, caching Rust, transporte `zstd`/SSH) y podar casos saturados.
  3. **Revisión estructural:** suite completa, `sentinela check --all`, `sentinela problemas --proyecto sentinela`, auditoría de hardcodeos en capa pública, `Cargo.lock` y sincronía portátil ↔ `dev66`.
  4. **Contraste de madurez `v1.0`:** actualizar la tabla de umbrales en [`Agente/documentacion/bucle-sentinela-2026-12-25.md`](Agente/documentacion/bucle-sentinela-2026-12-25.md).

**Contexto técnico.** Binario único Rust (`crates/sentinela-{core,alcance,infra,taller,cli}`); `sentinela-core` (0 hardcodeos de taller desde `V4`, manifiesto autónomo `V21`, `MIT OR Apache-2.0`) y `sentinela-alcance` (0 referencias) son la base pura ya embebida en `glory-harness` (`V28`/`V29`, `vendor/sentinela-core`); `sentinela-taller`/`infra`/`cli` concentran las referencias de taller que pasan a capa opcional sin romper `~/.config/sentinela/config.toml`. Enrutado del taller: `R:` local → 66 caliente → Colab Pro (`colab-1..2` CPU, `colab-gpu` T4 explícito) → `freestyle-1` → `instabox-1`. Historial en `Agente/documentacion/auditorias/` y `Agente/completados/`.

## Siguiente bloque

- **V27 cerrada (hito de contraste, medición base):** `bench-v1` `L1 22,7 ms`, `L2 58,7 ms`, `L3 vivo 6388,4 ms`/`caché 2869,1 ms`, `L4 197,9 ms`, `L5 292,7 ms`, `L6 2222,5 ms`; `bench-competidores` `C1 48,7 ms` vs `ast-grep 23,8`/`ruff 32,5`, `C2 8` vs `5`/`1`, `C3 2499 B` vs `8029`/`794`, `C4 19,4 ms`; `check --all` OK, `docs-sync` OK, `doctor 21/0`; faltan `oxlint`/`biome`/`opengrep`/`CC Safety Net`, `C5` A/B y auditoría de flujo completa.
- **V28 cerrada (hito de contraste, competidores JS/TS):** `bench-competidores` mide `oxlint 1.99.0` y `biome 2.6.12` además de `ast-grep`/`ruff`; `C1 sentinela 164,9 ms` vs `ast-grep 33,4`/`ruff 42,9`/`oxlint 175,3`/`biome 189,4`; `C2 8` vs `5`/`1`/`1`/`3`; `C3 2487 B` vs `8029`/`794`/`695`/`1083`; `C4 53,6 ms`; `sentinela test --completa` OK (345 pruebas, 142 s); `sentinela close` OK.
- **V29 — completar hito de contraste:** `opengrep`/`semgrep` y `CC Safety Net`/`agent-damage-control`, `C5` A/B en `glory-harness` sobre `bench-v2` (sincronizando `vendor/sentinela-core`), `auditar-flujo-taller` post-`V22` y muestreo de AI slop.
- **Después (`V30+`):** `SG-171` (residual operativo), `SG-176` (Kaggle GPU manual) y resto de `P2`/`P5` (adaptador CLI/hooks universal para harnesses externos).

## Pendientes

- [ ] `SG-171` — **Cerrar limpieza operativa del taller (resto de `SG-171`).** Docs, `config.toml` y prueba `ya-arriba` quedaron cerrados en `V20`; falta resolver puerto `3108` (`WANDORIUS` + `cap-rust`), deriva `4190` (`../PROYECTO TASKS/.env.example`), PID ajeno `25920` (`WANDORI-OS`) y `mutagen-agent` ociosos. · origen: [auditoría 2026-12-25 noche](Agente/documentacion/auditorias/auditoria-flujo-2026-12-25-noche.md) · prioridad: alta · urgencia: alta
- [ ] `SG-176` — **Añadir soporte explícito a Kaggle GPU solo para entrenamientos y lotes largos estables.** Subcomando manual `sentinela kaggle doctor|push|status|output` en capa `[taller]` opt-in usando `~/.kaggle/access_token` (nunca en la cascada automática de `sentinela cargo`/`test`), registro en `motores.log` y nota clara en `AGENTS*.md`/`sentinela ruta`/`--help` para que los agentes lo elijan a mano en entrenamientos ML o corridas largas desatendidas (9–12 h sin cortes). Criterio de hecho: `canario-v1` (taller + perfil público) en verde y prueba real `push → status → output` con SHA-256 verificado. · prioridad: media · urgencia: normal · plan: `Agente/planes/plan-soporte-kaggle-gpu-2026-12-26.md`

## Bloqueos

- `SG-175` — Bug externo de Capy en operaciones `execution: background` (reporte demorado decenas de minutos aunque el comando termine en segundos, visto 2026-12-26); mitigación local ya aplicada en `AGENTS.md` §0 (primer plano con timeout acotado). Desbloqueo: corrección en Capy.
- La VPS 89 está fuera de servicio desde el 2026-12-14; no se reabre sin decisión de la usuaria.
- `SG-142` P2 (ensamblar el build web en remoto) pendiente de decisión de la usuaria; el commit `a70f070` de `plugin-base` sigue local por WIP ajeno.
- `SG-130` residual P3: quedan WANDORI-OS, PROYECTO TASKS, templates glory y perfiles/duplicados; desbloqueo por cada sesión dueña.

## Planes activos

- `Agente/planes/plan-soporte-kaggle-gpu-2026-12-26.md` — `SG-176` — soporte manual/explícito a Kaggle GPU en capa `[taller]` solo para entrenamientos IA y corridas largas estables (fuera de la cascada de `cargo`).
- Bucle continuo general en [`Agente/documentacion/bucle-sentinela-2026-12-25.md`](Agente/documentacion/bucle-sentinela-2026-12-25.md) bajo la skill `bucle-mejora`.
