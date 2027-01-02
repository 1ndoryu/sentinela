/*! ¿Está el proyecto arriba en el taller, a medias, o parado?

[por que no basta mirar `tmux`] Una sesión viva con el proceso muerto pasa el `has-session`; un
puerto que responde 200 puede serlo de otro proceso; y un túnel cerrado deja un servicio sano que el
navegador del portátil no alcanza. El estado se arma con las cuatro piezas: sesiones, dueños, sondas
y túnel, y cualquier pieza que no se pueda comprobar lo deja en `Deriva` —nunca en «arriba».

[por que `Deriva` y no un error] `up` necesita distinguir «no hay nada» (arranca) de «hay algo y no
se puede demostrar que esté bien» (se arranca encima, parando lo nuestro antes). Un `Err` obligaría
a adivinar cuál de los dos era. */

use std::time::Duration;

use crate::comandos;
use crate::contexto::Contexto;
use crate::duenos::{self, Quien};
use crate::estado;
use crate::ficha::{Ficha, Modo};
use crate::procesos;
use crate::rutas::Rutas;
use crate::sondas;
use crate::transporte;

/// Foto del proyecto en el taller, con lo que la sostiene.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Situacion {
    Arriba { sesiones: usize, tunel: Option<u32> },
    Parado,
    Deriva(String),
}

/// Sonda corta de `status`: tres segundos por puerto, como el tablero.
const SONDA_CORTA: Duration = Duration::from_secs(3);

/// Estado real del proyecto en su modo efectivo.
pub fn situacion(ctx: &Contexto, ficha: &Ficha, modo: Modo, rutas: &Rutas) -> Situacion {
    situacion_con(ctx, ficha, modo, rutas, None, None)
}

/// V196: lo que la ssh por lotes del `status` global ya trajo para un proyecto.
pub enum Previo {
    /// Proyecto sin puertos: solo si su réplica existe.
    Existe(anyhow::Result<bool>),
    /// Sesiones vivas, dueños de los puertos y sondas ya corridas en el taller (vacío si no hubo).
    Puertos { vivas: usize, consulta: anyhow::Result<Vec<duenos::Dueno>>, sondas: Vec<(u16, bool)> },
}

/// Como [`situacion`], pero reutiliza una consulta de dueños ya hecha (SG-74: `up` la necesita
/// antes para vetar puertos ajenos y la repetía aquí; un ssh menos en el camino ya-arriba).
pub fn situacion_con(ctx: &Contexto, ficha: &Ficha, modo: Modo, rutas: &Rutas, consulta_previa: Option<anyhow::Result<Vec<duenos::Dueno>>>, tuneles_previos: Option<&[procesos::Proceso]>) -> Situacion {
    let remotos = ficha.puertos_remotos(modo);
    // Sin puertos, «arriba» es que la réplica exista: `[].every` daría verde con la réplica ausente.
    if remotos.is_empty() {
        return situacion_sin_puertos(rutas, transporte::existe(&ctx.ajustes, &rutas.dir_remoto));
    }
    let sesiones: Vec<String> = remotos.iter().map(|p| comandos::sesion_tmux(&ficha.id, *p)).collect();
    // V191: sin consulta previa, sesiones y dueños van en una sola ssh (antes dos por proyecto).
    let (vivas, consulta) = match consulta_previa {
        Some(c) => {
            let vivas = match transporte::correr(&ctx.ajustes.host, &comandos::orden_sesiones_vivas(&sesiones), &[], &ctx.ajustes) {
                Ok(s) if s.codigo == 0 => contar_sesiones(&s.stdout),
                Ok(s) => return Situacion::Deriva(format!("`tmux` falló en {}: {}", ctx.ajustes.host, s.stderr.trim())),
                Err(e) => return Situacion::Deriva(format!("sin ssh a {}: {e}", ctx.ajustes.host)),
            };
            (vivas, c)
        }
        None => {
            let salida = match transporte::correr(&ctx.ajustes.host, &comandos::orden_situacion(&ficha.id, &sesiones, &remotos, &rutas.dir_remoto), &[], &ctx.ajustes) {
                Ok(s) if s.codigo == 0 => s,
                Ok(s) => return Situacion::Deriva(format!("`tmux` falló en {}: {}", ctx.ajustes.host, s.stderr.trim())),
                Err(e) => return Situacion::Deriva(format!("sin ssh a {}: {e}", ctx.ajustes.host)),
            };
            partir_situacion(&salida.stdout, remotos.len())
        }
    };
    situacion_medida(ctx, ficha, modo, vivas, consulta, tuneles_previos, &[])
}

