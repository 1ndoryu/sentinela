/*! `sentinela puertos`: mapa de puertos del área y quién ocupa cada uno en las dos máquinas.

[por que existe] Un puerto repetido en el registro no falla al declararlo: falla en el `up`, cuando
el segundo proyecto no puede escuchar y la sonda responde con la página del primero. Otro caso
real: un túnel de una versión anterior queda vivo ocupando el puerto local y el `up` nuevo choca
contra él. Nada de eso se ve mirando una ficha suelta; aquí se ven juntos y sin tocar los servicios.

[por que solo lectura] Es un diagnóstico: enseña el mapa y las colisiones, y no cierra ni abre nada
(eso lo hacen `up`/`stop`). Solo se informa del puerto `5174` y nunca se lee su proceso: es de
`opencode-propio`, un servidor vivo de la usuaria que no es del taller (§6).

[por que el modo efectivo] `build` sustituye puertos y locales por los de su bloque; comparar los
puertos de `dev` de un proyecto con los de `build` de otro daría colisiones que nunca coinciden en
la realidad. Se juzga por lo que cada ficha sirve de verdad con su modo por defecto.

[por que una sola consulta remota] `ssh` tarda ~2,7 s por viaje: los puertos del taller caben en una
`ss -ltnpH` y se cruzan aquí. El portátil usa un solo `netstat` y se cruza igual. */

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Serialize;

use crate::ciclo::estado_arranque::modo_activo;
use crate::contexto::Contexto;
use crate::ficha::{Ficha, Modo, Registro};
use crate::{procesos, sondas, transporte};

/// Puerto del servidor de `opencode-propio`: de la usuaria, fuera del taller (§6).
pub const PUERTO_AJENO: u16 = 5174;

/// Puertos del propio tablero, que tampoco se reenvían al portátil.
const PROPIOS: [u16; 2] = [5175, 8787];

/// Una ocupación real de un puerto.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Ocupante {
    /// `laptop` o el host del taller.
    pub maquina: String,
    pub puerto: u16,
    pub direccion: String,
    pub pid: Option<u32>,
    /// Imagen o inicio de la línea de órdenes; vacío si no se pudo leer.
    pub orden: String,
}

/// Una colisión: dos fichas que reclaman el mismo puerto en la misma máquina.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Colision {
    pub puerto: u16,
    /// `laptop` o el host del taller.
    pub donde: String,
    pub ids: Vec<String>,
}

/// Un `PORT=` de un `.env` que no coincide con lo declarado en la ficha.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DerivaEnv {
    pub id: String,
    pub archivo: String,
    pub puerto: u16,
    pub motivo: String,
}

/// Lo que se enseña por consola y lo que lleva `--json`.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Informe {
    pub colisiones: Vec<Colision>,
    pub deriva_env: Vec<DerivaEnv>,
    /// Lo que escucha en el taller en un puerto declarado por el área (o por otro, si se pidió).
    pub ocupantes: Vec<Ocupante>,
    /// Túneles del taller vivos en el portátil, uno por puerto local.
    pub tuneles: Vec<Ocupante>,
    /// Puertos declarados cuyo dueño no es del área: lo que el `up` va a encontrar ocupado.
    pub ajenos: Vec<Ocupante>,
    /// Puertos declarados que nadie escucha; `(ids, puerto)`.
    pub libres: Vec<(String, u16)>,
    /// Lo que impidió leer algo; siempre nombra la máquina o el archivo.
    pub errores: Vec<String>,
}

impl Informe {
    /// ¿Hay algo que impida un `up`? Un puerto libre no: puede ser un proyecto parado.
    pub fn exige_accion(&self) -> bool {
        !self.colisiones.is_empty() || !self.deriva_env.is_empty() || !self.ajenos.is_empty() || !self.errores.is_empty()
    }
}

/// Fichas que participan en el mapa: todas menos las ignoradas (`sentinela ignore`).
fn activas<'a>(registro: &'a Registro, ignorados: &BTreeSet<String>) -> Vec<&'a Ficha> {
    registro.proyectos.iter().filter(|f| !f.sin_escanear && !ignorados.contains(&f.id)).collect()
}

