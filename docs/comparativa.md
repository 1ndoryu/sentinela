# Comparativa con otras herramientas

Qué mide `sentinela` frente a otras herramientas, cómo se mide y qué no se puede concluir.
La metodología se fijó en `SG-201`; las cifras definitivas se publican en `SG-197` (hito de
contraste).

## Qué se compara (y qué no)

`scripts/bench/bench_competidores.py` mide cuatro cosas sobre un corpus congelado
(`scripts/bench/fixtures/corpus`) y un A/B de agente que vive en `glory-harness`:

| Código | Qué mide | Contra qué | Unidad |
|---|---|---|---|
| `C1` | Latencia de un análisis completo del corpus | `ast-grep`, `ruff`, `oxlint`, `biome`, `opengrep`, `semgrep` | ms (mediana de 3) |
| `C2` | Hallazgos sobre el mismo corpus | las mismas herramientas | nº de hallazgos |
| `C3` | Tamaño de la salida JSON | las mismas herramientas | bytes |
| `C4` | Latencia de la guardia ante un comando peligroso (`cargo build`) | `CC Safety Net`, `agent-damage-control` | ms (mediana de 10) |
| `C5` | A/B de un agente con `sentinela` opt-in ON frente a OFF | `glory-harness` | pass@1, tokens, llamadas, segundos |

**Lo que no se compara:** la calidad de las reglas más allá del corpus (cada herramienta tiene su
catálogo y su criterio), la cobertura de lenguajes, la facilidad de instalación, el coste de
mantener las reglas ni el rendimiento con proyectos grandes. `C2` cuenta hallazgos, no aciertos:
un número mayor no es mejor por sí mismo. `C1` mide el proceso completo (arranque incluido) en un
portátil Windows con las herramientas instaladas en local, no en un servidor dedicado.

## Metodología

Reglas fijadas antes de medir; si una medición las incumple, no se publica como resultado.

1. **Pre-registro.** El corpus, las tareas, las métricas y el veredicto esperado se escriben
   antes de correr el bench. Cambiar el corpus o la métrica después de ver los números obliga a
   declararlo como exploración, no como confirmación.
2. **Holdout.** Cuando el conjunto de tareas lo permita, una parte no se toca hasta el hito; si
   el conjunto es demasiado pequeño (6 tareas), se declara que no hay holdout y el resultado se
   marca como exploratorio.
3. **Grading independiente.** El resultado de una tarea lo decide el `grade` de la tarea
   (`glory-harness`), no el modelo ni `sentinela`. El agente no puede aprobar su propio trabajo.
4. **Aislar el timing.** Las latencias (`C1`, `C4`) se miden con el corpus copiado a un
   directorio temporal, con la misma máquina y el mismo binario para todos los competidores; se
   reporta la mediana de 3 (10 en `C4`) y no el mejor caso.
5. **Coste y tokens.** `C5` publica tokens de prompt, de compleción y de caché, llamadas,
   herramientas y segundos, con el delta y el ratio ON/OFF de cada uno. Una mejora de pass@1 que
   sube el coste no es una mejora gratis: se publica con su coste al lado.
6. **Ganancias y pérdidas por tarea.** No basta la media: `ganancias_perdidas` lista las tareas
   que pasan con `sentinela` y fallaban sin él (ganancias) y las que fallan con `sentinela` y
   pasaban sin él (pérdidas), con el neto. Si el JSON de origen no trae detalle por tarea, el
   campo queda en `null` y solo se publica el neto de agregados (`on.pasan - off.pasan`).
7. **Perfiles por modelo.** Cada A/B se publica como un perfil propio (modelo, proveedor, nivel
   de razonamiento, fecha, tareas): el mismo `sentinela` puede ganar con un modelo y perder con
   otro, y promediarlos esconde la regresión.
8. **Publicar nulos y regresiones.** Un empate, un resultado nulo o una regresión se publican
   igual que una mejora, con el mismo tamaño y en la misma tabla. El veredicto (`mejora`,
   `empate`, `regresion`, `sin-datos`) sale del neto de pass@1, no de la narrativa.
9. **Una repetición no es una conclusión.** El A/B de `C5` es a 1 repetición por tarea: sirve
   para detectar señales, no para afirmar superioridad. Cualquier afirmación pública se limita a
   lo medido, con el tamaño de muestra al lado.

## Cómo se recogen los datos

`scripts/bench/bench_competidores.py` escribe un JSON con:

- `C1_*`, `C2_*`, `C3_*`, `C4_*`: latencia, código de salida, bytes y hallazgos por herramienta;
  una herramienta ausente se informa como `{"ausente": ruta}` y no se inventa su número.
- `C5_glory_harness`: el perfil principal (`ab_sentinela`) con `off`, `on`, `ganancias_perdidas`,
  `neto`, `veredicto` y `coste` (delta y ratio ON/OFF de pass@1, tokens, llamadas y tiempo).
- `C5_perfiles`: todos los perfiles A/B de `bench_v2` (`ab_sentinela*`), cada uno con su modelo,
  proveedor, razonamiento, veredicto y coste.
