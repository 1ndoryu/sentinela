//! Subcomandos de `sentinela kaggle` (SG-176).

use clap::Subcommand;

#[derive(Subcommand)]
pub enum KaggleAccion {
    /// Comprueba token, permisos y usuario de Kaggle (nunca imprime el token).
    Doctor,
    /// Empaqueta y lanza un kernel privado en Kaggle; devuelve el ref sin esperar.
    Push {
        /// Script .py o carpeta con kernel.py/main.py.
        ruta: String,
        /// Slug del kernel (o usuario/slug); por defecto `<slug_prefijo>-<stem>`.
        #[arg(long)]
        slug: Option<String>,
        /// Fuerza GPU (T4 x2/P100).
        #[arg(long)]
        gpu: bool,
        /// Fuerza CPU.
        #[arg(long)]
        cpu: bool,
        /// Activa internet (por defecto ya activo).
        #[arg(long)]
        internet: bool,
        /// Desactiva internet.
        #[arg(long = "sin-internet")]
        sin_internet: bool,
        /// Archivo de entrada dentro de la carpeta (por defecto kernel.py o main.py).
        #[arg(long)]
        entrada: Option<String>,
        /// Espera hasta 5 min a que Kaggle asigne GPU; si no, sugiere otro medio.
        #[arg(long = "esperar-gpu")]
        esperar_gpu: bool,
    },
    /// Consulta puntual del estado del kernel (sin polling).
    Status {
        /// Slug del kernel (o usuario/slug).
        slug: Option<String>,
    },
    /// Descarga /kaggle/working al destino local.
    Output {
        /// Slug del kernel (o usuario/slug).
        slug: Option<String>,
        /// Carpeta local de destino.
        #[arg(long)]
        destino: String,
        /// Manifiesto JSON nombre→sha256 para verificar.
        #[arg(long = "verificar-sha256")]
        verificar_sha256: Option<String>,
    },
}
