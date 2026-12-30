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
- **Hito de contraste (cada 5–8 vueltas acumuladas; vencido → obligatorio; último: H134 en V134):** 1) `bench-vK` + `bench-competidores` (`C1..C5`) + `auditar-flujo-taller` + muestreo de AI slop (latencias y tokens propios y frente a alternativas abiertas, A/B `glory-harness` ON vs OFF, logs del taller y auditoría de commits recientes); 2) evolución del examen (`bench-v(K+1)`): técnicas/herramientas abiertas con licencia compatible (parsing rápido, reglas AST/léxicas anti-slop, hooks `PreToolUse`/`PostToolUse`, caching Rust, transporte `zstd`/SSH) y podar casos saturados; 3) revisión estructural: suite completa, `sentinela check --all`, `sentinela problemas --proyecto sentinela`, hardcodeos en capa pública, `Cargo.lock` y sincronía portátil ↔ `dev66`; 4) contraste de madurez `v1.0`: actualizar la tabla de umbrales en la bitácora.

**Contexto técnico.** Binario único Rust (`crates/sentinela-{core,alcance,infra,taller,cli}`); `sentinela-core` (0 hardcodeos, `MIT OR Apache-2.0`) y `sentinela-alcance` son la base pura embebida en `glory-harness` (`vendor/sentinela-core`); `sentinela-taller`/`infra`/`cli` concentran lo de taller (capa opcional) sin romper `~/.config/sentinela/config.toml`. Enrutado: `R:` local → 66 → Colab Pro (`colab-1..6`, tope `max_activas` 2; GPU opt-in) → `freestyle-1` → `instabox-1`. Historial en `Agente/documentacion/auditorias/` y `Agente/completados/`.

## Siguiente bloque

- **Prioridad máxima (`SG-210`, `V119+`):** fases `SG-210a`..`SG-210g` del [plan de guardia mecánica](Agente/planes/plan-guardia-mecanica-bucles-2026-12-29.md). V136 cerró `SG-219`; `SG-210g` (F7) sigue a la espera de activar `[respaldo_docs]`; siguiente `SG-213` (en `gh/py-core` del bucle de glory-harness) y `SG-210`.
- **Pendiente de Wan (`SG-211` P2):** añadir el plugin Capy `sentinela-guardia` (revisión `/settings/mcp/add/01MB2NYSHHKH0AHWPAH2C0QEJK`, «Only me») y probar el bloqueo en un hilo nuevo; el código, tests y smoke local ya están en `a77f128` + `c39af96`.

## Pendientes

- [ ] `SG-210` — **Guardia mecánica de protocolo, bucles, privacidad de `Agente/`+`roadmap.md`, tamaño de skills/`AGENTS*.md` y respaldo en GitHub.** Plan [plan-guardia-mecanica-bucles-2026-12-29.md](Agente/planes/plan-guardia-mecanica-bucles-2026-12-29.md) (7 fases; F1 V117 `8472ebe`, F2 V119 `5ae5da9`, F3 V120 `f1b1ba0`, F4 V122 `aa356da`, F5 V123 `31c59e1`/`4ac435f`, F6 V124 `5165712`, F7 V125 `9af0286` (falta activar `[respaldo_docs]`; plan sin archivar): hecho cuando el DoD esté verde y el plan archivado. · prioridad: alta · urgencia: inmediata · guardia-y-anti-slop.
- [ ] `SG-213` — **Hook de edición con sentinela para Python (`Lenguaje::Py`) y aviso compacto al editar.** Plan [plan-hook-edicion-python-2026-12-29.md](Agente/planes/plan-hook-edicion-python-2026-12-29.md): `.py` como fuente (`#`, cadenas triples, `def`/`class` por indentación), `except` en `error-enmascarado`/`error-silenciado`, `codigo-incompleto` con `#`; sync del vendor en `glory-harness` y A/B con `GLORY_SENTINELA=1` en `bench-v2`. **Paralelo (`bucles-paralelos`):** el bucle de `glory-harness` puede hacer fases de `crates/sentinela-core/` en worktree `gh/<tema>`; revisar si existe rama `gh/*` antes de arrancarla aquí. · prioridad: media · guardia-y-anti-slop.

- [ ] `SG-220` — **Falso negativo de `ui-input-numerico-crudo`: la primitiva exenta sin el componente del sistema.** Visto el 2026-12-30 en `separador-vst` (SV-48): su `primitivas/Deslizador.tsx` es un envoltorio pelado del `<input type="range">` nativo; la regla lo exime por vivir en `primitivas/` y el gate queda verde aunque el control no usa el componente/estilo del sistema (range nativo azul en «Elegir tramo»). Hecho cuando la regla (o una nueva) detecte la primitiva que no delega en el componente del sistema, con prueba, o cuando el criterio de exención quede documentado como deliberado. Nota 2026-12-30: el caso del Separador (SV-48) quedó resuelto al reimplementar su `Deslizador` con el trazo del sistema, sin `input` nativo; la detección genérica de la regla sigue pendiente. · prioridad: baja · urgencia: baja · guardia-y-anti-slop.

## Bloqueos

- Retiro de `roadmap.md` del árbol e historial de los repos públicos (como `SG-194`/`SG-195`): requiere respaldo verificado y autorización explícita para `--force-with-lease`.

## Planes activos

- `Agente/planes/plan-guardia-mecanica-bucles-2026-12-29.md` — `SG-210` — guardia mecánica de protocolo, bucles, skills/`AGENTS*.md` y respaldo en GitHub (fases `SG-210a`..`SG-210g`).
- `Agente/planes/plan-hook-edicion-python-2026-12-29.md` — `SG-213` — hook de edición para Python (`Lenguaje::Py` en `sentinela-core`, `except`, vendor y A/B en `bench-v2`).
- Bucle continuo general en [`Agente/documentacion/bucle-sentinela-2026-12-25.md`](Agente/documentacion/bucle-sentinela-2026-12-25.md) bajo la skill `bucle-mejora`.
- Frente de investigación en [`Agente/documentacion/investigacion/`](Agente/documentacion/investigacion/README.md) — 1 vuelta cada 8 vueltas y en cada hito de contraste.