- `perfil_corrida`: fecha, host, plataforma, CPU, versión de `sentinela` y commit con que se midió.
- `comparacion_baseline`: delta contra `scripts/bench/baseline_competidores.json`.

Las pruebas de las funciones de comparación viven en `scripts/bench/pruebas_bench_competidores.py`
(`python3 scripts/bench/pruebas_bench_competidores.py`, sin herramientas externas).

## Resultados

### C1..C4 — línea base 2026-12-27 (V55)

Medición única en el portátil (Windows x86_64) con las herramientas locales; pendiente de
re-medición con versiones y hardware registrados en `SG-197`. En `C1` y `C3` gana el menor
número; `C2` cuenta hallazgos y no ordena.

| Herramienta | `C1` ms | `C2` hallazgos | `C3` bytes |
|---|---:|---:|---:|
| `sentinela` | 78,3 | 8 | 2 487 |
| `ast-grep` | 31,5 | 5 | 8 029 |
| `ruff` | 32,3 | 1 | 794 |
| `oxlint` | 139,3 | 1 | 694 |
| `biome` | 114,5 | 3 | 1 083 |
| `opengrep` | 12 143,7 | 2 | 4 766 |
| `semgrep` | 7 324,8 | 2 | 4 949 |

| Guardia (`C4`) | ms |
|---|---:|
| `sentinela guardia` | 16,4 |
| `agent-damage-control` | 165,7 |
| `CC Safety Net` | 399,2 |

`sentinela` pierde en latencia frente a `ast-grep` y `ruff` (2,5× y 2,4× más lento) y gana en
tamaño de salida frente a todas menos `ruff`, `oxlint` y `biome`. La guardia es la más rápida de
las tres medidas.

### C5 — A/B por perfil de modelo

Datos de `glory-harness/scripts/bench/datos/glory_harness.json` (2026-12-27, 6 tareas, 1
repetición por tarea). Sin detalle por tarea en el JSON de origen: `ganancias_perdidas` es
`null` y el neto es la diferencia de agregados.

| Perfil | Modelo | Razonamiento | OFF | ON | Neto | Veredicto | Tokens prompt ON/OFF | Llamadas ON/OFF |
|---|---|---|---:|---:|---:|---|---:|---:|
| `ab_sentinela` | `deepseek-v4-flash` (deepseek) | medium | 3/6 | 5/6 | +2 | mejora | 1 197 546 / 1 848 977 (−35 %) | 139 / 229 |
| `ab_sentinela_v42` | `hy4-flash` (opencode-go) | none | 3/6 | 2/6 | −1 | regresión | 1 145 939 / 816 971 (+40 %) | 134 / 100 |

## Resultados nulos y regresiones

- **Regresión (`ab_sentinela_v42`, `hy4-flash`):** con `sentinela` ON el agente pasa 2/6 frente a
  3/6 sin él, gasta 40 % más de tokens de prompt y hace 34 llamadas más. Es el mismo binario que
  mejora con `deepseek-v4-flash`: el efecto depende del modelo y no se puede presentar como una
  mejora general.
- **Nulo:** no hay todavía ninguna medición con detalle por tarea que permita separar ganancias de
  pérdidas; hasta que `SG-197` lo mida, el neto publicado es de agregados.
- **Sin datos:** `C5` a 1 repetición por tarea no permite intervalo de confianza; cualquier
  diferencia de ±1 tarea es ruido.

## Límites

- El preprint de Modulator que motivó esta metodología (no revisado por pares, 28 tareas, 3
  ejecuciones por tarea) se cita como señal, no como verdad establecida.
- El corpus de `C1..C4` es pequeño y congelado: mide latencia y tamaño de salida, no precisión.
- `C5` mide un agente con un modelo concreto en un harness concreto (`glory-harness`); no
  extrapola a otros modelos, harnesses ni tareas.
- Las cifras de `C1..C4` son de un portátil Windows; `SG-197` las re-mide en el taller con
  versiones y hardware registrados.

## Cómo reproducir

```bash
python3 scripts/bench/pruebas_bench_competidores.py
python3 scripts/bench/bench_competidores.py --out /tmp/bench.json
python3 scripts/bench/bench_v1.py --out /tmp/bench-v1.json
```

`--bin`, `--tools`, `--node-tools`, `--ruff`, `--semgrep`, `--agent-damage-control`,
`--glory-json`, `--baseline` y `--raiz` cambian las rutas; por defecto apuntan a las del
portátil. En `SG-197` se corren en el taller con las herramientas instaladas allí.

## Estado

- `SG-201` (esta metodología): hecho — `bench_competidores.py` publica ganancias/pérdidas,
  coste/tokens y perfiles por modelo, y este documento fija las reglas.
- `SG-197` (hito de contraste): pendiente — re-medir `C1..C5`, registrar versiones y hardware,
  actualizar `baseline_competidores.json` si cambia y enlazar esta página desde `README.md`.