/// Reclamos del registro por puerto y máquina, en el modo activo de cada ficha.
///
/// SG-186: un túnel dev vivo manda aunque la ficha declare `build` (igual que `status` con
/// `modo_activo`); si no, `puertos` marcaba como ajeno el túnel dev de `WANDORI-OS`.
fn reclamos(
    registro: &Registro,
    host: &str,
    ignorados: &BTreeSet<String>,
    vivos: &[procesos::Proceso],
) -> BTreeMap<(String, u16), BTreeSet<String>> {
    let mut mapa: BTreeMap<(String, u16), BTreeSet<String>> = BTreeMap::new();
    for ficha in activas(registro, ignorados) {
        let modo = modo_activo(ficha, vivos, host);
        for p in ficha.puertos_remotos(modo) {
            mapa.entry((host.to_owned(), p)).or_default().insert(ficha.id.clone());
        }
        if ficha.usa_tunel() {
            for p in ficha.puertos_locales(modo) {
                mapa.entry(("laptop".to_owned(), p)).or_default().insert(ficha.id.clone());
            }
        }
    }
    mapa
}

/// Colisiones: el mismo puerto reclamado por dos fichas en la misma máquina.
pub fn colisiones(reclamos: &BTreeMap<(String, u16), BTreeSet<String>>) -> Vec<Colision> {
    reclamos.iter()
        .filter(|(_, ids)| ids.len() > 1)
        .map(|((donde, puerto), ids)| Colision { puerto: *puerto, donde: donde.clone(), ids: ids.iter().cloned().collect() })
        .collect()
}

/// ¿Puerto que no se reenvía al portátil ni se cede a un proyecto?
pub fn es_protegido(puerto: u16) -> bool {
    puerto == PUERTO_AJENO || PROPIOS.contains(&puerto)
}

/// Puertos protegidos que una ficha reclama: se avisa, no se reserva nada.
pub fn protegidos_de(ficha: &Ficha, modo: Modo) -> Vec<u16> {
    let mut todos: BTreeSet<u16> = ficha.puertos_remotos(modo).into_iter().collect();
    todos.extend(ficha.puertos_locales(modo));
    todos.extend(ficha.tuneles_extra.iter().flat_map(|[a, b]| [*a, *b]));
    todos.extend(ficha.tunel_portatil.iter().flat_map(|[a, b]| [*a, *b]));
    todos.into_iter().filter(|p| es_protegido(*p)).collect()
}

/// Escuchas de una `ss -ltnpH`: puerto → línea.
fn lineas_por_puerto(salida: &str) -> BTreeMap<u16, String> {
    let mut mapa = BTreeMap::new();
    for linea in salida.lines() {
        let Some(d) = sondas::direccion_de_ss(linea) else { continue; };
        let Some(p) = d.rsplit_once(':').and_then(|(_, p)| p.parse::<u16>().ok()) else { continue; };
        mapa.entry(p).or_insert_with(|| linea.to_owned());
    }
    mapa
}

/// Ocupante de una línea de `ss -ltnpH`. El nombre del programa va entre comillas tras `users:(("`, y
/// puede faltar sin privilegios: entonces no se inventa.
pub fn ocupante_de_ss(host: &str, linea: &str) -> Option<Ocupante> {
    let direccion = sondas::direccion_de_ss(linea)?;
    let puerto: u16 = direccion.rsplit_once(':')?.1.parse().ok()?;
    let pid = linea.split("pid=").nth(1).and_then(|r| r.split(',').next()).and_then(|n| n.trim().parse().ok());
    let orden = linea.split("\"").nth(1).unwrap_or("").to_owned();
    Some(Ocupante { maquina: host.to_owned(), puerto, direccion, pid, orden })
}

/// Escuchas del portátil según `netstat`, una sola llamada.
///
/// [por que en Windows sin `-p TCP`] Con el filtro quedan fuera las filas IPv6 y Vite escucha en
/// `[::1]`: un dev vivo saldría como puerto libre y el informe diría que no hay nada.
pub fn ocupantes_laptop(netstat: &str) -> Vec<Ocupante> {
    let mut salida = Vec::new();
    for linea in netstat.lines() {
        let campos: Vec<&str> = linea.split_whitespace().collect();
        // Windows: Proto, Local, Remota, Estado, PID. Linux (`netstat -ltn`): Proto, Recv-Q, Send-Q, Local, Peer.
        let (local, estado, pid) = if campos.len() >= 5 && campos[0].eq_ignore_ascii_case("TCP") {
            (campos[1], campos[3].to_ascii_uppercase(), campos[4].parse().ok())
        } else if campos.len() >= 4 && campos[0].eq_ignore_ascii_case("tcp") {
            (campos[3], "LISTEN".to_owned(), None)
        } else {
            continue;
        };
        if !estado.starts_with("LISTEN") { continue; }
        // La dirección IPv6 viene con o sin corchetes según la versión; el puerto es lo de detrás del último `:`.
        let Some(puerto) = local.rsplit_once(':').and_then(|(_, p)| p.trim_end_matches(']').parse::<u16>().ok()) else { continue; };
        salida.push(Ocupante { maquina: "laptop".to_owned(), puerto, direccion: local.to_owned(), pid, orden: String::new() });
    }
    salida
}

