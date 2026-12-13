//! Binario `sentinela`. La lógica vive en los otros crates; aquí solo el contrato de la CLI.
//!
//! [por que `std::process::exit` y no `?`] Un gate necesita decir «hay hallazgos» con el código
//! de salida (1), distinto de «no se pudo ejecutar» (2); `?` siempre saldría con 1.

use std::path::PathBuf;

use clap::{Parser, Subcommand};

mod alcance;
mod check;
mod mando;
mod prueba;
mod remoto;

#[derive(Parser)]
#[command(name = "sentinela", version, about = "Gate y mando del taller en un solo binario")]
struct Cli {
    #[command(subcommand)]
    comando: Comando,
}

#[derive(Subcommand)]
enum Comando {
    /// Analiza el árbol y falla si hay hallazgos.
    Check {
        /// Exige cero hallazgos en todo el árbol (autovigilancia).
        #[arg(long)]
        all: bool,
        /// Lee las rutas tocadas de la entrada estándar, una por línea.
        #[arg(long = "touched-stdin")]
        tocados_stdin: bool,
        /// Raíz del análisis; por defecto, el directorio actual.
        #[arg(long)]
        raiz: Option<String>,
        /// Salida JSON completa para el tablero.
        #[arg(long)]
        json: bool,
        /// Rutas concretas (relativas a la raíz).
        rutas: Vec<String>,
        /// Manifiesto de alcance escrito en el portátil: aporta huella, proyecto y rutas.
        #[arg(long)]
        alcance: Option<String>,
        /// Ya estamos en la 89: analizar aquí en vez de delegar.
        #[arg(long = "en-taller")]
        en_taller: bool,
    },
    /// Calcula el alcance del cambio y deja el manifiesto para la 89 (solo portátil).
    Alcance {
        /// Raíz del proyecto; por defecto, el directorio actual.
        #[arg(long)]
        raiz: Option<String>,
        /// Nombre del proyecto (carpeta de la caché); por defecto, el de la raíz.
        #[arg(long)]
        proyecto: Option<String>,
        /// Fuerza el nivel completo.
        #[arg(long)]
        completo: bool,
        /// Nivel explícito: docs, front-rapido, rust-rapido o completo.
        #[arg(long)]
        nivel: Option<String>,
        /// Dónde dejar el manifiesto JSON para el wrapper.
        #[arg(long)]
        salida: Option<String>,
    },
    /// Compila y prueba en la 89 solo lo que el alcance exige, sin repetir lo ya verde.
    Test {
        /// Filtro de `cargo test`.
        filtro: Option<String>,
        /// Manifiesto de alcance escrito en el portátil.
        #[arg(long)]
        alcance: Option<String>,
        /// Raíz del proyecto; por defecto, el directorio actual.
        #[arg(long)]
        raiz: Option<String>,
        /// Nombre del proyecto (carpeta de caché y de la réplica).
        #[arg(long)]
        proyecto: Option<String>,
        /// Ya estamos en la 89: no delegar, correr aquí.
        #[arg(long = "en-taller")]
        en_taller: bool,
    },
    /// Cierra una tarea: árbol limpio, tarea fuera del roadmap y sello vigente.
    Close {
        /// Id del proyecto; sin él, el de la carpeta actual.
        id: Option<String>,
        /// Id de la tarea del plan, tal cual aparece en `roadmap.md`.
        #[arg(long)]
        tarea: String,
        /// Carpeta del proyecto; por defecto, el directorio actual.
        #[arg(long)]
        raiz: Option<String>,
    },
    /// Lista las reglas con su familia y qué detectan.
    Reglas {
        #[arg(long)]
        json: bool,
    },
    /// Explica una regla: qué detecta y cómo se arregla.
    Explicar {
        /// Nombre de la regla (acepta el sufijo `-rs` opcional).
        regla: String,
        #[arg(long)]
        json: bool,
    },
    /// Instala el binario en la 89 desde la réplica (deja `.prev` para volver atrás).
    SelfInstall {
        /// Host del taller; por defecto, el de la config.
        #[arg(long)]
        host: Option<String>,
        /// Carpeta del proyecto `sentinela` en la 89; por defecto, `<dir_remoto>/sentinela`.
        #[arg(long)]
        dir: Option<String>,
    },
    /// Corre un comando bajo la cola del taller (candado, techo de memoria y preflight).
    Heavy {
        /// Comando y argumentos; todo lo que va detrás.
        #[arg(trailing_var_arg = true, required = true)]
        comando: Vec<String>,
    },
    /// Barrido de limpieza de la 89 (siempre como `dev`, nunca como `root`).
    SweepDev {
        /// Solo dice qué borraría; no borra nada.
        #[arg(long = "dry-run")]
        dry_run: bool,
    },
    /// Foto del taller en el JSON del panel (contrato v1).
    Sonda {
        /// Añade la foto a `~/taller/_datos/estado.jsonl`.
        #[arg(long)]
        registrar: bool,
    },
    /// Recrea las sesiones `tmux` caídas de los proyectos supervisados.
    Vigilar,
    /// Arranca (o repara) un proyecto en la 89 y lo deja visible desde el portátil.
    Up {
        /// Id del proyecto en el registro.
        id: String,
        /// Restaura la base de la 89 desde el portátil aunque ya esté arriba.
        #[arg(long)]
        bd: bool,
        /// No toca la base (arranque rápido tras cambiar código).
        #[arg(long = "sin-bd")]
        sin_bd: bool,
        /// Fuerza el modo dev.
        #[arg(long)]
        dev: bool,
        /// Fuerza el modo build (el front compilado lo sirve el backend).
        #[arg(long)]
        build: bool,
        /// Deja el proyecto bajo el vigilante (reinicio automático).
        #[arg(long)]
        permanente: bool,
        /// Lo saca del vigilante.
        #[arg(long = "no-permanente", conflicts_with = "permanente")]
        no_permanente: bool,
        /// Solo reabre el túnel del portátil, sin sesiones ni preparación.
        #[arg(long = "solo-tunel")]
        solo_tunel: bool,
        /// Carpeta del área de trabajo; por defecto se busca hacia arriba.
        #[arg(long)]
        area: Option<String>,
    },
    /// Para las sesiones del proyecto y cierra sus túneles.
    Stop {
        id: String,
        #[arg(long)]
        area: Option<String>,
    },
    /// Estado real (sesiones, dueños, sondas y túnel) de uno o todos los proyectos.
    Status {
        id: Option<String>,
        /// Incluye los proyectos sin servicio.
        #[arg(long = "con-ignorados")]
        con_ignorados: bool,
        #[arg(long)]
        area: Option<String>,
    },
    /// Últimas líneas de los logs de cada puerto del proyecto.
    Logs {
        id: String,
        /// Líneas por puerto.
        #[arg(long, default_value_t = 40)]
        lineas: usize,
        #[arg(long)]
        area: Option<String>,
    },
    /// URLs que el navegador del portátil alcanza.
    Open {
        id: String,
        #[arg(long)]
        area: Option<String>,
    },
    /// Lee o fija la bandera `permanente` del proyecto en el registro.
    Permanente {
        id: String,
        /// Sin bandera, solo dice cómo está.
        #[arg(long = "si", conflicts_with = "no")]
        si: bool,
        #[arg(long = "no", conflicts_with = "si")]
        no: bool,
        #[arg(long)]
        area: Option<String>,
    },
    /// Compila el `.exe` de Windows de una app de escritorio y lo instala en el portátil.
    App {
        /// Id del proyecto en el registro.
        id: String,
        #[arg(long)]
        area: Option<String>,
    },
    /// Artefactos que un proyecto consume de otro y si están al día.
    Artefactos {
        /// Salida JSON completa.
        #[arg(long)]
        json: bool,
        #[arg(long)]
        area: Option<String>,
    },
    /// Mapa de puertos del área: colisiones, deriva de `.env` y quién ocupa cada uno.
    Puertos {
        /// Salida JSON completa.
        #[arg(long)]
        json: bool,
        #[arg(long)]
        area: Option<String>,
    },
    /// Corre cargo en la 89 con el entorno, el target y la base de datos de la rama.
    Cargo {
        /// Subcomando y argumentos de cargo; todo lo que va detrás.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
        /// Id del proyecto; por defecto, el del repositorio actual.
        #[arg(long)]
        proyecto: Option<String>,
        #[arg(long)]
        area: Option<String>,
    },
    /// Vulnerabilidades conocidas en las dependencias, medidas en la 89.
    Audit {
        /// Sobre un proyecto del registro; sin él, todos los activos.
        #[arg(long)]
        proyecto: Option<String>,
        /// Salida JSON completa.
        #[arg(long)]
        json: bool,
        /// Ignora la caché y vuelve a preguntar (la base de RUSTSEC cambia sin tocar el lockfile).
        #[arg(long)]
        fresco: bool,
        #[arg(long)]
        area: Option<String>,
    },
    /// Busca datos personales en lo que se va a comitear, en el árbol o en el historial.
    Privacidad {
        /// Lo que entraría en el próximo commit (por defecto).
        #[arg(long)]
        staged: bool,
        /// Todo lo rastreado por git.
        #[arg(long)]
        todo: bool,
        /// Las líneas añadidas de todos los commits.
        #[arg(long)]
        historial: bool,
        /// Repo a escanear; por defecto, el directorio actual.
        #[arg(long)]
        raiz: Option<String>,
        /// Términos privados; por defecto, `~/.config/sentinela/privacidad.local.toml`.
        #[arg(long)]
        config: Option<String>,
    },
    /// Publica un dev de la 89 en `<nombre>-dev.<zona>` por el túnel de Cloudflare.
    PublicarHost {
        /// Host completo, por ejemplo `mn-dev.wandori.us`.
        host: String,
        /// Puerto de la 89 que se publica.
        #[arg(long)]
        puerto: Option<u16>,
        /// Proyecto del registro cuyo `hostsPublicos` se actualiza.
        #[arg(long)]
        proyecto: Option<String>,
        /// Host del que copiar la política de Access al crear la app.
        #[arg(long = "copiar-acceso")]
        copiar_acceso: Option<String>,
        /// Cambia el destino de un host ya publicado.
        #[arg(long)]
        repuntar: bool,
        /// Escribe en Cloudflare y en `registro.json` (por defecto solo enseña el plan).
        #[arg(long)]
        aplicar: bool,
        #[arg(long)]
        area: Option<String>,
    },
    /// Gestiona la configuración global de sentinela.
    #[command(subcommand)]
    Config(ConfigComando),
}

