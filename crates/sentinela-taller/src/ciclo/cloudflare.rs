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

/// Zona, cuenta y túnel que declara `taller.json` en `devPublico`.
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
        let _ = entrada.write_all(config.as_bytes());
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
    lineas.push(format!("  4. registro.json   : {registro}"));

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
                lineas.push(format!("✓ registro.json: {host} → puerto {puerto} en {id}"));
            }
        }
    }
    Ok(Informe::ok(lineas.join("\n")))
}

/// Plan para `registro.json`: qué acción y el texto nuevo, sin escribir.
fn plan_registro(ctx: &Contexto, id: &str, host: &str, puerto: u16) -> anyhow::Result<(Accion, String)> {
    let ruta = crate::taller::ruta_taller(&ctx.area);
    let texto = std::fs::read_to_string(&ruta)
        .map_err(|e| anyhow::anyhow!("no se pudo leer {}: {e}", ruta.display()))?;
    let nuevo = fijar_host_publico(&texto, id, host, puerto)?;
    let accion = if nuevo == texto { Accion::Ya } else if texto.contains(&format!("\"{host}\"")) { Accion::Repuntar } else { Accion::Crear };
    Ok((accion, nuevo))
}

/// Escribe el registro con tmp+rename, como el tablero.
fn escribir_registro(ctx: &Contexto, texto: &str) -> anyhow::Result<()> {
    let ruta = crate::taller::ruta_taller(&ctx.area);
    let tmp = ruta.with_extension("json.tmp");
    std::fs::write(&tmp, texto)?;
    std::fs::rename(&tmp, &ruta)?;
    Ok(())
}

/// Mete `host`/`puerto` en el proyecto `id` conservando el formato del archivo.
///
/// [por que reescribe el bloque y no el JSON entero] El registro se lee a mano y se diffea; volver
/// a serializarlo entero cambiaría todas las sangrías y el diff dejaría de ser legible.
pub fn fijar_host_publico(texto: &str, id: &str, host: &str, puerto: u16) -> anyhow::Result<String> {
    let marca = format!("\"id\": \"{id}\"");
    let inicio = texto.find(&marca).ok_or_else(|| anyhow::anyhow!("proyecto \"{id}\" no está en registro.json"))?;
    let fin = texto[inicio + 1..].find("\"id\": \"").map_or(texto.len(), |i| inicio + 1 + i);
    let bloque = &texto[inicio..fin];
    let nuevo_bloque = fijar_puerto(bloque, host, puerto)?;
    let nuevo = format!("{}{}{}", &texto[..inicio], nuevo_bloque, &texto[fin..]);
    serde_json::from_str::<Value>(&nuevo).map_err(|e| anyhow::anyhow!("el registro quedaría inválido: {e}"))?;
    Ok(nuevo)
}

/// `hostsPublicos` y `puertosPublicos` se leen en paralelo: un host ya declarado conserva su índice.
fn fijar_puerto(bloque: &str, host: &str, puerto: u16) -> anyhow::Result<String> {
    let hosts_txt = entre_corchetes(bloque, "hostsPublicos")
        .ok_or_else(|| anyhow::anyhow!("falta \"hostsPublicos\" en el proyecto del registro; añádelo a mano"))?;
    let puertos_txt = entre_corchetes(bloque, "puertosPublicos")
        .ok_or_else(|| anyhow::anyhow!("falta \"puertosPublicos\" en el proyecto del registro; añádelo a mano"))?;
    let items = |t: &str| t.split(',').map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).collect::<Vec<_>>();
    let hosts = items(hosts_txt);
    let indice = hosts.iter().position(|h| h == &format!("\"{host}\""));
    let nuevos_hosts = match indice {
        Some(_) => hosts_txt.to_owned(),
        None => { let mut v = hosts; v.push(format!("\"{host}\"")); v.join(", ") }
    };
    let mut puertos = items(puertos_txt);
    match indice {
        Some(i) if i < puertos.len() => puertos[i] = puerto.to_string(),
        _ => puertos.push(puerto.to_string()),
    }
    let texto = bloque
        .replacen(&format!("\"hostsPublicos\": [{hosts_txt}]"), &format!("\"hostsPublicos\": [{nuevos_hosts}]"), 1)
        .replacen(&format!("\"puertosPublicos\": [{puertos_txt}]"), &format!("\"puertosPublicos\": [{}]", puertos.join(", ")), 1);
    Ok(texto)
}

