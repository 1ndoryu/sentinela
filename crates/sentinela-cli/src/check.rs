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

#[derive(Clone)]
pub struct Opciones {
    pub todo: bool,
    /// Barrido global de todos los proyectos activos.
    pub todos: bool,
    pub tocados_stdin: bool,
    pub raiz: PathBuf,
    pub json: bool,
    pub rutas: Vec<String>,
    /// Manifiesto de alcance del portátil: aporta huella, proyecto y rutas.
    pub alcance: Option<PathBuf>,
    /// Ya estamos en el taller con la réplica delante: analizar aquí y no delegar.
    pub en_taller: bool,
}

/// Ejecuta la pasada; devuelve el código de salida (`0` limpio, `1` con hallazgos, `2` error).
pub fn ejecutar(opciones: &Opciones) -> i32 {
    // El barrido global no se combina con una sola raíz ni con rutas sueltas.
    if opciones.todos {
        if !opciones.rutas.is_empty() || opciones.tocados_stdin || opciones.alcance.is_some() {
            eprintln!("sentinela: --todos no se combina con rutas, --touched-stdin ni --alcance");
            return 2;
        }
        return super::check_todos::ejecutar(opciones);
    }
    // La réplica llega como `~/taller/x` entre comillas: se expande aquí, no en el shell.
    let mut expandidas = opciones.clone();
    expandidas.raiz = sentinela_taller::ruta::con_tilde(&opciones.raiz);
    let opciones = &expandidas;
    // Un solo `.md` tocado no se analiza: el motor no lo trata como fuente y el agente merece
    // la respuesta en la misma línea, no el ruido de «no hay archivos que analizar».
    if let Some(alcance) = &opciones.alcance {
        return con_alcance(opciones, alcance);
    }
    // Sin manifiesto y fuera del taller: el proyecto es donde el agente está parado. Se calcula
    // aquí el alcance y se delega en una sola conexión; el agente no tiene que correr `alcance`
    // antes, que es justo el paso que se olvidaba.
    // `--en-taller` lo pone el portátil al delegar; pero un repo con su propio `.git` dentro de la
    // réplica (clon suelto, no Mutagen) parecía portátil y se delegaba a sí mismo: `ssh dev66`
    // desdel taller falla. Si la carpeta ya está bajo `dir_remoto`, se analiza aquí.
    if !opciones.en_taller && !opciones.tocados_stdin && opciones.rutas.is_empty()
        && !en_replica(&opciones.raiz)
    {
        // Sin git no hay alcance que calcular (réplica del taller): se analiza el árbol aquí.
        if let Some(raiz) = raiz_git(&opciones.raiz) {
            let mut local = opciones.clone();
            local.raiz = raiz;
            return auto_alcance(&local);
        }
    }
    analisis_local(opciones)
}