/// V196: como [`situacion_con`], pero con lo que la ssh por lotes del `status` global ya trajo.
pub fn situacion_previa(ctx: &Contexto, ficha: &Ficha, modo: Modo, rutas: &Rutas, previo: Previo, tuneles_previos: Option<&[procesos::Proceso]>) -> Situacion {
    match previo {
        Previo::Existe(r) => situacion_sin_puertos(rutas, r),
        Previo::Puertos { vivas, consulta, sondas } => situacion_medida(ctx, ficha, modo, vivas, consulta, tuneles_previos, &sondas),
    }
}

/// V196: réplica presente o no cuando el proyecto no tiene puertos que sondear.
fn situacion_sin_puertos(rutas: &Rutas, existe: anyhow::Result<bool>) -> Situacion {
    match existe {
        Ok(true) => Situacion::Arriba { sesiones: 0, tunel: None },
        Ok(false) => Situacion::Parado,
        Err(e) => Situacion::Deriva(format!("no se pudo comprobar {}: {e}", rutas.dir_remoto)),
    }
}

/// V196: túnel, dueños ajenos y sondas a partir de las sesiones vivas ya contadas.
fn situacion_medida(ctx: &Contexto, ficha: &Ficha, modo: Modo, vivas: usize, consulta: anyhow::Result<Vec<duenos::Dueno>>, tuneles_previos: Option<&[procesos::Proceso]>, sondas_hechas: &[(u16, bool)]) -> Situacion {
    let remotos = ficha.puertos_remotos(modo);
    let locales = ficha.puertos_locales(modo);
    // SG-140: el censo de procesos ssh se comparte entre proyectos en un status global (una sola llamada, no una por ficha).
    let tunel = match tuneles_previos {
        Some(vivos) => tunel_vivo_con(ctx, ficha, modo, vivos),
        None => tunel_vivo(ctx, ficha, modo),
    };
    if consulta.as_ref().is_ok_and(|d| !duenos::ajenos(d).is_empty()) {
        return Situacion::Deriva(consulta.as_ref().ok().map_or_else(String::new, |d| duenos::resumen_ajenos(&duenos::ajenos(d))));
    }
    // Con sesiones vivas hay algo que sondear; sin ellas, el puerto que responda es de otro.
    let responden = if vivas > 0 {
        // Con túnel se sondea el extremo del portátil (es lo que verá el navegador); sin él, el taller.
        remotos.iter().zip(locales.iter()).all(|(p, l)| {
            // V196: si el lote ya corrió el curl en el taller, su resultado manda.
            if let Some(ok) = sondas_hechas.iter().find(|(puerto, _)| puerto == p).map(|(_, ok)| *ok) { return ok; }
            let (ruta, marcador) = ficha.ruta_sonda(modo, *p);
            if ficha.usa_tunel() && tunel.is_some() {
                sondas::acepta_local(*l, &ruta, marcador.as_deref())
            } else {
                sondas::esperar_sonda_remota(&ctx.ajustes, *p, &ruta, SONDA_CORTA, marcador.as_deref())
            }
        })
    } else {
        false
    };
    if vivas == remotos.len() && responden && (tunel.is_some() || !ficha.usa_tunel()) {
        if let Err(e) = &consulta {
            return Situacion::Deriva(format!("no se pudo comprobar el dueño de los puertos ({e})"));
        }
        return Situacion::Arriba { sesiones: vivas, tunel };
    }
    if vivas == 0 && tunel.is_none() { return Situacion::Parado; }
    Situacion::Deriva(format!(
        "{}: tmux {vivas}/{}, tunel {}, probe {}",
        ctx.ajustes.host, remotos.len(),
        tunel.map_or_else(|| "caído".to_owned(), |p| format!("pid {p}")),
        if responden { "verde" } else { "sin respuesta" },
    ))
}