/// Contenido de `"clave": [ ... ]` dentro del bloque, tal cual está escrito.
fn entre_corchetes<'a>(bloque: &'a str, clave: &str) -> Option<&'a str> {
    let marca = format!("\"{clave}\": [");
    let inicio = bloque.find(&marca)? + marca.len();
    let fin = bloque[inicio..].find(']')? + inicio;
    Some(&bloque[inicio..fin])
}

/// Zona, cuenta y túnel del bloque `devPublico` de `taller.json`.
pub fn dev_publico(ctx: &Contexto) -> anyhow::Result<DevPublico> {
    let ruta = crate::taller::ruta_taller(&ctx.area);
    let texto = std::fs::read_to_string(&ruta).map_err(|e| anyhow::anyhow!("no se pudo leer {}: {e}", ruta.display()))?;
    let valor: Value = serde_json::from_str(&texto)?;
    let d = valor.get("devPublico").ok_or_else(|| anyhow::anyhow!("taller.json: falta el bloque 'devPublico'"))?;
    let campo = |k: &str| d.get(k).and_then(Value::as_str).map(str::to_owned)
        .ok_or_else(|| anyhow::anyhow!("taller.json: devPublico.{k} vacío"));
    Ok(DevPublico { zona: campo("zona")?, cuenta: campo("cuenta")?, tunel: campo("tunel")? })
}

/// Ficha por id, con el mensaje de la CLI si no existe (para el puerto por defecto).
pub fn puerto_de(ficha: &Ficha) -> Option<u16> {
    ficha.puertos_remotos(ficha.modo_efectivo(None)).first().copied()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn registro() -> String {
        r#"{
  "proyectos": [
    {
      "id": "mn",
      "hostsPublicos": ["mn-dev.z.dev"],
      "puertosPublicos": [3110],
      "otros": 1
    },
    {
      "id": "otro"
    }
  ]
}
"#.to_string()
    }

    #[test]
    fn un_host_nuevo_se_anade_y_el_viejo_conserva_su_indice() {
        let base = registro();
        let nuevo = fijar_host_publico(&base, "mn", "dos-dev.z.dev", 3199).unwrap_or_default();
        assert!(nuevo.contains("\"hostsPublicos\": [\"mn-dev.z.dev\", \"dos-dev.z.dev\"]"), "{nuevo}");
        assert!(nuevo.contains("\"puertosPublicos\": [3110, 3199]"), "{nuevo}");
        let repunto = fijar_host_publico(&nuevo, "mn", "mn-dev.z.dev", 3111).unwrap_or_default();
        assert!(repunto.contains("\"puertosPublicos\": [3111, 3199]"), "{repunto}");
        assert!(repunto.contains("\"otros\": 1"), "{repunto}");
        assert!(serde_json::from_str::<Value>(&repunto).is_ok());
    }

    #[test]
    fn un_proyecto_sin_listas_no_se_inventa() {
        assert!(fijar_host_publico(&registro(), "otro", "x-dev.z.dev", 3110).is_err());
    }

    #[test]
    fn un_id_que_no_existe_falla_antes_de_tocar_nada() {
        assert!(fijar_host_publico(&registro(), "fantasma", "x-dev.z.dev", 3110).is_err());
    }

    #[test]
    fn dos_proyectos_uno_al_lado_del_otro_no_se_pisan() {
        let base = registro().replace("\"id\": \"otro\"", "\"id\": \"otro\", \"hostsPublicos\": [\"o-dev.z.dev\"], \"puertosPublicos\": [3000]");
        let nuevo = fijar_host_publico(&base, "mn", "mn-dev.z.dev", 3110).unwrap_or_default();
        assert!(nuevo.contains("\"o-dev.z.dev\""), "{nuevo}");
        assert_eq!(nuevo.matches("3110").count(), 1, "{nuevo}");
    }
}
