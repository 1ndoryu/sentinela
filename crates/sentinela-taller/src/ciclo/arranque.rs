/*! `up`: deja el proyecto sirviendo en el taller y visible desde el portátil.

[por que el orden importa y está escrito aquí] Sincronizar antes de tocar nada; comprobar dueños
antes de arrancar (un puerto ajeno no es «ya arriba»); parar el otro modo antes de mirar el estado;
preparar antes de crear las sesiones; escuchar antes de sondear; y sondear antes de dar verde. Cada
uno de esos pasos tiene un caso real detrás y moverlo rompe algo que ya se arregló una vez.

[por que el túnel va al final] Abrir el túnel antes de que el servicio escuche solo consigue un
puerto local que acepta conexiones y no lleva a ninguna parte. Con `ExitOnForwardFailure` un reenvío
rechazado mataría el ssh, pero un puerto local libre y un remoto cerrado no lo están. */

use std::path::Path;
use std::time::Duration;

use crate::contexto::Contexto;
use crate::estado::{self, Estado};
use crate::ficha::{Ficha, Modo};
use crate::rutas::Rutas;
use crate::{duenos, mutagen, sondas, transporte, tunel};

use super::estado_arranque::{self, Situacion};
use super::preparar;
use super::{validar, Informe};

/// Tope de espera de los puertos tras lanzar los botones.
const ESPERA_ESCUCHA: Duration = Duration::from_secs(15);

/// Opciones de `sentinela up`.
#[derive(Debug, Clone, Default)]
pub struct Opciones {
    pub bd: bool,
    pub sin_bd: bool,
    pub dev: bool,
    pub build: bool,
    pub permanente: Option<bool>,
    pub solo_tunel: bool,
    /// No compila el Rust en este 'up': usa el binario ya publicado (SG-63).
    pub sin_compilar: bool,
    /// Ignora las huellas de SG-63 y recompila Rust y front aunque parezcan al día.
    pub forzar_build: bool,
}

/// Arranca (o repara) el proyecto.
pub fn ejecutar(ctx: &Contexto, id: &str, op: &Opciones) -> Informe {
    // SG-87: un `up` cancelado a mitad deja la fila «iniciado» sin su «ok/error» final en motores.log.
    crate::uso::registrar_motor("66", id, "up", "iniciado", 0, 0, 0, 0.0);
    let inicio = std::time::Instant::now();
    let informe = match intentar(ctx, id, op) {
        Ok(r) => r,
        Err(e) => Informe::mal(format!("up {id}: {e}: NO verde")),
    };
    // SG-63: cada 'up' deja fila con su duración total; antes solo se veía en la salida.
    crate::uso::registrar_motor("66", id, "up", if informe.codigo == 0 { "ok" } else { "error" }, inicio.elapsed().as_secs(), 0, 0, 0.0);
    informe
}


/// Flush de Mutagen y consulta de dueños en paralelo (SG-74): el binario local y el ssh no se
/// necesitan entre sí, y `situacion_con` reutiliza la consulta en vez de repetir el ssh.
fn mutagen_y_duenos(ctx: &Contexto, ficha: &Ficha, modo: Modo, rutas: &Rutas, raiz: &Path) -> anyhow::Result<Vec<duenos::Dueno>> {
    let t_mutagen = std::time::Instant::now();
    eprintln!("[up {}] mutagen...", ficha.id);
    let (res_mutagen, consulta) = std::thread::scope(|s| {
        let bin_mutagen = ajustes_mutagen(ctx)?;
        let ignores = ctx.taller.ignores_sync(&ficha.id);
        let raiz_hilo = raiz.to_path_buf();
        let h_mutagen = s.spawn(move || mutagen::asegurar(&bin_mutagen, &ficha.id, &raiz_hilo, &ignores, &ctx.ajustes));
        let consulta = duenos::duenos(&ctx.ajustes, &ficha.id, &ficha.puertos_remotos(modo), &rutas.dir_remoto);
        let res_mutagen = h_mutagen.join().unwrap_or_else(|_| Err(anyhow::anyhow!("el hilo de Mutagen entró en pánico")));
        Ok::<_, anyhow::Error>((res_mutagen, consulta))
    })?;
    res_mutagen?;
    eprintln!("[up {}] mutagen: {}s", ficha.id, t_mutagen.elapsed().as_secs());
    consulta
}