/// V196: parte la salida de `script_situacion_lote` en un [`Previo`] por proyecto, en el mismo
/// orden; `None` si falta la marca de algún proyecto (el lote no se cree y se consulta uno a uno).
pub fn partir_lote(salida: &str, items: &[comandos::ItemSituacion]) -> Option<Vec<Previo>> {
    let mut bloques: Vec<Vec<&str>> = vec![Vec::new(); items.len()];
    let mut vistos = vec![false; items.len()];
    let mut actual: Option<usize> = None;
    for linea in salida.lines() {
        if let Some(resto) = linea.trim().strip_prefix(comandos::PREFIJO_MARCA).and_then(|r| r.strip_suffix("__")) {
            actual = resto.parse::<usize>().ok().filter(|i| *i < items.len());
            if let Some(i) = actual { vistos[i] = true; }
            continue;
        }
        if let Some(i) = actual { bloques[i].push(linea); }
    }
    if vistos.iter().any(|v| !v) { return None; }
    Some(items.iter().enumerate().map(|(i, it)| {
        let texto = bloques[i].join("\n");
        if it.puertos.is_empty() {
            Previo::Existe(Ok(texto.lines().any(|l| l.trim() == "si")))
        } else {
            let (cuerpo, sondas_txt) = texto.split_once(comandos::MARCA_SONDAS).unwrap_or((texto.as_str(), ""));
            let (vivas, consulta) = partir_situacion(cuerpo, it.puertos.len());
            Previo::Puertos { vivas, consulta, sondas: leer_sondas(sondas_txt) }
        }
    }).collect())
}

/// V196: líneas `<puerto>=<código>` que dejó el curl del lote; verde solo con `200`.
fn leer_sondas(texto: &str) -> Vec<(u16, bool)> {
    texto.lines().filter_map(|l| {
        let (p, codigo) = l.trim().split_once('=')?;
        Some((p.parse::<u16>().ok()?, codigo.trim() == "200"))
    }).collect()
}

/// V191: parte la salida de `orden_situacion` en (sesiones vivas, dueños de los puertos).
fn partir_situacion(salida: &str, puertos: usize) -> (usize, anyhow::Result<Vec<duenos::Dueno>>) {
    let Some((vivas_txt, duenos_txt)) = salida.split_once(comandos::MARCA_DUENOS) else {
        return (0, Err(anyhow::anyhow!("salida sin marca de dueños")));
    };
    let vivas = contar_sesiones(vivas_txt);
    let lista = duenos::analizar_duenos(duenos_txt);
    // Una línea que falte podría ser un puerto ajeno sin ver: se trata como fallo, no como libre.
    let consulta = if lista.len() == puertos {
        Ok(lista)
    } else {
        Err(anyhow::anyhow!("salida inesperada al leer dueños ({}/{} puertos)", lista.len(), puertos))
    };
    (vivas, consulta)
}

fn contar_sesiones(salida: &str) -> usize {
    salida.lines().map(str::trim).filter(|l| !l.is_empty()).count()
}

/// PID del túnel del portátil para este modo, si sigue siendo el nuestro y está vivo.
///
/// [por que se comprueba la forma] Un PID guardado puede haberse reutilizado por otro proceso. Solo
/// cuenta si la línea de órdenes sigue siendo exactamente la de estos reenvíos.
pub fn tunel_vivo(ctx: &Contexto, ficha: &Ficha, modo: Modo) -> Option<u32> {
    tunel_vivo_con(ctx, ficha, modo, &procesos::ssh_vivos())
}

