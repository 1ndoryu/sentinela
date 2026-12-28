/*! Cliente de la API de Cloudflare con `curl`, y la aplicación del plan de `publicar-host`.

[por que `curl` y no un cliente HTTP] El binario no debe arrastrar un árbol TLS para cuatro
peticiones JSON; `curl` está en Windows 11 y en el taller, y el token va por `--config -` en su entrada
estándar para que no aparezca en la lista de procesos.

[por que aquí y no en un script aparte] §2: nada llama a Cloudflare por su cuenta. El orden
Access → ingress → DNS → registro es el mismo que ya usa el tablero, y vive en un solo sitio para
que un cambio de orden no se aplique en una mitad y no en la otra. */

use std::io::Write as _;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde_json::Value;

use crate::contexto::Contexto;
use crate::ficha::Ficha;

use super::publicar::{self, Accion, PlanDns, RegistroDns, Regla};
use super::Informe;

/// Base de la API; fija para que ninguna config pueda apuntar a otro sitio.
const API: &str = "https://api.cloudflare.com/client/v4";

/// Zona, cuenta y túnel que declara `[dev_publico]` en `config.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DevPublico { pub zona: String, pub cuenta: String, pub tunel: String }

/// Opciones de `publicar-host`.
#[derive(Debug, Clone, Default)]
pub struct Opciones {
    pub host: String,
    pub puerto: Option<u16>,
    pub proyecto: Option<String>,
    pub copiar_acceso: Option<String>,
    pub repuntar: bool,
    pub aplicar: bool,
}

/// Lee el token del entorno o de `~/.cloudflare/dev-publico.token`.
///
/// [por que fuera del repo] Es una credencial de la usuaria: no viaja por Mutagen ni se commitea.
pub fn token() -> anyhow::Result<String> {
    if let Some(t) = std::env::var_os("CLOUDFLARE_API_TOKEN") {
        let t = t.to_string_lossy().trim().to_owned();
        if !t.is_empty() { return Ok(t); }
    }
    let casa = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from).ok_or_else(|| anyhow::anyhow!("sin HOME ni USERPROFILE: no sé dónde buscar el token"))?;
    let ruta = casa.join(".cloudflare").join("dev-publico.token");
    let texto = std::fs::read_to_string(&ruta).map_err(|_| anyhow::anyhow!(
        "falta el token: define CLOUDFLARE_API_TOKEN o crea {}", ruta.display()))?;
    let token = texto.trim().to_owned();
    if token.is_empty() { anyhow::bail!("{} está vacío", ruta.display()); }
    Ok(token)
}

/// Una petición a la API. Falla con los mensajes que devuelve Cloudflare, no con «HTTP 400».
pub fn pedir(token: &str, metodo: &str, ruta: &str, cuerpo: Option<&str>) -> anyhow::Result<Value> {
    // `--config -` es la única forma de que el token no acabe en `ps`/la tabla de procesos.
    let mut config = format!(
        "url = \"{API}{ruta}\"\nheader = \"Authorization: Bearer {token}\"\nheader = \"Content-Type: application/json\"\n",
    );
    config.push_str(&format!("request = \"{metodo}\"\n"));
    if let Some(c) = cuerpo { config.push_str(&format!("data = \"{}\"\n", c.replace('\\', "\\\\").replace('"', "\\\""))); }
    let mut hijo = Command::new("curl")
        .args(["-sS", "--max-time", "20", "--config", "-"])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped())
        .spawn().map_err(|e| anyhow::anyhow!("no se pudo lanzar curl: {e}"))?;
    if let Some(mut entrada) = hijo.stdin.take() {
        let _ = entrada.write_all(config.as_bytes()); // si curl cierra stdin antes de leer, el error lo da su salida y el código de salida
    }
    let salida = hijo.wait_with_output().map_err(|e| anyhow::anyhow!("curl terminó mal: {e}"))?;
    if !salida.status.success() {
        anyhow::bail!("Cloudflare {metodo} {ruta}: curl falló ({})", String::from_utf8_lossy(&salida.stderr).trim());
    }
    let valor: Value = serde_json::from_slice(&salida.stdout)
        .map_err(|e| anyhow::anyhow!("Cloudflare {metodo} {ruta}: respuesta no JSON ({e})"))?;
    let ok = valor.get("success").and_then(Value::as_bool).unwrap_or(false);
    if !ok {
        let motivo = valor.get("errors").and_then(Value::as_array).map(|errores| {
            errores.iter().filter_map(|e| e.get("message").and_then(Value::as_str))
                .collect::<Vec<_>>().join("; ")
        }).unwrap_or_default();
        anyhow::bail!("Cloudflare {metodo} {ruta}: {}", if motivo.is_empty() { "sin detalle".to_owned() } else { motivo });
    }
    Ok(valor.get("result").cloned().unwrap_or(Value::Null))
}

