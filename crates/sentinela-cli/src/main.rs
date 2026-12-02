//! Binario `sentinela`. En `S0` solo el contrato mínimo: `--version`, `--help`,
//! `config doctor` y `config migrar` (lectura de la config privada del taller).

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "sentinela", version, about = "Gate y mando del taller en un solo binario")]
struct Cli {
    #[command(subcommand)]
    comando: Comando,
}

#[derive(Subcommand)]
enum Comando {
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

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    match cli.comando {
        Comando::Config(ConfigComando::Doctor) => sentinela_taller::config::doctor(),
        Comando::Config(ConfigComando::Migrar { area }) => {
            sentinela_taller::config::migrar(area.as_deref())
        }
    }
}
