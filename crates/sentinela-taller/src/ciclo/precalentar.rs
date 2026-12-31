//! `sentinela precalentar` y `stop --ociosos` (SG-65): la flota caliente sin competir de día.
//! Deja proyectos listos (`_bin`, target y `dist` por huella) sin arrancar sus servicios:
//! reutiliza `preparar`, que ya salta lo que está al día y desborda el frío a Colab.
//! En lote (`--todos`) es cortés: no entra si `cm-heavy` está ocupado ni si la 66 va cargada.

use std::collections::HashSet;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use crate::cita::cita;
use crate::contexto::Contexto;
use crate::ficha::Ficha;
use crate::{mutagen, transporte, uso};

use super::preparar::{self, OpcionesPrep};
use super::{validar, Informe};

fn ahora_s() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// `sentinela precalentar [proyecto | --todos] [--instalar-cron]`.
pub fn ejecutar(ctx: &Contexto, proyecto: Option<&str>, todos: bool, instalar_cron: bool) -> Informe {
    if instalar_cron { return instalar_cron_nocturno(ctx); }
    let objetivos: Vec<&Ficha> = match (proyecto, todos) {
        (Some(id), _) => match ctx.ficha(id) { Ok(f) => vec![f], Err(e) => return Informe::mal(format!("precalentar: {e}")) },
        (None, true) => activos(ctx),
        (None, false) => return Informe::mal("precalentar: di un proyecto o --todos".to_owned()),
    };
    if todos {
        if let Some(motivo) = guarda_cortes(ctx) {
            return Informe::mal(format!("precalentar --todos: nada que hacer ({motivo})"));
        }
    }
    let mut lineas = Vec::new();
    let mut fallos = 0;
    for ficha in objetivos {
        if todos && cm_heavy_ocupado(ctx) {
            lineas.push(format!("{}: saltado (cm-heavy ocupado)", ficha.id));
            continue;
        }
        if nada_que_calentar(ficha) {
            uso::registrar_motor("precalentar", &ficha.id, "precalentar", "ok", 0, 0, 0, 0.0);
            lineas.push(format!("{}: nada que calentar", ficha.id));
            continue;
        }
        match precalentar_uno(ctx, ficha) {
            Ok(dur) => lineas.push(format!("{}: caliente en {dur}s", ficha.id)),
            Err(e) => { fallos += 1; lineas.push(format!("{}: fallo ({e})", ficha.id)); }
        }
    }
    let resumen = format!("precalentar: {}\n{}", if fallos == 0 { "listo" } else { "con fallos" }, lineas.join("\n"));
    if fallos == 0 { Informe::ok(resumen) } else { Informe::mal(resumen) }
}

/// SG-102: causa corta de un error para motores.log (una linea, max 160 caracteres).
fn causa_corta(texto: &str) -> String {
    texto.lines().next().unwrap_or("sin detalle").chars().filter(|c| *c != '\t' && *c != '\r').take(160).collect()
}

fn resultado_precalentar<T>(res: &anyhow::Result<T>) -> String {
    match res {
        Ok(_) => "ok".to_owned(),
        Err(e) => format!("error:{}", causa_corta(&e.to_string())),
    }
}

/// SG-146: sin `precompilar`, `build` ni `dependencias` no hay nada que calentar; `preparar`
/// intentaba publicar botones de un binario que nunca se compila (p. ej. `glory-harness`).
fn nada_que_calentar(ficha: &Ficha) -> bool {
    ficha.precompilar.is_empty() && ficha.build.is_none() && ficha.dependencias.is_empty()
}

fn precalentar_uno(ctx: &Contexto, ficha: &Ficha) -> anyhow::Result<u64> {
    validar(ctx, ficha)?;
    let inicio = Instant::now();
    let raiz = ctx.raiz(ficha);
    if let Some(mutagen) = &ctx.taller.mutagen {
        mutagen::asegurar(mutagen, &ficha.id, &raiz, &ctx.taller.ignores_sync(&ficha.id), &ctx.ajustes)?;
    }
    let rama = ctx.rama(ficha);
    let rutas = ctx.rutas(ficha, &rama);
    let modo = ficha.modo_efectivo(None);
    let res = preparar::preparar(ctx, ficha, &rutas, &rama, modo, &OpcionesPrep { sin_compilar: false, forzar_build: false });
    let dur = inicio.elapsed().as_secs();
    // SG-102: la fila de error lleva la causa (primera linea, sin tabuladores) para diagnosticar sin re-correr.
    let resultado = resultado_precalentar(&res);
    uso::registrar_motor("precalentar", &ficha.id, "precalentar", &resultado, dur, 0, 0, 0.0);
    res.map(|_| dur)
}