/// Deriva entre `PORT=` de `.env`/`.env.example` y lo declarado en la ficha.
///
/// [por que solo aviso] El backend lee `PORT` del entorno; si el `.env` pone otro, el `up` arranca
/// en un puerto que la ficha no conoce y choca contra lo que ahí hubiera.
fn deriva_de_ficha(ficha: &Ficha, raiz: &Path, declarados: &BTreeSet<u16>, reclamo: &BTreeMap<u16, Vec<String>>) -> Vec<DerivaEnv> {
    let mut salida = Vec::new();
    // `env.PORT` de la ficha se exporta antes del botón y pisa lo que diga el `.env` (dotenvy no
    // sobrescribe): si ya manda un puerto declarado, la línea del `.env` no cambia el arranque.
    if let Some(p) = ficha.env.get("PORT").and_then(|v| v.trim().parse::<u16>().ok()) {
        if declarados.contains(&p) { return salida; }
    }
    for archivo in [".env", ".env.example"] {
        let Ok(texto) = std::fs::read_to_string(crate::ruta::dentro(raiz, archivo)) else { continue; };
        for linea in texto.lines() {
            let Some(resto) = linea.trim_start().strip_prefix("PORT") else { continue; };
            let Some(valor) = resto.trim_start().strip_prefix('=') else { continue; };
            let Ok(puerto) = valor.split('#').next().unwrap_or("").trim().parse::<u16>() else { continue; };
            if declarados.contains(&puerto) { continue; }
            let otros: Vec<&str> = reclamo.get(&puerto).map(|v| v.iter().filter(|x| **x != ficha.id).map(String::as_str).collect()).unwrap_or_default();
            let motivo = if otros.is_empty() {
                format!("PORT={puerto} no está en puertos/auxiliares de {}", ficha.id)
            } else {
                format!("PORT={puerto} lo declara {}", otros.join(", "))
            };
            salida.push(DerivaEnv { id: ficha.id.clone(), archivo: format!("{}/{archivo}", ficha.ruta.trim_end_matches('/')), puerto, motivo });
        }
    }
    salida
}

/// Un túnel del taller vivo: `ssh` hacia el host con al menos un `-L`.
fn es_tunel_del_taller(
    ficha: &Ficha,
    p: &procesos::Proceso,
    vivos: &[procesos::Proceso],
    host: &str,
) -> bool {
    let pares = ficha.pares_tunel(modo_activo(ficha, vivos, host));
    !pares.is_empty() && procesos::es_tunel(p, host, &pares)
}

