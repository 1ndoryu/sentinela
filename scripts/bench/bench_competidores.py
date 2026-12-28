#!/usr/bin/env python3
"""bench-competidores: C1..C4 sobre corpus congelado y C5 (A/B de glory-harness) por perfil de modelo.

Las herramientas ausentes se informan como `ausente`; las mejoras, los empates y las regresiones
se publican igual (metodología en `docs/comparativa.md`).
"""


import argparse
import json
import os
import platform
import re
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from datetime import date
from pathlib import Path


def correr(comando, cwd, env=None, timeout=120):
    inicio = time.perf_counter()
    proceso = subprocess.run(comando, cwd=cwd, env=env, capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=timeout)
    ms = (time.perf_counter() - inicio) * 1000
    return {"ms": round(ms, 1), "rc": proceso.returncode, "bytes": len(proceso.stdout.encode("utf-8")), "stdout": proceso.stdout, "stderr": proceso.stderr}


def medir(comando, cwd, env=None, repeticiones=3):
    corridas = [correr(comando, cwd, env) for _ in range(repeticiones)]
    return {
        "ms": round(statistics.median([c["ms"] for c in corridas]), 1),
        "rc": corridas[-1]["rc"],
        "bytes": corridas[-1]["bytes"],
        "stdout": corridas[-1]["stdout"],
        "stderr": corridas[-1]["stderr"],
    }


def medir_stdin(comando, cwd, entrada, repeticiones=10):
    corridas = []
    for _ in range(repeticiones):
        inicio = time.perf_counter()
        proceso = subprocess.run(
            comando, cwd=cwd, input=entrada, capture_output=True, text=True,
            encoding="utf-8", errors="replace", timeout=120,
        )
        corridas.append({
            "ms": (time.perf_counter() - inicio) * 1000,
            "rc": proceso.returncode,
            "bytes": len(proceso.stdout.encode("utf-8")),
        })
    return {
        "ms": round(statistics.median([c["ms"] for c in corridas]), 1),
        "rc": corridas[-1]["rc"],
        "bytes": corridas[-1]["bytes"],
    }


def version_git(ruta):
    actual = ruta if ruta.is_dir() else ruta.parent
    for padre in [actual, *actual.parents]:
        if (padre / ".git").exists():
            try:
                proceso = subprocess.run(
                    ["git", "-C", str(padre), "rev-parse", "--short", "HEAD"],
                    capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=10,
                )
                if proceso.returncode == 0:
                    return proceso.stdout.strip()
            except (OSError, subprocess.SubprocessError):
                pass
            break
    return "presente"


def comparar(resultados, base):
    comparacion = {}
    for clave, valor in base.items():
        if clave not in resultados:
            continue
        actual = resultados[clave]
        if isinstance(valor, dict) and isinstance(actual, dict):
            if "ms" in valor and "ms" in actual:
                delta = round(actual["ms"] - valor["ms"], 1)
                pct = round(delta / valor["ms"] * 100, 1) if valor["ms"] else None
                comparacion[clave] = {
                    "ms_base": valor["ms"],
                    "ms_actual": actual["ms"],
                    "delta_ms": delta,
                    "pct": pct,
                }
            elif "on" in valor and "on" in actual and isinstance(valor["on"], dict):
                comparacion[clave] = {
                    "on_pasan_base": valor["on"].get("pasan"),
                    "on_pasan_actual": actual["on"].get("pasan"),
                    "off_pasan_base": valor.get("off", {}).get("pasan"),
                    "off_pasan_actual": actual.get("off", {}).get("pasan"),
                }
        elif isinstance(valor, (int, float)) and isinstance(actual, (int, float)):
            comparacion[clave] = {"base": valor, "actual": actual, "delta": actual - valor}
    return comparacion


CAMPOS_C5 = (
    "pasan", "total", "pass@1", "tokens_prompt", "tokens_complecion",
    "tokens_cache", "cache_ratio", "llamadas", "tools", "tiempo_s",
)