/// Proyectos activos para el lote: con servicio, no ignorados ni retirados.
fn activos(ctx: &Contexto) -> Vec<&Ficha> {
    let ignorados = crate::gestion::proyectos::leer_ignorados(&crate::gestion::proyectos::ruta_ignorados());
    ctx.registro.proyectos.iter()
        .filter(|f| !f.sin_servicio && !ignorados.contains_key(&f.id))
        .filter(|f| !matches!(f.estado.as_deref(), Some("ignorado" | "legacy")))
        .collect()
}

/// Guarda del lote: load de la 66 por encima de 1.5 -> no se calienta nada.
fn guarda_cortes(ctx: &Contexto) -> Option<String> {
    let salida = transporte::correr(&ctx.ajustes.host, "cut -d' ' -f1 /proc/loadavg", &[], &ctx.ajustes).ok()?;
    let load: f64 = salida.stdout.trim().parse().ok()?;
    if load > 1.5 { Some(format!("load {load} > 1.5 en {}", ctx.ajustes.host)) } else { None }
}

/// ¿Hay un titular de `cm-heavy` ahora mismo? (buzón `.owner`, SG-64).
fn cm_heavy_ocupado(ctx: &Contexto) -> bool {
    transporte::correr(&ctx.ajustes.host, "cat ~/.local/share/cm-heavy/cm-heavy.lock.owner 2>/dev/null", &[], &ctx.ajustes)
        .is_ok_and(|s| s.stdout.contains("pid="))
}

/// Cron nocturno ocioso en dev66 (03:17): `precalentar --todos`, que ya se salta a sí mismo
/// si hay trabajo interactivo (cm-heavy ocupado o load alta). Idempotente: no duplica la línea.
/// SG-137: la linea del cron, pura y probada. `cd` + `--area` explicito: el cron corre con
/// cwd=$HOME y sin area Contexto no encuentra el taller (SG-102).
pub(crate) fn linea_cron() -> String {
    "17 3 * * * cd $HOME/taller && $HOME/.local/bin/sentinela precalentar --todos --area $HOME/taller >> $HOME/.local/share/sentinela/precalentar.log 2>&1".to_owned()
}

fn instalar_cron_nocturno(ctx: &Contexto) -> Informe {
    // SG-137: idempotente de verdad: se borra cualquier linea vieja de precalentar y se anade la nueva (nunca duplica).
    let linea = linea_cron();
    let interior = format!("{{ crontab -l 2>/dev/null | grep -v 'sentinela precalentar' || true; echo '{linea}'; }} | crontab -; crontab -l 2>/dev/null | grep 'sentinela precalentar' || true");
    let orden = format!("bash -lc {}", cita(&interior));
    match transporte::correr(&ctx.ajustes.host, &orden, &[], &ctx.ajustes) {
        Ok(s) if s.codigo == 0 && s.stdout.contains("sentinela precalentar") => Informe::ok(format!("cron nocturno instalado: {}", s.stdout.trim())),
        Ok(s) => Informe::mal(format!("cron no instalado (codigo {}, {}): {}", s.codigo, ctx.ajustes.host, s.stderr.trim())),
        Err(e) => Informe::mal(format!("cron no instalado: {e}")),
    }
}

/// `sentinela stop --ociosos`: baja sesiones `tmux` `--dev` no permanentes sin actividad.
pub fn parar_ociosos(ctx: &Contexto) -> Informe {
    let registros = crate::comandos::dir_supervisar_remoto(&ctx.ajustes.dir_remoto);
    let interior = format!("for s in $(tmux list-sessions -F '#{{session_name}}' 2>/dev/null); do printf '%s\\t%s\\t%s\\n' \"$s\" \"$(tmux display-message -p -t \"$s\" '#{{session_activity}}' 2>/dev/null)\" \"$(tmux display-message -p -t \"$s\" '#{{pane_start_command}}' 2>/dev/null)\"; done; echo __REGISTROS__; ls {registros} 2>/dev/null");
    let orden = format!("bash -lc {}", cita(&interior));
    let salida = match transporte::correr(&ctx.ajustes.host, &orden, &[], &ctx.ajustes) {
        Ok(s) => s,
        Err(e) => return Informe::mal(format!("stop --ociosos: {e}")),
    };
    let umbral_h: u64 = std::env::var("SENTINELA_DEV_IDLE_H").ok().and_then(|v| v.parse().ok()).unwrap_or(6);
    let cierre = sesiones_ociosas(&salida.stdout, ahora_s(), umbral_h);
    if cierre.is_empty() {
        return Informe::ok("stop --ociosos: ninguna sesion --dev ociosa (o todas permanentes)".to_owned());
    }
    let matar: Vec<String> = cierre.iter().map(|s| format!("tmux kill-session -t {}", cita(s))).collect();
    let orden_kill = format!("bash -lc {}", cita(&matar.join("; ")) );
    match transporte::correr(&ctx.ajustes.host, &orden_kill, &[], &ctx.ajustes) {
        Ok(s) if s.codigo == 0 => Informe::ok(format!("stop --ociosos: cerradas {{{}}}", cierre.join(", "))),
        Ok(s) => Informe::mal(format!("stop --ociosos: kill devolvio {}: {}", s.codigo, s.stderr.trim())),
        Err(e) => Informe::mal(format!("stop --ociosos: {e}")),
    }
}

