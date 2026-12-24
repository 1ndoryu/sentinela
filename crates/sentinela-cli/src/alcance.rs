/*! `sentinela alcance`: el cerebro del portátil. Calcula qué hay que verificar y lo deja en un papel.

[por que este comando vive separado de `check`] `check` corre en el taller, donde no hay `.git`. Este
corre en el portátil, donde sí, y no analiza nada: solo mira `git diff`, decide el nivel y escribe
el manifiesto que el wrapper manda al taller junto con las rutas tocadas.

[por que también informa del sello] Un agente que pregunta «¿qué toca?» necesita la misma respuesta
que usará el cierre: si ya hay cache hit, se le dice aquí y no se compila nada. */

use std::path::PathBuf;

use sentinela_alcance::manifiesto::Manifiesto;
use sentinela_alcance::nivel::Nivel;
use sentinela_alcance::plan;

pub struct Opciones {
    pub raiz: PathBuf,
    /// Nombre del proyecto: nombra la carpeta de la caché.
    pub proyecto: String,
    /// Fuerza el nivel completo (equivalente a `--full`).
    pub completo: bool,
    /// Confirma la suite completa sobre un alcance que no la pide (SG-12).
    pub completa: bool,
    /// Motivo registrado de esa confirmación.
    pub motivo: Option<String>,
    /// Nivel pedido a mano; manda sobre el clasificador.
    pub nivel: Option<String>,
    /// Dónde escribir el manifiesto; sin esto, solo se informa.
    pub salida: Option<PathBuf>,
}

pub fn ejecutar(opciones: &Opciones) -> i32 {
    if !sentinela_alcance::git::es_repo(&opciones.raiz) {
        eprintln!("sentinela: {} no es un repo git; el alcance se calcula en el portátil", opciones.raiz.display());
        return 2;
    }
    let version = env!("CARGO_PKG_VERSION");
    let nivel = match opciones.nivel.as_deref().map(Nivel::de) {
        Some(Some(nivel)) => Some(nivel),
        Some(None) => {
            eprintln!("sentinela: nivel desconocido; usa docs, front-rapido, rust-rapido o completo");
            return 2;
        }
        None => None,
    };
    let plan = match plan::calcular(&opciones.raiz, &opciones.proyecto, version, opciones.completo, nivel) {
        Ok(plan) => plan,
        Err(e) => {
            eprintln!("sentinela: {e}");
            return 2;
        }
    };

    let pedido = if opciones.completo || nivel == Some(Nivel::Completo) { Nivel::Completo } else { plan.nivel };
    if pedido == Nivel::Completo {
        let real = sentinela_alcance::clasificador::clasificar(&plan.huella.rutas, &sentinela_alcance::stack::Stack::detectar(&opciones.raiz), false);
        let sugerencia = sentinela_alcance::clasificador::filtro_de_modulo(&plan.huella.rutas).map(|f| format!("sentinela test {f}")).unwrap_or_else(|| "sentinela alcance y sentinela test <filtro>".to_owned());
        if let Err(codigo) = sentinela_taller::uso::comprobar(&opciones.proyecto, plan.huella.corta(), real, pedido, opciones.completa, opciones.motivo.as_deref(), &sugerencia) { return codigo; }
    }
    let manifiesto = Manifiesto {
        huella: plan.huella.valor.clone(),
        commit: plan.huella.commit.clone(),
        rama: plan.huella.rama.clone(),
        proyecto: opciones.proyecto.clone(),
        nivel: plan.nivel,
        version: version.to_owned(),
        rutas: plan.huella.rutas.clone(),
        lineas_nuevas: Default::default(),
    };
    let mut manifiesto = manifiesto;
    if opciones.salida.is_some() { manifiesto.rellenar_lineas_nuevas(&opciones.raiz); }
    if let Some(ruta) = &opciones.salida {
        if let Err(e) = manifiesto.escribir(ruta) {
            eprintln!("sentinela: {e}");
            return 2;
        }
    }
    // La primera línea es la que un agente lee; el detalle va detrás.
    println!("{}", plan.resumen());
    println!("rama {} commit {} archivos {}", plan.huella.rama, plan.huella.commit, plan.huella.rutas.len());
    if !plan.cubiertas.is_empty() {
        let nombres: Vec<&str> = plan.cubiertas.iter().map(|e| e.etiqueta()).collect();
        println!("sello verde cubre: {}", nombres.join(", "));
    }
    if let Some(ruta) = &opciones.salida {
        println!("alcance escrito en {}", ruta.display());
    }
    // Se informa del sello, pero el código de salida dice si falta trabajo: 1 = falta algo.
    if plan.cache_hit() || plan.sin_etapas() { 0 } else { 1 }
}