/// Pasada sobre el árbol de este equipo: la del taller y la de un portátil sin git.
fn analisis_local(opciones: &Opciones) -> i32 {
    let completa = !opciones.tocados_stdin && (opciones.rutas.is_empty() || opciones.todo);
    let archivos = if opciones.tocados_stdin {
        let entrada = std::io::stdin().lock().lines().map_while(Result::ok);
        descubrir::filtrar_tocados(&opciones.raiz, entrada)
    } else if completa {
        descubrir::descubrir(&opciones.raiz)
    } else {
        descubrir::filtrar_tocados(&opciones.raiz, opciones.rutas.iter().cloned())
    };

    if archivos.is_empty() {
        eprintln!("sentinela: no hay archivos que analizar en {}", opciones.raiz.display());
        return 2;
    }

    let resultado = motor::correr(&opciones.raiz, archivos, completa);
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

/// Alcance y delegación en un paso, desde el proyecto en el que está el agente.
///
/// [por que se sube a la raíz de git] Un agente suele estar en `src/` o en una subcarpeta: calcular
/// la huella desde ahí daría un alcance que no es el del proyecto.
pub(crate) fn auto_alcance(opciones: &Opciones) -> i32 {
    let Some(raiz) = raiz_git(&opciones.raiz) else {
        eprintln!("sentinela: {} no es un repositorio git", opciones.raiz.display());
        return 2;
    };
    let proyecto = raiz.canonicalize().ok()
        .and_then(|r| r.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "proyecto".to_owned());
    let version = env!("CARGO_PKG_VERSION");
    let plan = match sentinela_alcance::plan::calcular(&raiz, &proyecto, version, opciones.todo, None) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("sentinela: {e}");
            return 2;
        }
    };
    // Con `--all` no vale la caché: la pregunta es «¿está limpio el árbol entero?», y una firma
    // vieja del mismo cambio no responde eso.
    if plan.sin_etapas() || (plan.analisis_cubierto() && !opciones.todo) {
        println!("{}", plan.resumen_analisis());
        return 0;
    }
    let manifiesto = Manifiesto {
        huella: plan.huella.valor.clone(),
        commit: plan.huella.commit.clone(),
        rama: plan.huella.rama.clone(),
        proyecto: proyecto.clone(),
        nivel: plan.nivel,
        version: version.to_owned(),
        rutas: plan.huella.rutas.clone(),
    };
    // `--all` es el árbol entero, no el cambio: sin rutas, el taller descubre todo con `descubrir`.
    // Antes se colaba la lista de `git diff` y `check --all` desde el portátil solo miraba lo
    // tocado: un verde que no era el de la autovigilancia.
    let mut manifiesto = manifiesto;
    if opciones.todo { manifiesto.rutas.clear(); }
    let ruta = manifiesto_local(&proyecto);
    if let Err(e) = manifiesto.escribir(&ruta) {
        eprintln!("sentinela: {e}");
        return 2;
    }
    let mut delegadas = opciones.clone();
    delegadas.raiz = raiz;
    delegar_alcance(&delegadas, &ruta)
}

/// ¿La ruta ya es la réplica del taller? Entonces no hay a quién delegar.
pub(crate) fn en_replica(raiz: &std::path::Path) -> bool {
    let Ok(ajustes) = sentinela_taller::config::ajustes() else { return false };
    let base = sentinela_taller::ruta::con_tilde(std::path::Path::new(&ajustes.dir_remoto));
    dentro_de(&base, raiz)
}

/// `raiz` está dentro de `base`, comparando rutas reales (un symlink no engaña).
fn dentro_de(base: &std::path::Path, raiz: &std::path::Path) -> bool {
    let (Ok(base), Ok(raiz)) = (base.canonicalize(), raiz.canonicalize()) else { return false };
    raiz.starts_with(base)
}

/// Raíz del repositorio desde cualquier subcarpeta; si no hay git, la carpeta tal cual.
pub(crate) fn raiz_git(desde: &std::path::Path) -> Option<PathBuf> {
    let salida = std::process::Command::new("git")
        .arg("-C").arg(desde).args(["rev-parse", "--show-toplevel"])
        .output().ok()?;
    if !salida.status.success() { return None; }
    let texto = String::from_utf8(salida.stdout).ok()?;
    let ruta = PathBuf::from(texto.trim());
    ruta.is_dir().then_some(ruta)
}

/// Dónde deja el portátil el manifiesto que acaba de calcular: uno por corrida, fuera del repo.
pub(crate) fn manifiesto_local(proyecto: &str) -> PathBuf {
    let base = match std::env::var_os("XDG_DATA_HOME") {
        Some(datos) => PathBuf::from(datos),
        None => match std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
            Some(casa) => PathBuf::from(casa).join(".local").join("share"),
            None => std::env::temp_dir(),
        },
    };
    let carpeta = base.join("sentinela").join("alcance");
    let nombre = format!("{}-{}.json", cache::sanear(proyecto), std::process::id());
    sentinela_taller::ruta::dentro(&carpeta, nombre)
}

