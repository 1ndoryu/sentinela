#!/usr/bin/env python3
"""Pruebas deterministas de bench_competidores (sin herramientas externas ni red).

Uso: python3 scripts/bench/pruebas_bench_competidores.py
"""
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import bench_competidores as bench  # noqa: E402
import carga  # noqa: E402


class GananciasPerdidas(unittest.TestCase):
    def test_ganancia_perdida_y_empate_por_tarea(self):
        off = {"a": False, "b": True, "c": True, "d": False}
        on = {"a": True, "b": False, "c": True, "d": False}
        gp = bench.ganancias_perdidas(off, on)
        self.assertEqual(gp["ganancias"], ["a"])
        self.assertEqual(gp["perdidas"], ["b"])
        self.assertEqual(gp["empates"], ["c", "d"])
        self.assertEqual(gp["neto"], 0)
        self.assertEqual(gp["comparadas"], 4)

    def test_neto_positivo_y_negativo(self):
        self.assertEqual(bench.ganancias_perdidas({"a": False, "b": False}, {"a": True, "b": True})["neto"], 2)
        self.assertEqual(bench.ganancias_perdidas({"a": True, "b": True}, {"a": False, "b": False})["neto"], -2)

    def test_solo_compara_tareas_presentes_en_los_dos_lados(self):
        gp = bench.ganancias_perdidas({"a": False, "b": False}, {"a": True, "c": True})
        self.assertEqual(gp["ganancias"], ["a"])
        self.assertEqual(gp["comparadas"], 1)

    def test_sin_detalle_devuelve_none(self):
        self.assertIsNone(bench.ganancias_perdidas(None, None))


class NormalizarPorTarea(unittest.TestCase):
    def test_diccionario(self):
        off, on = bench.normalizar_por_tarea({"b2-13": {"off": False, "on": True}})
        self.assertEqual(off, {"b2-13": False})
        self.assertEqual(on, {"b2-13": True})

    def test_lista(self):
        off, on = bench.normalizar_por_tarea([{"tarea": "b2-13", "off": 0, "on": 1}])
        self.assertEqual(off, {"b2-13": False})
        self.assertEqual(on, {"b2-13": True})

    def test_vacio_o_invalido(self):
        self.assertEqual(bench.normalizar_por_tarea(None), (None, None))
        self.assertEqual(bench.normalizar_por_tarea({"b2-13": {"off": True}}), (None, None))


class ResumenAb(unittest.TestCase):
    AB = {
        "fecha": "2026-12-27",
        "modelo": "deepseek-v4-flash (deepseek)",
        "nota": "A/B a 1 repetición; mismo modelo y razonamiento medium.",
        "tareas": 6,
        "off": {
            "pasan": 3, "total": 6, "pass@1": 0.5, "tokens_prompt": 1000, "tokens_complecion": 100,
            "tokens_cache": 500, "cache_ratio": 0.5, "llamadas": 20, "tools": 30, "tiempo_s": 100.0,
        },
        "on": {
            "pasan": 5, "total": 6, "pass@1": 0.8333, "tokens_prompt": 800, "tokens_complecion": 90,
            "tokens_cache": 400, "cache_ratio": 0.5, "llamadas": 15, "tools": 20, "tiempo_s": 80.0,
        },
    }

    def test_perfil_modelo_y_veredicto(self):
        r = bench.resumen_ab("ab_sentinela", self.AB)
        self.assertEqual(r["modelo"], "deepseek-v4-flash")
        self.assertEqual(r["proveedor"], "deepseek")
        self.assertEqual(r["razonamiento"], "medium")
        self.assertEqual(r["neto"], 2)
        self.assertEqual(r["veredicto"], "mejora")
        self.assertIsNone(r["ganancias_perdidas"])

    def test_coste_tokens(self):
        r = bench.resumen_ab("ab_sentinela", self.AB)
        self.assertEqual(r["coste"]["tokens_prompt"]["delta"], -200)
        self.assertEqual(r["coste"]["tokens_prompt"]["ratio"], 0.8)
        self.assertEqual(r["coste"]["pass@1"]["delta"], 0.3333)
        self.assertEqual(r["coste"]["llamadas"]["ratio"], 0.75)

    def test_regresion_con_detalle_por_tarea(self):
        ab = dict(
            self.AB,
            modelo="hy4-flash (opencode-go)",
            nota="mismo modelo y --razonamiento none",
            off={"pasan": 3, "total": 6},
            on={"pasan": 2, "total": 6},
            por_tarea={
                "t1": {"off": True, "on": False},
                "t2": {"off": True, "on": True},
                "t3": {"off": False, "on": False},
            },
        )
        r = bench.resumen_ab("ab_sentinela_v42", ab)
        self.assertEqual(r["razonamiento"], "none")
        self.assertEqual(r["veredicto"], "regresion")
        self.assertEqual(r["neto"], -1)
        self.assertEqual(r["ganancias_perdidas"]["perdidas"], ["t1"])
        self.assertEqual(r["ganancias_perdidas"]["empates"], ["t2", "t3"])

    def test_sin_datos(self):
        r = bench.resumen_ab("ab_vacio", {"modelo": "", "off": {}, "on": {}})
        self.assertEqual(r["modelo"], "desconocido")
        self.assertEqual(r["veredicto"], "sin-datos")
        self.assertIsNone(r["neto"])
        self.assertIsNone(r["coste"]["pass@1"])


