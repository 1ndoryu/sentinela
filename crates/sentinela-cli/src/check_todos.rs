/*! `sentinela check --todos`: barrido global de todos los proyectos activos en 1 sola sesión SSH.

[por que una sola sesión] Abrir una conexión por proyecto (21 `ssh` seguidos) costaba ~56 s y
hacía el barrido poco usable. El portátil sincroniza la config si cambió y delega una vez; en el
taller el binario recorre las réplicas locales de `~/taller/<id>` en secuencia.

[por que de dos en dos] El taller comparte RAM con producción: el barrido va con 2 hilos
como mucho (SG-70 REV-21); el resto del coste ya se fue al quitar una conexión por proyecto. */

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

use sentinela_core::descubrir;
use sentinela_core::hallazgo::Hallazgo;
use sentinela_core::motor;

use crate::check::Opciones;

/// Resultado de analizar un proyecto. `estado`: `ok`, `hallazgos` o `error`.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ResultadoProyecto {
    pub proyecto: String,
    pub estado: String,
    pub hallazgos: usize,
    pub reglas_principales: Vec<String>,
    pub tiempo_ms: u64,
    pub detalle: String,
}

/// Resumen para `--json`.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Total {
    pub proyectos: usize,
    pub hallazgos: usize,
    pub con_hallazgos: usize,
    pub errores: usize,
    pub tiempo_ms: u64,
}

/// Punto de entrada desde `check`: decide si delega al taller o analiza aquí.
pub fn ejecutar(opciones: &Opciones) -> i32 {
    if opciones.en_taller { return en_taller(opciones); }
    delegar(opciones)
}

/// Portátil: sincroniza lo que cambió y lanza el barrido en el taller con una sola conexión.
fn delegar(opciones: &Opciones) -> i32 {
    let ajustes = match sentinela_taller::config::ajustes() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("sentinela: {e}");
            return 2;
        }
    };
    if let Err(e) = sentinela_taller::transporte::sincronizar_config_si_cambio(&ajustes) {
        eprintln!("sentinela: config sin sincronizar: {e}");
    }
    if let Err(e) = sentinela_taller::transporte::sincronizar_ignorados_si_cambio(&ajustes) {
        eprintln!("sentinela: ignorados sin sincronizar: {e}");
    }
    let sub = format!(
        "check --todos --en-taller{}",
        if opciones.json { " --json" } else { "" },
    );
    let orden = format!("{} {sub}", crate::remoto::SENTINELA_REMOTO);
    match sentinela_taller::transporte::correr_heredando(&ajustes, &orden) {
        Ok(codigo) => codigo,
        Err(e) => {
            eprintln!("sentinela: {e}");
            2
        }
    }
}

/// Taller: recorre las réplicas en secuencia. Un fallo de un proyecto no aborta el resto.
fn en_taller(opciones: &Opciones) -> i32 {
    let ids = match sentinela_taller::proyectos::activos() {
        Ok(ids) => ids,
        Err(e) => {
            eprintln!("sentinela: {e}");
            return 2;
        }
    };
    let ajustes = match sentinela_taller::config::ajustes() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("sentinela: {e}");
            return 2;
        }
    };
    let base = sentinela_taller::ruta::con_tilde(Path::new(&ajustes.dir_remoto));
    let mut resultados: Vec<ResultadoProyecto> = Vec::with_capacity(ids.len());
    for grupo in ids.chunks(2) {
        let medidos: Vec<ResultadoProyecto> = std::thread::scope(|s| {
            let handles: Vec<_> = grupo.iter().map(|id| {
                let raiz = sentinela_taller::ruta::dentro(&base, id);
                (id.clone(), s.spawn(move || analizar(id, &raiz)))
            }).collect();
            handles.into_iter().map(|(id, h)| h.join().unwrap_or_else(|_| ResultadoProyecto {
                proyecto: id, estado: "error".to_owned(), hallazgos: 0, reglas_principales: Vec::new(),
                tiempo_ms: 0, detalle: "hilo de análisis en pánico".to_owned(),
            })).collect()
        });
        resultados.extend(medidos);
    }
    if opciones.json {
        imprimir_json(&resultados);
    } else {
        println!("{}", tabla(&resultados));
    }
    codigo_salida(&resultados)
}