/// Crea la app de Access copiando la política `allow` de otra app.
///
/// Sin política la app deniega todo: si el segundo paso falla, el host queda cerrado, no abierto.
fn crear_app_acceso(
    token: &str, cuenta: &str, host: &str, referencia: &str, apps: &Value,
) -> anyhow::Result<()> {
    let app_ref = apps.as_array()
        .and_then(|a| a.iter().find(|x| x.get("domain").and_then(Value::as_str) == Some(referencia)))
        .and_then(|x| x.get("id")).and_then(Value::as_str)
        .ok_or_else(|| anyhow::anyhow!("no encuentro la app de referencia {referencia}"))?;
    let politicas = pedir(token, "GET", &format!("/accounts/{cuenta}/access/apps/{app_ref}/policies"), None)?;
    let permitida = politicas.as_array()
        .and_then(|a| a.iter().find(|p| p.get("decision").and_then(Value::as_str) == Some("allow")))
        .and_then(|p| p.get("include")).cloned()
        .ok_or_else(|| anyhow::anyhow!("{referencia} no tiene política allow que copiar"))?;
    let cuerpo = serde_json::json!({ "name": host, "domain": host, "type": "self_hosted", "session_duration": "24h" });
    let app = pedir(token, "POST", &format!("/accounts/{cuenta}/access/apps"), Some(&cuerpo.to_string()))?;
    let app_id = app.get("id").and_then(Value::as_str)
        .ok_or_else(|| anyhow::anyhow!("Cloudflare no devolvió la app creada"))?;
    let pol = serde_json::json!({ "name": "Acceso del propietario", "decision": "allow", "precedence": 1, "include": permitida });
    pedir(token, "POST", &format!("/accounts/{cuenta}/access/apps/{app_id}/policies"), Some(&pol.to_string()))?;
    Ok(())
}

/// `sentinela publicar-host`: enseña el plan y, con `--aplicar`, lo escribe en ese orden.
pub fn ejecutar(ctx: &Contexto, op: &Opciones) -> Informe {
    match intentar(ctx, op) {
        Ok(r) => r,
        Err(e) => Informe::mal(format!("publicar-host: {e}")),
    }
}

/// Puerto a publicar: el pedido o el primero que la ficha sirve en modo build (dev público).
fn puerto_a_publicar(ctx: &Contexto, op: &Opciones) -> anyhow::Result<u16> {
    let Some(pedido) = op.puerto else {
        let id = op.proyecto.as_deref().ok_or_else(|| anyhow::anyhow!(
            "sin --puerto hace falta --proyecto para saber qué puerto publicar"))?;
        let ficha = ctx.ficha(id)?;
        let p = ficha.puertos_remotos(ficha.modo_efectivo(None)).first().copied()
            .ok_or_else(|| anyhow::anyhow!("la ficha de {} no declara puerto remoto", ficha.id))?;
        return publicar::validar_puerto(p);
    };
    publicar::validar_puerto(pedido)
}

