#!/usr/bin/env python3
"""bench-v2: transferencia reproducible de `run --colab --out` (>= 5 MB) con sha256."""

import argparse
import hashlib
import json
import subprocess
import tempfile
import time
from pathlib import Path


def carga(mb):
    total = mb * 1024 * 1024
    linea = b"0123456789abcdef" * 3 + b"0123456789abcde\n"
    return (linea * (total // len(linea) + 1))[:total]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--bin", default="sentinela")
    parser.add_argument("--proyecto", default="sentinela")
    parser.add_argument("--area")
    parser.add_argument("--mb", type=int, default=5)
    parser.add_argument("--timeout", type=int, default=600)
    parser.add_argument("--out")
    args = parser.parse_args()
    if args.mb < 5:
        parser.error("--mb debe ser >= 5 para el escenario bench-v2")
    datos = carga(args.mb)
    esperado = hashlib.sha256(datos).hexdigest()
    with tempfile.TemporaryDirectory(prefix="sentinela-transfer-") as tmp:
        destino = Path(tmp) / "salida.bin"
        codigo = (
            "import sys;"
            f"n={len(datos)};"
            "l=b'0123456789abcdef'*3+b'0123456789abcde\\n';"
            "sys.stdout.buffer.write((l*(n//len(l)+1))[:n])"
        )
        comando = [args.bin, "run", "--proyecto", args.proyecto]
        if args.area:
            comando += ["--area", args.area]
        comando += ["--colab", "--out", str(destino), "--", "python3", "-c", codigo]
        inicio = time.perf_counter()
        proceso = subprocess.run(
            comando, capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=args.timeout
        )
        ms = round((time.perf_counter() - inicio) * 1000, 1)
        bytes_out = destino.stat().st_size if destino.exists() else 0
        sha = hashlib.sha256(destino.read_bytes()).hexdigest() if destino.exists() else ""
        ok = proceso.returncode == 0 and bytes_out == len(datos) and sha == esperado
        resultado = {
            "escenario": "transferencia_colab_out",
            "mb": args.mb,
            "bytes": bytes_out,
            "sha256": sha,
            "sha256_esperado": esperado,
            "ok": ok,
            "rc": proceso.returncode,
            "ms": ms,
            "mb_s": round((bytes_out / (1024 * 1024)) / (ms / 1000), 2) if ms > 0 else 0,
            "stdout": proceso.stdout.strip()[-500:],
            "stderr": proceso.stderr.strip()[-500:],
        }
        texto = json.dumps(resultado, indent=2, ensure_ascii=False)
        print(texto)
        if args.out:
            Path(args.out).write_text(texto + "\n", encoding="utf-8")
        return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
