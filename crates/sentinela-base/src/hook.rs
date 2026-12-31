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

use crate::salud::protocolo_area::{CARPETA_AGENTE, CARPETA_AGENTE_BARRA, ROADMAP};
use sentinela_alcance::{cache, clasificador, huella::Huella, nivel::Nivel, stack::Stack};

pub mod post;
pub mod stop;

/// Nombre del hook que se instala.
pub const HOOK: &str = "pre-push";

/// `sentinela hook install`: escribe `.git/hooks/pre-push` y lo deja ejecutable.
pub fn instalar(raiz: &Path) -> Result<()> {
    if let Some(valor) = hooks_path_configurado(raiz) {
        bail!("core.hooksPath ya está configurado en {valor}: git ignora los hooks locales. Usa `sentinela hook install --global` o quita core.hooksPath con `git config --unset core.hooksPath`");
    }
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

/// Carpeta de los hooks globales: `~/.config/sentinela/git-hooks`.
pub(crate) fn dir_hooks_globales() -> Result<std::path::PathBuf> {
    let casa = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))
        .map(std::path::PathBuf::from)
        .ok_or_else(|| anyhow::anyhow!("sin HOME/USERPROFILE no sé dónde poner los hooks"))?;
    Ok(casa.join(".config").join("sentinela").join("git-hooks"))
}

/// `sentinela hook install --global`: cables `pre-commit` y `pre-push` en la config del usuario.
///
/// Los hooks salen `0` al instante fuera de `area-trabajo` (no hay ancestro con `AGENTS.md` y
/// `AGENTS-detalle.md`) y llevan `SENTINELA_PASAR=1` como escape humano.
pub fn instalar_global() -> Result<()> {
    let dir = dir_hooks_globales()?;
    escribir_hooks_globales(&dir)?;
    let ruta_git = dir.to_string_lossy().replace('\\', "/");
    let estado = std::process::Command::new("git")
        .args(["config", "--global", "core.hooksPath", &ruta_git])
        .status()
        .context("no se pudo ejecutar git config")?;
    if !estado.success() { bail!("git config --global core.hooksPath falló"); }
    println!("OK (hooks globales en {}; core.hooksPath = {})", dir.display(), ruta_git);
    Ok(())
}

/// Contenido que este binario escribiría en los hooks globales (`pre-commit`, `pre-push`).
/// [por que se separa de escribir] `guardia verificar` compara lo instalado con esto (SG-217).
pub fn contenido_hooks_globales() -> Result<Vec<(&'static str, String)>> {
    let bin = std::env::current_exe().context("no se pudo saber la ruta del binario")?;
    let cita = crate::cita::cita(&bin.display().to_string());
    // Solo repos bajo area-trabajo: un ancestro con los dos documentos del protocolo.
    let filtro = "raiz=$(git rev-parse --show-toplevel 2>/dev/null) || exit 0\n\
                  d=$raiz; dentro=0\n\
                  while [ -n \"$d\" ]; do\n\
                    if [ -f \"$d/AGENTS.md\" ] && [ -f \"$d/AGENTS-detalle.md\" ]; then dentro=1; break; fi\n\
                    [ \"$d\" = \"/\" ] && break\n\
                    p=$(dirname \"$d\"); [ \"$p\" = \"$d\" ] && break; d=$p\n\
                  done\n\
                  [ \"$dentro\" = \"1\" ] || exit 0\n";
    let comentario = format!("# Instalado por `sentinela hook install --global`. Bloquea secretos evidentes, datos personales, marcas legacy nuevas, `{CARPETA_AGENTE_BARRA}`/`{ROADMAP}` sin excepción y `.md` sobre tope.");
    let pre_commit = format!(
        "#!/bin/sh\n\
         {comentario}\n\
         # Emergencia humana: SENTINELA_PASAR=1 git commit\n\
         [ -n \"$SENTINELA_PASAR\" ] && exit 0\n\
         {filtro}\
\
         archivos=$(git -C \"$raiz\" diff --cached --name-only --diff-filter=ACMR 2>/dev/null)\n\
         if [ -n \"$archivos\" ]; then\n\
           env_malos=$(printf '%s\\n' \"$archivos\" | grep -E '(^|/)\\.env(\\.[^/]*)?$' | grep -vE '(^|/)\\.env\\.example$')\n\
           clave_malos=$(printf '%s\\n' \"$archivos\" | grep -E '\\.(pem|key)$|(^|/)config/settings\\.json$')\n\
           malos=$(printf '%s\\n%s\\n' \"$env_malos\" \"$clave_malos\" | sed '/^$/d')\n\
           if [ -n \"$malos\" ]; then\n\
             echo 'sentinela hook: archivo prohibido en staged:' >&2\n\
             printf '%s\\n' \"$malos\" >&2\n\
             exit 1\n\
           fi\n\
         fi\n\
         legacy=$(git -C \"$raiz\" diff --cached -U0 --no-color -- . ':(exclude,glob)**/apoyo.rs' ':(exclude,glob)**/excepciones.rs' ':(exclude,glob)**/cierre.rs' ':(exclude,glob)**/hook.rs' ':(exclude,glob)**/supresion_sin_justificacion.rs' 2>/dev/null | grep -E '^\\+[[:space:]]*(//|/\\*|\\*|#).*((sentinel-disable)|(varsense-disable))' || true)\n\
         if [ -n \"$legacy\" ]; then\n\
           echo 'sentinela hook: marca legacy nueva en el staged (usa sentinela-ok con motivo de 15+ caracteres):' >&2\n\
           printf '%s\\n' \"$legacy\" >&2\n\
           exit 1\n\
         fi\n\
         {cita} hook pre-commit --raiz \"$raiz\" || exit 1\n\
         exec {cita} privacidad --staged --raiz \"$raiz\"\n",
    );
    let pre_push = format!(
        "#!/bin/sh\n\
         # Instalado por `sentinela hook install --global`. Bloquea `git push` si el código no tiene sello.\n\
         # Emergencia humana: SENTINELA_PASAR=1 git push\n\
         [ -n \"$SENTINELA_PASAR\" ] && exit 0\n\
         {filtro}\
\
         exec {cita} hook verificar --raiz \"$raiz\"\n",
    );
    Ok(vec![("pre-commit", pre_commit), ("pre-push", pre_push)])
}