/// Levanta el mapa completo. Ninguna máquina caída impide ver la otra: se anota y se sigue.
pub fn revisar(ctx: &Contexto) -> Informe {
    let mut informe = Informe::default();
    let ignorados = crate::gestion::proyectos::ids_ignorados();
    let vivos = procesos::ssh_vivos();
    let mapa = reclamos(&ctx.registro, &ctx.ajustes.host, &ignorados, &vivos);
    informe.colisiones = colisiones(&mapa);
    for ficha in activas(&ctx.registro, &ignorados) {
        let modo = modo_activo(ficha, &vivos, &ctx.ajustes.host);
        for p in protegidos_de(ficha, modo) {
            informe.errores.push(format!("{}: declara el puerto protegido {p}; no se reenvía ni se le cede", ficha.id));
        }
    }

    // Deriva de `.env`: el árbol editable vive en el portátil, donde está el `.env`.
    let mut reclamo: BTreeMap<u16, Vec<String>> = BTreeMap::new();
    for ficha in activas(&ctx.registro, &ignorados) {
        let modo = modo_activo(ficha, &vivos, &ctx.ajustes.host);
        let mut declarados: BTreeSet<u16> = ficha.puertos_remotos(modo).into_iter().collect();
        declarados.extend(ficha.puertos_locales(modo));
        for p in &declarados { reclamo.entry(*p).or_default().push(ficha.id.clone()); }
        if ficha.ruta.trim().is_empty() { continue; }
        informe.deriva_env.extend(deriva_de_ficha(ficha, &ctx.raiz(ficha), &declarados, &reclamo));
    }

    // El taller: los puertos remotos que reclama el área, en una sola consulta.
    let remotos: Vec<u16> = mapa.keys().filter(|(d, _)| d != "laptop").map(|(_, p)| *p).collect();
    match transporte::correr(&ctx.ajustes.host, "ss -ltnpH", &[], &ctx.ajustes) {
        Ok(s) if s.codigo == 0 => {
            let (ocupantes, errores, libres) = cruzar_remotos(&ctx.ajustes.host, &remotos, &s.stdout, &mapa);
            informe.ocupantes.extend(ocupantes);
            informe.errores.extend(errores);
            informe.libres.extend(libres);
        }
        Ok(s) => informe.errores.push(format!("`ss` falló en {}: {}", ctx.ajustes.host, s.stderr.trim())),
        Err(e) => informe.errores.push(format!("sin ssh a {}: {e}", ctx.ajustes.host)),
    }

    // El portátil: sus escuchas se cruzan con los puertos locales declarados y con los túneles vivos.
    let locales: Vec<u16> = mapa.keys().filter(|(d, _)| d == "laptop").map(|(_, p)| *p).collect();
    // Qué proceso es túnel de qué ficha, por PID: un `ssh` con exactamente los reenvíos de su modo.
    let mut tunel_por_pid: BTreeMap<u32, String> = BTreeMap::new();
    for ficha in activas(&ctx.registro, &ignorados) {
        for p in &vivos {
            if es_tunel_del_taller(ficha, p, &vivos, &ctx.ajustes.host) {
                tunel_por_pid.insert(p.pid, ficha.id.clone());
            }
        }
    }
    let escuchas = ocupantes_laptop(&procesos::netstat());
    for p in &locales {
        let Some(mut o) = escuchas.iter().find(|o| o.puerto == *p).cloned() else {
            informe.libres.push((ids_de(&mapa, "laptop", *p), *p));
            continue;
        };
        // Un `ssh` con los reenvíos de una ficha es su túnel; cualquier otro proceso es ajeno y choca con
        // el túnel que `up` va a abrir en ese puerto local.
        match o.pid.and_then(|pid| tunel_por_pid.get(&pid)) {
            Some(id) => { o.orden = format!("túnel de {id}"); informe.tuneles.push(o); }
            None => {
                o.orden = format!("no es túnel del área; el puerto lo reclama {}", ids_de(&mapa, "laptop", *p));
                informe.ajenos.push(o);
            }
        }
    }
    informe.libres.sort_by_key(|(_, p)| *p);
    informe
}

/// Cruza la `ss -ltnpH` del taller con los puertos reclamados: ocupantes, avisos y libres.
///
/// Devuelve las tres listas para que quien llama no anide el `match` dentro del `for`.
fn cruzar_remotos(
    host: &str, remotos: &[u16], ss: &str,
    mapa: &BTreeMap<(String, u16), BTreeSet<String>>,
) -> (Vec<Ocupante>, Vec<String>, Vec<(String, u16)>) {
    let por_puerto = lineas_por_puerto(ss);
    let mut ocupantes = Vec::new();
    let mut errores = Vec::new();
    let mut libres = Vec::new();
    for p in remotos {
        let Some(o) = por_puerto.get(p).and_then(|l| ocupante_de_ss(host, l)) else {
            libres.push((ids_de(mapa, host, *p), *p));
            continue;
        };
        // Un backend en `0.0.0.0` queda expuesto sin firewall: el `up` lo dice igual.
        if sondas::es_publica(&o.direccion) {
            errores.push(format!("puerto {p} escucha fuera de loopback en {host}"));
        }
        ocupantes.push(o);
    }
    (ocupantes, errores, libres)
}

/// Los ids que reclaman un puerto en una máquina, para el texto.
fn ids_de(mapa: &BTreeMap<(String, u16), BTreeSet<String>>, donde: &str, puerto: u16) -> String {
    mapa.get(&(donde.to_owned(), puerto))
        .map(|ids| ids.iter().cloned().collect::<Vec<_>>().join(","))
        .unwrap_or_default()
}

