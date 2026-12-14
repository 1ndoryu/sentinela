/*! `publicar-host`: llevar un dev del taller a `<nombre>-dev.<zona>` por el túnel de Cloudflare.

[por que el orden es Access → ingress → DNS → registro] Una app de Access sin política deniega todo,
así que el host queda cerrado pero no abierto; el ingress antes del DNS evita que el nombre resuelva
hacia un túnel que no lo conoce; y la sección `[[registro.proyectos]]` de `config.toml` va al final: si se
escribe antes y un paso falla, el tablero anuncia un host que no existe.

[por que los planificadores son puros] Decidir «crear / ya / repuntar» es donde se rompió una vez: un
`PUT` a ciegas sobre el ingress del túnel reemplaza la lista entera y se lleva los hosts de otros
proyectos. Sin red, cada rama se prueba con sus tres casos.

[por que `--aplicar` no es el valor por defecto] Escribir en DNS es de la usuaria (§3); el comando
enseña el plan y solo cambia algo cuando se le dice explícitamente. */

/// Lo que hay que hacer con una regla de ingress, un CNAME o una app de Access.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Accion { Ya, Crear, Repuntar }

impl Accion {
    pub fn como_texto(self) -> &'static str {
        match self { Accion::Ya => "ya existe", Accion::Crear => "crear", Accion::Repuntar => "repuntar" }
    }
}

/// Regla de ingress tal como la devuelve Cloudflare.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Regla { pub hostname: Option<String>, pub service: String }

/// Plan del ingress: la lista completa, porque el `PUT` reemplaza la lista entera.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanIngress { pub accion: Accion, pub de: Option<String>, pub reglas: Vec<Regla> }

/// Servicio del catch-all: tiene que seguir siendo la última regla.
const CATCH_ALL: &str = "http_status:404";

/// ¿Qué hacer para que `host` lleve a `http://127.0.0.1:puerto` sin tocar los demás hosts?
///
/// [por que se niega con reglas ajenas sin hostname] El `PUT` reemplaza la lista entera: una regla
/// sin hostname y sin ser el catch-all (un `ssh://`, un `service` fijo) se perdería en silencio.
pub fn planificar_ingress(reglas: &[Regla], host: &str, puerto: u16, repuntar: bool) -> anyhow::Result<PlanIngress> {
    if reglas.iter().any(|r| r.hostname.is_none() && r.service != CATCH_ALL) {
        anyhow::bail!("el túnel tiene reglas sin hostname distintas del catch-all; no las reescribo");
    }
    let servicio = format!("http://127.0.0.1:{puerto}");
    let con_host: Vec<Regla> = reglas.iter().filter(|r| r.hostname.is_some()).cloned().collect();
    let Some(i) = con_host.iter().position(|r| r.hostname.as_deref() == Some(host)) else {
        let mut salida = con_host;
        let corte = salida.len();
        salida.insert(corte, Regla { hostname: Some(host.to_owned()), service: servicio });
        salida.push(Regla { hostname: None, service: CATCH_ALL.to_owned() });
        return Ok(PlanIngress { accion: Accion::Crear, de: None, reglas: salida });
    };
    let de = con_host[i].service.clone();
    if de == servicio { return Ok(PlanIngress { accion: Accion::Ya, de: None, reglas: reglas.to_vec() }); }
    if !repuntar {
        return Ok(PlanIngress { accion: Accion::Repuntar, de: Some(de), reglas: reglas.to_vec() });
    }
    let mut salida = con_host;
    salida[i].service = servicio;
    salida.push(Regla { hostname: None, service: CATCH_ALL.to_owned() });
    Ok(PlanIngress { accion: Accion::Repuntar, de: Some(de), reglas: salida })
}

/// Plan del CNAME: solo `CNAME` + proxied + mismo destino es `ya`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanDns { Crear, Ya, Conflicto }

/// Registro DNS ya existente: tipo, nombre, contenido y si está proxied.
pub struct RegistroDns<'a> { pub tipo: &'a str, pub nombre: &'a str, pub contenido: &'a str, pub proxied: bool }

