/*! Los verbos que mandan sin arrancar: `stop`, `status`, `logs`, `open`, `permanente`,
`--solo-tunel` y `publicar-host`.

[por que viven aparte de `arranque`] Comparten el contexto y el `Informe`, pero ninguno prepara ni
compila: si `stop` tuviera que cargar con la preparación, un fallo del build impediría parar algo
que ya está corriendo. `publicar-host` es además el único que habla con Cloudflare, y ese trato
(túnel, Access, DNS, registro en este orden) tiene su propia cabecera.

[por que los planificadores son funciones puras] Decidir «crear / ya / repuntar» es donde se metió
la pata una vez: un `PUT` a ciegas sobre el ingress de Cloudflare reemplaza la lista entera y se
lleva los hosts de otros proyectos. Una función sin red se puede probar con sus tres casos. */

use std::path::Path;

use crate::contexto::Contexto;
use crate::estado::{self, EstadoTunel};
use crate::ficha::{Ficha, Modo};
use crate::rutas::Rutas;
use crate::procesos;
use crate::{transporte, tunel};

use super::estado_arranque::{self, Situacion};
use super::{parar_sesiones, validar, Informe};

/// `up --solo-tunel`: deja solo los reenvíos del portátil, sin sesiones ni preparación.
pub fn solo_tunel(ctx: &Contexto, ficha: &Ficha, modo: Modo) -> anyhow::Result<Informe> {
    let vivos = procesos::ssh_vivos();
    let modo = estado_arranque::modo_para_tunel(ficha, modo, &vivos, &ctx.ajustes.host);
    let modo = if modo == Modo::Build && sesion_dev_viva(ctx, ficha) { Modo::Dev } else { modo };
    let pares = ficha.pares_tunel(modo);
    let inversos = ficha.pares_inversos();
    if pares.is_empty() && inversos.is_empty() {
        return Ok(Informe::mal(format!("up {} --solo-tunel: la ficha no declara ningún reenvío para el portátil", ficha.id)));
    }
    let mut hechos = Vec::new();
    if !pares.is_empty() {
        // Un túnel con la misma forma ya abierto se adopta: abrir otro duplicaba el ssh y en
        // Windows los dos `-L` convivían en el mismo puerto local.
        if let Some(pid) = pid_de_tunel(&procesos::ssh_vivos(), &ctx.ajustes.host, &pares) {
            estado::escribir_tunel(&ficha.id, &EstadoTunel { pid, pares: pares.clone(), en: crate::bd::marca_tiempo(), reparo_epoch: 0, reparos: 0 })?;
            return Ok(Informe::ok(format!("up {} --solo-tunel: túnel ya abierto (pid {pid})", ficha.id)));
        }
        // Con `ExitOnForwardFailure` un puerto local tomado hace fallar el túnel nuevo.
        cerrar_en_puertos(ctx, &pares, &inversos);
        let args = tunel::args_directo(&ctx.ajustes, &pares, ficha.es_permanente());
        let log = crate::rutas::log_local(&ficha.id, "tunel");
        let Some(t) = tunel::abrir(&ctx.ajustes, &args, &log, std::time::Duration::from_secs(8))? else {
            return Ok(Informe::mal(format!("up {} --solo-tunel: el túnel no levantó (log {})", ficha.id, log.display())));
        };
        estado::escribir_tunel(&ficha.id, &EstadoTunel {
            pid: t.pid, pares: pares.clone(), en: crate::bd::marca_tiempo(), reparo_epoch: 0, reparos: 0,
        })?;
        hechos.push(format!("túnel {} (pid {})", pares.iter().map(|(l, r)| format!("{l}->{r}")).collect::<Vec<_>>().join(", "), t.pid));
    }
    if !inversos.is_empty() {
        // Dos `-R` al mismo puerto del taller se pisan; el viejo se cierra antes.
        for p in procesos::ssh_vivos() {
            if procesos::es_tunel(&p, &ctx.ajustes.host, &inversos) { tunel::matar(p.pid); }
        }
        let args = tunel::args_inverso(&ctx.ajustes, &inversos);
        let log = crate::rutas::log_local(&ficha.id, "tunel-inverso");
        let Some(t) = tunel::abrir(&ctx.ajustes, &args, &log, std::time::Duration::from_secs(8))? else {
            return Ok(Informe::mal(format!("up {} --solo-tunel: el túnel inverso no levantó (log {})", ficha.id, log.display())));
        };
        hechos.push(format!("inverso {} (pid {})", inversos.iter().map(|(r, l)| format!("taller:{r}<-{l}")).collect::<Vec<_>>().join(", "), t.pid));
    }
    Ok(Informe::ok(format!("up {} --solo-tunel: {}", ficha.id, hechos.join("; "))))
}

