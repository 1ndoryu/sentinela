/*! `sentinela check`: la puerta de calidad.

[por que la salida es tan corta] La lee un agente, no una persona: 20 líneas accionables en vez
de un reporte de mil. El detalle completo va por `--json`, que es lo que consume el tablero.

Modo estricto por defecto: cualquier hallazgo sale con 1. `--all` exige cero sobre el árbol
completo; sin `--all` se exige cero sobre los archivos de `--touched` (o de la entrada estándar),
que es la deuda heredada que no se toca pero tampoco crece. */

use std::io::BufRead;
use std::path::PathBuf;

use sentinela_alcance::cache;
use sentinela_alcance::nivel::Etapa;
use sentinela_alcance::Manifiesto;
use sentinela_core::descubrir;
use sentinela_core::hallazgo::Hallazgo;
use sentinela_core::motor::{self, Resultado};

/// Tope de líneas de hallazgos impresas; el resto se resume.
const MAXIMO_LINEAS: usize = 20;

pub struct Opciones {
    pub todo: bool,
    pub tocados_stdin: bool,
    pub raiz: PathBuf,
    pub json: bool,
    pub rutas: Vec<String>,
    /// Manifiesto de alcance del portátil: aporta huella, proyecto y rutas.
    pub alcance: Option<PathBuf>,
    /// Ya estamos en la 89 con la réplica delante: analizar aquí y no delegar.
    pub en_taller: bool,
}

/// Ejecuta la pasada; devuelve el código de salida (`0` limpio, `1` con hallazgos, `2` error).
pub fn ejecutar(opciones: &Opciones) -> i32 {
    // Un solo `.md` tocado no se analiza: el motor no lo trata como fuente y el agente merece
    // la respuesta en la misma línea, no el ruido de «no hay archivos que analizar».
    if let Some(alcance) = &opciones.alcance {
        return con_alcance(opciones, alcance);
    }
    let archivos = if opciones.tocados_stdin {
        let entrada = std::io::stdin().lock().lines().map_while(Result::ok);
        descubrir::filtrar_tocados(&opciones.raiz, entrada)
    } else if opciones.rutas.is_empty() || opciones.todo {
        descubrir::descubrir(&opciones.raiz)
    } else {
        descubrir::filtrar_tocados(&opciones.raiz, opciones.rutas.iter().cloned())
    };

    if archivos.is_empty() {
        eprintln!("sentinela: no hay archivos que analizar en {}", opciones.raiz.display());
        return 2;
    }

    let resultado = motor::correr(&opciones.raiz, archivos);
    for aviso in &resultado.avisos {
        eprintln!("sentinela: {aviso}");
    }
    println!("{}", resultado.escaneados);
    if resultado.callados > 0 {
        eprintln!("sentinela: {} hallazgos callados por sentinela.toml", resultado.callados);
    }

    if opciones.json {
        imprimir_json(&resultado);
    } else {
        imprimir_compacto(&resultado);
    }
    if resultado.hallazgos.is_empty() { 0 } else { 1 }
}

/// Pasada con manifiesto: la huella y el nivel vienen del portátil, y el sello manda.
///
/// [por que se guarda el sello aquí y no en el portátil] El sello dice «esta huella ya pasó el
/// análisis», y el análisis corrió en la 89. Quien mide es quien firma; el portátil solo transporta
/// el manifiesto y lo consulta por esta misma carpeta de caché.
fn con_alcance(opciones: &Opciones, ruta: &std::path::Path) -> i32 {
    // En la 89 se analiza; en el portátil solo se calcula el alcance y se delega.
    if !opciones.en_taller { return delegar_alcance(opciones, ruta); }
    let manifiesto = match Manifiesto::leer(ruta) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("sentinela: {e}");
            return 2;
        }
    };
    let version = env!("CARGO_PKG_VERSION");
    let plan = sentinela_alcance::plan::desde_manifiesto(&manifiesto, &opciones.raiz, version);
    // `check` solo posee la etapa de análisis; las de prueba son de `test`.
    if plan.sin_etapas() || plan.analisis_cubierto() {
        println!("{}", plan.resumen_analisis());
        return 0;
    }

    let archivos = descubrir::filtrar_tocados(&opciones.raiz, manifiesto.rutas.iter().cloned());
    let resultado = motor::correr(&opciones.raiz, archivos);
    for aviso in &resultado.avisos {
        eprintln!("sentinela: {aviso}");
    }
    println!("{}", resultado.escaneados);
    if opciones.json { imprimir_json(&resultado); } else { imprimir_compacto(&resultado); }

    // Solo un verde se firma: cachear un rojo lo convertiría en un rojo fantasma.
    if !resultado.hallazgos.is_empty() { return 1; }
    if let Err(e) = cache::anotar(
        &manifiesto.proyecto, &plan.huella.valor, &plan.huella.commit, &plan.huella.rama,
        plan.nivel, &[Etapa::Analisis], version,
    ) {
        eprintln!("sentinela: sello no guardado: {e}");
    }
    0
}