fn intentar(ctx: &Contexto, op: &Opciones) -> anyhow::Result<Informe> {
    let dev = dev_publico(ctx)?;
    let host = publicar::validar_host(&op.host, &dev.zona)?;
    let puerto = puerto_a_publicar(ctx, op)?;
    let token = token()?;
    let tuneles = pedir(&token, "GET", &format!("/accounts/{}/cfd_tunnel?name={}&is_deleted=false", dev.cuenta, dev.tunel), None)?;
    let tunel_id = tuneles.as_array().and_then(|a| a.first()).and_then(|t| t.get("id")).and_then(Value::as_str)
        .ok_or_else(|| anyhow::anyhow!("no existe el túnel {}", dev.tunel))?
        .to_owned();
    let zonas = pedir(&token, "GET", &format!("/zones?name={}", dev.zona), None)?;
    let zona_id = zonas.as_array().and_then(|a| a.first()).and_then(|z| z.get("id")).and_then(Value::as_str)
        .ok_or_else(|| anyhow::anyhow!("no existe la zona {}", dev.zona))?
        .to_owned();
    let apps = pedir(&token, "GET", &format!("/accounts/{}/access/apps?per_page=100", dev.cuenta), None)?;
    let config = pedir(&token, "GET", &format!("/accounts/{}/cfd_tunnel/{tunel_id}/configurations", dev.cuenta), None)?;
    let dns = pedir(&token, "GET", &format!("/zones/{zona_id}/dns_records?name={host}"), None)?;

    let reglas: Vec<Regla> = config.get("config").and_then(|c| c.get("ingress")).and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|r| Some(Regla {
            hostname: r.get("hostname").and_then(Value::as_str).map(str::to_owned),
            service: r.get("service").and_then(Value::as_str)?.to_owned(),
        })).collect())
        .unwrap_or_default();
    let ing = publicar::planificar_ingress(&reglas, &host, puerto, op.repuntar)?;
    let pares_acceso: Vec<(&str, &str)> = apps.as_array().map(|a| a.iter().filter_map(|x| Some((
        x.get("type").and_then(Value::as_str)?,
        x.get("domain").and_then(Value::as_str)?,
    ))).collect()).unwrap_or_default();
    let acc = publicar::planificar_access(&pares_acceso, &host)?;
    let destino = format!("{tunel_id}.cfargotunnel.com");
    let registros: Vec<RegistroDns<'_>> = dns.as_array().map(|a| a.iter().filter_map(|r| Some(RegistroDns {
        tipo: r.get("type").and_then(Value::as_str)?,
        nombre: r.get("name").and_then(Value::as_str)?,
        contenido: r.get("content").and_then(Value::as_str)?,
        proxied: r.get("proxied").and_then(Value::as_bool).unwrap_or(false),
    })).collect()).unwrap_or_default();
    let plan_dns = publicar::planificar_dns(&registros, &host, &destino);

    let mut lineas = vec![
        format!("Host {host} → http://127.0.0.1:{puerto} (túnel {})", dev.tunel),
        format!("  1. Access app      : {}{}", acc.como_texto(),
            if acc == Accion::Crear { format!(" (política copiada de {})", op.copiar_acceso.as_deref().unwrap_or("sin --copiar-acceso")) } else { String::new() }),
        format!("  2. Ingress         : {}{}", ing.accion.como_texto(),
            ing.de.as_ref().map_or_else(String::new, |d| format!(" ({d} → http://127.0.0.1:{puerto})"))),
        format!("  3. DNS CNAME       : {} → {destino} (proxied)", match plan_dns {
            PlanDns::Crear => "crear", PlanDns::Ya => "ya existe", PlanDns::Conflicto => "conflicto",
        }),
    ];
    let registro = match op.proyecto.as_deref() {
        None => "omitido (sin --proyecto)".to_owned(),
        Some(id) => format!("{} en {id}", plan_registro(ctx, id, &host, puerto)?.0.como_texto()),
    };
    lineas.push(format!("  4. config.toml     : {registro}"));

    let pendiente = acc != Accion::Ya || ing.accion != Accion::Ya || plan_dns == PlanDns::Crear
        || op.proyecto.as_deref().is_some_and(|id| plan_registro(ctx, id, &host, puerto).is_ok_and(|(a, _)| a != Accion::Ya));
    if plan_dns == PlanDns::Conflicto {
        lineas.push("El DNS de ese nombre no es el CNAME del túnel: no lo sobrescribo.".to_owned());
    }
    if !pendiente {
        lineas.push("Nada que cambiar: el host ya está publicado.".to_owned());
        return Ok(Informe::ok(lineas.join("\n")));
    }
    if !op.aplicar {
        lineas.push("Simulación: no se ha cambiado nada. Para aplicar: --aplicar (escribe DNS).".to_owned());
        return Ok(Informe::ok(lineas.join("\n")));
    }

    // Orden: Access (con su política) antes de que el nombre resuelva, ingress, DNS y registro.
    if acc == Accion::Crear {
        let referencia = op.copiar_acceso.as_deref().ok_or_else(|| anyhow::anyhow!(
            "--copiar-acceso <host> es obligatorio para crear la app: de ahí se copia la política allow"))?;
        crear_app_acceso(&token, &dev.cuenta, &host, referencia, &apps)?;
        lineas.push(format!("✓ Access app {host} creada con política allow"));
    }
    if ing.accion != Accion::Ya {
        let reglas_json: Vec<Value> = ing.reglas.iter().map(|r| match &r.hostname {
            Some(h) => serde_json::json!({ "hostname": h, "service": r.service }),
            None => serde_json::json!({ "service": r.service }),
        }).collect();
        let cuerpo = serde_json::json!({ "config": { "ingress": reglas_json } });
        pedir(&token, "PUT", &format!("/accounts/{}/cfd_tunnel/{tunel_id}/configurations", dev.cuenta), Some(&cuerpo.to_string()))?;
        lineas.push(format!("✓ Ingress: {host} → http://127.0.0.1:{puerto}"));
    }
    if plan_dns == PlanDns::Crear {
        let cuerpo = serde_json::json!({ "type": "CNAME", "name": host, "content": destino, "proxied": true, "ttl": 1 });
        pedir(&token, "POST", &format!("/zones/{zona_id}/dns_records"), Some(&cuerpo.to_string()))?;
        lineas.push(format!("✓ DNS: CNAME {host} creado"));
    }
    if let Some(id) = op.proyecto.as_deref() {
        if let Ok((accion_reg, nuevo)) = plan_registro(ctx, id, &host, puerto) {
            if accion_reg != Accion::Ya {
                escribir_registro(ctx, &nuevo)?;
                lineas.push(format!("✓ config.toml: {host} → puerto {puerto} en {id}"));
            }
        }
    }
    Ok(Informe::ok(lineas.join("\n")))
}