/// Escribe `pre-commit` y `pre-push` en `dir` (sin tocar la config global de git).
fn escribir_hooks_globales(dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    for (nombre, contenido) in contenido_hooks_globales()? {
        let destino = crate::ruta::dentro(dir, nombre);
        std::fs::write(&destino, contenido)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&destino, std::fs::Permissions::from_mode(0o755))?;
        }
    }
    Ok(())
}

/// `sentinela hook verificar --global`: comprueba `core.hooksPath` y los dos archivos.
/// Devuelve `0` si están, `1` si falta algo.
pub fn verificar_global() -> i32 {
    let dir = match dir_hooks_globales() {
        Ok(d) => d,
        Err(e) => { eprintln!("sentinela: {e}"); return 2; }
    };
    let esperado = dir.to_string_lossy().replace('\\', "/");
    let salida = std::process::Command::new("git")
        .args(["config", "--global", "--get", "core.hooksPath"])
        .output();
    let actual = salida.ok().filter(|s| s.status.success())
        .map(|s| String::from_utf8_lossy(&s.stdout).trim().replace('\\', "/"));
    let coincide = actual.as_deref() == Some(esperado.trim_end_matches('/'));
    let faltan: Vec<&str> = ["pre-commit", "pre-push"]
        .into_iter()
        .filter(|n| !crate::ruta::dentro(&dir, n).is_file())
        .collect();
    if coincide && faltan.is_empty() {
        println!("OK (hooks globales activos en {esperado})");
        0
    } else {
        if !coincide {
            eprintln!("sentinela: core.hooksPath = {:?} (esperado {esperado})", actual);
        }
        for n in faltan { eprintln!("sentinela: falta {n} en {}", dir.display()); }
        1
    }
}

/// `sentinela hook pre-commit --raiz <repo>`: gate del `pre-commit` global (SG-210d).
///
/// [por que existe] El `pre-commit` global ya bloquea secretos y marcas legacy; este gate impide
/// que vuelvan a entrar `Agente/` o `roadmap.md` sin excepción motivada, valida los topes de los
/// `.md` de `docs/`/`skills/` y del `roadmap.md` con excepción, y recuerda `git push` si el repo
/// lleva `ahead >= 8`. Sin red: solo git local y disco.
pub fn pre_commit(raiz: &Path) -> i32 {
    if std::env::var("SENTINELA_PASAR").is_ok_and(|v| v == "1") {
        return 0;
    }
    let (bloqueos, avisos) = revisar_pre_commit(raiz);
    for aviso in &avisos {
        eprintln!("sentinela hook: {aviso}");
    }
    if bloqueos.is_empty() {
        return 0;
    }
    eprintln!("sentinela hook pre-commit: commit bloqueado:");
    for b in &bloqueos {
        eprintln!("  - {b}");
    }
    eprintln!("corrige lo anterior o usa SENTINELA_PASAR=1 como humano");
    1
}