/// Calcula en el portátil, deja el manifiesto en la 89 y corre allí `check --alcance`.
fn delegar_alcance(opciones: &Opciones, ruta: &std::path::Path) -> i32 {
    let manifiesto = match Manifiesto::leer(ruta) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("sentinela: {e}");
            return 2;
        }
    };
    // Un cambio de sólo documentación no se analiza: ni ssh ni motor, se responde aquí.
    if manifiesto.nivel == sentinela_alcance::Nivel::Docs {
        println!("OK (docs {}, nada que verificar)", &manifiesto.huella[..12.min(manifiesto.huella.len())]);
        return 0;
    }
    // El portátil guarda su propio sello tras cada pasada verde: la siguiente corrida con la misma
    // huella se responde aquí y no abre conexión. Es lo que hace el cache hit de verdad instantáneo.
    let version = env!("CARGO_PKG_VERSION");
    let plan = sentinela_alcance::plan::desde_manifiesto(&manifiesto, &opciones.raiz, version);
    if plan.sin_etapas() || plan.analisis_cubierto() {
        println!("{}", plan.resumen_analisis());
        return 0;
    }
    let ajustes = match sentinela_taller::config::ajustes() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("sentinela: {e}");
            return 2;
        }
    };
    let replicas = format!("{}/{}", ajustes.dir_remoto.trim_end_matches('/'), manifiesto.proyecto);
    let destino = crate::remoto::ruta_remota(&manifiesto.proyecto);
    // La réplica se cita: `PROYECTO TASKS` tiene espacio y `--raiz` es un solo argumento.
    let orden = format!(
        "mkdir -p ~/.local/share/sentinela/alcance && cat > {destino} && \
         sentinela check --en-taller --alcance {destino} --raiz {}{json}",
        sentinela_taller::cita::cita(&replicas),
        json = if opciones.json { " --json" } else { "" },
    );
    let codigo = crate::remoto::delegar_manifiesto(&ajustes.host, &orden, &manifiesto);
    // Verde remoto = sello en el portátil también: la réplica ya lo escribió, esta copia evita el
    // ssh de la próxima vez. Si fallara el guardado, la corrida sigue siendo válida.
    if codigo == 0 {
        let _ = cache::anotar(
            &manifiesto.proyecto, &manifiesto.huella, &manifiesto.commit, &manifiesto.rama,
            manifiesto.nivel, &[Etapa::Analisis], version,
        );
    }
    codigo
}

fn imprimir_compacto(resultado: &Resultado) {
    for h in resultado.hallazgos.iter().take(MAXIMO_LINEAS) {
        println!("{}:{}: [{}] {}", h.ruta, h.linea, h.regla, h.mensaje);
    }
    if resultado.hallazgos.len() > MAXIMO_LINEAS {
        println!("… {} hallazgos más; usa --json para verlos todos", resultado.hallazgos.len() - MAXIMO_LINEAS);
    }
}

fn imprimir_json(resultado: &Resultado) {
    #[derive(serde::Serialize)]
    struct Salida<'a> {
        escaneados: &'a str,
        archivos: u64,
        bytes: u64,
        hallazgos: &'a [Hallazgo],
        avisos: &'a [String],
    }
    let salida = Salida {
        escaneados: &resultado.escaneados,
        archivos: resultado.archivos,
        bytes: resultado.bytes,
        hallazgos: &resultado.hallazgos,
        avisos: &resultado.avisos,
    };
    match serde_json::to_string_pretty(&salida) {
        Ok(texto) => println!("{texto}"),
        Err(e) => eprintln!("sentinela: no se pudo serializar: {e}"),
    }
}
