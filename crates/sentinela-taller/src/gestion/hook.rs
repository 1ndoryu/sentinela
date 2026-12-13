/*! `sentinela hook install | verificar`: el `pre-push` que pide sello verde.

[por que un hook y no solo el gate] El gate mide lo que el agente pide medir; el hook mide lo que
sale del portátil. Un push con cambios sin sello es la forma de que dos agentes se pisen sin que
nadie haya analizado el árbol.

[por que deja pasar los docs] Un commit de `.md` no tiene nada que sellar: bloquearlo obligaría a
medir por escribir el roadmap (misma regla que `close`).

[por que graba la ruta del binario] El `PATH` de un hook no es el de la terminal: con la ruta
absoluta del binario que lo instaló, el hook funciona igual desde cualquier shell. */

use std::path::Path;

use anyhow::{bail, Context, Result};
use sentinela_alcance::{cache, clasificador, huella::Huella, nivel::Nivel, stack::Stack};

/// Nombre del hook que se instala.
pub const HOOK: &str = "pre-push";

/// `sentinela hook install`: escribe `.git/hooks/pre-push` y lo deja ejecutable.
pub fn instalar(raiz: &Path) -> Result<()> {
    let hooks = ruta_hooks(raiz)?;
    std::fs::create_dir_all(&hooks)?;
    let bin = std::env::current_exe().context("no se pudo saber la ruta del binario")?;
    let script = format!(
        "#!/bin/sh\n\
         # Instalado por `sentinela hook install`. Bloquea `git push` si el código no tiene sello.\n\
         # Emergencia humana: SENTINELA_PASAR=1 git push\n\
         [ -n \"$SENTINELA_PASAR\" ] && exit 0\n\
         exec {} hook verificar --raiz .\n",
        crate::cita::cita(&bin.display().to_string()),
    );
    let destino = hooks.join(HOOK);
    std::fs::write(&destino, script)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&destino, std::fs::Permissions::from_mode(0o755))?;
    }
    println!("OK (hook {HOOK} instalado en {})", destino.display());
    Ok(())
}

/// `sentinela hook verificar`: `0` si el estado actual tiene sello (o solo hay docs), `1` si no.
pub fn verificar(raiz: &Path) -> i32 {
    let version = env!("CARGO_PKG_VERSION");
    let huella = match Huella::calcular(raiz, version) {
        Ok(h) => h,
        Err(e) => {
            eprintln!("sentinela hook: no se pudo calcular la huella: {e}");
            return 2;
        }
    };
    // Sin código distinto de la base, o solo docs: no hay nada que sellar.
    //
    // [por que también la lista vacía] Tras commitear, el árbol no tiene rutas y `check` responde
    // «docs» sin sello: sin esta salida, el hook bloquearía cualquier push para siempre.
    let stack = Stack::detectar(raiz);
    if huella.rutas.is_empty() || clasificador::clasificar(&huella.rutas, &stack, false) == Nivel::Docs {
        return 0;
    }
    let proyecto = raiz.canonicalize().ok()
        .and_then(|r| r.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "proyecto".to_owned());
    match cache::leer(&proyecto, &huella.valor) {
        Some(sello) if sello.cubre(sentinela_alcance::nivel::Etapa::Analisis, version) => 0,
        _ => {
            eprintln!(
                "sentinela hook: el código actual no tiene sello ({} {}):\n\
                 corre `sentinela check` y `sentinela test`, o usa SENTINELA_PASAR=1 para saltarlo",
                huella.corta(), proyecto,
            );
            1
        }
    }
}

fn ruta_hooks(raiz: &Path) -> Result<std::path::PathBuf> {
    let salida = std::process::Command::new("git").arg("-C").arg(raiz)
        .args(["rev-parse", "--git-path", "hooks"]).output()
        .with_context(|| format!("no se pudo preguntar a git en {}", raiz.display()))?;
    if !salida.status.success() { bail!("{} no es un repositorio git", raiz.display()); }
    let texto = String::from_utf8_lossy(&salida.stdout).trim().to_owned();
    let ruta = Path::new(&texto);
    Ok(if ruta.is_absolute() { ruta.to_path_buf() } else { crate::ruta::dentro(raiz, ruta) })
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::process::Command;

    fn repo(nombre: &str) -> Option<std::path::PathBuf> {
        let base = std::env::temp_dir().join(format!("sentinela-hook-{nombre}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).ok()?;
        let estado = Command::new("git").arg("-C").arg(&base)
            .args(["-c", "user.email=t@t", "-c", "user.name=t", "init", "-q"]).status().ok()?;
        estado.success().then_some(base)
    }

    #[test]
    fn el_hook_se_instala_con_la_ruta_del_binario_y_el_escape() {
        let Some(base) = repo("instala") else { return };
        assert!(instalar(&base).is_ok());
        let destino = base.join(".git/hooks/pre-push");
        let texto = std::fs::read_to_string(&destino).unwrap_or_default();
        assert!(texto.contains("SENTINELA_PASAR=1"), "sin escape humano no hay hook usable");
        assert!(texto.contains("hook verificar"));
        assert!(texto.contains(&std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default()));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn sin_sello_bloquea_y_con_sello_pasa() {
        use sentinela_alcance::nivel::Etapa;
        let Some(base) = repo("sello") else { return };
        std::fs::write(base.join("a.rs"), "pub fn a() {}\n").ok();
        let _ = Command::new("git").arg("-C").arg(&base)
            .args(["-c", "user.email=t@t", "-c", "user.name=t", "add", "-A"]).status();
        let _ = Command::new("git").arg("-C").arg(&base)
            .args(["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-qm", "base"]).status();
        assert_eq!(verificar(&base), 0, "sin cambios no hay nada que sellar");
        std::fs::write(base.join("a.rs"), "pub fn b() {}\n").ok();
        assert_eq!(verificar(&base), 1, "código sin sello bloquea el push");
        let version = env!("CARGO_PKG_VERSION");
        let huella = Huella::calcular(&base, version).ok();
        let proyecto = base.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if let Some(h) = huella {
            let _ = cache::anotar(&proyecto, &h.valor, &h.commit, &h.rama, Nivel::Completo, &[Etapa::Analisis], version);
            assert_eq!(verificar(&base), 0, "con sello, el push pasa");
        }
        let _ = std::fs::remove_dir_all(&base);
    }
}