/// Texto compacto: una línea por hallazgo, ordenadas por tipo, y un resumen final.
pub fn como_texto(informe: &Informe) -> String {
    let mut lineas = Vec::new();
    for c in &informe.colisiones {
        lineas.push(format!("colision  {} {:<8} {}", c.donde, c.puerto, c.ids.join(" + ")));
    }
    for d in &informe.deriva_env {
        lineas.push(format!("deriva    {:<18} {:<8} {}", d.archivo, d.puerto, d.motivo));
    }
    for o in &informe.ocupantes {
        lineas.push(format!("escucha   {} {:<8} pid {} {}", o.maquina, o.puerto, o.pid.map_or_else(|| "?".to_owned(), |p| p.to_string()), o.orden));
    }
    for o in &informe.tuneles {
        lineas.push(format!("tunel     laptop {:<8} pid {} {}", o.puerto, o.pid.map_or_else(|| "?".to_owned(), |p| p.to_string()), o.orden));
    }
    for o in &informe.ajenos {
        lineas.push(format!("ajeno     laptop {:<8} pid {} {}", o.puerto, o.pid.map_or_else(|| "?".to_owned(), |p| p.to_string()), o.orden));
    }
    for (ids, p) in &informe.libres {
        lineas.push(format!("libre     {ids} {p}"));
    }
    for e in &informe.errores {
        lineas.push(format!("error     {e}"));
    }
    if lineas.is_empty() { lineas.push("puertos: el área no declara puertos".to_owned()); }
    lineas.push(format!(
        "{} colisiones, {} derivas, {} ocupados, {} túneles, {} libres, {} ajenos{}",
        informe.colisiones.len(), informe.deriva_env.len(), informe.ocupantes.len(), informe.tuneles.len(),
        informe.libres.len(), informe.ajenos.len(),
        if informe.errores.is_empty() { String::new() } else { format!(", {} errores", informe.errores.len()) },
    ));
    lineas.join("\n")
}