#[derive(Subcommand)]
enum ConfigComando {
    /// Comprueba que la config existe, tiene los permisos correctos y las claves conocidas.
    Doctor,
    /// Genera config.toml a partir de la config privada del taller (solo lectura, no escribe).
    Migrar {
        /// Carpeta del área de trabajo.
        #[arg(long)]
        area: Option<String>,
    },
}

fn main() {
    let cli = Cli::parse();
    let codigo = match cli.comando {
        Comando::Check { all, tocados_stdin, raiz, json, rutas, alcance, en_taller } => {
            let opciones = check::Opciones {
                todo: all,
                tocados_stdin,
                raiz: raiz.map_or_else(|| PathBuf::from("."), PathBuf::from),
                json,
                rutas,
                alcance: alcance.map(PathBuf::from),
                en_taller,
            };
            check::ejecutar(&opciones)
        }
        Comando::Alcance { raiz, proyecto, completo, nivel, salida } => {
            let raiz = raiz.map_or_else(|| PathBuf::from("."), PathBuf::from);
            let proyecto = proyecto.unwrap_or_else(|| nombre_de_proyecto(&raiz));
            alcance::ejecutar(&alcance::Opciones {
                raiz,
                proyecto,
                completo,
                nivel,
                salida: salida.map(PathBuf::from),
            })
        }
        Comando::Test { filtro, alcance, raiz, proyecto, en_taller } => {
            let raiz = raiz.map_or_else(|| PathBuf::from("."), PathBuf::from);
            preparar_prueba(&raiz, &proyecto, filtro, alcance.map(PathBuf::from), en_taller)
        }
        Comando::Close { id, tarea, raiz } => sentinela_taller::cierre::ejecutar(
            &sentinela_taller::cierre::Opciones {
                id: id.as_deref(),
                tarea: &tarea,
                raiz: raiz.map_or_else(|| PathBuf::from("."), PathBuf::from),
            },
        ),
        Comando::Reglas { json } => resultado(sentinela_taller::reglas(json)),
        Comando::Explicar { regla, json } => resultado(sentinela_taller::explicar(&regla, json)),
        Comando::SelfInstall { host, dir } => instalar(host, dir),
        Comando::Heavy { comando } => {
            // Un `heavy` de fuera del taller es casi siempre un error de dedo: el contrato de la 89
            // dice que nada compila fuera de `cm-heavy`, y aquí estamos dentro de él.
            if cfg!(not(target_os = "linux")) {
                eprintln!("sentinela: `heavy` solo tiene sentido en la 89 (Linux); aquí no hay cola que pedir");
                2
            } else {
                sentinela_infra::heavy::ejecutar(&comando, &sentinela_infra::heavy::Config::default())
            }
        }
        Comando::SweepDev { dry_run } => {
            if cfg!(not(target_os = "linux")) {
                eprintln!("sentinela: `sweep-dev` corre en la 89 (Linux); nada que barrer aquí");
                2
            } else {
                sentinela_infra::sweep::ejecutar(dry_run)
            }
        }
        Comando::Sonda { registrar } => sentinela_infra::sonda::ejecutar(registrar),
        Comando::Vigilar => sentinela_infra::vigilante::ejecutar(),
        Comando::Up { id, bd, sin_bd, dev, build, permanente, no_permanente, solo_tunel, area } => {
            mando::up(&mando::UpArgs {
                id, bd, sin_bd, dev, build,
                permanente: if permanente { Some(true) } else if no_permanente { Some(false) } else { None },
                solo_tunel, area,
            })
        }
        Comando::Stop { id, area } => mando::stop(&id, &area),
        Comando::Status { id, con_ignorados, area } => mando::status(id.as_deref(), con_ignorados, &area),
        Comando::Logs { id, lineas, area } => mando::logs(&id, lineas, &area),
        Comando::Open { id, area } => mando::open(&id, &area),
        Comando::Permanente { id, si, no, area } => {
            mando::permanente(&id, if si { Some(true) } else if no { Some(false) } else { None }, &area)
        }
        Comando::App { id, area } => mando::app(&id, &area),
        Comando::Artefactos { json, area } => mando::artefactos(json, &area),
        Comando::Puertos { json, area } => mando::puertos(json, &area),
        Comando::Cargo { args, proyecto, area } => mando::cargo(&args, &proyecto, &area),
        Comando::Audit { proyecto, json, fresco, area } => mando::audit(&proyecto, json, fresco, &area),
        Comando::Privacidad { staged, todo, historial, raiz, config } => {
            mando::privacidad(staged, todo, historial, &raiz, &config)
        }
        Comando::PublicarHost { host, puerto, proyecto, copiar_acceso, repuntar, aplicar, area } => {
            mando::publicar_host(&mando::PublicarArgs { host, puerto, proyecto, copiar_acceso, repuntar, aplicar, area })
        }
        Comando::Config(ConfigComando::Doctor) => resultado(sentinela_taller::config::doctor()),
        Comando::Config(ConfigComando::Migrar { area }) => {
            resultado(sentinela_taller::config::migrar(area.as_deref()))
        }
    };
    std::process::exit(codigo);
}

