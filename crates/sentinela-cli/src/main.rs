//! Binario `sentinela`. La lógica vive en los otros crates; aquí solo el contrato de la CLI.
//!
//! [por que `std::process::exit` y no `?`] Un gate necesita decir «hay hallazgos» con el código
//! de salida (1), distinto de «no se pudo ejecutar» (2); `?` siempre saldría con 1.

use std::path::PathBuf;

use clap::{Parser, Subcommand};

mod check;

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
        Comando::Check { all, tocados_stdin, raiz, json, rutas } => {
            let opciones = check::Opciones {
                todo: all,
                tocados_stdin,
                raiz: raiz.map_or_else(|| PathBuf::from("."), PathBuf::from),
                json,
                rutas,
            };
            check::ejecutar(&opciones)
        }
        Comando::Config(ConfigComando::Doctor) => resultado(sentinela_taller::config::doctor()),
        Comando::Config(ConfigComando::Migrar { area }) => {
            resultado(sentinela_taller::config::migrar(area.as_deref()))
        }
    };
    std::process::exit(codigo);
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