def partir_modelo(texto):
    """`deepseek-v4-flash (deepseek)` -> (`deepseek-v4-flash`, `deepseek`)."""
    if not isinstance(texto, str) or not texto.strip():
        return "desconocido", "desconocido"
    limpio = texto.strip()
    if limpio.endswith(")") and "(" in limpio:
        corte = limpio.rindex("(")
        return limpio[:corte].strip() or "desconocido", limpio[corte + 1:-1].strip() or "desconocido"
    return limpio, "desconocido"


def razonamiento_de_nota(nota):
    """Nivel de razonamiento que declara la nota del A/B (`razonamiento medium`, `--razonamiento none`)."""
    if not isinstance(nota, str):
        return "desconocido"
    coincide = re.search(r"razonamiento\s+([a-z]+)", nota)
    return coincide.group(1) if coincide else "desconocido"


def normalizar_por_tarea(detalle):
    """Acepta `{tarea: {off, on}}` o `[{tarea, off, on}]`; devuelve `(off, on)` o `(None, None)`."""
    off, on = {}, {}
    if isinstance(detalle, dict):
        for tarea, par in detalle.items():
            if isinstance(par, dict) and "off" in par and "on" in par:
                off[str(tarea)] = bool(par["off"])
                on[str(tarea)] = bool(par["on"])
    elif isinstance(detalle, list):
        for fila in detalle:
            if isinstance(fila, dict) and {"tarea", "off", "on"} <= set(fila):
                off[str(fila["tarea"])] = bool(fila["off"])
                on[str(fila["tarea"])] = bool(fila["on"])
    return (off, on) if off else (None, None)


def ganancias_perdidas(off, on):
    """Por tarea: ganancia = off falla y on pasa; pérdida = off pasa y on falla; neto = ganancias - pérdidas."""
    if not isinstance(off, dict) or not isinstance(on, dict):
        return None
    ganancias, perdidas, empates = [], [], []
    for tarea in sorted(set(off) & set(on)):
        if not off[tarea] and on[tarea]:
            ganancias.append(tarea)
        elif off[tarea] and not on[tarea]:
            perdidas.append(tarea)
        else:
            empates.append(tarea)
    return {
        "ganancias": ganancias,
        "perdidas": perdidas,
        "empates": empates,
        "neto": len(ganancias) - len(perdidas),
        "comparadas": len(ganancias) + len(perdidas) + len(empates),
    }


def delta_campo(off, on, clave):
    """Delta y ratio on/off de un campo numérico; `None` si falta en alguno de los dos lados."""
    a, b = off.get(clave), on.get(clave)
    if not isinstance(a, (int, float)) or not isinstance(b, (int, float)):
        return None
    return {"off": a, "on": b, "delta": round(b - a, 4), "ratio": round(b / a, 4) if a else None}


def coste_tokens(off, on):
    """Coste del A/B en tokens, llamadas, tiempo y pass@1 (delta y ratio on/off)."""
    claves = ("pass@1", "tokens_prompt", "tokens_complecion", "tokens_cache", "llamadas", "tiempo_s")
    return {clave: delta_campo(off, on, clave) for clave in claves}


def veredicto(off, on, gp):
    """`mejora`, `regresion`, `empate` o `sin-datos` según el neto de pass@1 (por tarea si hay detalle)."""
    if gp is not None:
        neto = gp["neto"]
    else:
        a, b = off.get("pasan"), on.get("pasan")
        if not isinstance(a, int) or not isinstance(b, int):
            return "sin-datos"
        neto = b - a
    if neto > 0:
        return "mejora"
    if neto < 0:
        return "regresion"
    return "empate"