/// `sentinela puertos [--json]`: el mapa y el código (2 si exige actuar).
pub fn ejecutar(ctx: &Contexto, json: bool) -> (i32, String) {
    let informe = revisar(ctx);
    let codigo = if informe.exige_accion() { 2 } else { 0 };
    let texto = if json {
        serde_json::to_string_pretty(&informe).unwrap_or_else(|_| "{}".to_owned())
    } else {
        como_texto(&informe)
    };
    (codigo, texto)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn mapa(entradas: &[(&str, u16, &str)]) -> BTreeMap<(String, u16), BTreeSet<String>> {
        let mut m: BTreeMap<(String, u16), BTreeSet<String>> = BTreeMap::new();
        for (donde, puerto, id) in entradas { m.entry(((*donde).to_owned(), *puerto)).or_default().insert((*id).to_owned()); }
        m
    }

    #[test]
    fn dos_fichas_en_el_mismo_puerto_son_colision() {
        let m = mapa(&[("dev66", 3110, "mn"), ("dev66", 3110, "web"), ("laptop", 3000, "mn")]);
        let c = colisiones(&m);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0], Colision { puerto: 3110, donde: "dev66".to_owned(), ids: vec!["mn".to_owned(), "web".to_owned()] });
    }

    #[test]
    fn el_mismo_puerto_en_dos_maquinas_no_es_colision() {
        // 3110 en el taller y 3110 en el portátil son procesos distintos.
        let m = mapa(&[("dev66", 3110, "mn"), ("laptop", 3110, "web")]);
        assert!(colisiones(&m).is_empty());
    }

    #[test]
    fn los_protegidos_no_se_ceden() {
        assert!(es_protegido(PUERTO_AJENO));
        assert!(es_protegido(5175));
        assert!(!es_protegido(3110));
    }

    #[test]
    fn la_linea_de_ss_se_lee_con_y_sin_pid() {
        let con = "LISTEN 0 4096 127.0.0.1:3110 0.0.0.0:* users:((\"glory-backend\",pid=4242,fd=3))";
        let o = ocupante_de_ss("dev66", con).unwrap_or_default();
        assert_eq!((o.puerto, o.pid, o.orden.as_str()), (3110, Some(4242), "glory-backend"));
        let sin = "LISTEN 0 4096 0.0.0.0:3105 0.0.0.0:*";
        let o = ocupante_de_ss("dev66", sin).unwrap_or_default();
        assert_eq!((o.puerto, o.pid, o.orden.as_str()), (3105, None, ""));
        assert!(sondas::es_publica(&o.direccion));
    }

    #[test]
    fn el_netstat_de_windows_cuenta_las_filas_ipv6() {
        let texto = "  TCP    127.0.0.1:3110         127.0.0.1:0            LISTENING       4242\n\
                     \x20 TCP    [::1]:5182             [::]:0                 LISTENING       99\n\
                     \x20 TCP    127.0.0.1:50000        127.0.0.1:3110         ESTABLISHED     77\n";
        let o = ocupantes_laptop(texto);
        let puertos: Vec<u16> = o.iter().map(|x| x.puerto).collect();
        assert!(puertos.contains(&3110) && puertos.contains(&5182));
        assert!(!puertos.contains(&50000), "una conexión no es una escucha");
    }

    #[test]
    fn una_deriva_se_ve_aunque_el_puerto_sea_de_otro() {
        let dir = std::env::temp_dir().join(format!("sentinela-deriva-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let f = dir.join(".env");
        let _ = std::fs::write(&f, "PORT=3200 # viejo\nOTRA=1\nPORTX=5\n");
        let mut reclamo: BTreeMap<u16, Vec<String>> = BTreeMap::new();
        reclamo.insert(3200, vec!["otro".to_owned()]);
        let Some(ficha) = serde_json::from_str::<Ficha>(r#"{"id":"app","ruta":"app"}"#).ok() else { return; };
        let avisos = deriva_de_ficha(&ficha, &dir, &BTreeSet::from([3110]), &reclamo);
        assert_eq!(avisos.len(), 1);
        assert_eq!(avisos[0].puerto, 3200);
        // `PORTX=5` no es `PORT`: un prefijo no basta.
        assert!(avisos[0].motivo.contains("otro"));
        // Con `env.PORT` que pisa al `.env`, la línea vieja del archivo no deriva.
        let Some(con_env) = serde_json::from_str::<Ficha>(r#"{"id":"app","ruta":"app","env":{"PORT":"3110"}}"#).ok() else { return; };
        assert!(deriva_de_ficha(&con_env, &dir, &BTreeSet::from([3110]), &reclamo).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn ficha_wandori_build() -> Ficha {
        serde_json::from_str(r#"{"id":"WANDORI-OS","modo":"build","puertos":[3104,3177],"puertosLocales":[13104,15177],"puertosRemotos":[3104,3177],"build":{"puertos":[3104],"puertosLocales":[13104]}}"#)
            .expect("ficha WANDORI-OS")
    }

    fn tunel_wandori_dev() -> procesos::Proceso {
        procesos::Proceso {
            pid: 24580,
            imagen: "ssh.exe".into(),
            orden: "ssh -N -L 127.0.0.1:13104:127.0.0.1:3104 -L 127.0.0.1:15177:127.0.0.1:3177 dev66".into(),
        }
    }

    #[test]
    fn sg186_puertos_reconoce_tunel_dev_aunque_la_ficha_declare_build() {
        let ficha = ficha_wandori_build();
        let p = tunel_wandori_dev();
        let vivos = vec![p.clone()];
        assert_eq!(modo_activo(&ficha, &vivos, "dev66"), Modo::Dev);
        assert!(es_tunel_del_taller(&ficha, &p, &vivos, "dev66"));
        assert!(!es_tunel_del_taller(&ficha, &p, &[], "dev66"));
    }

    #[test]
    fn sg186_reclamos_usa_el_modo_activo() {
        let registro = Registro { proyectos: vec![ficha_wandori_build()] };
        let p = tunel_wandori_dev();
        let con_dev = reclamos(&registro, "dev66", &BTreeSet::new(), &[p]);
        assert!(con_dev.get(&("laptop".to_owned(), 15177)).is_some_and(|ids| ids.contains("WANDORI-OS")));
        assert!(con_dev.get(&("dev66".to_owned(), 3177)).is_some_and(|ids| ids.contains("WANDORI-OS")));
        let sin_dev = reclamos(&registro, "dev66", &BTreeSet::new(), &[]);
        assert!(!sin_dev.contains_key(&("laptop".to_owned(), 15177)));
        assert!(sin_dev.get(&("laptop".to_owned(), 13104)).is_some_and(|ids| ids.contains("WANDORI-OS")));
        assert!(sin_dev.get(&("dev66".to_owned(), 3104)).is_some_and(|ids| ids.contains("WANDORI-OS")));
    }
}