/// Situación y trato del front a la vez (SG-74): son dos ssh independientes y en el camino
/// ya-arriba iban en serie (la sonda de huellas tras la de sesiones). Si luego no está arriba,
/// el front ya construido lo salta `preparar` por huella; el error solo se propaga en la rama
/// ya-arriba, que es donde hoy se propaga.
fn previo_y_front(ctx: &Contexto, ficha: &Ficha, modo: Modo, rutas: &Rutas, consulta: Option<anyhow::Result<Vec<duenos::Dueno>>>, forzar_build: bool) -> (Situacion, anyhow::Result<()>) {
    std::thread::scope(|s| {
        let h_front = (modo == Modo::Build).then(|| s.spawn(|| preparar::construir_front_publico(ctx, ficha, rutas, forzar_build)));
        let previo = estado_arranque::situacion_con(ctx, ficha, modo, rutas, consulta, None);
        let res_front = match h_front {
            Some(h) => h.join().unwrap_or_else(|_| Err(anyhow::anyhow!("el hilo del front entró en pánico"))),
            None => Ok(()),
        };
        (previo, res_front)
    })
}

fn intentar(ctx: &Contexto, id: &str, op: &Opciones) -> anyhow::Result<Informe> {
    let ficha = ctx.ficha(id)?;
    validar(ctx, ficha)?;
    let modo = ficha.modo_efectivo(super::modo_pedido(op.dev, op.build));
    let rama = ctx.rama(ficha);
    let rutas = ctx.rutas(ficha, &rama);
    if op.solo_tunel { return super::mando::solo_tunel(ctx, ficha, modo); }
    // El túnel necesita la réplica igual que el arranque: se sincroniza antes de decidir nada.
    let raiz = ctx.raiz(ficha);
    let consulta = mutagen_y_duenos(ctx, ficha, modo, &rutas, &raiz)?;
    if !duenos::ajenos(&consulta).is_empty() {
        return Ok(Informe::mal(format!("up {id}: {}: NO verde", duenos::resumen_ajenos(&duenos::ajenos(&consulta)))));
    }
    // Las sesiones del otro modo no las ve el estado: se paran antes de mirar nada.
    let otros: Vec<u16> = ficha.puertos_todos().into_iter().filter(|p| !ficha.puertos_remotos(modo).contains(p)).collect();
    if !otros.is_empty() { super::parar_sesiones(ctx, &ficha.id, &otros)?; }
    estado_arranque::cerrar_tuneles_huerfanos(ctx, ficha, modo);
    let (previo, res_front) = previo_y_front(ctx, ficha, modo, &rutas, Some(Ok(consulta)), op.forzar_build);
    let permanente = op.permanente.unwrap_or_else(|| ficha.es_permanente());
    let sincronizar = ficha.bd_desde_local.is_some() && !op.sin_bd
        && (!matches!(previo, Situacion::Arriba { .. }) || op.bd);
    if let Situacion::Arriba { sesiones, tunel } = previo {
        if !sincronizar && op.permanente.is_none() && !op.forzar_build {
            // Ya está arriba: en build se rehace el front (el backend lo sirve del disco) y se sale.
            if modo == Modo::Build { res_front?; }
            if let Some(pid) = tunel { anotar_tunel_adoptado(ctx, ficha, modo, pid); }
            return Ok(Informe::ok(format!("up {id}: ya-arriba (modo {}, tmux {sesiones}, tunel {}); front tratado",
                modo.como_texto(), tunel.map_or_else(|| "caído".to_owned(), |p| format!("pid {p}")))));
        }
    }
    if sincronizar {
        // La base solo se restaura con el backend parado.
        super::parar_sesiones(ctx, &ficha.id, &ficha.puertos_todos())?;
        sondas::esperar_libre(&ctx.ajustes, &ficha.puertos_remotos(modo), ESPERA_ESCUCHA)
            .map_err(|m| anyhow::anyhow!("{m}"))?;
    }
    let prep = preparar::preparar(ctx, ficha, &rutas, &rama, modo, &preparar::OpcionesPrep { sin_compilar: op.sin_compilar, forzar_build: op.forzar_build })?;
    if sincronizar {
        let tablas = ficha.bd_desde_local.as_ref().map(|b| b.verificar.clone()).unwrap_or_default();
        let nombre = prep.nombre_bd.clone().ok_or_else(|| anyhow::anyhow!("bdDesdeLocal sin base: la ficha no declara Cargo.toml con [package]"))?;
        crate::bd::sincronizar(&ctx.ajustes, &ctx.taller, &nombre, &raiz, &tablas, op.bd)?;
    }
    let remotos = ficha.puertos_remotos(modo);
    let t_tmux = std::time::Instant::now();
    eprintln!("[up {id}] tmux...");
    for (i, p) in remotos.iter().enumerate() {
        let Some(boton) = prep.botones.get(i).or_else(|| prep.botones.first()) else {
            anyhow::bail!("la ficha no declara botón para el puerto {p}");
        };
        let orden = crate::comandos::orden_up(&rutas.dir_remoto, &ctx.ajustes.dir_remoto, &rutas.dir_logs, &rutas.target, &ficha.id, *p, boton, &prep.env, permanente)?;
        super::remoto(&ctx.ajustes, &orden)?;
    }
    crate::uso::registrar_motor("66", id, "tmux", "ok", t_tmux.elapsed().as_secs(), 0, 0, 0.0);
    eprintln!("[up {id}] tmux: {}s", t_tmux.elapsed().as_secs());
    if let Err(m) = estado_arranque::esperar_escucha(ctx, &remotos, Duration::from_millis(ficha.arranque_ms())) {
        // Un puerto público en el taller queda expuesto sin firewall: se paran las sesiones propias.
        super::parar_sesiones(ctx, &ficha.id, &remotos)?;
        anyhow::bail!("{m}");
    }
    if let Ok(ajenos) = estado_arranque::ajenos_tras_arrancar(ctx, ficha, modo, &rutas) {
        if !ajenos.is_empty() {
            super::parar_sesiones(ctx, &ficha.id, &ajenos)?;
            anyhow::bail!("los puertos {ajenos:?} los ocupa un proceso ajeno en {}", ctx.ajustes.host);
        }
    }
    let pid = abrir_tunel(ctx, ficha, modo, permanente)?;
    let t_sonda = std::time::Instant::now();
    eprintln!("[up {id}] sonda...");
    for (i, p) in remotos.iter().enumerate() {
        let (ruta, marcador) = ficha.ruta_sonda(modo, *p);
        let locales = ficha.puertos_locales(modo);
        let ok = if ficha.usa_tunel() {
            let l = locales.get(i).copied().unwrap_or(*p);
            sondas::esperar_sonda(l, &ruta, Duration::from_millis(ficha.arranque_ms()), marcador.as_deref())
        } else {
            sondas::esperar_sonda_remota(&ctx.ajustes, *p, &ruta, Duration::from_millis(ficha.arranque_ms()), marcador.as_deref())
        };
        if !ok {
            crate::uso::registrar_motor("66", id, "sonda", "error", t_sonda.elapsed().as_secs(), 0, 0, 0.0);
            anyhow::bail!("probe sin respuesta {} (puerto {p})",
                if ficha.usa_tunel() { "por el túnel" } else { "en el taller" });
        }
    }
    crate::uso::registrar_motor("66", id, "sonda", "ok", t_sonda.elapsed().as_secs(), 0, 0, 0.0);
    eprintln!("[up {id}] sonda: {}s", t_sonda.elapsed().as_secs());
    estado::escribir(&ficha.id, &Estado {
        host: ctx.ajustes.host.clone(), tunel_pid: pid, puertos: remotos.clone(), creado_en: crate::bd::marca_tiempo(),
    })?;
    Ok(Informe::ok(format!("up {id}: arrancado en {} (modo {}, puertos {}, {}) + probe verde",
        ctx.ajustes.host, modo.como_texto(), remotos.iter().map(u16::to_string).collect::<Vec<_>>().join(", "),
        pid.map_or_else(|| "sin túnel".to_owned(), |p| format!("túnel pid {p}")))))
}