/// PID de un ssh vivo que ya es exactamente este túnel (mismos pares y mismo host).
pub fn pid_de_tunel(vivos: &[procesos::Proceso], host: &str, pares: &[(u16, u16)]) -> Option<u32> {
    vivos.iter().find(|p| procesos::es_tunel(p, host, pares)).map(|p| p.pid)
}

/// Cierra los ssh nuestros que ocupan los puertos locales del proyecto con otra forma.
fn cerrar_en_puertos(ctx: &Contexto, pares: &[(u16, u16)], inversos: &[(u16, u16)]) {
    let locales: Vec<u16> = pares.iter().map(|(l, _)| *l).collect();
    for p in procesos::ssh_vivos() {
        if procesos::es_tunel(&p, &ctx.ajustes.host, pares) || procesos::es_tunel(&p, &ctx.ajustes.host, inversos) {
            continue;
        }
        if procesos::ocupa_puertos(&p, &ctx.ajustes.host, &locales) { tunel::matar(p.pid); }
    }
}

/// SG-178: ¿hay una sesión tmux del modo dev viva aunque el túnel no esté?
fn sesion_dev_viva(ctx: &Contexto, ficha: &Ficha) -> bool {
    let dev = ficha.puertos_remotos(Modo::Dev);
    let build = ficha.puertos_remotos(Modo::Build);
    let extra: Vec<u16> = dev.iter().copied().filter(|p| !build.contains(p)).collect();
    if extra.is_empty() { return false; }
    let sesiones: Vec<String> = extra.iter().map(|p| crate::comandos::sesion_tmux(&ficha.id, *p)).collect();
    let orden = crate::comandos::orden_sesiones_vivas(&sesiones);
    transporte::correr(&ctx.ajustes.host, &orden, &[], &ctx.ajustes)
        .is_ok_and(|s| s.codigo == 0 && s.stdout.lines().any(|l| !l.trim().is_empty()))
}

/// `stop`: para las sesiones del proyecto y cierra los túneles que ocupen sus puertos.
///
/// [por que sin la puerta de `usa_tunel`] Un proyecto que dejó de usar túnel conserva los ssh de
/// cuando sí lo usaba, y el estado solo guarda el pid del modo efectivo. Sin cerrarlos, el `up`
/// siguiente choca en el puerto local con `ExitOnForwardFailure`.
/// `stop --ociosos` (SG-65): delega en `precalentar` (ahi vive la regla pura de ocio).
pub fn parar_ociosos(ctx: &Contexto) -> Informe { super::precalentar::parar_ociosos(ctx) }

pub fn stop(ctx: &Contexto, id: &str) -> Informe {
    match intentar_stop(ctx, id) {
        Ok(r) => r,
        Err(e) => Informe::mal(format!("stop {id}: {e}: NO verde")),
    }
}

