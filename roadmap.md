# Roadmap — sentinela

**Objetivo.** Consolidar `sentinela` (`beta 0.1.0` → `1.0`) sobre **dos pilares de igual prioridad**:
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

**Bucle de trabajo (dos velocidades, skill `bucle-mejora` + `bucles-paralelos`).** Vueltas acotadas registradas en [`Agente/documentacion/bucle-sentinela-2026-12-25.md`](Agente/documentacion/bucle-sentinela-2026-12-25.md), sin backlog inflado; cada vuelta de código cierra con commit, `push`, `self-install` (si afecta operación diaria) y `sentinela close "sentinela" --tarea V<N>`. **WIP autónomo (cero paradas):** `roadmap.md`/`Agente/**` sucios no bloquean (se absorben y commitean por archivo); WIP de código `> 2 h` se adopta o pasa a `rescate/<tema>`; WIP `< 2 h` se resuelve con `git worktree` en `C:\tmp\wt-*` o rotando de eje:
- **Vuelta corta (`V<N>`, 1 foco, 1–2 cambios acotados):**
  1. **Decidir eje (árbol `bucle-mejora` + mandato de `## Pendientes` + balance de pilares):** bloqueos/esperas críticas del taller, bugs de corrupción o fuga de cuota → anti-monocultivo (máx. 2 vueltas seguidas en el mismo eje) → **tareas accionables de `## Pendientes` (sin bloqueo externo/humano) por delante de §4**, cerrando su ID en la misma vuelta (o por fases) → **balance cada 4 vueltas** (1 de taller y 1 de portabilidad/competidores/`glory-harness`) → rotar entre los 6 ejes de §2 de la bitácora.
  2. **Hipótesis y filtro anti-hinchazón:** fijar evidencia (`archivo:línea`, log o cifra de competidor), delta esperado, comprobación de no-rotura del taller y criterio de reversión antes de editar.
  3. **Implementar y pasar `canario-v1`:** test reproductor + `sentinela check` solo sobre lo tocado + canario local (perfil taller + perfil público si aplica; remoto solo si toca transporte/pool).
  4. **Verificar impacto:** re-medir antes → después; si no mejora, rompe el taller o degrada otro eje, revertir o ajustar antes de cerrar.
  5. **Cerrar y afinar:** registrar commit y deltas en la bitácora (compactando al superar ~35 vueltas), empujar a `origin/main` y añadir a `bench-v(K+1)` cualquier fallo real no cubierto.
- **Hito de contraste (cada 5–8 vueltas acumuladas; vencido → obligatorio, hoy `SG-197`):**
  1. **Correr `bench-vK` + `bench-competidores` (`C1..C5`) + `auditar-flujo-taller` + muestreo de AI slop:** latencias y tokens propios y frente a alternativas abiertas, A/B `glory-harness` (ON vs OFF), logs del taller y auditoría de commits recientes para cazar slop.
  2. **Investigación y evolución del examen (`bench-v(K+1)`):** revisar técnicas/herramientas abiertas con licencia compatible (parsing rápido, reglas AST/léxicas anti-slop, hooks `PreToolUse`/`PostToolUse`, caching Rust, transporte `zstd`/SSH) y podar casos saturados.
  3. **Revisión estructural:** suite completa, `sentinela check --all`, `sentinela problemas --proyecto sentinela`, auditoría de hardcodeos en capa pública, `Cargo.lock` y sincronía portátil ↔ `dev66`.
  4. **Contraste de madurez `v1.0`:** actualizar la tabla de umbrales en [`Agente/documentacion/bucle-sentinela-2026-12-25.md`](Agente/documentacion/bucle-sentinela-2026-12-25.md).
- **Frente de investigación (1 vuelta cada 8 vueltas y en cada hito de contraste):** vuelta `V<N>` de solo docs en `competencia-y-benchmarks` (sin `crates/` ni `sentinela.toml`, sin builds/GPU/Colab, ≤45 min): revisa 1 fuente (Modulator, `ast-grep`, `opengrep`/`semgrep`, `oxlint`/`biome`, `ruff`, `CC Safety Net`, `agent-damage-control`…), actualiza su MD en `Agente/documentacion/investigacion/` (README + 1 MD/fuente ≤18.000 chars) y deriva 0–3 tareas `SG-xxx` con eje, hipótesis medible, coste y reversión; lo descartado queda en el MD. No añade ejes ni comandos nuevos.

