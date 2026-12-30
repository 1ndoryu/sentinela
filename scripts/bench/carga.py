#!/usr/bin/env python3
"""Carga de la máquina junto a cada medición del bench (H134: la varianza entre corridas sigue la carga).

`muestra()` toma una foto barata (contadores de CPU del sistema en Windows; carga media en Unix) y
`carga_entre(antes, despues)` la convierte en `cpu_ocupada_pct` o `carga_media`, más `procesos`.
Solo biblioteca estándar."""
import ctypes
import os
import subprocess
import sys


class _Filetime(ctypes.Structure):
    _fields_ = [("bajo", ctypes.c_uint32), ("alto", ctypes.c_uint32)]


def _entero(ft):
    return (ft.alto << 32) | ft.bajo


def muestra():
    """Foto de los contadores de CPU del sistema (None si la plataforma no los da)."""
    if os.name != "nt":
        return None
    try:
        ocioso, nucleo, usuario = _Filetime(), _Filetime(), _Filetime()
        kernel32 = ctypes.windll.kernel32
        if not kernel32.GetSystemTimes(ctypes.byref(ocioso), ctypes.byref(nucleo), ctypes.byref(usuario)):
            return None
        return (_entero(ocioso), _entero(nucleo) + _entero(usuario))
    except (AttributeError, OSError, ctypes.ArgumentError) as e:
        print(f"aviso: sin contadores de CPU: {e}", file=sys.stderr)
        return None


def procesos():
    """Número de procesos vivos del sistema, o None si no se puede medir."""
    orden = ["tasklist", "/NH"] if os.name == "nt" else ["ps", "-e", "--no-headers"]
    try:
        salida = subprocess.run(orden, capture_output=True, text=True, timeout=30)
    except (OSError, subprocess.SubprocessError) as e:
        print(f"aviso: no se pudo contar procesos: {e}", file=sys.stderr)
        return None
    if salida.returncode != 0:
        return None
    return sum(1 for linea in salida.stdout.splitlines() if linea.strip())


def cpu_ocupada(antes, despues):
    """Porcentaje de CPU ocupada entre dos fotos de `muestra()`; None si no hay delta."""
    if not antes or not despues:
        return None
    total = despues[1] - antes[1]
    ocioso = despues[0] - antes[0]
    if total <= 0:
        return None
    return round(100.0 * (1.0 - ocioso / total), 1)


def carga_media():
    """Carga media de 1 minuto en Unix; None en Windows o si no está disponible."""
    if not hasattr(os, "getloadavg"):
        return None
    try:
        return round(os.getloadavg()[0], 2)
    except OSError as e:
        print(f"aviso: sin carga media: {e}", file=sys.stderr)
        return None


def carga_entre(antes, despues):
    """Carga observada entre dos muestras: CPU ocupada (%) o carga media, y procesos vivos ahora."""
    cpu = cpu_ocupada(antes, despues)
    return {
        "cpu_ocupada_pct": cpu,
        "carga_media": carga_media() if cpu is None else None,
        "procesos": procesos(),
    }