fn intentar_stop(ctx: &Contexto, id: &str) -> anyhow::Result<Informe> {
    let ficha = ctx.ficha(id)?;
    validar(ctx, ficha)?;
    let modo = ficha.modo_efectivo(None);
    let rutas = ctx.rutas(ficha, &ctx.rama(ficha));
    let registrado = estado::leer(id).and_then(|e| e.tunel_pid)
        .or_else(|| estado::leer_tunel(id).map(|t| t.pid))
        .filter(|pid| tunel::vivo(*pid));
    let locales = ficha.locales_todos();
    let mut pids: Vec<u32> = Vec::new();
    if let Some(p) = registrado { pids.push(p); }
    for p in procesos::ssh_vivos() {
        if procesos::ocupa_puertos(&p, &ctx.ajustes.host, &locales) && !pids.contains(&p.pid) {
            pids.push(p.pid);
        }
    }
    let remoto = parar_sesiones(ctx, id, &ficha.puertos_todos());
    let mut cerrados = Vec::new();
    for pid in &pids {
        cerrados.push(format!("pid {pid} {}", if tunel::matar(*pid) { "cerrado" } else { "no cerrado" }));
    }
    let tras = estado_arranque::situacion(ctx, ficha, modo, &rutas);
    let nota = format!("remoto {}, túnel {}",
        if remoto.is_ok() { "ok".to_owned() } else { format!("falló ({})", remoto.err().map(|e| e.to_string()).unwrap_or_default()) },
        if cerrados.is_empty() { "no era nuestro o ya caído".to_owned() } else { cerrados.join(", ") });
    if tras == Situacion::Parado {
        estado::borrar(id);
        let ruta = estado::ruta_tunel(id);
        if ruta.is_file() { let _ = std::fs::remove_file(&ruta); } // estado ya consumido por el stop: si no se borro, el siguiente up lo sobrescribe
        return Ok(Informe::ok(format!("stop {id}: detenido ({nota}) + sin sesiones ni túnel")));
    }
    Ok(Informe::mal(format!("stop {id}: NO verde ({nota}; {})", describir(&tras))))
}

/// `status`: texto legible o JSON; el código 2 distingue «no se pudo saber» de «está parado».
pub fn status(ctx: &Contexto, id: Option<&str>, con_ignorados: bool, reparar: bool) -> Informe {
    match intentar_status(ctx, id, con_ignorados, reparar) {
        Ok(r) => r,
        Err(e) => Informe::mal(format!("status: {e}")),
    }
}

fn intentar_status(ctx: &Contexto, id: Option<&str>, con_ignorados: bool, reparar: bool) -> anyhow::Result<Informe> {
    let fichas: Vec<&Ficha> = match id {
        Some(id) => vec![ctx.ficha(id)?],
        None => ctx.registro.proyectos.iter().collect(),
    };
    // Un ignorado (p. ej. una herramienta retirada) no sale en el listado general; `status <id>`
    // y `--con-ignorados` lo siguen enseñando.
    let ignorados = crate::gestion::proyectos::leer_ignorados(&crate::gestion::proyectos::ruta_ignorados());
    let censo = crate::procesos::ssh_vivos(); // SG-140: un solo censo de tuneles para todo el listado
    // Un proyecto sin servicio no tiene nada que sondear: se dice y se sigue.
    let elegidas: Vec<&Ficha> = fichas.into_iter().filter(|ficha| {
        !((ficha.sin_servicio && id.is_none() && !con_ignorados) || (id.is_none() && !con_ignorados && ignorados.contains_key(&ficha.id)))
    }).collect();
    // V196: `ctx.rama` lanza un `git` por proyecto (~0,14 s cada uno: 19 en serie son ~2,6 s);
    // las ramas se leen en paralelo y el orden de salida no cambia.
    let ramas: Vec<String> = std::thread::scope(|s| {
        let handles: Vec<_> = elegidas.iter().map(|ficha| s.spawn(move || ctx.rama(ficha))).collect();
        handles.into_iter().map(|h| h.join().unwrap_or_else(|_| "main".to_owned())).collect()
    });
    let objetivos: Vec<(&Ficha, Modo, Rutas)> = elegidas.iter().zip(ramas).map(|(ficha, rama)| {
        let modo = estado_arranque::modo_activo(ficha, &censo, &ctx.ajustes.host);
        (*ficha, modo, ctx.rutas(ficha, &rama))
    }).collect();
    // SG-140: 8 sondas a la vez (eran 3: el status global tardaba 26-40 s); el orden se conserva.
    let mut situaciones: Vec<Situacion> = Vec::with_capacity(objetivos.len());
    if let Some(previos) = previos_en_lote(ctx, &objetivos, &censo) {
        // V196: la ssh por lotes ya trajo sesiones y dueños de todos; quedan túnel y sondas, en paralelo.
        let medidos: Vec<Situacion> = std::thread::scope(|s| {
            let vivos: &[procesos::Proceso] = &censo;
            let handles: Vec<_> = objetivos.iter().zip(previos).map(|(ob, previo)| {
                let (ficha, modo, rutas) = ob;
                s.spawn(move || estado_arranque::situacion_previa(ctx, *ficha, *modo, rutas, previo, Some(vivos)))
            }).collect();
            handles.into_iter().map(|h| h.join().unwrap_or_else(|_| Situacion::Deriva("hilo de status en pánico".to_owned()))).collect()
        });
        situaciones.extend(medidos);
    } else {
        for grupo in objetivos.chunks(8) {
            let medidos: Vec<Situacion> = std::thread::scope(|s| {
                let handles: Vec<_> = grupo.iter().map(|(ficha, modo, rutas)| s.spawn(|| estado_arranque::situacion_con(ctx, ficha, *modo, rutas, None, Some(&censo)))).collect();
                handles.into_iter().map(|h| h.join().unwrap_or_else(|_| Situacion::Deriva("hilo de status en pánico".to_owned()))).collect()
            });
            situaciones.extend(medidos);
        }
    }
    let mut lineas = Vec::new();
    let mut deriva = false;
    for ((ficha, _, _), s) in objetivos.iter().zip(situaciones.iter()) {
        if matches!(s, Situacion::Deriva(_)) { deriva = true; }
        // SG-138: con --reparar, un tunel caido con servicio arriba se rearma aqui mismo
        // (backoff de 60 s entre intentos, causa al log del tunel, sin duplicar: solo_tunel adopta).
        let reparo_txt = if reparar && tunel_caido(s) { format!(" {}", reparar_tunel(ctx, ficha)) } else { String::new() };
        lineas.push(format!("{:<28} {}{reparo_txt}", ficha.id, con_reparacion_tunel(describir(s), &ficha.id)));
    }
    if lineas.is_empty() {
        return Ok(Informe::ok("status: no hay proyectos con servicio en el registro"));
    }
    Ok(Informe { codigo: if deriva { 2 } else { 0 }, resumen: lineas.join("\n") })
}