**Contexto técnico.** Binario único Rust (`crates/sentinela-{core,alcance,infra,taller,cli}`); `sentinela-core` (0 hardcodeos, `MIT OR Apache-2.0`) y `sentinela-alcance` son la base pura embebida en `glory-harness` (`V28`/`V29`, `vendor/sentinela-core`); `sentinela-taller`/`infra`/`cli` concentran las referencias de taller (capa opcional) sin romper `~/.config/sentinela/config.toml`. Enrutado: `R:` local → 66 caliente → Colab Pro (`colab-1..6` CPU; GPU opt-in) → `freestyle-1` → `instabox-1`. Historial en `Agente/documentacion/auditorias/` y `Agente/completados/`.

## Siguiente bloque

- **Después** V105 (SG-194). Próximo: `SG-195` (`sentinela` sin `Agente/` + historial) y `SG-196`..`SG-198`.

## Pendientes

- [ ] `SG-195` — **Quitar `Agente/` de `sentinela` (repo del bucle, al final) y reescribir su historial.** `git rm -r --cached Agente` + `.gitignore`, commit; backup verificado (SG-192), reescritura (`filter-repo`/`filter-branch`), `git log --all -- Agente` vacío, `git fsck` OK, force-push `--force-with-lease`, resetear `main` local y réplicas; `problemas --proyecto sentinela` OK. · prioridad: alta · F5.
- [ ] `SG-196` — **README en inglés y skill en inglés.** `README.en.md` concisa (~8-10k chars) enlazada desde `README.md`; `skills/sentinela/SKILL.en.md` enlazada desde la skill ES; `sentinela check` docs OK. · prioridad: media · F6.
- [ ] `SG-201` — **Metodología de comparativa para `SG-197` (de `investigacion/modulator-2026-12-28.md`).** Añadir a `bench_competidores.py` ganancias/pérdidas y perfiles por modelo, y el esqueleto de `docs/comparativa.md`: publicar nulos y regresiones, coste/tokens y ganancias/pérdidas por tarea (no solo medias). · prioridad: alta · F6.
- [ ] `SG-197` — **Hito de contraste y comparativa pública.** Instalar en `dev66` las herramientas del bench que falten (o montar `R:`), correr `bench_v1.py` + `bench_competidores.py` (`C1..C5`, con `--baseline`), registrar versiones/hardware, actualizar `baseline_competidores.json` si cambia, publicar `docs/comparativa.md` (tabla honesta gana/pierde) enlazada desde README; no afirmar superioridad fuera de lo medido; metodología `SG-201`. · prioridad: alta · F6.
- [ ] `SG-198` — **Lanzamiento `v1.0.0`.** Bump `Cargo.toml` `0.1.0` → `1.0.0`, `sentinela test --completa`, `self-install`, tag `v1.0.0`, release con binarios Linux/Windows, verificar descarga + `--version` = `1.0.0` + `check`, badge release y checklist final (CI verde, sin `Agente/` en públicos, respaldo, regla, comparativa, docs ES/EN); `sentinela close` y `goal.record`. · prioridad: alta · F7.
- [ ] `SG-199` — **Gate en `finish` (Stop hook) para Claude Code/Codex/OpenCode.** `sentinela hook stop-claude`/`stop-codex`/`stop-opencode`: si hay cambios sin sello vigente o `check --solo-nuevo` falla sobre la revisión actual, rechazar el finish con el motivo y el comando exacto; reutiliza `Huella`/`cache::leer`/`hook verificar`; pruebas y docs. · prioridad: media · post-v1.0.0 · investigación.
- [ ] `SG-200` — **`archivo-truncado` + `edit-mismatch`/`missing-path` (de Modulator).** Regla estática `archivo-truncado` en `sentinela-core` (JSON inválido; llaves/cadenas/comentarios abiertos en Rust/TS/JS/Python/Go; excluir `.jsx/.tsx/CSS/YAML/TOML`; >256 KiB no) y hook PostToolUse que, si un edit falla, devuelva las líneas numeradas alrededor del objetivo (≤2 KiB) o las cercanas si falta la ruta; pruebas y docs. · prioridad: media · post-v1.0.0 · investigación.

## Bloqueos

## Planes activos

- [Plan de lanzamiento de la primera versión estable (`v1.0.0`)](Agente/planes/plan-lanzamiento-v1-2026-12-28.md) — cara pública (CI, release, metadatos), `docs/` y limpieza, respaldo verificado de `Agente/`, regla `carpeta-agente`, reescritura de historial de repos públicos, README/skill en inglés, superioridad medida y release `v1.0.0`.
- Bucle continuo general en [`Agente/documentacion/bucle-sentinela-2026-12-25.md`](Agente/documentacion/bucle-sentinela-2026-12-25.md) bajo la skill `bucle-mejora`.
- Frente de investigación en [`Agente/documentacion/investigacion/`](Agente/documentacion/investigacion/README.md) — 1 vuelta cada 8 vueltas y en cada hito de contraste.
