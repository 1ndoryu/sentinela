#!/usr/bin/env python3
"""bench-v1: latencias L1..L6 de sentinela sobre el binario real (mediana de 3)."""

import argparse
import json
import statistics
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from carga import carga_entre, muestra  # noqa: E402


def medir(comando, cwd, repeticiones):
    tiempos = []
    codigo = 0
    antes = muestra()
    for _ in range(repeticiones):
        inicio = time.perf_counter()
        proceso = subprocess.run(comando, cwd=cwd, capture_output=True, text=True, timeout=180)
        tiempos.append((time.perf_counter() - inicio) * 1000)
        codigo = proceso.returncode
    carga = carga_entre(antes, muestra())
    return {"ms": round(statistics.median(tiempos), 1), "rc": codigo, "corridas": [round(t, 1) for t in tiempos], "carga": carga}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--bin", default="sentinela")
    parser.add_argument("--raiz", default=str(Path(__file__).resolve().parents[2]))
    parser.add_argument("--repeticiones", type=int, default=3)
    parser.add_argument("--sin-l6", action="store_true")
    parser.add_argument("--out")
    args = parser.parse_args()
    raiz = Path(args.raiz)
    b = args.bin
    r = args.repeticiones
    resultados = {
        "L1_version": medir([b, "--version"], raiz, r),
        "L2_ruta": medir([b, "ruta"], raiz, r),
        "L3_doctor_vivo": medir([b, "doctor", "--vivo"], raiz, r),
        "L3_doctor_cache": medir([b, "doctor"], raiz, r),
        "L4_problemas": medir([b, "problemas", "--proyecto", "sentinela"], raiz, r),
        "L5_check": medir([b, "check"], raiz, r),
    }
    if not args.sin_l6:
        resultados["L6_up_sin_bd"] = medir([b, "up", "sentinela", "--sin-bd"], raiz, 1)
    texto = json.dumps(resultados, indent=2, ensure_ascii=False)
    print(texto)
    if args.out:
        Path(args.out).write_text(texto + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