/// Analiza una réplica. Un error de carpeta o de lectura se queda en `error` con 0 hallazgos.
fn analizar(id: &str, raiz: &Path) -> ResultadoProyecto {
    let inicio = Instant::now();
    let error = |detalle: String| ResultadoProyecto {
        proyecto: id.to_owned(),
        estado: "error".to_owned(),
        hallazgos: 0,
        reglas_principales: Vec::new(),
        tiempo_ms: inicio.elapsed().as_millis() as u64,
        detalle,
    };
    if !raiz.is_dir() {
        return error(format!("la réplica {} no existe", raiz.display()));
    }
    let archivos = descubrir::descubrir(raiz);
    if archivos.is_empty() {
        return error("sin archivos fuente en la réplica".to_owned());
    }
    let resultado = motor::correr(raiz, archivos, true);
    if resultado.archivos == 0 {
        return error("no se leyó ningún archivo de la réplica".to_owned());
    }
    let hallazgos = resultado.hallazgos.len();
    ResultadoProyecto {
        proyecto: id.to_owned(),
        estado: if hallazgos == 0 { "ok".to_owned() } else { "hallazgos".to_owned() },
        hallazgos,
        reglas_principales: reglas_principales(&resultado.hallazgos),
        tiempo_ms: inicio.elapsed().as_millis() as u64,
        detalle: resultado.avisos.join("; "),
    }
}

/// Top 3 de reglas por frecuencia; empate por nombre para que dos corridas coincidan.
fn reglas_principales(hallazgos: &[Hallazgo]) -> Vec<String> {
    let mut cuenta: BTreeMap<&str, usize> = BTreeMap::new();
    for h in hallazgos { *cuenta.entry(h.regla).or_insert(0) += 1; }
    let mut pares: Vec<(&str, usize)> = cuenta.into_iter().collect();
    pares.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    pares.into_iter().take(3).map(|(r, n)| format!("{r} ({n})")).collect()
}

/// Tabla compacta: `Proyecto | Hallazgos | Reglas principales | Tiempo` + fila `Total`.
fn tabla(resultados: &[ResultadoProyecto]) -> String {
    let mut lineas = vec!["Proyecto | Hallazgos | Reglas principales | Tiempo".to_owned()];
    for r in resultados {
        let reglas = if r.estado == "error" { r.detalle.clone() } else if r.reglas_principales.is_empty() { "-".to_owned() } else { r.reglas_principales.join(", ") };
        let hallazgos = if r.estado == "error" { "-".to_owned() } else { r.hallazgos.to_string() };
        lineas.push(format!("{} | {} | {} | {}", r.proyecto, hallazgos, reglas, segundos(r.tiempo_ms)));
    }
    let t = total(resultados);
    let resumen = format!("{} con hallazgos, {} errores", t.con_hallazgos, t.errores);
    lineas.push(format!("Total | {} | {} | {}", t.hallazgos, resumen, segundos(t.tiempo_ms)));
    lineas.join("\n")
}

fn segundos(ms: u64) -> String {
    format!("{:.1}s", ms as f64 / 1000.0)
}

fn total(resultados: &[ResultadoProyecto]) -> Total {
    Total {
        proyectos: resultados.len(),
        hallazgos: resultados.iter().map(|r| r.hallazgos).sum(),
        con_hallazgos: resultados.iter().filter(|r| r.estado == "hallazgos").count(),
        errores: resultados.iter().filter(|r| r.estado == "error").count(),
        tiempo_ms: resultados.iter().map(|r| r.tiempo_ms).sum(),
    }
}

/// `0` si todo está limpio; `1` si hay hallazgos; `2` si falló algún proyecto.
fn codigo_salida(resultados: &[ResultadoProyecto]) -> i32 {
    let t = total(resultados);
    if t.errores > 0 { 2 } else if t.hallazgos > 0 { 1 } else { 0 }
}