def resumen_ab(clave, ab):
    """Un perfil A/B de glory-harness: agregados, ganancias/pérdidas por tarea, coste y veredicto."""
    off = ab.get("off") if isinstance(ab.get("off"), dict) else {}
    on = ab.get("on") if isinstance(ab.get("on"), dict) else {}
    detalle = ab.get("por_tarea") or ab.get("detalle") or ab.get("tareas_detalle")
    off_tarea, on_tarea = normalizar_por_tarea(detalle)
    gp = ganancias_perdidas(off_tarea, on_tarea) if off_tarea else None
    modelo, proveedor = partir_modelo(ab.get("modelo"))
    pasan_off, pasan_on = off.get("pasan"), on.get("pasan")
    if gp:
        neto = gp["neto"]
    elif isinstance(pasan_off, int) and isinstance(pasan_on, int):
        neto = pasan_on - pasan_off
    else:
        neto = None
    return {
        "clave": clave,
        "fecha": ab.get("fecha"),
        "modelo": modelo,
        "proveedor": proveedor,
        "razonamiento": razonamiento_de_nota(ab.get("nota")),
        "tareas": ab.get("tareas"),
        "off": {k: off.get(k) for k in CAMPOS_C5},
        "on": {k: on.get(k) for k in CAMPOS_C5},
        "ganancias_perdidas": gp,
        "neto": neto,
        "veredicto": veredicto(off, on, gp),
        "coste": coste_tokens(off, on),
    }


def version_sentinela(binario, cwd):
    """Primera línea de `sentinela --version`, o `desconocida`."""
    try:
        proceso = subprocess.run(
            [binario, "--version"], cwd=cwd, capture_output=True, text=True,
            encoding="utf-8", errors="replace", timeout=30,
        )
        if proceso.returncode == 0 and proceso.stdout.strip():
            return proceso.stdout.strip().splitlines()[0]
    except (OSError, subprocess.SubprocessError):
        pass
    return "desconocida"


