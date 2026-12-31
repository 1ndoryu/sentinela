//! SG-217: `sentinela guardia verificar`: las piezas que instala el binario (hooks globales de
//! git, plugin de OpenCode y hooks de Claude/Codex/Antigravity) frente a lo que escribiría este
//! binario. «Desactualizada» = la pieza existe con otro contenido (p. ej. la dejó un binario
//! anterior); `sentinela self-install` las refresca y el comando de cada pieza las repara a mano.

use std::path::{Path, PathBuf};

/// Estado de una pieza de la guardia.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Estado {
    AlDia,
    Desactualizada,
    NoInstalada,
}

/// Una pieza de la guardia, su estado y el comando que la repara.
pub struct Pieza {
    pub nombre: &'static str,
    pub estado: Estado,
    pub detalle: String,
    pub comando: &'static str,
}

/// Rutas donde viven las piezas (la de esta máquina o la de una prueba).
pub struct RutasGuardianes {
    pub hooks_dir: Option<PathBuf>,
    pub hooks_path: Option<String>,
    pub opencode: Option<PathBuf>,
    pub claude: Option<PathBuf>,
    pub codex: Option<PathBuf>,
    pub antigravity: Option<PathBuf>,
}

impl RutasGuardianes {
    /// Rutas reales: `~/.config/sentinela/git-hooks`, `~/.config/opencode/plugins/...` y las de
    /// cada adaptador, más `core.hooksPath` de la config global de git.
    pub fn actual() -> Self {
        let hooks_path = std::process::Command::new("git")
            .args(["config", "--global", "--get", "core.hooksPath"])
            .output()
            .ok()
            .filter(|s| s.status.success())
            .map(|s| String::from_utf8_lossy(&s.stdout).trim().replace('\\', "/"));
        Self {
            hooks_dir: crate::hook::dir_hooks_globales().ok(),
            hooks_path,
            opencode: super::plugin::ruta_plugin(),
            claude: super::claude::ruta(),
            codex: super::codex::ruta(),
            antigravity: super::antigravity::ruta(),
        }
    }
}

/// Revisa todas las piezas con las rutas reales de esta máquina.
pub fn revisar() -> Vec<Pieza> {
    revisar_en(&RutasGuardianes::actual())
}

/// Revisa las piezas frente a lo que este binario escribiría hoy.
pub fn revisar_en(r: &RutasGuardianes) -> Vec<Pieza> {
    vec![
        hooks_globales(r),
        opencode(r),
        adaptador("claude", r.claude.as_deref(), &["guardia hook-claude", "hook stop-claude", "hook post-claude"], "guardia instalar-claude"),
        adaptador("codex", r.codex.as_deref(), &["guardia hook-codex", "hook stop-codex"], "guardia instalar-codex"),
        adaptador("antigravity", r.antigravity.as_deref(), &["guardia hook-antigravity"], "guardia instalar-antigravity"),
    ]
}

/// `sentinela guardia verificar`: imprime cada pieza y sale `1` si alguna está desactualizada.
pub fn ejecutar() -> i32 {
    let piezas = revisar();
    let mut desactualizadas = 0;
    for p in &piezas {
        let etiqueta = match p.estado {
            Estado::AlDia => "OK",
            Estado::Desactualizada => "DESACTUALIZADA",
            Estado::NoInstalada => "no instalada",
        };
        println!("{etiqueta:<15} {:<14} {}", p.nombre, p.detalle);
        if p.estado == Estado::Desactualizada {
            desactualizadas += 1;
        }
    }
    if desactualizadas > 0 {
        eprintln!("guardia verificar: {desactualizadas} pieza(s) desactualizada(s); repara con `sentinela self-install` o con el comando de cada una");
        1
    } else {
        println!("guardia verificar: OK (piezas al día)");
        0
    }
}

fn pieza(nombre: &'static str, estado: Estado, detalle: String, comando: &'static str) -> Pieza {
    Pieza { nombre, estado, detalle, comando }
}