/// Tope de un `.md` de `docs/`/`skills/` en el `pre-commit` (mismo número que `md-largo`).
const MD_MAX_PRINCIPAL: usize = 18_000;
/// `ahead` desde el que el `pre-commit` recuerda `git push` por stderr (no bloquea).
const AHEAD_RECORDAR: usize = 8;

/// `(bloqueos, avisos)` del `pre-commit` para lo que está en staged en `raiz`.
fn revisar_pre_commit(raiz: &Path) -> (Vec<String>, Vec<String>) {
    let mut bloqueos: Vec<String> = Vec::new();
    let mut avisos: Vec<String> = Vec::new();
    let Ok(salida) = std::process::Command::new("git").arg("-C").arg(raiz)
        .args(["diff", "--cached", "--name-only", "--diff-filter=ACMR"]).output() else {
        return (bloqueos, avisos);
    };
    if !salida.status.success() {
        return (bloqueos, avisos);
    }
    let staged: Vec<String> = String::from_utf8_lossy(&salida.stdout)
        .lines()
        .map(|l| l.trim().replace('\\', "/"))
        .filter(|l| !l.is_empty())
        .collect();
    if staged.is_empty() {
        return (bloqueos, avisos);
    }
    let excepciones = sentinela_core::excepciones::Excepciones::cargar(raiz);
    let cubre = |regla: &'static str, ruta: &str| excepciones.cubre(&sentinela_core::hallazgo::Hallazgo::nuevo(regla, ruta, 1, ""));
    let agente = staged.iter().filter(|r| *r == CARPETA_AGENTE || r.starts_with(CARPETA_AGENTE_BARRA)).count();
    if agente > 0 && !cubre("carpeta-agente", CARPETA_AGENTE_BARRA) {
        bloqueos.push(format!(
            "{CARPETA_AGENTE_BARRA}: {agente} archivo(s) en staged; es documentación local: sácalo del repo o registra una excepción motivada `carpeta-agente` en sentinela.toml"
        ));
    }
    let roadmap_staged = staged.iter().any(|r| r == ROADMAP);
    if roadmap_staged && !cubre("carpeta-agente", ROADMAP) {
        bloqueos.push(format!(
            "{ROADMAP} en staged; es documentación local: sácalo del repo o registra una excepción motivada `carpeta-agente` en sentinela.toml"
        ));
    }
    for r in staged.iter().filter(|r| r.ends_with(".md") && (r.starts_with("docs/") || r.starts_with("skills/"))) {
        let Ok(texto) = std::fs::read_to_string(raiz.join(r)) else { continue };
        let caracteres = texto.chars().count();
        if caracteres > MD_MAX_PRINCIPAL && !cubre("md-largo", r) {
            bloqueos.push(format!("{r}: {caracteres} caracteres (tope {MD_MAX_PRINCIPAL}); compacta o registra una supresión motivada (diagnóstico de `sentinela problemas`, fuera de `check`)"));
        }
    }
    if roadmap_staged && cubre("carpeta-agente", ROADMAP) {
        for (_, detalle) in crate::salud::planes::revisar_roadmap(raiz) {
            if detalle.contains("caracteres (tope") || detalle.contains("tarea cerrada") {
                bloqueos.push(format!("{ROADMAP}: {detalle} (diagnóstico de `sentinela problemas`, fuera de `check`)"));
            }
        }
    }
    if let Some(ahead) = commits_ahead(raiz).filter(|n| *n >= AHEAD_RECORDAR) {
        avisos.push(format!("{ahead} commits sin empujar (ahead {ahead}): haz `git push`"));
    }
    (bloqueos, avisos)
}

/// Commits locales por delante del upstream (`None` sin upstream).
fn commits_ahead(raiz: &Path) -> Option<usize> {
    let salida = std::process::Command::new("git").arg("-C").arg(raiz)
        .args(["rev-list", "--count", "@{u}..HEAD"]).output().ok()?;
    if !salida.status.success() { return None; }
    String::from_utf8_lossy(&salida.stdout).trim().parse().ok()
}

/// `sentinela hook verificar`: `0` si el estado actual tiene sello (o solo hay docs/scripts), `1` si no.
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
    if huella.rutas.is_empty() || matches!(clasificador::clasificar(&huella.rutas, &stack, false), Nivel::Docs | Nivel::Scripts) {
        return 0;
    }
    let proyecto = proyecto_de(raiz);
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