/// Pasada con manifiesto: la huella y el nivel vienen del portátil, y el sello manda.
///
/// [por que se guarda el sello aquí y no en el portátil] El sello dice «esta huella ya pasó el
/// análisis», y el análisis corrió en el taller. Quien mide es quien firma; el portátil solo transporta
/// el manifiesto y lo consulta por esta misma carpeta de caché.
fn con_alcance(opciones: &Opciones, ruta: &std::path::Path) -> i32 {
    // En el taller se analiza; en el portátil solo se calcula el alcance y se delega.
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

    // Una réplica vacía o desincronizada daría «cero archivos, cero hallazgos»: un verde falso
    // justo cuando el trabajo está sin llegar. Se dice y se sale con 2.
    if !opciones.raiz.is_dir() {
        eprintln!("sentinela: la réplica {} no existe: sincroniza el proyecto antes de analizar", opciones.raiz.display());
        return 2;
    }
    // Alcance sin rutas es el árbol entero (`--all`): la pasada completa.
    let completa = manifiesto.rutas.is_empty();
    let archivos = if completa {
        descubrir::descubrir(&opciones.raiz)
    } else {
        descubrir::filtrar_tocados(&opciones.raiz, manifiesto.rutas.iter().cloned())
    };
    if archivos.is_empty() {
        if !completa && descubrir::alguna_existe_en_raiz(&opciones.raiz, manifiesto.rutas.iter().map(String::as_str)) {
            return responder_sin_fuentes(opciones, &plan, &manifiesto, version);
        }
        eprintln!(
            "sentinela: ninguna de las {} rutas del alcance está en {}: réplica incompleta o desincronizada",
            manifiesto.rutas.len(), opciones.raiz.display()
        );
        return 2;
    }
    let resultado = motor::correr(&opciones.raiz, archivos, completa);
    for aviso in &resultado.avisos {
        eprintln!("sentinela: {aviso}");
    }
    // Cero archivos leídos no es «limpio»: es un alcance sin réplica. Firmarlo daría un verde
    // que sobrevive a la sincronización y salta el análisis de verdad.
    if resultado.archivos == 0 {
        eprintln!("sentinela: no se leyó ningún archivo del alcance en {}", opciones.raiz.display());
        return 2;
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

/// Calcula en el portátil, deja el manifiesto en el taller y corre allí `check --alcance`.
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
    let sub = format!(
        "check --en-taller --alcance {destino} --raiz {}{json}",
        sentinela_taller::cita::cita(&replicas),
        json = if opciones.json { " --json" } else { "" },
    );
    let orden = crate::remoto::orden_con_manifiesto(&destino, &sub);
    // La config del portátil viaja antes de la orden (`S0-auto-sync`): si cambió, el taller la recibe
    // ahora; si no cambió, la marca local evita la sesión de más.
    if let Err(e) = sentinela_taller::transporte::sincronizar_config_si_cambio(&ajustes) {
        eprintln!("sentinela: config sin sincronizar: {e}");
    }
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

fn responder_sin_fuentes(
    opciones: &Opciones,
    plan: &sentinela_alcance::plan::Plan,
    manifiesto: &Manifiesto,
    version: &str,
) -> i32 {
    if opciones.json {
        println!(
            "{}",
            serde_json::json!({"escaneados": "0", "archivos": 0, "bytes": 0, "hallazgos": [], "avisos": []})
        );
    } else {
        println!("OK (sin archivos fuente que analizar en el alcance)");
    }
    if let Err(e) = cache::anotar(
        &manifiesto.proyecto, &plan.huella.valor, &plan.huella.commit, &plan.huella.rama,
        plan.nivel, &[Etapa::Analisis], version,
    ) {
        eprintln!("sentinela: sello no guardado: {e}");
    }
    0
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

#[cfg(test)]
mod pruebas {
    use super::dentro_de;

    /// La réplica del taller analiza en local; una carpeta vecina no.
    #[test]
    fn replica_reconocida_por_ruta() {
        let casa = std::env::temp_dir().join(format!("sentinela-replica-{}", std::process::id()));
        let dentro = casa.join("taller").join("PROYECTO TASKS");
        let Ok(()) = std::fs::create_dir_all(&dentro) else { return };
        assert!(dentro_de(&casa.join("taller"), &dentro));
        assert!(!dentro_de(&casa.join("taller"), &casa));
        let _ = std::fs::remove_dir_all(&casa);
    }
}