/// `self-install`: host y carpeta por defecto salen de la config del taller.
fn instalar(host: Option<String>, dir: Option<String>) -> i32 {
    let ajustes = match sentinela_taller::config::ajustes() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("sentinela: {e}");
            return 2;
        }
    };
    let host = host.unwrap_or_else(|| ajustes.host.clone());
    let dir = dir.unwrap_or_else(|| format!("{}/sentinela", ajustes.dir_remoto.trim_end_matches('/')));
    remoto::self_install(&host, &dir)
}

/// Resuelve de la config lo que `test` necesita para llegar a la 89.
fn preparar_prueba(
    raiz: &std::path::Path,
    proyecto: &Option<String>,
    filtro: Option<String>,
    alcance: Option<PathBuf>,
    en_taller: bool,
) -> i32 {
    let ajustes = match sentinela_taller::config::ajustes() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("sentinela: {e}");
            return 2;
        }
    };
    // El análisis vive en la 89; sin esta parada, `--local` compilaría en el portátil.
    if !en_taller && ajustes.lugar != "taller" {
        eprintln!("sentinela: [analisis] lugar = {:?}: `test` solo sabe correr en el taller", ajustes.lugar);
        return 2;
    }
    let nombre = proyecto.clone().or_else(|| {
        alcance.as_ref().and_then(|r| sentinela_alcance::Manifiesto::leer(r).ok()).map(|m| m.proyecto)
    }).unwrap_or_else(|| nombre_de_proyecto(raiz));
    let rama = alcance_de_rama(&alcance);
    prueba::ejecutar(&prueba::Opciones {
        alcance,
        // En la 89 la réplica ya es la raíz; llega con `~` y se expande aquí.
        raiz: sentinela_taller::ruta::con_tilde(raiz),
        proyecto: Some(nombre.clone()),
        filtro,
        host: ajustes.host,
        dir_remoto: format!("{}/{}", ajustes.dir_remoto.trim_end_matches('/'), nombre),
        target: format!("{}/{}_{}", ajustes.target_base.trim_end_matches('/'), nombre, rama),
        // `cm-heavy` vive en `/usr/local/bin`, que el PATH no interactivo de ssh puede no traer
        // (y el `preludio` del taller mete el node por delante). Ruta absoluta, sin adivinar.
        lock: format!("/usr/local/bin/{}", ajustes.lock),
        en_taller,
    })
}

/// Rama del manifiesto, saneada como `rcargo`: el target es `<proyecto>_<rama-slug>`.
fn alcance_de_rama(alcance: &Option<PathBuf>) -> String {
    let rama = alcance.as_ref()
        .and_then(|r| sentinela_alcance::Manifiesto::leer(r).ok())
        .map(|m| m.rama)
        .unwrap_or_else(|| "main".to_owned());
    let limpio: String = rama.to_lowercase().chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let limpio = limpio.trim_matches('-').to_owned();
    if limpio.is_empty() { "main".to_owned() } else { limpio }
}

/// Nombre del proyecto a partir de su carpeta: `MN-Inmobiliaria`, no `MN-Inmobiliaria/.`.
fn nombre_de_proyecto(raiz: &std::path::Path) -> String {
    raiz.canonicalize().ok()
        .and_then(|r| r.file_name().map(|n| n.to_string_lossy().into_owned()))
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "proyecto".to_owned())
}

/// Traduce un `Result` de la CLI a código de salida, diciendo el error por stderr.
fn resultado(r: anyhow::Result<()>) -> i32 {
    match r {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("sentinela: {e}");
            2
        }
    }
}