/// SG-140: como tunel_vivo pero sobre un censo ya levantado (el status global lo comparte entre fichas).
pub fn tunel_vivo_con(ctx: &Contexto, ficha: &Ficha, modo: Modo, vivos: &[procesos::Proceso]) -> Option<u32> {
    let pares = ficha.pares_tunel(modo);
    if pares.is_empty() { return None; }
    let guardado = estado::leer(&ficha.id).and_then(|e| e.tunel_pid);
    let coincide = |pid: u32| vivos.iter().any(|p| p.pid == pid && procesos::es_tunel(p, &ctx.ajustes.host, &pares));
    if guardado.is_some_and(coincide) { return guardado; }
    // Sin registro (o con él viejo), vale cualquier ssh nuestro con la forma exacta: adoptarlo evita
    // abrir un segundo túnel que chocaría en el mismo puerto local.
    vivos.iter().find(|p| procesos::es_tunel(p, &ctx.ajustes.host, &pares)).map(|p| p.pid)
}

/// SG-178: ¿hay un túnel con la forma exacta del modo dev entre los ssh vivos?
pub fn tunel_dev_vivo(ficha: &Ficha, vivos: &[procesos::Proceso], host: &str) -> bool {
    let pares = ficha.pares_tunel(Modo::Dev);
    !pares.is_empty() && vivos.iter().any(|p| procesos::es_tunel(p, host, &pares))
}

/// SG-178: modo que manda en `status`: un túnel dev vivo se reconoce aunque la ficha declare build.
pub fn modo_activo(ficha: &Ficha, vivos: &[procesos::Proceso], host: &str) -> Modo {
    modo_para_tunel(ficha, ficha.modo_efectivo(None), vivos, host)
}

/// SG-178: `--solo-tunel`/`--reparar` no sustituyen un túnel dev vivo por el de build.
pub fn modo_para_tunel(ficha: &Ficha, pedido: Modo, vivos: &[procesos::Proceso], host: &str) -> Modo {
    if pedido == Modo::Build && tunel_dev_vivo(ficha, vivos, host) { Modo::Dev } else { pedido }
}

/// Cierra los túneles nuestros que ocupan puertos locales del proyecto con otra forma (otro modo).
///
/// [por que] `ExitOnForwardFailure` hace fallar el túnel nuevo si el puerto local está tomado, y el
/// viejo no lo reconoce el matcher exacto: se quedaría huérfano ocupando el puerto para siempre.
pub fn cerrar_tuneles_huerfanos(ctx: &Contexto, ficha: &Ficha, modo: Modo) -> usize {
    let esperados = ficha.pares_tunel(modo);
    let locales = ficha.locales_todos();
    let mut cerrados = 0;
    for p in procesos::ssh_vivos() {
        if procesos::es_tunel(&p, &ctx.ajustes.host, &esperados) { continue; }
        if procesos::ocupa_puertos(&p, &ctx.ajustes.host, &locales) && crate::tunel::matar(p.pid) {
            cerrados += 1;
        }
    }
    cerrados
}

/// ¿Los puertos los ocupa alguien que no es el proyecto?
pub fn ajenos(ctx: &Contexto, ficha: &Ficha, modo: Modo, rutas: &Rutas) -> anyhow::Result<String> {
    let remotos = ficha.puertos_remotos(modo);
    let d = duenos::duenos(&ctx.ajustes, &ficha.id, &remotos, &rutas.dir_remoto)?;
    let a = duenos::ajenos(&d);
    Ok(if a.is_empty() { String::new() } else { duenos::resumen_ajenos(&a) })
}