/// V196: una ssh con la situación de todos los proyectos del `status` global; `None` si falla
/// (entonces cada proyecto consulta por su cuenta, con los mismos mensajes que antes).
fn previos_en_lote(ctx: &Contexto, objetivos: &[(&Ficha, Modo, Rutas)], censo: &[procesos::Proceso]) -> Option<Vec<estado_arranque::Previo>> {
    if objetivos.is_empty() { return Some(Vec::new()); }
    let items: Vec<crate::comandos::ItemSituacion> = objetivos.iter().map(|(ficha, modo, rutas)| {
        let puertos = ficha.puertos_remotos(*modo);
        // V196: con túnel vivo se sondea el portátil (local, sin ssh); sin él, el curl va en el lote.
        let tunel = estado_arranque::tunel_vivo_con(ctx, ficha, *modo, censo);
        let sondas = if puertos.is_empty() || (ficha.usa_tunel() && tunel.is_some()) { Vec::new() } else {
            puertos.iter().map(|p| { let (ruta, marcador) = ficha.ruta_sonda(*modo, *p); (*p, ruta, marcador) }).collect()
        };
        crate::comandos::ItemSituacion {
            proyecto: ficha.id.clone(),
            sesiones: puertos.iter().map(|p| crate::comandos::sesion_tmux(&ficha.id, *p)).collect(),
            puertos,
            dir_remoto: rutas.dir_remoto.clone(),
            sondas,
        }
    }).collect();
    let script = crate::comandos::script_situacion_lote(&items);
    let salida = transporte::correr(&ctx.ajustes.host, "bash -s", script.as_bytes(), &ctx.ajustes).ok()?;
    if salida.codigo != 0 { return None; }
    estado_arranque::partir_lote(&salida.stdout, &items)
}

/// SG-138: hay servicio arriba pero el tunel no (o la deriva lo dice): candidato a reparo.
fn tunel_caido(s: &Situacion) -> bool {
    match s {
        Situacion::Arriba { sesiones, tunel } => *sesiones > 0 && tunel.is_none(),
        Situacion::Deriva(m) => m.to_ascii_lowercase().contains("tunel"),
        Situacion::Parado => false,
    }
}

