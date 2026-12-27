#!/usr/bin/env python3
"""bench-competidores: C1..C4 sobre corpus congelado (herramientas ausentes se informan)."""

import argparse
import json
import os
import shutil
import statistics
import subprocess
import tempfile
import time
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


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--bin", default="sentinela")
    parser.add_argument("--tools", default="C:/tmp/bench-tools/bin")
    parser.add_argument("--node-tools", default="C:/tmp/bench-tools")
    parser.add_argument("--ruff", default="C:/tmp/bench-tools-ruff/bin/ruff.exe")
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
    for nombre in ("opengrep", "semgrep"):
        resultados[f"C1_{nombre}"] = {"ausente": nombre}
    guardia = medir([args.bin, "guardia", "comprobar", "cargo build"], raiz, repeticiones=10)
    resultados["C4_guardia"] = {"ms": guardia["ms"], "rc": guardia["rc"], "bytes": guardia["bytes"]}
    resultados["C4_competidores"] = {"ausente": "CC Safety Net / agent-damage-control"}
    resultados["C5_glory_harness"] = {"pendiente": "A/B con LLM requiere presupuesto de API; se mide en hito dedicado"}
    texto = json.dumps(resultados, indent=2, ensure_ascii=False)
    print(texto)
    if args.out:
        Path(args.out).write_text(texto + "\n", encoding="utf-8")
    shutil.rmtree(temp, ignore_errors=True)


if __name__ == "__main__":
    main()