/// Puertos cuyo proceso vivo corre sin el entorno que pide la ficha (otra rama, otro `.env`).
///
/// [por que importa] Un `up` tras cambiar de rama dejaría el servidor con la `DATABASE_URL` vieja y
/// el health verde: responde, pero contra otra base.
pub fn puertos_con_otro_entorno(ctx: &Contexto, ficha: &Ficha, modo: Modo, esperado: &std::collections::BTreeMap<String, String>) -> Vec<u16> {
    if esperado.is_empty() { return Vec::new(); }
    let remotos = ficha.puertos_remotos(modo);
    let Some(pid_por_puerto) = pids_de_escucha(ctx, &remotos) else { return remotos };
    let mut salida = Vec::new();
    for (p, pid) in pid_por_puerto {
        let Some(pid) = pid else { salida.push(p); continue; };
        let Ok(env) = transporte::correr(&ctx.ajustes.host, &format!("tr '\\0' '\\n' < /proc/{pid}/environ"), &[], &ctx.ajustes) else {
            salida.push(p);
            continue;
        };
        // La última aparición manda: si el proceso tiene `K=` dos veces, vale la de atrás.
        let distintas = esperado.iter().any(|(k, v)| {
            let clave = format!("{k}=");
            let valor = format!("{k}={v}");
            env.stdout.lines().rev().find(|l| l.starts_with(&clave)) != Some(valor.as_str())
        });
        if distintas { salida.push(p); }
    }
    salida
}

/// PID que escucha en cada puerto según `ss -ltnpH`; `None` si no se pudo leer.
fn pids_de_escucha(ctx: &Contexto, puertos: &[u16]) -> Option<Vec<(u16, Option<u32>)>> {
    let s = transporte::correr(&ctx.ajustes.host, "ss -ltnpH", &[], &ctx.ajustes).ok()?;
    if s.codigo != 0 { return None; }
    Some(puertos.iter().map(|p| {
        let pid = s.stdout.lines()
            .find(|l| sondas::direccion_de_ss(l).is_some_and(|d| d.ends_with(&format!(":{p}"))))
            .and_then(|l| l.split("pid=").nth(1))
            .and_then(|r| r.split(',').next())
            .and_then(|n| n.parse().ok());
        (*p, pid)
    }).collect())
}

/// ¿Escuchan todos los puertos en loopback y ninguno fuera?
pub fn esperar_escucha(ctx: &Contexto, puertos: &[u16], limite: Duration) -> Result<(), String> {
    sondas::esperar_escucha(&ctx.ajustes, puertos, limite)
}