/// SG-138: rearma el tunel de la ficha si el backoff lo permite; deja la causa en su log.
fn reparar_tunel(ctx: &Contexto, ficha: &Ficha) -> String {
    let ahora = crate::overflow::estado::epoch();
    let previo = estado::leer_tunel(&ficha.id);
    let ultimo = previo.as_ref().map_or(0, |e| e.reparo_epoch);
    if !crate::sistema::tunel::puede_reparar(ultimo, ahora) {
        return format!("(reparo en espera: backoff, ultimo hace {}s)", ahora - ultimo);
    }
    let log = crate::rutas::log_local(&ficha.id, "tunel");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&log) {
        use std::io::Write as _;
        let _ = writeln!(f, "{} sentinela status --reparar: tunel caido con servicio arriba; intento de reparo", crate::bd::marca_tiempo()); // el log del tunel es telemetria: si no se puede escribir, el reparo sigue igual
    }
    let modo = ficha.modo_efectivo(None);
    let informe = solo_tunel(ctx, ficha, modo);
    // El intento cuenta aunque falle: el backoff tambien protege de reintentos en bucle.
    if let Some(mut e) = estado::leer_tunel(&ficha.id) {
        e.reparo_epoch = ahora;
        e.reparos = previo.map_or(1, |p| p.reparos + 1);
        let _ = estado::escribir_tunel(&ficha.id, &e); // si no se puede persistir, el proximo status reintenta sin backoff (degradado, no roto)
    }
    match informe {
        Ok(inf) => format!("(reparo: {})", inf.resumen),
        Err(err) => format!("(reparo fallido: {err})"),
    }
}

/// Texto de una situación, con lo que la sostiene.
/// SG-80: una deriva por túnel caído dice cómo repararla sin reiniciar el servicio.
fn con_reparacion_tunel(desc: String, id: &str) -> String {
    if desc.contains("tunel caído") || desc.contains("túnel caído") { format!("{desc} (repara: sentinela status {id} --reparar o sentinela up {id} --solo-tunel)") } else { desc }
}

fn describir(s: &Situacion) -> String {
    match s {
        // Sin puertos ni túnel (`sesiones: 0, tunel: None`) no hay nada que sostener: decirlo
        // como «túnel caído» era una falsa alarma en cada proyecto sin servicio.
        Situacion::Arriba { sesiones: 0, tunel: None } => "arriba (sin servicio)".to_owned(),
        Situacion::Arriba { sesiones, tunel } => format!(
            "arriba ({sesiones} tmux, túnel {})",
            tunel.map_or_else(|| "caído".to_owned(), |p| format!("pid {p}")),
        ),
        Situacion::Parado => "parado".to_owned(),
        Situacion::Deriva(m) => format!("deriva: {m}"),
    }
}

/// `logs`: las últimas líneas de cada puerto, con su cabecera.
pub fn logs(ctx: &Contexto, id: &str, lineas: usize) -> Informe {
    match intentar_logs(ctx, id, lineas) {
        Ok(r) => r,
        Err(e) => Informe::mal(format!("logs {id}: {e}")),
    }
}

fn intentar_logs(ctx: &Contexto, id: &str, lineas: usize) -> anyhow::Result<Informe> {
    let ficha = ctx.ficha(id)?;
    validar(ctx, ficha)?;
    let rutas = ctx.rutas(ficha, &ctx.rama(ficha));
    let partes: Vec<String> = ficha.puertos_todos().iter().map(|p| {
        format!("echo {}; tail -n {} {} 2>&1",
            crate::cita::cita(&format!("== {p}")), lineas,
            crate::cita::cita(&format!("{}/dev-up-{id}-{p}.log", rutas.dir_logs)))
    }).collect();
    if partes.is_empty() {
        return Ok(Informe::mal(format!("logs {id}: la ficha no declara puertos")));
    }
    let salida = transporte::correr(&ctx.ajustes.host, &partes.join("; "), &[], &ctx.ajustes)?;
    if salida.codigo != 0 {
        return Ok(Informe::mal(format!("logs {id}: {} falló: {}", ctx.ajustes.host, salida.stderr.trim())));
    }
    Ok(Informe::ok(salida.stdout))
}