/// Plan para `[[registro.proyectos]]` de `config.toml`: qué acción y el texto nuevo, sin escribir.
fn plan_registro(_ctx: &Contexto, id: &str, host: &str, puerto: u16) -> anyhow::Result<(Accion, String)> {
    let ruta = crate::config::ruta_config();
    let texto = std::fs::read_to_string(&ruta)
        .map_err(|e| anyhow::anyhow!("no se pudo leer {}: {e}", ruta.display()))?;
    let nuevo = fijar_host_publico(&texto, id, host, puerto)?;
    let accion = if nuevo == texto { Accion::Ya } else if texto.contains(&format!("\"{host}\"")) { Accion::Repuntar } else { Accion::Crear };
    Ok((accion, nuevo))
}

/// Escribe la config con tmp+rename.
fn escribir_registro(_ctx: &Contexto, texto: &str) -> anyhow::Result<()> {
    let ruta = crate::config::ruta_config();
    let tmp = ruta.with_extension("toml.tmp");
    std::fs::write(&tmp, texto)?;
    std::fs::rename(&tmp, &ruta)?;
    Ok(())
}

/// Mete `host`/`puerto` en el proyecto `id` de `[[registro.proyectos]]` conservando comentarios
/// y el formato del resto del archivo (`toml_edit`).
///
/// [por que toml_edit y no reescribir todo] La config se lee y se diffea a mano; reserializarla
/// entera cambiaría comentarios y sangrías. `hostsPublicos` y `puertosPublicos` van por índice: un
/// host ya declarado conserva su posición.
pub fn fijar_host_publico(texto: &str, id: &str, host: &str, puerto: u16) -> anyhow::Result<String> {
    let mut doc: toml_edit::DocumentMut = texto.parse()
        .map_err(|e| anyhow::anyhow!("la config no es TOML válido: {e}"))?;
    let proyectos = doc.get_mut("registro").and_then(|r| r.get_mut("proyectos"))
        .and_then(toml_edit::Item::as_array_of_tables_mut)
        .ok_or_else(|| anyhow::anyhow!("la config no tiene [[registro.proyectos]]"))?;
    let tabla = proyectos.iter_mut()
        .find(|t| t.get("id").and_then(toml_edit::Item::as_str) == Some(id))
        .ok_or_else(|| anyhow::anyhow!("proyecto \"{id}\" no está en [[registro.proyectos]] de config.toml"))?;
    let hosts = tabla.get("hostsPublicos").and_then(toml_edit::Item::as_array)
        .ok_or_else(|| anyhow::anyhow!("falta hostsPublicos en el proyecto {id} de config.toml; añádelo a mano"))?;
    let puertos = tabla.get("puertosPublicos").and_then(toml_edit::Item::as_array)
        .ok_or_else(|| anyhow::anyhow!("falta puertosPublicos en el proyecto {id} de config.toml; añádelo a mano"))?;
    let indice = hosts.iter().position(|h| h.as_str() == Some(host));
    let mut nuevos_hosts: Vec<String> = hosts.iter().filter_map(|h| h.as_str().map(str::to_owned)).collect();
    let mut nuevos_puertos: Vec<i64> = puertos.iter().filter_map(|p| p.as_integer()).collect();
    match indice {
        Some(i) => {
            if i < nuevos_puertos.len() { nuevos_puertos[i] = i64::from(puerto); } else { nuevos_puertos.push(i64::from(puerto)); }
        }
        None => {
            if !nuevos_hosts.contains(&host.to_owned()) {
                nuevos_hosts.push(host.to_owned());
                nuevos_puertos.push(i64::from(puerto));
            }
        }
    }
    let tabla = proyectos.iter_mut()
        .find(|t| t.get("id").and_then(toml_edit::Item::as_str) == Some(id))
        .ok_or_else(|| anyhow::anyhow!("proyecto \"{id}\" no está en config.toml"))?;
    tabla["hostsPublicos"] = toml_edit::value(nuevos_hosts.iter().map(String::as_str).collect::<toml_edit::Array>());
    tabla["puertosPublicos"] = toml_edit::value(nuevos_puertos.iter().copied().collect::<toml_edit::Array>());
    let nuevo = doc.to_string();
    // Se valida lo que se va a escribir: un error aquí no debe dejar la config rota.
    toml::from_str::<toml::Value>(&nuevo)
        .map_err(|e| anyhow::anyhow!("la config quedaría inválida: {e}"))?;
    Ok(nuevo)
}