/// Hooks globales de git (`pre-commit`, `pre-push`) frente al contenido que generaría este binario.
fn hooks_globales(r: &RutasGuardianes) -> Pieza {
    let comando = "hook install --global";
    let Some(dir) = &r.hooks_dir else {
        return pieza("hooks-globales", Estado::NoInstalada, "sin HOME/USERPROFILE".to_owned(), comando);
    };
    let Ok(esperado) = crate::hook::contenido_hooks_globales() else {
        return pieza("hooks-globales", Estado::NoInstalada, "no se pudo resolver la ruta del binario".to_owned(), comando);
    };
    let (mut faltan, mut viejos) = (Vec::new(), Vec::new());
    for (nombre, contenido) in &esperado {
        let ruta = crate::ruta::dentro(dir, nombre);
        match std::fs::read_to_string(&ruta) {
            Ok(actual) if actual == *contenido => {}
            Ok(_) => viejos.push(*nombre),
            Err(_) => faltan.push(*nombre),
        }
    }
    if faltan.len() == esperado.len() {
        return pieza("hooks-globales", Estado::NoInstalada, format!("sin instalar en {}", dir.display()), comando);
    }
    let ruta_ok = r.hooks_path.as_deref().is_some_and(|p| {
        p.trim_end_matches('/') == dir.to_string_lossy().replace('\\', "/").trim_end_matches('/')
    });
    if viejos.is_empty() && faltan.is_empty() && ruta_ok {
        return pieza("hooks-globales", Estado::AlDia, format!("{} y core.hooksPath", dir.display()), comando);
    }
    let mut partes = Vec::new();
    if !viejos.is_empty() {
        partes.push(format!("contenido viejo: {}", viejos.join(", ")));
    }
    if !faltan.is_empty() {
        partes.push(format!("faltan: {}", faltan.join(", ")));
    }
    if !ruta_ok {
        partes.push("core.hooksPath no apunta a esa carpeta".to_owned());
    }
    pieza("hooks-globales", Estado::Desactualizada, partes.join("; "), comando)
}

/// Plugin de OpenCode (`~/.config/opencode/plugins/sentinela-guardia.js`) frente al versionado.
fn opencode(r: &RutasGuardianes) -> Pieza {
    let comando = "guardia instalar-opencode";
    let Some(ruta) = &r.opencode else {
        return pieza("opencode", Estado::NoInstalada, "sin carpeta de config del usuario".to_owned(), comando);
    };
    let esperado = super::plugin::normalizar_eol(super::plugin::PLUGIN_OPENCODE);
    match std::fs::read_to_string(ruta) {
        Err(_) => pieza("opencode", Estado::NoInstalada, format!("sin {}", ruta.display()), comando),
        Ok(actual) if super::plugin::normalizar_eol(&actual) == esperado => pieza("opencode", Estado::AlDia, ruta.display().to_string(), comando),
        Ok(_) => pieza("opencode", Estado::Desactualizada, format!("{} no coincide con el plugin de este binario", ruta.display()), comando),
    }
}

/// Hook de un adaptador (JSON): sin el comando → no instalado; con parte de los comandos → desactualizado.
fn adaptador(nombre: &'static str, ruta: Option<&Path>, comandos: &[&str], comando: &'static str) -> Pieza {
    let Some(ruta) = ruta else {
        return pieza(nombre, Estado::NoInstalada, "sin carpeta de config".to_owned(), comando);
    };
    let Ok(texto) = std::fs::read_to_string(ruta) else {
        return pieza(nombre, Estado::NoInstalada, format!("sin {}", ruta.display()), comando);
    };
    let Ok(valor) = serde_json::from_str::<serde_json::Value>(&texto) else {
        return pieza(nombre, Estado::Desactualizada, format!("{} no es JSON válido", ruta.display()), comando);
    };
    let plano = valor.to_string();
    let hay = comandos.iter().filter(|c| plano.contains(**c)).count();
    if hay == 0 {
        pieza(nombre, Estado::NoInstalada, format!("sin hook de sentinela en {}", ruta.display()), comando)
    } else if hay < comandos.len() {
        pieza(nombre, Estado::Desactualizada, format!("{} tiene hooks viejos (faltan: {})", ruta.display(), comandos.iter().filter(|c| !plano.contains(**c)).copied().collect::<Vec<_>>().join(", ")), comando)
    } else {
        pieza(nombre, Estado::AlDia, ruta.display().to_string(), comando)
    }
}