fn imprimir_json(resultados: &[ResultadoProyecto]) {
    #[derive(serde::Serialize)]
    struct Salida<'a> {
        proyectos: &'a [ResultadoProyecto],
        total: Total,
    }
    let salida = Salida { proyectos: resultados, total: total(resultados) };
    match serde_json::to_string_pretty(&salida) {
        Ok(texto) => println!("{texto}"),
        Err(e) => eprintln!("sentinela: no se pudo serializar: {e}"),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn hallazgo(regla: &'static str) -> Hallazgo {
        Hallazgo::nuevo(regla, "src/a.rs", 1, "x")
    }

    fn resultado(proyecto: &str, estado: &str, hallazgos: usize) -> ResultadoProyecto {
        ResultadoProyecto {
            proyecto: proyecto.to_owned(),
            estado: estado.to_owned(),
            hallazgos,
            reglas_principales: vec![],
            tiempo_ms: 100,
            detalle: String::new(),
        }
    }

    #[test]
    fn top_tres_reglas_por_frecuencia_y_empate_por_nombre() {
        let hs = vec![
            hallazgo("zeta"), hallazgo("beta"), hallazgo("beta"),
            hallazgo("alfa"), hallazgo("alfa"), hallazgo("delta"),
        ];
        assert_eq!(reglas_principales(&hs), vec!["alfa (2)", "beta (2)", "delta (1)"]);
        assert!(reglas_principales(&[]).is_empty());
    }

    #[test]
    fn la_tabla_tiene_cabecera_y_total() {
        let mut a = resultado("A", "hallazgos", 2);
        a.reglas_principales = vec!["larga (2)".to_owned()];
        let b = resultado("B", "ok", 0);
        let mut c = resultado("C", "error", 0);
        c.detalle = "la réplica no existe".to_owned();
        let texto = tabla(&[a, b, c]);
        let lineas: Vec<&str> = texto.lines().collect();
        assert_eq!(lineas[0], "Proyecto | Hallazgos | Reglas principales | Tiempo");
        assert!(lineas[1].starts_with("A | 2 | larga (2) | "), "{texto}");
        assert!(lineas[3].starts_with("C | - | la réplica no existe | "), "{texto}");
        assert_eq!(lineas[4], "Total | 2 | 1 con hallazgos, 1 errores | 0.3s");
    }

    #[test]
    fn codigos_cero_uno_y_dos() {
        assert_eq!(codigo_salida(&[resultado("A", "ok", 0)]), 0);
        assert_eq!(codigo_salida(&[resultado("A", "hallazgos", 1)]), 1);
        assert_eq!(codigo_salida(&[resultado("A", "ok", 0), resultado("B", "error", 0)]), 2);
    }

    #[test]
    fn el_json_lleva_proyectos_y_total() {
        let salida = SalidaPrueba::crear(&[resultado("A", "hallazgos", 3)]);
        let valor: serde_json::Value = serde_json::from_str(&salida).unwrap_or_default();
        assert_eq!(valor["proyectos"][0]["proyecto"], "A");
        assert_eq!(valor["proyectos"][0]["estado"], "hallazgos");
        assert_eq!(valor["proyectos"][0]["hallazgos"], 3);
        assert_eq!(valor["total"]["hallazgos"], 3);
        assert_eq!(valor["total"]["proyectos"], 1);
    }

    /// Serializa igual que `imprimir_json` sin pasar por stdout.
    struct SalidaPrueba;
    impl SalidaPrueba {
        fn crear(resultados: &[ResultadoProyecto]) -> String {
            #[derive(serde::Serialize)]
            struct Salida<'a> {
                proyectos: &'a [ResultadoProyecto],
                total: Total,
            }
            serde_json::to_string_pretty(&Salida { proyectos: resultados, total: total(resultados) })
                .unwrap_or_default()
        }
    }
}