/// `open`: las URLs que el navegador del portátil alcanza, una por puerto remoto.
///
/// [por que los locales y no los del taller] Un proyecto con túnel se sirve en el laptop por el puerto
/// local; imprimir el del taller daría una URL que no existe desde aquí.
pub fn open(ctx: &Contexto, id: &str) -> Informe {
    let ficha = match ctx.ficha(id) { Ok(f) => f, Err(e) => return Informe::mal(format!("open {id}: {e}")) };
    let modo = estado_arranque::modo_activo(ficha, &procesos::ssh_vivos(), &ctx.ajustes.host);
    let remotos = ficha.puertos_remotos(modo);
    if remotos.is_empty() {
        return Informe::mal(format!("open {id}: la ficha no declara puertos en modo {}", modo.como_texto()));
    }
    let locales = ficha.puertos_locales(modo);
    let urls: Vec<String> = remotos.iter().enumerate().map(|(i, p)| {
        let puerto = if ficha.usa_tunel() { locales.get(i).copied().unwrap_or(*p) } else { *p };
        // Sin túnel, el servicio vive en el taller; la URL usa el host del taller.
        if ficha.usa_tunel() { format!("http://localhost:{puerto}") } else { format!("http://{}:{puerto}", ctx.ajustes.host) }
    }).collect();
    Informe::ok(urls.join("\n"))
}

/// `permanente <id>`: lee (sin `--`), fija `true`/`false` y reescribe el registro con tmp+rename.
pub fn permanente(ctx: &Contexto, id: &str, valor: Option<bool>) -> Informe {
    let ficha = match ctx.ficha(id) { Ok(f) => f, Err(e) => return Informe::mal(format!("permanente: {e}")) };
    let Some(valor) = valor else {
        return Informe::ok(format!("permanente {id}: {}", if ficha.es_permanente() { "sí" } else { "no" }));
    };
    match fijar_permanente(&crate::config::ruta_config(), id, valor) {
        Ok(true) => Informe::ok(format!("permanente {id}: {}", if valor { "sí" } else { "no" })),
        Ok(false) => Informe::ok(format!("permanente {id}: ya estaba en {}", if valor { "sí" } else { "no" })),
        Err(e) => Informe::mal(format!("permanente {id}: {e}")),
    }
}

