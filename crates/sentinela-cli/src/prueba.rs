/*! `sentinela test [filtro]`: compila y prueba en la 89 solo las etapas que el alcance pide.

[por que el plan se calcula en la 89] El sello verde y el `cm-heavy` viven allí: quien corre las
etapas es quien sabe qué ya está medido. El portátil solo calcula la huella (necesita `.git`) y
manda el manifiesto; este comando corre en la 89 con `--en-taller` y no crea nada propio.

[por que no hay `cargo` invocado por fuera de `cm-heavy`] AGENTS §2: el lock, el target y
`RUSTC_WRAPPER=` son del wrapper. Aquí se compone exactamente esa línea (`rcargo` la genera igual)
porque el binario ya está en la 89 y no puede volver a pasar por Node. */

use std::path::{Path, PathBuf};

use sentinela_alcance::cache::{self, Sello};
use sentinela_alcance::nivel::{Etapa, Nivel};
use sentinela_alcance::plan::{self, Plan};
use sentinela_alcance::Manifiesto;

pub struct Opciones {
    /// Manifiesto del portátil; sin él se usa la huella del árbol entero y el nivel completo.
    pub alcance: Option<PathBuf>,
    pub raiz: PathBuf,
    pub proyecto: Option<String>,
    /// Filtro de `cargo test`.
    pub filtro: Option<String>,
    /// Host SSH del taller (`dev89`).
    pub host: String,
    /// Réplica del proyecto en la 89 (`/home/dev/taller/<id>`).
    pub dir_remoto: String,
    /// `CARGO_TARGET_DIR` del proyecto en la 89.
    pub target: String,
    /// Envoltorio de carga pesada (`cm-heavy`).
    pub lock: String,
    /// Ejecutarse aquí mismo: es la 89, ya con la réplica delante.
    pub en_taller: bool,
}

pub fn ejecutar(opciones: &Opciones) -> i32 {
    if opciones.en_taller { return local(opciones); }
    delegar(opciones)
}

/// Ejecuta las etapas que falten, aquí. Devuelve el código de salida del gate.
fn local(opciones: &Opciones) -> i32 {
    let version = env!("CARGO_PKG_VERSION");
    let plan = match calcular(opciones, version) {
        Ok(plan) => plan,
        Err(e) => {
            eprintln!("sentinela: {e}");
            return 2;
        }
    };
    if plan.cache_hit() {
        println!("{}", plan.resumen());
        return 0;
    }
    let pendientes: Vec<Etapa> = plan.pendientes.iter().copied()
        .filter(|e| plan.nivel.etapas_prueba().contains(e)).collect();
    if pendientes.is_empty() {
        println!("{}", plan.resumen());
        println!("pendiente de análisis: usa `sentinela check --alcance`");
        return 1;
    }
    println!("{}", plan.resumen());

    let mut verdes: Vec<Etapa> = plan.cubiertas.clone();
    for etapa in pendientes {
        if let Err(codigo) = correr(opciones, &plan, etapa) { return codigo; }
        verdes.push(etapa);
    }
    if let Err(e) = firmar(opciones, &plan, &verdes, version) {
        eprintln!("sentinela: sello no guardado: {e}");
    }
    0
}

/// Lleva el manifiesto a la 89 y corre allí el mismo binario en modo `--en-taller`.
///
/// [por que por stdin y no por `scp`] Un `scp` es un segundo camino a la misma máquina; con la
/// entrada estándar el manifiesto viaja en la misma conexión que la orden y no queda un archivo
/// suelto que limpiar. `BatchMode=yes` impide que ssh se quede pidiendo contraseña.
fn delegar(opciones: &Opciones) -> i32 {
    let manifiesto = match &opciones.alcance {
        Some(ruta) => match Manifiesto::leer(ruta) {
            Ok(m) => m,
            Err(e) => {
                eprintln!("sentinela: {e}");
                return 2;
            }
        },
        None => {
            eprintln!("sentinela: `test` fuera del taller necesita `--alcance` (lo escribe `sentinela alcance`)");
            return 2;
        }
    };
    let proyecto = opciones.proyecto.clone().unwrap_or_else(|| manifiesto.proyecto.clone());
    let remoto = format!("{}/{}", opciones.dir_remoto.trim_end_matches('/'), proyecto);
    let destino = crate::remoto::ruta_remota(&proyecto);
    let filtro = opciones.filtro.as_ref().map(|f| format!(" --{f}")).unwrap_or_default();
    // El manifiesto entra por stdin y se escribe con `cat`: sin comillas en el JSON, sin escapes.
    let orden = format!(
        "mkdir -p ~/.local/share/sentinela/alcance && cat > {destino} && \
         sentinela test --en-taller --alcance {destino} --raiz {remoto} --proyecto {proyecto}{filtro}"
    );
    // La salida del remoto va a la consola del agente tal cual: es la evidencia que se lee.
    crate::remoto::delegar_manifiesto(&opciones.host, &orden, &manifiesto)
}

