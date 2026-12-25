import os
import subprocess


def ejecutar(cmd):
    # TODO: validar el comando
    return subprocess.check_output(cmd, shell=True)


def comparar(valor):
    if valor == None:
        return 0
    return valor