/// Deja la entrada `id` de `[[registro.proyectos]]` en `permanente: valor`; `false` si no había
/// nada que cambiar.
///
/// [por que tmp + rename] La config la lee el doctor y los comandos a la vez: un truncado a medias
/// los dejaría sin ficha. [por que se borra `supervisar`] Dos claves para lo mismo son dos verdades.
/// [por que toml_edit] Conserva comentarios y formato del resto de la config.
pub fn fijar_permanente(ruta: &Path, id: &str, valor: bool) -> anyhow::Result<bool> {
    let texto = std::fs::read_to_string(ruta)
        .map_err(|e| anyhow::anyhow!("config no legible ({}): {e}", ruta.display()))?;
    let mut doc: toml_edit::DocumentMut = texto.parse()
        .map_err(|e| anyhow::anyhow!("config no legible ({}): {e}", ruta.display()))?;
    let entradas = doc.get_mut("registro").and_then(|r| r.get_mut("proyectos"))
        .and_then(toml_edit::Item::as_array_of_tables_mut)
        .ok_or_else(|| anyhow::anyhow!("config sin [[registro.proyectos]]"))?;
    let entrada = entradas.iter_mut()
        .find(|p| p.get("id").and_then(toml_edit::Item::as_str) == Some(id))
        .ok_or_else(|| anyhow::anyhow!("sin entrada '{id}' en config.toml"))?;
    let ya = entrada.get("permanente").and_then(toml_edit::Item::as_bool).unwrap_or(false) == valor
        && !entrada.contains_key("supervisar");
    if ya { return Ok(false); }
    entrada["permanente"] = toml_edit::value(valor);
    entrada.remove("supervisar");
    let tmp = ruta.with_extension("toml.tmp");
    std::fs::write(&tmp, doc.to_string())?;
    std::fs::rename(&tmp, ruta)?;
    Ok(true)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_registro_queda_con_permanente_y_sin_el_alias() {
        let caja = std::env::temp_dir().join("sentinela-mando-permanente");
        std::fs::create_dir_all(&caja).ok();
        let ruta = caja.join("config.toml");
        std::fs::write(&ruta, "# config\n[registro]\nversion = 1\n\n[[registro.proyectos]]\nid = \"x\"\nsupervisar = true\n\n[[registro.proyectos]]\nid = \"y\"\n").ok();
        // `true` ya era el valor efectivo (por el alias), pero el alias tiene que salir igual.
        assert_eq!(fijar_permanente(&ruta, "x", true).ok(), Some(true));
        assert_eq!(fijar_permanente(&ruta, "x", true).ok(), Some(false));
        let texto = std::fs::read_to_string(&ruta).unwrap_or_default();
        assert!(texto.contains("permanente = true"), "{texto}");
        assert!(!texto.contains("supervisar"), "{texto}");
        assert!(texto.contains("id = \"y\""), "{texto}");
        assert!(texto.contains("# config"), "conserva comentarios: {texto}");
        assert!(fijar_permanente(&ruta, "z", true).is_err());
    }

    #[test]
    fn un_registro_ilegible_no_se_pisa() {
        let caja = std::env::temp_dir().join("sentinela-mando-permanente-roto");
        std::fs::create_dir_all(&caja).ok();
        let ruta = caja.join("config.toml");
        std::fs::write(&ruta, "[ no toml").ok();
        assert!(fijar_permanente(&ruta, "x", true).is_err());
        assert_eq!(std::fs::read_to_string(&ruta).unwrap_or_default(), "[ no toml");
    }

    #[test]
    fn adoptar_el_tunel_ya_abierto_no_abre_otro() {
        let p = |pid, orden: &str| procesos::Proceso { pid, imagen: "ssh.exe".into(), orden: orden.into() };
        let vivos = vec![
            p(1, "ssh -N -L 127.0.0.1:3100:127.0.0.1:3100 otro"),
            p(2, "ssh -N -L 127.0.0.1:5184:127.0.0.1:5184 dev66"),
        ];
        assert_eq!(pid_de_tunel(&vivos, "dev66", &[(5184, 5184)]), Some(2));
        assert_eq!(pid_de_tunel(&vivos, "dev66", &[(5184, 5185)]), None, "otros pares no se adoptan");
        assert_eq!(pid_de_tunel(&vivos, "dev66", &[(5184, 5184), (5185, 5185)]), None, "un reenvío de más no vale");
    }

    #[test]
    fn stop_solo_cierra_tuneles_del_host_del_taller() {
        let locales = [3100u16];
        let otro = procesos::Proceso { pid: 1, imagen: "ssh.exe".into(), orden: "ssh -L 3100:127.0.0.1:3100 otro".into() };
        assert!(!procesos::ocupa_puertos(&otro, "dev66", &locales));
        let nuestro = procesos::Proceso { pid: 2, imagen: "ssh.exe".into(), orden: "ssh -L 3100:127.0.0.1:3100 dev66".into() };
        assert!(procesos::ocupa_puertos(&nuestro, "dev66", &locales));
    }

    /// SG-138: candidato a reparo = servicio arriba sin tunel (o deriva que lo nombra).
    #[test]
    fn sg138_tunel_caido_detecta_servicio_arriba_sin_tunel() {
        assert!(super::tunel_caido(&Situacion::Arriba { sesiones: 2, tunel: None }));
        assert!(!super::tunel_caido(&Situacion::Arriba { sesiones: 2, tunel: Some(7) }));
        assert!(!super::tunel_caido(&Situacion::Arriba { sesiones: 0, tunel: None }));
        assert!(super::tunel_caido(&Situacion::Deriva("tunel caido: banner exchange".into())));
        assert!(!super::tunel_caido(&Situacion::Parado));
    }


    #[test]
    fn sg80_status_sugiere_solo_tunel_si_el_tunel_cayo() {
        let d = super::con_reparacion_tunel("deriva: dev66: tmux 1/1, tunel caído, probe verde".to_owned(), "x");
        assert!(d.contains("sentinela up x --solo-tunel"), "{d}");
        assert!(!super::con_reparacion_tunel("parado".to_owned(), "x").contains("solo-tunel"));
    }

    #[test]
    fn el_status_nombra_lo_que_sostiene_cada_situacion() {
        assert_eq!(describir(&Situacion::Parado), "parado");
        assert_eq!(describir(&Situacion::Arriba { sesiones: 1, tunel: Some(7) }), "arriba (1 tmux, túnel pid 7)");
        assert_eq!(describir(&Situacion::Arriba { sesiones: 2, tunel: None }), "arriba (2 tmux, túnel caído)");
        assert_eq!(describir(&Situacion::Arriba { sesiones: 0, tunel: None }), "arriba (sin servicio)");
        assert!(describir(&Situacion::Deriva("x".into())).starts_with("deriva:"));
    }
}