/// Zona, cuenta y túnel de la tabla `[dev_publico]` de `config.toml`.
pub fn dev_publico(_ctx: &Contexto) -> anyhow::Result<DevPublico> {
    dev_publico_de(&crate::config::ruta_config())
}

/// Igual que [`dev_publico`], desde una ruta explícita.
pub fn dev_publico_de(ruta: &std::path::Path) -> anyhow::Result<DevPublico> {
    let texto = std::fs::read_to_string(ruta).map_err(|e| anyhow::anyhow!("no se pudo leer {}: {e}", ruta.display()))?;
    let valor: toml::Value = toml::from_str(&texto)
        .map_err(|e| anyhow::anyhow!("la config no es TOML válido: {e}"))?;
    let d = valor.get("dev_publico").ok_or_else(|| anyhow::anyhow!("config.toml: falta la tabla [dev_publico]"))?;
    let campo = |k: &str| d.get(k).and_then(toml::Value::as_str).map(str::to_owned)
        .ok_or_else(|| anyhow::anyhow!("config.toml: dev_publico.{k} vacío"));
    Ok(DevPublico { zona: campo("zona")?, cuenta: campo("cuenta")?, tunel: campo("tunel")? })
}

/// Ficha por id, con el mensaje de la CLI si no existe (para el puerto por defecto).
pub fn puerto_de(ficha: &Ficha) -> Option<u16> {
    ficha.puertos_remotos(ficha.modo_efectivo(None)).first().copied()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn config() -> String {
        r#"# config
[dev_publico]
zona = "z.dev"
cuenta = "c1"
tunel = "t"

[[registro.externosPropios]]
exe = "x.exe"

[[registro.proyectos]]
id = "mn"
hostsPublicos = ["mn-dev.z.dev"]
puertosPublicos = [3110]
otros = 1

[[registro.proyectos]]
id = "otro"

[[registro.proyectos]]
id = "tercero"
hostsPublicos = ["o-dev.z.dev"]
puertosPublicos = [3000]
"#.to_string()
    }

    fn valor(texto: &str) -> Vec<(Vec<String>, Vec<i64>)> {
        let Ok(v) = toml::from_str::<toml::Value>(texto) else { return Vec::new() };
        let Some(lista) = v.get("registro").and_then(|r| r.get("proyectos")).and_then(toml::Value::as_array) else { return Vec::new() };
        lista.iter().map(|p| {
            let hosts = p.get("hostsPublicos").and_then(toml::Value::as_array)
                .map(|a| a.iter().filter_map(|h| h.as_str().map(str::to_owned)).collect()).unwrap_or_default();
            let puertos = p.get("puertosPublicos").and_then(toml::Value::as_array)
                .map(|a| a.iter().filter_map(toml::Value::as_integer).collect()).unwrap_or_default();
            (hosts, puertos)
        }).collect()
    }

    #[test]
    fn un_host_nuevo_se_anade_y_el_viejo_conserva_su_indice() {
        let nuevo = fijar_host_publico(&config(), "mn", "dos-dev.z.dev", 3199).unwrap_or_default();
        assert!(nuevo.contains("# config"), "conserva comentarios: {nuevo}");
        let v = valor(&nuevo);
        assert_eq!(v[0], (vec!["mn-dev.z.dev".to_owned(), "dos-dev.z.dev".to_owned()], vec![3110, 3199]), "{nuevo}");
        let repunto = fijar_host_publico(&nuevo, "mn", "mn-dev.z.dev", 3111).unwrap_or_default();
        assert_eq!(valor(&repunto)[0], (vec!["mn-dev.z.dev".to_owned(), "dos-dev.z.dev".to_owned()], vec![3111, 3199]), "{repunto}");
        assert!(repunto.contains("otros = 1"), "{repunto}");
    }

    #[test]
    fn un_proyecto_sin_listas_no_se_inventa() {
        assert!(fijar_host_publico(&config(), "otro", "x-dev.z.dev", 3110).is_err());
    }

    #[test]
    fn un_id_que_no_existe_falla_antes_de_tocar_nada() {
        assert!(fijar_host_publico(&config(), "fantasma", "x-dev.z.dev", 3110).is_err());
    }

    #[test]
    fn dos_proyectos_uno_al_lado_del_otro_no_se_pisan() {
        let nuevo = fijar_host_publico(&config(), "mn", "mn-dev.z.dev", 3110).unwrap_or_default();
        assert_eq!(nuevo, config(), "si ya está, el texto no cambia");
        let v = valor(&nuevo);
        assert_eq!(v[2], (vec!["o-dev.z.dev".to_owned()], vec![3000]));
    }

    #[test]
    fn dev_publico_sale_de_la_tabla() {
        let caja = std::env::temp_dir().join(format!("sentinela-devpub-{}", std::process::id()));
        std::fs::create_dir_all(&caja).ok();
        let ruta = caja.join("config.toml");
        std::fs::write(&ruta, config()).ok();
        let d = dev_publico_de(&ruta).unwrap_or(DevPublico { zona: String::new(), cuenta: String::new(), tunel: String::new() });
        assert_eq!((d.zona.as_str(), d.cuenta.as_str(), d.tunel.as_str()), ("z.dev", "c1", "t"));
        let _ = std::fs::remove_dir_all(&caja);
    }
}
