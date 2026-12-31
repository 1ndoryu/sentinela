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
    /// SG-219: mismo resultado que `--json` en SARIF 2.1.0 (CI y GitHub code scanning).
    pub sarif: bool,
    pub rutas: Vec<String>,
    /// Manifiesto de alcance del portátil: aporta huella, proyecto y rutas.
    pub alcance: Option<PathBuf>,
    /// Ya estamos en el taller con la réplica delante: analizar aquí y no delegar.
    pub en_taller: bool,
    /// SG-129: solo bloquean hallazgos en lineas anadidas/modificadas del diff.
    pub solo_nuevo: bool,
}

/// Ejecuta la pasada; devuelve el código de salida (`0` limpio, `1` con hallazgos, `2` error).
pub fn ejecutar(opciones: &Opciones) -> i32 {
    // SG-129: --solo-nuevo es una pasada parcial por diff; con --all/--todos seria contradictorio.
    if opciones.solo_nuevo && (opciones.todo || opciones.todos) {
        eprintln!("sentinela: --solo-nuevo no se combina con --all ni --todos");
        return 2;
    }
    // El barrido global no se combina con una sola raíz ni con rutas sueltas.
    if opciones.todos {
        if !opciones.rutas.is_empty() || opciones.tocados_stdin || opciones.alcance.is_some() || opciones.sarif {
            eprintln!("sentinela: --todos no se combina con rutas, --touched-stdin, --alcance ni --sarif");
            return 2;
        }
        #[cfg(feature = "taller")]
        { return super::check_todos::ejecutar(opciones); }
        #[cfg(not(feature = "taller"))]
        { eprintln!("sentinela: --todos requiere la feature `taller`"); return 2; }
    }
    // La réplica llega como `~/taller/x` entre comillas: se expande aquí, no en el shell.
    let mut expandidas = opciones.clone();
    expandidas.raiz = sentinela_base::ruta::con_tilde(&opciones.raiz);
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

/// SG-210c/SG-224: líneas informativas al final de `check` (WIP >= 2 h, worktree >= 12 h o
/// ahead >= 5; con `--all`, topes de docs/roadmap que bloquea el hook `pre-commit`); no cambian
/// el código de salida. Con `--json` van por stderr para no romper el JSON.
fn avisar_estado_repo(raiz: &std::path::Path, json: bool, completa: bool) {
    let mut avisos: Vec<String> = sentinela_base::salud::sync::aviso_estado_repo(raiz).into_iter().collect();
    if completa { avisos.extend(sentinela_base::salud::sync::aviso_topes_protocolo(raiz)); }
    for aviso in avisos {
        if json { eprintln!("sentinela: {aviso}"); } else { println!("{aviso}"); }
    }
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
    // SG-129 en local (sin manifiesto): los rangos salen de git aqui mismo.
    let rangos_local = if opciones.solo_nuevo {
        let rutas: Vec<String> = archivos.iter().map(|a| a.ruta.clone()).collect();
        let rangos = sentinela_alcance::git::lineas_anadidas(&opciones.raiz, &rutas);
        if rangos.is_empty() {
            eprintln!("sentinela: --solo-nuevo sin rangos de lineas nuevas (sin repo git o sin diff): no hay verde honesto");
            return 2;
        }
        Some(rangos)
    } else { None };

    let mut resultado = motor::correr(&opciones.raiz, archivos, completa);
    if let Some(rangos) = &rangos_local {
        let fuera = filtrar_solo_nuevo(&mut resultado, rangos);
        if fuera > 0 { eprintln!("sentinela: --solo-nuevo: {fuera} hallazgos heredados fuera del diff no bloquean"); }
    }
    for aviso in &resultado.avisos {
        eprintln!("sentinela: {aviso}");
    }
    if opciones.sarif { eprintln!("sentinela: {}", resultado.escaneados); } else { println!("{}", resultado.escaneados); }
    if resultado.callados > 0 {
        eprintln!("sentinela: {} hallazgos callados por sentinela.toml", resultado.callados);
    }

    if opciones.sarif {
        imprimir_sarif(&resultado);
    } else if opciones.json {
        imprimir_json(&resultado);
    } else {
        imprimir_compacto(&resultado);
    }
    avisar_estado_repo(&opciones.raiz, opciones.json || opciones.sarif, completa);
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
    if se_responde_sin_analizar(&plan, opciones.solo_nuevo, opciones.todo) {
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
        lineas_nuevas: Default::default(),
    };
    // `--all` es el árbol entero, no el cambio: sin rutas, el taller descubre todo con `descubrir`.
    // Antes se colaba la lista de `git diff` y `check --all` desde el portátil solo miraba lo
    // tocado: un verde que no era el de la autovigilancia.
    let mut manifiesto = manifiesto;
    if opciones.todo { manifiesto.rutas.clear(); }
    // SG-129: los rangos viajan en el manifiesto; el taller nunca consulta git.
    if opciones.solo_nuevo { manifiesto.rellenar_lineas_nuevas(&raiz); }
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
    let Ok(ajustes) = sentinela_base::config::ajustes() else { return false };
    let base = sentinela_base::ruta::con_tilde(std::path::Path::new(&ajustes.dir_remoto));
    dentro_de(&base, raiz)
}

/// `raiz` está dentro de `base`, comparando rutas reales (un symlink no engaña).
fn dentro_de(base: &std::path::Path, raiz: &std::path::Path) -> bool {
    let (Ok(base), Ok(raiz)) = (base.canonicalize(), raiz.canonicalize()) else { return false };
    raiz.starts_with(base)
}

/// Raíz del repositorio desde cualquier subcarpeta; `None` si no hay `.git` en `desde` ni en sus
/// ancestros (SG-218: sin lanzar `git` fuera de un repo).
pub(crate) fn raiz_git(desde: &std::path::Path) -> Option<PathBuf> {
    if !sentinela_base::salud::sync::en_repo_git(desde) { return None; }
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
    sentinela_base::ruta::dentro(&carpeta, nombre)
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
    // SG-129: --solo-nuevo sin rangos en el manifiesto seria un verde falso: error claro.
    if opciones.solo_nuevo && manifiesto.lineas_nuevas.is_empty() {
        eprintln!("sentinela: --solo-nuevo: el manifiesto no trae rangos de lineas nuevas; recalca el alcance en el portatil");
        return 2;
    }
    let version = env!("CARGO_PKG_VERSION");
    let plan = sentinela_alcance::plan::desde_manifiesto(&manifiesto, &opciones.raiz, version);
    // `check` solo posee la etapa de análisis; las de prueba son de `test`.
    // SG-129: con --solo-nuevo el sello completo no vale: hay que analizar y filtrar.
    // V106: con el arbol entero (--all, manifiesto sin rutas) tampoco: el sello es del cambio.
    let completa = manifiesto.rutas.is_empty();
    if se_responde_sin_analizar(&plan, opciones.solo_nuevo, completa) {
        if opciones.sarif { imprimir_sarif(&Resultado::default()); } else { println!("{}", plan.resumen_analisis()); }
        return 0;
    }

    // Una réplica vacía o desincronizada daría «cero archivos, cero hallazgos»: un verde falso
    // justo cuando el trabajo está sin llegar. Se dice y se sale con 2.
    if !opciones.raiz.is_dir() {
        eprintln!("sentinela: la réplica {} no existe: sincroniza el proyecto antes de analizar", opciones.raiz.display());
        return 2;
    }
    // Alcance sin rutas es el árbol entero (`--all`): la pasada completa.
    let archivos = if completa {
        descubrir::descubrir(&opciones.raiz)
    } else {
        descubrir::filtrar_tocados(&opciones.raiz, manifiesto.rutas.iter().cloned())
    };
    if archivos.is_empty() {
        if !completa && descubrir::alguna_existe_en_raiz(&opciones.raiz, manifiesto.rutas.iter().map(String::as_str)) {
            return responder_sin_fuentes(opciones);
        }
        eprintln!(
            "sentinela: ninguna de las {} rutas del alcance está en {}: réplica incompleta o desincronizada",
            manifiesto.rutas.len(), opciones.raiz.display()
        );
        return 2;
    }
    let mut resultado = motor::correr(&opciones.raiz, archivos, completa);
    // SG-129: en modo solo-nuevo el resultado se filtra a lo anadido/modificado del diff.
    let heredados = if opciones.solo_nuevo { filtrar_solo_nuevo(&mut resultado, &manifiesto.lineas_nuevas) } else { 0 };
    for aviso in &resultado.avisos {
        eprintln!("sentinela: {aviso}");
    }
    // Cero archivos leídos no es «limpio»: es un alcance sin réplica. Firmarlo daría un verde
    // que sobrevive a la sincronización y salta el análisis de verdad.
    if resultado.archivos == 0 {
        eprintln!("sentinela: no se leyó ningún archivo del alcance en {}", opciones.raiz.display());
        return 2;
    }
    if heredados > 0 { eprintln!("sentinela: --solo-nuevo: {heredados} hallazgos heredados fuera del diff no bloquean"); }
    if opciones.sarif { eprintln!("sentinela: {}", resultado.escaneados); } else { println!("{}", resultado.escaneados); }
    if opciones.sarif { imprimir_sarif(&resultado); } else if opciones.json { imprimir_json(&resultado); } else { imprimir_compacto(&resultado); }

    // Solo un verde se firma: cachear un rojo lo convertiría en un rojo fantasma.
    // Y solo una pasada completa firma el sello: --solo-nuevo no cubre la huella entera (SG-129).
    if !resultado.hallazgos.is_empty() { return 1; }
    if opciones.solo_nuevo { return 0; }
    if let Err(e) = cache::anotar(
        &manifiesto.proyecto, &plan.huella.valor, &plan.huella.commit, &plan.huella.rama,
        plan.nivel, &[Etapa::Analisis], version,
    ) {
        eprintln!("sentinela: sello no guardado: {e}");
    }
    0
}

/// V140: el portátil solo firma `analisis` si el alcance trae fuentes. Un manifiesto de solo docs
/// (o config) lo contesta el taller con `responder_sin_fuentes` sin firmar; firmarlo aquí daría
/// un verde que nadie comprobó.
fn firma_analisis(manifiesto: &Manifiesto, raiz: &std::path::Path) -> bool {
    manifiesto.rutas.is_empty()
        || !descubrir::filtrar_tocados(raiz, manifiesto.rutas.iter().cloned()).is_empty()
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
    // --all o un manifiesto sin rutas es el arbol entero: el sello del cambio no lo contesta.
    let completa = opciones.todo || manifiesto.rutas.is_empty();
    if se_responde_sin_analizar(&plan, opciones.solo_nuevo, completa) {
        if opciones.sarif { imprimir_sarif(&Resultado::default()); } else { println!("{}", plan.resumen_analisis()); }
        return 0;
    }
    #[cfg(feature = "taller")]
    {
        let ajustes = match sentinela_base::config::ajustes() {
            Ok(a) => a,
            Err(_) => {
                let mut local = opciones.clone();
                if !manifiesto.rutas.is_empty() { local.rutas = manifiesto.rutas.clone(); }
                return analisis_local(&local);
            }
        };
        let replicas = format!("{}/{}", ajustes.dir_remoto.trim_end_matches('/'), manifiesto.proyecto);
        let destino = crate::remoto::ruta_remota(&manifiesto.proyecto);
        // La réplica se cita: `PROYECTO TASKS` tiene espacio y `--raiz` es un solo argumento.
        let sub = format!(
            "check --en-taller --alcance {destino} --raiz {}{json}{sarif}{solo}",
            sentinela_base::cita::cita(&replicas),
            json = if opciones.json { " --json" } else { "" },
            sarif = if opciones.sarif { " --sarif" } else { "" },
            solo = if opciones.solo_nuevo { " --solo-nuevo" } else { "" },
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
        if codigo == 0 && firma_analisis(&manifiesto, &opciones.raiz) {
            let _ = cache::anotar(
                &manifiesto.proyecto, &manifiesto.huella, &manifiesto.commit, &manifiesto.rama,
                manifiesto.nivel, &[Etapa::Analisis], version,
            );
        }
        avisar_estado_repo(&opciones.raiz, opciones.json || opciones.sarif, completa);
        codigo
    }
    #[cfg(not(feature = "taller"))]
    {
        let mut local = opciones.clone();
        if !manifiesto.rutas.is_empty() { local.rutas = manifiesto.rutas.clone(); }
        analisis_local(&local)
    }
}

/// ¿La pasada se contesta sin analizar? Un nivel sin etapas, si. Un sello que cubre el analisis,
/// solo si la pasada no es `--solo-nuevo` ni completa: con `--all` (o un manifiesto sin rutas) la
/// pregunta es por el arbol entero y una firma vieja del mismo cambio no la contesta.
fn se_responde_sin_analizar(plan: &sentinela_alcance::plan::Plan, solo_nuevo: bool, completa: bool) -> bool {
    plan.sin_etapas() || (plan.analisis_cubierto() && !solo_nuevo && !completa)
}

/// El alcance no trae fuentes (solo `.gitignore`, config o docs sueltos): no hay nada que analizar
/// en este cambio, pero tampoco se firma el sello. La huella es la del arbol de codigo entero y
/// esa pasada no lo miro; firmarla daria un verde que nadie comprobo (lo destapo V106).
fn responder_sin_fuentes(opciones: &Opciones) -> i32 {
    if opciones.sarif {
        imprimir_sarif(&Resultado::default());
    } else if opciones.json {
        println!(
            "{}",
            serde_json::json!({"escaneados": "0", "archivos": 0, "bytes": 0, "hallazgos": [], "avisos": []})
        );
    } else {
        println!("OK (sin archivos fuente que analizar en el alcance)");
    }
    0
}

/// SG-129: conserva solo hallazgos cuya linea cae en un rango anadido/modificado del diff.
/// Devuelve cuantos heredados se han retirado (no bloquean, pero se anuncian).
fn filtrar_solo_nuevo(resultado: &mut Resultado, rangos: &std::collections::BTreeMap<String, Vec<(usize, usize)>>) -> usize {
    let normaliza = |r: &str| r.replace('\\', "/");
    let mapa: std::collections::BTreeMap<String, &Vec<(usize, usize)>> = rangos.iter().map(|(k, v)| (normaliza(k), v)).collect();
    let antes = resultado.hallazgos.len();
    resultado.hallazgos.retain(|h| {
        mapa.get(&normaliza(&h.ruta)).is_some_and(|rs| rs.iter().any(|(a, b)| (*a..=*b).contains(&h.linea)))
    });
    antes - resultado.hallazgos.len()
}

/// SG-128: lineas de arreglo, una por regla distinta en orden de aparicion.
fn lineas_de_sugerencia(hallazgos: &[Hallazgo]) -> Vec<String> {
    let mut vistas: Vec<&str> = Vec::new();
    let mut salida = Vec::new();
    for h in hallazgos {
        if !vistas.contains(&h.regla) {
            vistas.push(h.regla);
            salida.push(format!("  -> [{}] {}", h.regla, h.sugerencia));
        }
    }
    salida
}

fn imprimir_compacto(resultado: &Resultado) {
    for h in resultado.hallazgos.iter().take(MAXIMO_LINEAS) {
        println!("{}:{}: [{}] {}", h.ruta, h.linea, h.regla, h.mensaje);
    }
    // SG-128: el arreglo recomendado, una linea por regla distinta (no por hallazgo).
    for linea in lineas_de_sugerencia(&resultado.hallazgos) { println!("{linea}"); }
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

/// SG-219: el mismo resultado que `--json`, en SARIF 2.1.0 (stdout limpio: solo el documento).
fn imprimir_sarif(resultado: &Resultado) {
    let documento = sentinela_core::sarif::documento(&resultado.hallazgos, env!("CARGO_PKG_VERSION"));
    match serde_json::to_string_pretty(&documento) {
        Ok(texto) => println!("{texto}"),
        Err(e) => eprintln!("sentinela: no se pudo serializar: {e}"),
    }
}

#[cfg(test)]
mod pruebas {
    use super::dentro_de;
    use sentinela_core::motor::Resultado;

    /// SG-128: una linea de arreglo por regla distinta, en orden de aparicion.
    #[test]
    fn sg128_sugerencias_compactas_por_regla() {
        let h = |regla: &'static str, s: &'static str| sentinela_core::hallazgo::Hallazgo {
            regla, ruta: "a.rs".into(), linea: 1, mensaje: "m".into(), sugerencia: s, reemplazo: None,
        };
        let hallazgos = vec![h("regla-b", "haz B"), h("regla-a", "haz A"), h("regla-b", "haz B")];
        let lineas = super::lineas_de_sugerencia(&hallazgos);
        assert_eq!(lineas, vec!["  -> [regla-b] haz B".to_owned(), "  -> [regla-a] haz A".to_owned()]);
    }

    #[test]
    fn sg129_filtrar_solo_nuevo_conserva_lo_del_diff() {
        let mut resultado = Resultado::default();
        let h = |ruta: &str, linea: usize| sentinela_core::hallazgo::Hallazgo::nuevo("x", ruta, linea, "m");
        resultado.hallazgos = vec![h("src/a.rs", 1), h("src/a.rs", 2), h("src/a.rs", 5), h("src/b.rs", 2)];
        let mut rangos: std::collections::BTreeMap<String, Vec<(usize, usize)>> = std::collections::BTreeMap::new();
        rangos.insert("src/a.rs".to_owned(), vec![(2, 3)]);
        let fuera = super::filtrar_solo_nuevo(&mut resultado, &rangos);
        assert_eq!(fuera, 3);
        assert_eq!(resultado.hallazgos.len(), 1);
        assert_eq!(resultado.hallazgos[0].linea, 2);
    }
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

    fn plan_con(cubiertas: Vec<sentinela_alcance::nivel::Etapa>) -> sentinela_alcance::plan::Plan {
        let huella = sentinela_alcance::huella::Huella {
            valor: "a".repeat(64), commit: "c".into(), rama: "main".into(),
            rutas: vec![], raiz: std::path::PathBuf::from("."),
        };
        sentinela_alcance::plan::Plan {
            huella, nivel: sentinela_alcance::nivel::Nivel::Completo,
            stack: sentinela_alcance::stack::Stack::default(), pendientes: vec![], cubiertas,
        }
    }

    /// V140: un alcance sin fuentes (solo docs o config) no firma `analisis` en el portátil.
    #[test]
    fn v140_sin_fuentes_no_firma_analisis() {
        let raiz = std::env::temp_dir().join(format!("sentinela-v140-{}", std::process::id()));
        let _ = std::fs::create_dir_all(raiz.join("docs"));
        let _ = std::fs::write(raiz.join("docs/a.md"), "# a\n");
        let _ = std::fs::write(raiz.join("a.rs"), "fn main() {}\n");
        let man = |rutas: Vec<String>| sentinela_alcance::Manifiesto {
            huella: "a".repeat(64), commit: "c".into(), rama: "main".into(), proyecto: "p".into(),
            nivel: sentinela_alcance::nivel::Nivel::Completo, version: "1.0.0".into(), rutas, lineas_nuevas: Default::default(),
        };
        assert!(!super::firma_analisis(&man(vec!["docs/a.md".into()]), &raiz));
        assert!(super::firma_analisis(&man(vec!["a.rs".into()]), &raiz));
        assert!(super::firma_analisis(&man(vec![]), &raiz));
        let _ = std::fs::remove_dir_all(&raiz);
    }

    /// V106: con --all o --solo-nuevo un sello que cubre el analisis no contesta la pasada.
    #[test]
    fn v106_el_sello_no_contesta_all_ni_solo_nuevo() {
        let cubierto = plan_con(vec![sentinela_alcance::nivel::Etapa::Analisis]);
        assert!(super::se_responde_sin_analizar(&cubierto, false, false));
        assert!(!super::se_responde_sin_analizar(&cubierto, false, true), "con --all hay que analizar");
        assert!(!super::se_responde_sin_analizar(&cubierto, true, false), "con --solo-nuevo hay que analizar");
        assert!(!super::se_responde_sin_analizar(&plan_con(vec![]), false, false));
    }
}