fn calcular(opciones: &Opciones, version: &str) -> anyhow::Result<Plan> {
    if let Some(ruta) = &opciones.alcance {
        let manifiesto = Manifiesto::leer(ruta)?;
        return Ok(plan::desde_manifiesto(&manifiesto, &opciones.raiz, version));
    }
    let proyecto = opciones.proyecto.clone().unwrap_or_else(|| "proyecto".to_owned());
    plan::desde_arbol(&opciones.raiz, &proyecto, version, Nivel::Completo)
}

/// Corre una etapa con el entorno del wrapper. `Err(codigo)` si falla lo que se mide.
fn correr(opciones: &Opciones, plan: &Plan, etapa: Etapa) -> Result<(), i32> {
    if etapa == Etapa::Tsc { return correr_tsc(opciones, plan); }
    let args = argumentos(opciones, plan, etapa);
    eprintln!("sentinela: {etapa} en la 89…", etapa = etapa.etiqueta());
    // `cm-heavy` es el envoltorio del taller: sin él, dos builds pisan el mismo target.
    let estado = std::process::Command::new(&opciones.lock)
        .args(&args)
        .env("CARGO_TARGET_DIR", &opciones.target)
        .env("RUSTC_WRAPPER", "")
        .current_dir(&opciones.dir_remoto)
        .status();
    match estado {
        Ok(s) if s.success() => Ok(()),
        Ok(_) => Err(1),
        Err(e) => {
            eprintln!("sentinela: no se pudo ejecutar {}: {e}", opciones.lock);
            Err(2)
        }
    }
}

/// `tsc --noEmit` en cada front. No pasa por `cm-heavy`: no compila Rust ni toca el target.
fn correr_tsc(opciones: &Opciones, plan: &Plan) -> Result<(), i32> {
    let raiz = Path::new(&opciones.dir_remoto);
    let fronts = plan.stack.fronts(raiz);
    if fronts.is_empty() {
        eprintln!("sentinela: front-rapido sin `package.json` en la réplica; no hay tsc que correr");
        return Err(2);
    }
    for front in fronts {
        eprintln!("sentinela: tsc en {}…", front_relativo(raiz, &front));
        match std::process::Command::new("npx").args(["tsc", "--noEmit"]).current_dir(&front).status() {
            Ok(s) if s.success() => {}
            Ok(_) => return Err(1),
            Err(e) => {
                eprintln!("sentinela: no se pudo ejecutar npx: {e}");
                return Err(2);
            }
        }
    }
    Ok(())
}

fn argumentos(opciones: &Opciones, plan: &Plan, etapa: Etapa) -> Vec<String> {
    match etapa {
        Etapa::Analisis | Etapa::Tsc => Vec::new(),
        Etapa::CargoCheck => vec!["cargo".into(), "check".into(), "--all-targets".into()],
        Etapa::TestsCrate => {
            // Solo los crates que tocó el cambio; el resto ya quedó verde en su corrida.
            let crates = sentinela_alcance::clasificador::crates_tocados(&plan.huella.rutas);
            let mut v: Vec<String> = vec!["cargo".into(), "test".into()];
            for c in crates { v.push("-p".into()); v.push(c); }
            if let Some(filtro) = &opciones.filtro { v.push(filtro.clone()); }
            v
        }
        Etapa::Clippy => vec!["cargo".into(), "clippy".into(), "--all-targets".into(), "--".into(), "-D".into(), "warnings".into()],
        Etapa::SuiteCompleta => vec!["cargo".into(), "test".into(), "--workspace".into()],
    }
}

fn firmar(opciones: &Opciones, plan: &Plan, verdes: &[Etapa], version: &str) -> anyhow::Result<()> {
    let proyecto = match &opciones.alcance {
        Some(ruta) => Manifiesto::leer(ruta)?.proyecto,
        None => opciones.proyecto.clone().unwrap_or_else(|| "proyecto".to_owned()),
    };
    let sello = Sello {
        huella: plan.huella.valor.clone(),
        commit: plan.huella.commit.clone(),
        rama: plan.huella.rama.clone(),
        nivel: plan.nivel,
        etapas: verdes.to_vec(),
        version: version.to_owned(),
        registrado: cache::ahora(),
    };
    cache::guardar(&proyecto, &sello)
}

/// Ruta de un front del proyecto sin el prefijo de la raíz (para `cd` dentro de la réplica).
pub fn front_relativo(raiz: &Path, front: &Path) -> String {
    front.strip_prefix(raiz).unwrap_or(Path::new(".")).to_string_lossy().replace('\\', "/")
}