/// ¿Hace falta crear el CNAME `host → destino` proxied?
///
/// [por que un A/AAAA es conflicto] Un host con A directo más un CNAME son dos respuestas para el
/// mismo nombre; se para y se avisa en vez de crear un segundo registro encima.
pub fn planificar_dns(registros: &[RegistroDns<'_>], host: &str, destino: &str) -> PlanDns {
    let Some(r) = registros.iter().find(|r| r.nombre == host) else { return PlanDns::Crear; };
    if r.tipo == "CNAME" && r.proxied && r.contenido == destino { PlanDns::Ya } else { PlanDns::Conflicto }
}

/// Plan de la app de Access: existe como `self_hosted` → `ya`; no existe → `crear`.
///
/// [por que otro tipo se rechaza] Una app `bypass` o `warp` sobre el mismo host daría acceso sin la
/// política que se cree tener; se para y se revisa a mano.
pub fn planificar_access(apps: &[(&str, &str)], host: &str) -> anyhow::Result<Accion> {
    let Some((tipo, _)) = apps.iter().find(|(_, dominio)| *dominio == host).copied() else {
        return Ok(Accion::Crear);
    };
    if tipo == "self_hosted" { Ok(Accion::Ya) } else {
        anyhow::bail!("{host} tiene una app de Access tipo {tipo}; revísala a mano")
    }
}

/// Comprueba el host del dev público: un nivel bajo la zona, con sufijo `-dev`.
pub fn validar_host(host: &str, zona: &str) -> anyhow::Result<String> {
    let host = host.trim();
    let Some(etiqueta) = host.strip_suffix(&format!(".{zona}")) else {
        anyhow::bail!("el host '{host}' no termina en '.{zona}'");
    };
    let Some(nombre) = etiqueta.strip_suffix("-dev") else {
        anyhow::bail!("el host '{host}' no tiene la forma '<nombre>-dev.{zona}'");
    };
    let valido = !nombre.is_empty() && nombre.len() <= 42
        && nombre.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && nombre.ends_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && nombre.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if !valido {
        anyhow::bail!("'{nombre}' no es un subdominio usable (a-z, 0-9 y guiones, sin empezar ni acabar en guion)");
    }
    Ok(host.to_owned())
}

/// Puerto publicable: por debajo de 1024 hace falta `root` en el taller, que no existe.
pub fn validar_puerto(puerto: u16) -> anyhow::Result<u16> {
    if puerto < 1024 { anyhow::bail!("el puerto {puerto} es privilegiado (<1024) y en el taller no hay root"); }
    Ok(puerto)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Fallback de las pruebas: un plan imposible si el `Result` sale `Err`.
    fn nada() -> PlanIngress { PlanIngress { accion: Accion::Ya, de: None, reglas: Vec::new() } }

    fn regla(host: Option<&str>, servicio: &str) -> Regla {
        Regla { hostname: host.map(str::to_owned), service: servicio.to_owned() }
    }

    #[test]
    fn el_ingress_nuevo_entra_antes_del_catch_all() {
        let reglas = vec![regla(Some("otro-dev.z.dev"), "http://127.0.0.1:3000"), regla(None, CATCH_ALL)];
        let p = planificar_ingress(&reglas, "nuevo-dev.z.dev", 3110, false).unwrap_or_else(|_| nada());
        assert_eq!(p.accion, Accion::Crear);
        assert_eq!(p.reglas.len(), 3);
        assert_eq!(p.reglas[0].hostname.as_deref(), Some("otro-dev.z.dev"));
        assert_eq!(p.reglas[1].hostname.as_deref(), Some("nuevo-dev.z.dev"));
        assert_eq!(p.reglas[1].service, "http://127.0.0.1:3110");
        assert_eq!(p.reglas[2].service, CATCH_ALL);
    }

    #[test]
    fn una_regla_sin_hostname_que_no_es_catch_all_se_rechaza() {
        assert!(planificar_ingress(&[regla(None, "ssh://127.0.0.1:22")], "a-dev.z.dev", 3110, false).is_err());
    }

    #[test]
    fn un_ingress_igual_no_se_toca() {
        let reglas = vec![regla(Some("a-dev.z.dev"), "http://127.0.0.1:3110"), regla(None, CATCH_ALL)];
        let p = planificar_ingress(&reglas, "a-dev.z.dev", 3110, false).unwrap_or_else(|_| nada());
        assert_eq!(p.accion, Accion::Ya);
        assert_eq!(p.reglas, reglas);
    }

    #[test]
    fn repuntar_sin_bandera_avisa_y_no_cambia_nada() {
        let reglas = vec![regla(Some("a-dev.z.dev"), "http://127.0.0.1:3000"), regla(None, CATCH_ALL)];
        let p = planificar_ingress(&reglas, "a-dev.z.dev", 3110, false).unwrap_or_else(|_| nada());
        assert_eq!(p.accion, Accion::Repuntar);
        assert_eq!(p.de.as_deref(), Some("http://127.0.0.1:3000"));
        assert_eq!(p.reglas, reglas);
    }

    #[test]
    fn repuntar_con_bandera_cambia_solo_esa_regla_y_conserva_el_catch_all() {
        let reglas = vec![regla(Some("a-dev.z.dev"), "http://127.0.0.1:3000"),
                          regla(Some("b-dev.z.dev"), "http://127.0.0.1:3001"), regla(None, CATCH_ALL)];
        let p = planificar_ingress(&reglas, "a-dev.z.dev", 3110, true).unwrap_or_else(|_| nada());
        assert_eq!(p.accion, Accion::Repuntar);
        assert_eq!(p.reglas.len(), 3);
        assert_eq!(p.reglas[0].service, "http://127.0.0.1:3110");
        assert_eq!(p.reglas[1], reglas[1]);
        assert_eq!(p.reglas[2], reglas[2]);
    }

    #[test]
    fn el_host_debe_ser_un_nivel_bajo_la_zona() {
        assert!(validar_host("mn-dev.wandori.us", "wandori.us").is_ok());
        assert!(validar_host("MN-dev.wandori.us", "wandori.us").is_err());
        assert!(validar_host("a.b-dev.wandori.us", "wandori.us").is_err());
        assert!(validar_host("mn.wandori.us", "wandori.us").is_err());
        assert!(validar_host("-dev.wandori.us", "wandori.us").is_err());
        assert_eq!(validar_host(" mn-dev.wandori.us ", "wandori.us").unwrap_or_default(), "mn-dev.wandori.us");
    }

    #[test]
    fn el_puerto_privilegiado_se_rechaza() {
        assert!(validar_puerto(80).is_err());
        assert_eq!(validar_puerto(3110).unwrap_or_default(), 3110);
    }

    #[test]
    fn el_dns_distingue_crear_ya_y_conflicto() {
        let reg = |tipo: &'static str, contenido: &'static str, proxied: bool| {
            RegistroDns { tipo, nombre: "a-dev.z.dev", contenido, proxied }
        };
        assert_eq!(planificar_dns(&[], "a-dev.z.dev", "t.cfargotunnel.com"), PlanDns::Crear);
        assert_eq!(planificar_dns(&[reg("CNAME", "t.cfargotunnel.com", true)], "a-dev.z.dev", "t.cfargotunnel.com"), PlanDns::Ya);
        assert_eq!(planificar_dns(&[reg("CNAME", "t.cfargotunnel.com", true)], "a-dev.z.dev", "otro.cfargotunnel.com"), PlanDns::Conflicto);
        assert_eq!(planificar_dns(&[reg("CNAME", "t.cfargotunnel.com", false)], "a-dev.z.dev", "t.cfargotunnel.com"), PlanDns::Conflicto);
        assert_eq!(planificar_dns(&[reg("A", "203.0.113.10", true)], "a-dev.z.dev", "t.cfargotunnel.com"), PlanDns::Conflicto); // privacidad:ignorar — IP de ejemplo
    }

    #[test]
    fn un_access_de_otro_tipo_se_rechaza() {
        assert_eq!(planificar_access(&[], "a-dev.z.dev").ok(), Some(Accion::Crear));
        assert_eq!(planificar_access(&[("self_hosted", "a-dev.z.dev")], "a-dev.z.dev").ok(), Some(Accion::Ya));
        assert!(planificar_access(&[("bypass", "a-dev.z.dev")], "a-dev.z.dev").is_err());
    }
}