/// Dueños que siguen siendo ajenos, para fallar después de arrancar.
pub fn ajenos_tras_arrancar(ctx: &Contexto, ficha: &Ficha, modo: Modo, rutas: &Rutas) -> Result<Vec<u16>, String> {
    let remotos = ficha.puertos_remotos(modo);
    let d = duenos::duenos(&ctx.ajustes, &ficha.id, &remotos, &rutas.dir_remoto)
        .map_err(|e| format!("no se pudo comprobar el dueño de los puertos ({e})"))?;
    let a: Vec<u16> = d.iter().filter(|x| x.quien == Quien::Ajeno).map(|x| x.puerto).collect();
    Ok(a)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn ficha_wandori() -> Result<Ficha, String> {
        serde_json::from_str(r#"{
            "id": "WANDORI-OS",
            "modo": "build",
            "puertos": [3104, 3177],
            "puertosLocales": [13104, 15177],
            "puertosRemotos": [3104, 3177],
            "build": { "puertos": [3104], "puertosLocales": [13104] }
        }"#).map_err(|e| e.to_string())
    }

    fn ssh(pid: u32, orden: &str) -> procesos::Proceso {
        procesos::Proceso { pid, imagen: "ssh.exe".into(), orden: orden.into() }
    }

    #[test]
    fn v191_partir_situacion_cuenta_sesiones_y_valida_duenos() {
        let marca = super::comandos::MARCA_DUENOS;
        let salida = format!("sentinela-lowAn-3110\n\n{marca}\n3110 nuestro 42 node server.js\n3111 libre - -\n");
        let (vivas, consulta) = super::partir_situacion(&salida, 2);
        assert_eq!(vivas, 1);
        let lista = consulta.unwrap_or_default();
        assert_eq!(lista.len(), 2);
        assert_eq!((lista[0].puerto, lista[0].quien, lista[0].pid), (3110, super::duenos::Quien::Nuestro, Some(42)));
        assert_eq!((lista[1].puerto, lista[1].quien), (3111, super::duenos::Quien::Libre));
        // Faltan dueños o no hay marca: fallo explícito, nunca lista vacía silenciosa.
        let (vivas, consulta) = super::partir_situacion(&format!("s1\n{marca}\n3110 libre - -\n"), 2);
        assert_eq!(vivas, 1);
        assert!(consulta.is_err(), "un dueño de menos es fallo");
        let (vivas, consulta) = super::partir_situacion("s1\ns2\n", 1);
        assert_eq!(vivas, 0);
        assert!(consulta.is_err(), "sin marca es fallo");
    }

    #[test]
    fn v196_partir_lote_arma_un_previo_por_proyecto() {
        let items = vec![
            comandos::ItemSituacion { proyecto: "lowAn".into(), sesiones: vec!["s-lowAn-3110".into()], puertos: vec![3110], dir_remoto: "$HOME/taller/lowAn".into(), sondas: vec![(3110, "/salud".into(), None)] },
            comandos::ItemSituacion { proyecto: "solo".into(), sesiones: vec![], puertos: vec![], dir_remoto: "$HOME/taller/solo".into(), sondas: vec![] },
        ];
        let marca = comandos::MARCA_DUENOS;
        let sondas = comandos::MARCA_SONDAS;
        let salida = format!("{}\ns-lowAn-3110\n{marca}\n3110 nuestro 42 node server.js\n{sondas}\n3110=200\n{}\nsi\n", comandos::marca_lote(0), comandos::marca_lote(1));
        let previos = super::partir_lote(&salida, &items).unwrap_or_default();
        assert_eq!(previos.len(), 2);
        let ok_puertos = matches!(&previos[0], super::Previo::Puertos { vivas, consulta, sondas } if *vivas == 1 && consulta.is_ok() && sondas == &vec![(3110, true)]);
        assert!(ok_puertos, "lowAn debe traer sus sesiones, dueños y la sonda verde");
        let ok_existe = matches!(&previos[1], super::Previo::Existe(Ok(true)));
        assert!(ok_existe, "solo debe traer existe=si");
        assert!(super::partir_lote("sin marcas", &items).is_none(), "sin marcas no se cree el lote");
    }

    #[test]
    fn sg178_modo_activo_reconoce_tunel_dev() -> Result<(), String> {
        let ficha = ficha_wandori()?;
        let dev = ssh(7, "ssh -N -L 127.0.0.1:13104:127.0.0.1:3104 -L 127.0.0.1:15177:127.0.0.1:3177 dev66");
        assert_eq!(modo_activo(&ficha, &[dev], "dev66"), Modo::Dev);
        let build = ssh(8, "ssh -N -L 127.0.0.1:13104:127.0.0.1:3104 dev66");
        assert_eq!(modo_activo(&ficha, &[build], "dev66"), Modo::Build);
        assert_eq!(modo_activo(&ficha, &[], "dev66"), Modo::Build);
        Ok(())
    }

    #[test]
    fn sg178_modo_para_tunel_no_sustituye_dev_vivo() -> Result<(), String> {
        let ficha = ficha_wandori()?;
        let dev = ssh(7, "ssh -N -L 127.0.0.1:13104:127.0.0.1:3104 -L 127.0.0.1:15177:127.0.0.1:3177 dev66");
        assert_eq!(modo_para_tunel(&ficha, Modo::Build, &[dev], "dev66"), Modo::Dev);
        assert_eq!(modo_para_tunel(&ficha, Modo::Build, &[], "dev66"), Modo::Build);
        assert_eq!(modo_para_tunel(&ficha, Modo::Dev, &[], "dev66"), Modo::Dev);
        Ok(())
    }
}