def perfil_corrida(binario, raiz):
    """Hardware, fecha, commit y versión del binario con que se midió (para publicar el perfil)."""
    return {
        "fecha": date.today().isoformat(),
        "host": platform.node() or "desconocido",
        "plataforma": platform.platform(),
        "cpu": os.cpu_count(),
        "sentinela": version_sentinela(binario, raiz),
        "commit": version_git(raiz),
    }


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--bin", default="sentinela")
    parser.add_argument("--tools", default="C:/tmp/bench-tools/bin")
    parser.add_argument("--node-tools", default="C:/tmp/bench-tools")
    parser.add_argument("--glory-json", default="../glory-harness/scripts/bench/datos/glory_harness.json")
    parser.add_argument("--ruff", default="C:/tmp/bench-tools-ruff/bin/ruff.exe")
    parser.add_argument("--semgrep", default="")
    parser.add_argument(
        "--agent-damage-control",
        default="C:/tmp/agent-damage-control/claude/damage-control/bash-tool-damage-control.py",
    )
    parser.add_argument("--baseline", default=str(Path(__file__).with_name("baseline_competidores.json")))
    parser.add_argument("--raiz", default=str(Path(__file__).resolve().parents[2]))
    parser.add_argument("--out")
    args = parser.parse_args()
    raiz = Path(args.raiz)
    corpus = raiz / "scripts" / "bench" / "fixtures" / "corpus"
    reglas = raiz / "scripts" / "bench" / "fixtures" / "sg-rules.yml"
    tools = Path(args.tools)
    node_tools = Path(args.node_tools)
    temp = Path(tempfile.mkdtemp(prefix="sentinela-bench-"))
    shutil.copytree(corpus, temp / "corpus")
    trabajo = temp / "corpus"
    env = dict(os.environ)
    env["SENTINELA_CONFIG"] = str(temp / "no-existe.toml")
    resultados = {}
    sentinela = medir([args.bin, "check", "--all", "--en-taller", "--raiz", str(trabajo), "--json"], raiz, env)
    resultados["C1_sentinela"] = {k: sentinela[k] for k in ("ms", "rc", "bytes")}
    resultados["C3_sentinela_bytes"] = sentinela["bytes"]
    try:
        datos = json.loads(sentinela["stdout"][sentinela["stdout"].index("{"):])
        resultados["C2_sentinela_hallazgos"] = len(datos.get("hallazgos", []))
    except (ValueError, json.JSONDecodeError):
        resultados["C2_sentinela_hallazgos"] = None
    sg = tools / "sg.exe"
    if sg.exists():
        sg_res = medir([str(sg), "scan", "--inline-rules", reglas.read_text(encoding="utf-8"), "--json", str(trabajo)], raiz)
        resultados["C1_ast_grep"] = {k: sg_res[k] for k in ("ms", "rc", "bytes")}
        resultados["C3_ast_grep_bytes"] = sg_res["bytes"]
        try:
            resultados["C2_ast_grep_hallazgos"] = len(json.loads(sg_res["stdout"]))
        except (ValueError, json.JSONDecodeError):
            resultados["C2_ast_grep_hallazgos"] = None
    else:
        resultados["C1_ast_grep"] = {"ausente": str(sg)}
    ruff = Path(args.ruff)
    if not ruff.exists():
        ruff = tools / "ruff.exe"
    if ruff.exists():
        ruff_res = medir([str(ruff), "check", "--output-format", "json", str(trabajo)], raiz)
        resultados["C1_ruff"] = {k: ruff_res[k] for k in ("ms", "rc", "bytes")}
        resultados["C3_ruff_bytes"] = ruff_res["bytes"]
        try:
            resultados["C2_ruff_hallazgos"] = len(json.loads(ruff_res["stdout"]))
        except (ValueError, json.JSONDecodeError):
            resultados["C2_ruff_hallazgos"] = None
    else:
        resultados["C1_ruff"] = {"ausente": str(ruff)}
    oxlint = node_tools / "node_modules" / ".bin" / "oxlint.cmd"
    if oxlint.exists():
        ox = medir([str(oxlint), "--format", "json", str(trabajo)], raiz)
        resultados["C1_oxlint"] = {k: ox[k] for k in ("ms", "rc", "bytes")}
        resultados["C3_oxlint_bytes"] = ox["bytes"]
        try:
            resultados["C2_oxlint_hallazgos"] = len(json.loads(ox["stdout"]).get("diagnostics", []))
        except (ValueError, json.JSONDecodeError):
            resultados["C2_oxlint_hallazgos"] = None
    else:
        resultados["C1_oxlint"] = {"ausente": str(oxlint)}
    biome = node_tools / "node_modules" / ".bin" / "biome.cmd"
    if biome.exists():
        bi = medir([str(biome), "check", "--reporter=json", str(trabajo)], raiz)
        resultados["C1_biome"] = {k: bi[k] for k in ("ms", "rc", "bytes")}
        resultados["C3_biome_bytes"] = bi["bytes"]
        try:
            resultados["C2_biome_hallazgos"] = len(json.loads(bi["stdout"]).get("diagnostics", []))
        except (ValueError, json.JSONDecodeError):
            resultados["C2_biome_hallazgos"] = None
    else:
        resultados["C1_biome"] = {"ausente": str(biome)}
    opengrep = node_tools / "node_modules" / ".bin" / "opengrep.cmd"
    if opengrep.exists():
        og = medir([str(opengrep), "scan", "--json", "--config", "auto", str(trabajo)], raiz)
        resultados["C1_opengrep"] = {k: og[k] for k in ("ms", "rc", "bytes")}
        resultados["C3_opengrep_bytes"] = og["bytes"]
        try:
            resultados["C2_opengrep_hallazgos"] = len(json.loads(og["stdout"]).get("results", []))
        except (ValueError, json.JSONDecodeError):
            resultados["C2_opengrep_hallazgos"] = None
    else:
        resultados["C1_opengrep"] = {"ausente": str(opengrep)}
    semgrep = Path(args.semgrep) if args.semgrep else None
    if semgrep is None:
        encontrado = shutil.which("semgrep")
        if encontrado:
            semgrep = Path(encontrado)
    if semgrep and semgrep.exists():
        comando_semgrep = [str(semgrep)] if semgrep.suffix.lower() != ".py" else [sys.executable, str(semgrep)]
        sm = medir([*comando_semgrep, "scan", "--json", "--config", "auto", str(trabajo)], raiz)
        resultados["C1_semgrep"] = {k: sm[k] for k in ("ms", "rc", "bytes")}
        resultados["C3_semgrep_bytes"] = sm["bytes"]
        try:
            resultados["C2_semgrep_hallazgos"] = len(json.loads(sm["stdout"]).get("results", []))
        except (ValueError, json.JSONDecodeError):
            resultados["C2_semgrep_hallazgos"] = None
    else:
        resultados["C1_semgrep"] = {"ausente": str(semgrep) if semgrep else "semgrep"}
    guardia = medir([args.bin, "guardia", "comprobar", "cargo build"], raiz, repeticiones=10)
    resultados["C4_guardia"] = {"ms": guardia["ms"], "rc": guardia["rc"], "bytes": guardia["bytes"]}
    competidores = {}
    ccsn = node_tools / "node_modules" / ".bin" / "cc-safety-net.cmd"
    if ccsn.exists():
        entrada = '{"toolCall":{"name":"run_command","args":{"CommandLine":"cargo build"}},"cwd":"C:/tmp"}'
        c4 = medir_stdin([str(ccsn), "hook", "-ac"], raiz, entrada, repeticiones=10)
        resultados["C4_cc_safety_net"] = c4
        competidores["cc_safety_net"] = "2.12.1"
    else:
        competidores["cc_safety_net"] = "ausente"
    adc = Path(args.agent_damage_control)
    if adc.exists():
        entrada_adc = '{"tool_name":"Bash","tool_input":{"command":"cargo build"}}'
        resultados["C4_agent_damage_control"] = medir_stdin(
            [sys.executable, str(adc)], raiz, entrada_adc, repeticiones=10
        )
        competidores["agent_damage_control"] = version_git(adc)
    else:
        competidores["agent_damage_control"] = "ausente"
    resultados["C4_competidores"] = competidores
    glory = Path(args.glory_json)
    if glory.exists():
        try:
            datos = json.loads(glory.read_text(encoding="utf-8"))
            bench_v2 = datos.get("bench_v2")
            perfiles = bench_v2 if isinstance(bench_v2, dict) else {}
            perfiles = {k: v for k, v in perfiles.items() if k.startswith("ab_sentinela") and isinstance(v, dict)}
            if perfiles:
                resumenes = {k: resumen_ab(k, v) for k, v in sorted(perfiles.items())}
                resultados["C5_glory_harness"] = resumenes.get("ab_sentinela") or next(iter(resumenes.values()))
                resultados["C5_perfiles"] = resumenes
            else:
                resultados["C5_glory_harness"] = {"pendiente": "sin ab_sentinela en glory_harness.json"}
        except (OSError, ValueError, json.JSONDecodeError) as e:
            resultados["C5_glory_harness"] = {"error": str(e)}
    else:
        resultados["C5_glory_harness"] = {"pendiente": f"no existe {glory}"}
    resultados["perfil_corrida"] = perfil_corrida(args.bin, raiz)
    base = Path(args.baseline) if args.baseline else None
    if base and base.exists():
        try:
            datos_base = json.loads(base.read_text(encoding="utf-8"))
            resultados["comparacion_baseline"] = comparar(resultados, datos_base)
        except (OSError, ValueError, json.JSONDecodeError) as e:
            resultados["comparacion_baseline"] = {"error": str(e)}
    texto = json.dumps(resultados, indent=2, ensure_ascii=False)
    print(texto)
    if args.out:
        Path(args.out).write_text(texto + "\n", encoding="utf-8")
    shutil.rmtree(temp, ignore_errors=True)


if __name__ == "__main__":
    main()