/// Nombre del proyecto para la caché de sellos: el de la carpeta del repo ya resuelta.
pub fn proyecto_de(raiz: &Path) -> String {
    raiz.canonicalize().ok()
        .and_then(|r| r.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "proyecto".to_owned())
}

/// `core.hooksPath` configurado (global o local), si lo hay.
fn hooks_path_configurado(raiz: &Path) -> Option<String> {
    let salida = std::process::Command::new("git").arg("-C").arg(raiz)
        .args(["config", "--get", "core.hooksPath"]).output().ok()?;
    if !salida.status.success() { return None; }
    let valor = String::from_utf8_lossy(&salida.stdout).trim().to_owned();
    (!valor.is_empty()).then_some(valor)
}

/// Carpeta de hooks propia del repo (`.git/hooks`), sin seguir `core.hooksPath`.
fn ruta_hooks(raiz: &Path) -> Result<std::path::PathBuf> {
    let salida = std::process::Command::new("git").arg("-C").arg(raiz)
        .args(["rev-parse", "--git-common-dir"]).output()
        .with_context(|| format!("no se pudo preguntar a git en {}", raiz.display()))?;
    if !salida.status.success() { bail!("{} no es un repositorio git", raiz.display()); }
    let texto = String::from_utf8_lossy(&salida.stdout).trim().to_owned();
    let ruta = Path::new(&texto);
    let comun = if ruta.is_absolute() { ruta.to_path_buf() } else { crate::ruta::dentro(raiz, ruta) };
    Ok(comun.join("hooks"))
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
    fn sg181_hook_local_no_pisa_hooks_globales() {
        let Some(base) = repo("hooks-path") else { return };
        let global = base.join("global-hooks");
        if std::fs::create_dir_all(&global).is_err() { return; }
        let marcador = global.join("pre-push");
        if std::fs::write(&marcador, "global\n").is_err() { return; }
        let _ = Command::new("git").arg("-C").arg(&base)
            .args(["config", "core.hooksPath", &global.to_string_lossy()]).status();
        let hooks = ruta_hooks(&base).ok();
        assert!(hooks.is_some_and(|h| h.starts_with(&base) && h.ends_with("hooks")), "debe apuntar al repo");
        assert!(instalar(&base).is_err(), "con core.hooksPath no debe instalar local");
        let texto = std::fs::read_to_string(&marcador).unwrap_or_default();
        assert_eq!(texto, "global\n", "el hook global no se toca");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn los_hooks_globales_filtran_por_area_y_bloquean_secretos() {
        let dir = std::env::temp_dir().join(format!("sentinela-hooks-globales-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        if escribir_hooks_globales(&dir).is_err() { return; }
        let commit = std::fs::read_to_string(dir.join("pre-commit")).unwrap_or_default();
        let push = std::fs::read_to_string(dir.join("pre-push")).unwrap_or_default();
        for texto in [&commit, &push] {
            assert!(texto.contains("SENTINELA_PASAR=1"), "sin escape humano");
            assert!(texto.contains("AGENTS-detalle.md"), "sin filtro de área");
            assert!(texto.contains(&std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default()));
        }
        assert!(commit.contains("privacidad --staged"));
        assert!(commit.contains("hook pre-commit --raiz"), "el pre-commit global llama al gate SG-210d");
        assert!(commit.contains("config/settings\\.json"));
        assert!(push.contains("hook verificar --raiz"));
        let _ = std::fs::remove_dir_all(&dir);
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

    #[test]
    fn sg185_un_script_de_herramientas_no_bloquea_el_push() {
        let Some(base) = repo("script") else { return };
        std::fs::write(base.join("README.md"), "base\n").ok();
        let _ = Command::new("git").arg("-C").arg(&base)
            .args(["-c", "user.email=t@t", "-c", "user.name=t", "add", "-A"]).status();
        let _ = Command::new("git").arg("-C").arg(&base)
            .args(["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-qm", "base"]).status();
        let _ = std::fs::create_dir_all(base.join("scripts/ml"));
        std::fs::write(base.join("scripts/ml/correr_bench.py"), "print('ok')\n").ok();
        assert_eq!(verificar(&base), 0, "un script de herramientas no exige sello");
        let _ = std::fs::remove_dir_all(&base);
    }

    fn git_ok(base: &Path, args: &[&str]) -> bool {
        Command::new("git").arg("-C").arg(base).args(["-c", "user.email=t@t", "-c", "user.name=t"]).args(args).status().is_ok_and(|s| s.success())
    }

    #[test]
    fn sg210d_pre_commit_bloquea_roadmap_y_agente_sin_excepcion() {
        let Some(base) = repo("pc-agente") else { return };
        if std::fs::create_dir_all(base.join("Agente")).is_err() { return; }
        std::fs::write(base.join("Agente/nota.md"), "# nota\n").ok();
        std::fs::write(base.join("roadmap.md"), "## Pendientes\n\n").ok();
        if !git_ok(&base, &["add", "Agente/nota.md", "roadmap.md"]) { return; }
        let (bloqueos, _) = revisar_pre_commit(&base);
        assert!(bloqueos.iter().any(|b| b.contains("Agente/")), "{bloqueos:?}");
        assert!(bloqueos.iter().any(|b| b.contains("roadmap.md")), "{bloqueos:?}");
        assert_eq!(pre_commit(&base), 1, "sin excepción el commit se bloquea");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn sg210d_pre_commit_con_excepcion_valida_topes_y_x() {
        let Some(base) = repo("pc-excepcion") else { return };
        let toml = "[[excepcion]]\nruta = \"roadmap.md\"\nregla = \"carpeta-agente\"\nmotivo = \"roadmap privado con excepción motivada de prueba\"\nduenio = \"pruebas\"\nhasta = \"2027-06-30\"\n";
        std::fs::write(base.join("sentinela.toml"), toml).ok();
        std::fs::write(base.join("roadmap.md"), "## Pendientes\n\n- [ ] `SG-1` — **Tarea.**\n").ok();
        if !git_ok(&base, &["add", "roadmap.md"]) { return; }
        let (bloqueos, _) = revisar_pre_commit(&base);
        assert!(bloqueos.is_empty(), "con excepción y tope cabe: {bloqueos:?}");
        let largo = format!("## Pendientes\n\n{}", "- [ ] `SG-1` — **Tarea.**\n".repeat(900));
        std::fs::write(base.join("roadmap.md"), &largo).ok();
        let _ = git_ok(&base, &["add", "roadmap.md"]);
        let (bloqueos, _) = revisar_pre_commit(&base);
        assert!(bloqueos.iter().any(|b| b.contains("caracteres (tope 22000)") && b.contains("sentinela problemas")), "{bloqueos:?}");
        std::fs::write(base.join("roadmap.md"), "## Pendientes\n\n- [x] `SG-1` — **Hecha.**\n").ok();
        let _ = git_ok(&base, &["add", "roadmap.md"]);
        let (bloqueos, _) = revisar_pre_commit(&base);
        assert!(bloqueos.iter().any(|b| b.contains("tarea cerrada")), "{bloqueos:?}");
        if std::fs::create_dir_all(base.join("docs")).is_err() { return; }
        std::fs::write(base.join("docs/guia.md"), "x".repeat(18_001)).ok();
        let _ = git_ok(&base, &["add", "docs/guia.md"]);
        let (bloqueos, _) = revisar_pre_commit(&base);
        assert!(bloqueos.iter().any(|b| b.contains("docs/guia.md") && b.contains("18000") && b.contains("sentinela problemas")), "{bloqueos:?}");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn sg210d_pre_commit_avisa_git_push_con_ahead_8() {
        let Some(base) = repo("pc-ahead") else { return };
        let remoto = base.join("remoto.git");
        if !Command::new("git").args(["init", "--bare", "-q"]).arg(&remoto).status().is_ok_and(|s| s.success()) { return; }
        std::fs::write(base.join("nota.txt"), "0\n").ok();
        let remoto_txt = remoto.to_string_lossy().into_owned();
        if !git_ok(&base, &["add", "nota.txt"]) || !git_ok(&base, &["commit", "-qm", "base"]) { return; }
        if !git_ok(&base, &["remote", "add", "origin", &remoto_txt]) || !git_ok(&base, &["push", "-q", "-u", "origin", "HEAD"]) { return; }
        for i in 1..=8 {
            std::fs::write(base.join("nota.txt"), format!("{i}\n")).ok();
            let _ = git_ok(&base, &["add", "nota.txt"]);
            let _ = git_ok(&base, &["commit", "-qm", &format!("c{i}")]);
        }
        std::fs::write(base.join("otro.txt"), "x\n").ok();
        let _ = git_ok(&base, &["add", "otro.txt"]);
        let (bloqueos, avisos) = revisar_pre_commit(&base);
        assert!(bloqueos.is_empty(), "{bloqueos:?}");
        assert!(avisos.iter().any(|a| a.contains("8 commits sin empujar")), "{avisos:?}");
        assert_eq!(pre_commit(&base), 0, "el aviso de push no bloquea");
        let _ = std::fs::remove_dir_all(&base);
    }
}