class ModeloYNota(unittest.TestCase):
    def test_partir_modelo(self):
        self.assertEqual(bench.partir_modelo("deepseek-v4-flash (deepseek)"), ("deepseek-v4-flash", "deepseek"))
        self.assertEqual(bench.partir_modelo("solo-modelo"), ("solo-modelo", "desconocido"))
        self.assertEqual(bench.partir_modelo(None), ("desconocido", "desconocido"))

    def test_razonamiento_de_nota(self):
        self.assertEqual(bench.razonamiento_de_nota("mismo modelo y razonamiento medium; opt-in"), "medium")
        self.assertEqual(bench.razonamiento_de_nota("mismo modelo y --razonamiento none"), "none")
        self.assertEqual(bench.razonamiento_de_nota("sin pista"), "desconocido")
        self.assertEqual(bench.razonamiento_de_nota(None), "desconocido")


class CompararBaseline(unittest.TestCase):
    def test_comparar_con_perfil_nuevo(self):
        base = json.loads((Path(__file__).resolve().parent / "baseline_competidores.json").read_text(encoding="utf-8"))
        actual = {
            "C1_sentinela": {"ms": 80.0, "rc": 1, "bytes": 2500},
            "C5_glory_harness": bench.resumen_ab("ab_sentinela", ResumenAb.AB),
        }
        comp = bench.comparar(actual, base)
        self.assertEqual(comp["C1_sentinela"]["delta_ms"], round(80.0 - base["C1_sentinela"]["ms"], 1))
        self.assertEqual(comp["C1_sentinela"]["ms_base"], base["C1_sentinela"]["ms"])
        self.assertEqual(comp["C5_glory_harness"]["on_pasan_actual"], 5)
        self.assertEqual(comp["C5_glory_harness"]["off_pasan_base"], 3)


class HerramientasNode(unittest.TestCase):
    def test_version_paquete_lee_package_json(self):
        with tempfile.TemporaryDirectory() as tmp:
            raiz = Path(tmp)
            pkg = raiz / "node_modules" / "cc-safety-net" / "package.json"
            pkg.parent.mkdir(parents=True)
            pkg.write_text(json.dumps({"name": "cc-safety-net", "version": "2.15.0"}), encoding="utf-8")
            self.assertEqual(bench.version_paquete(raiz, "cc-safety-net"), "2.15.0")
            self.assertEqual(bench.version_paquete(raiz, "no-existe"), "desconocida")

    def test_ruta_herramienta_prefiere_el_binario_directo(self):
        with tempfile.TemporaryDirectory() as tmp:
            raiz = Path(tmp)
            exe = raiz / "oxlint.exe"
            exe.write_text("x", encoding="utf-8")
            shim = raiz / "node_modules" / ".bin" / "oxlint.cmd"
            self.assertEqual(bench.ruta_herramienta(raiz, "oxlint.cmd", str(exe)), exe)
            self.assertEqual(bench.ruta_herramienta(raiz, "oxlint.cmd", str(raiz / "no-existe.exe")), shim)
            self.assertEqual(bench.ruta_herramienta(raiz, "oxlint.cmd"), shim)

    def test_medir_node_usa_la_ruta_dada(self):
        with tempfile.TemporaryDirectory() as tmp:
            raiz = Path(tmp)
            resultados = {}
            guion = "import json;print(json.dumps({'diagnostics':[1,2]}))"
            bench.medir_node(Path(sys.executable), ["-c", guion], raiz, raiz, resultados, "oxlint", "diagnostics")
            self.assertEqual(resultados["C2_oxlint_hallazgos"], 2)
            self.assertNotIn("ausente", resultados["C1_oxlint"])

    def test_medir_node_ausente_si_no_existe(self):
        with tempfile.TemporaryDirectory() as tmp:
            raiz = Path(tmp)
            resultados = {}
            bench.medir_node(raiz / "no-existe.exe", [], raiz, raiz, resultados, "oxlint", "diagnostics")
            self.assertIn("ausente", resultados["C1_oxlint"])

    def test_parser_trae_binarios_directos_del_portatil(self):
        args = bench.crear_parser().parse_args([])
        self.assertTrue(args.oxlint.endswith("oxlint.exe"))
        self.assertTrue(args.opengrep.endswith("opengrep.exe"))


class PerfilCorrida(unittest.TestCase):
    def test_version_desconocida_si_no_existe(self):
        self.assertEqual(bench.version_sentinela("binario-que-no-existe-xyz", Path(__file__).resolve().parent), "desconocida")

    def test_perfil_corrida_tiene_campos(self):
        p = bench.perfil_corrida("binario-que-no-existe-xyz", Path(__file__).resolve().parent)
        for campo in ("fecha", "host", "plataforma", "cpu", "sentinela", "commit", "carga"):
            self.assertIn(campo, p)
        self.assertEqual(p["sentinela"], "desconocida")



class Carga(unittest.TestCase):
    def test_carga_entre_devuelve_campos(self):
        foto = carga.carga_entre(carga.muestra(), carga.muestra())
        for campo in ("cpu_ocupada_pct", "carga_media", "procesos"):
            self.assertIn(campo, foto)
        self.assertTrue(foto["procesos"] is None or foto["procesos"] >= 1)

    def test_cpu_ocupada_por_delta(self):
        self.assertEqual(carga.cpu_ocupada((10, 100), (60, 200)), 50.0)
        self.assertIsNone(carga.cpu_ocupada(None, None))
        self.assertIsNone(carga.cpu_ocupada((0, 10), (0, 10)))


if __name__ == "__main__":
    unittest.main(verbosity=2)