/// Sesiones a cerrar de la salida de `tmux`: `dev-*`, fuera del registro de permanentes,
/// con comando de dev (vite/npm/pnpm/bun) y actividad más vieja que el umbral. Pura y probada.
fn sesiones_ociosas(texto: &str, ahora: u64, umbral_h: u64) -> Vec<String> {
    let umbral = umbral_h.saturating_mul(3600);
    let mut registradas: HashSet<String> = HashSet::new();
    let mut sesiones = false;
    let mut fuera = Vec::new();
    for linea in texto.lines() {
        if linea.trim() == "__REGISTROS__" { sesiones = true; continue; }
        if !sesiones {
            let mut p = linea.split('\t');
            let (Some(nombre), Some(act), Some(cmd)) = (p.next(), p.next(), p.next()) else { continue };
            let Ok(act) = act.trim().parse::<u64>() else { continue };
            if !nombre.starts_with("dev-") || registradas.contains(nombre) { continue; }
            let es_dev = ["vite", "npm run dev", "pnpm dev", "bun run dev", "yarn dev"].iter().any(|m| cmd.contains(m));
            if es_dev && act > 0 && ahora.saturating_sub(act) > umbral { fuera.push(nombre.trim().to_owned()); }
        } else if let Some(s) = linea.trim().strip_suffix(".sh") {
            registradas.insert(s.to_owned());
        }
    }
    fuera.retain(|s| !registradas.contains(s));
    fuera
}

#[cfg(test)]
mod pruebas {
    /// SG-137: la linea del cron lleva cd, --todos y --area explicito (sin area el cron no corre).
    #[test]
    fn sg137_linea_cron_con_area_y_cd() {
        let linea = super::linea_cron();
        assert!(linea.contains("cd $HOME/taller"), "{linea}");
        assert!(linea.contains("precalentar --todos --area $HOME/taller"), "{linea}");
        assert!(linea.contains("17 3 * * *"), "{linea}");
    }

    /// SG-102: la fila de error de precalentar lleva la causa en una linea y acotada.
    #[test]
    fn sg102_resultado_con_causa_corta() {
        let largo = format!("error:101\t{}\nsegunda linea", "x".repeat(300));
        let res: anyhow::Result<u64> = Err(anyhow::anyhow!(largo));
        let fila = resultado_precalentar(&res);
        assert!(fila.starts_with("error:error:101"), "{fila}");
        assert!(!fila.contains('\n') && !fila.contains('\t'), "{fila}");
        assert!(fila.chars().count() <= 166, "{fila}");
        assert_eq!(resultado_precalentar(&Ok(7u64)), "ok");
    }

    use super::*;

    #[test]
    fn sg146_salta_fichas_sin_precompilar_build_ni_dependencias() -> anyhow::Result<()> {
        let vacia: Ficha = serde_json::from_str(r#"{"id":"glory-harness"}"#)?;
        assert!(nada_que_calentar(&vacia));
        let con_build: Ficha = serde_json::from_str(r#"{"id":"x","build":{"boton":[["cargo","run"]]}}"#)?;
        assert!(!nada_que_calentar(&con_build));
        let con_pre: Ficha = serde_json::from_str(r#"{"id":"x","precompilar":[["cargo","build"]]}"#)?;
        assert!(!nada_que_calentar(&con_pre));
        let con_deps: Ficha = serde_json::from_str(r#"{"id":"x","dependencias":["npm ci"]}"#)?;
        assert!(!nada_que_calentar(&con_deps));
        Ok(())
    }

    #[test]
    fn sg65_cierra_solo_dev_ociosas_no_permanentes() {
        let ahora = 1_000_000;
        let texto = "dev-wandori\t100\tsh -c vite\ndev-viejo\t999999\tnpm run dev\ndev-perm\t100\tvite\ntaller-x\t100\tvite\n__REGISTROS__\ndev-perm.sh\n";
        assert_eq!(sesiones_ociosas(texto, ahora, 6), vec!["dev-wandori"]);
        assert!(sesiones_ociosas("dev-a\t999999\tvite\n__REGISTROS__\n", ahora, 6).is_empty());
    }
}