/// Abre el túnel del modo, o adopta uno vivo con la misma forma.
///
/// SG-87: al adoptar un túnel vivo se actualizan sus dos estados (`.json` y `.tunel.json`) para
/// que `stop` lo cierre aunque la sesión que lo abrió ya no recuerde haberlo hecho.
fn anotar_tunel_adoptado(ctx: &Contexto, ficha: &Ficha, modo: Modo, pid: u32) {
    let _ = estado::escribir(&ficha.id, &Estado { host: ctx.ajustes.host.clone(), tunel_pid: Some(pid), puertos: ficha.puertos_remotos(modo), creado_en: crate::bd::marca_tiempo() });
    let _ = estado::escribir_tunel(&ficha.id, &estado::EstadoTunel { pid, pares: ficha.pares_tunel(modo), en: crate::bd::marca_tiempo(), reparo_epoch: 0, reparos: 0 }); // estado best-effort del tunel adoptado: sin el, el stop cierra por puertos igualmente
}

/// [por que adoptar] El túnel permanente (`--solo-tunel`) puede estar ya cubriendo estos reenvíos;
/// abrir otro choca en el puerto local y `ExitOnForwardFailure` mataría el nuevo.
fn abrir_tunel(ctx: &Contexto, ficha: &Ficha, modo: Modo, permanente: bool) -> anyhow::Result<Option<u32>> {
    if !ficha.usa_tunel() { return Ok(None); }
    let pares = ficha.pares_tunel(modo);
    if pares.is_empty() { return Ok(None); }
    if let Some(pid) = estado_arranque::tunel_vivo(ctx, ficha, modo) { anotar_tunel_adoptado(ctx, ficha, modo, pid); return Ok(Some(pid)); }
    let args = tunel::args_directo(&ctx.ajustes, &pares, permanente);
    let log = crate::rutas::log_local(&ficha.id, "tunel");
    let Some(t) = tunel::abrir(&ctx.ajustes, &args, &log, Duration::from_secs(8))? else {
        anyhow::bail!("el túnel ssh no levantó (log {}); revisa el acceso a {}", log.display(), ctx.ajustes.host);
    };
    Ok(Some(t.pid))
}

/// El binario de Mutagen que declara `[sync] binario` en `config.toml`.
fn ajustes_mutagen(ctx: &Contexto) -> anyhow::Result<String> {
    ctx.taller.mutagen.clone().ok_or_else(|| anyhow::anyhow!("config.toml no declara [sync] binario (Mutagen)"))
}

/// Orden manual del túnel (expuesta para `up --solo-tunel`).
pub fn args_tunel(ctx: &Contexto, ficha: &Ficha, pares: &[(u16, u16)]) -> Vec<String> {
    tunel::args_directo(&ctx.ajustes, pares, ficha.es_permanente())
}

/// Comprueba que el host declarado admite el túnel (misma regla que cualquier orden remota).
pub fn host_valido(ctx: &Contexto) -> bool {
    transporte::host_permitido(&ctx.ajustes.host, &ctx.ajustes.host)
}
