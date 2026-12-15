/*! Lo que hay que dejar listo en el taller antes de arrancar un solo proceso.

[por que este orden y no otro] Decidido el 2026-10-14 y conservado aquí: `.env` y base primero (el
proceso lee su entorno al nacer), luego dependencias y precompilado, luego el front, y solo al final
los binarios publicados. Si el front se construyera antes del binario, un fallo del build dejaría
una sesión arrancando un `dist` viejo; si los binarios se publicaran antes de compilar, se copiaría
el ejecutable de la vez anterior con fecha nueva.

[por que cada paso falla cerrado] Un `up` que sigue tras un `npm ci` roto arranca un servidor que no
compila, y el error aparece como un 500 tres capas más abajo. Cada paso dice qué falló y corta. */

use std::collections::BTreeMap;
use std::path::Path;

use crate::comandos;
use crate::contexto::Contexto;
use crate::entorno::{self, EnvRemotoListo};
use crate::ficha::{Argv, EnvRemoto, Ficha, Modo};
use crate::rutas::Rutas;
use crate::transporte;

/// Carpeta del front que Vite usa por defecto y dónde deja el build.
const FRONT: &str = "frontend";
const DIST_FRONT: &str = "frontend/dist";

/// Lo que el arranque necesita del paso de preparación.
pub struct Preparado {
    pub env: BTreeMap<String, String>,
    pub nombre_bd: Option<String>,
    pub botones: Vec<Argv>,
}

/// Preparal taller. `modo` decide si se construye el front y a dónde va el `.env` del front.
pub fn preparar(ctx: &Contexto, ficha: &Ficha, rutas: &Rutas, rama: &str, modo: Modo) -> anyhow::Result<Preparado> {
    let raiz = ctx.raiz(ficha);
    let toml = entorno::cargo_toml(&raiz);
    let bd = (!ctx.taller.bd.usuario.is_empty()).then_some((ctx.taller.bd.usuario.as_str(), ctx.taller.bd.socket.as_str()));
    let (env, nombre_bd) = entorno::entorno(toml.as_deref(), rama, None, &ficha.env, bd)?;
    let url_bd = nombre_bd.as_deref().map(|n| entorno::url_base(&ctx.taller.bd.usuario, &ctx.taller.bd.socket, n));

    let contenido_env = leer_env(ficha, &raiz, url_bd.as_deref())?;
    if let Some(nombre) = &nombre_bd {
        crear_base(ctx, nombre)?;
    }
    if let Some(contenido) = &contenido_env {
        let ruta = format!("{}/.env", rutas.dir_remoto);
        transporte::escribir_archivo(&ctx.ajustes, &ruta, contenido)?;
        escribir_env_front(ctx, ficha, rutas, &raiz, contenido, modo)?;
    }
    for sub in &ficha.dependencias {
        let orden = comandos::orden_npm_ci(&rutas.dir_remoto, &rutas.dir_logs, sub, &ficha.id);
        correr_largo(ctx, &orden, &format!("npm ci ({sub})"))?;
    }
    for argv in &ficha.precompilar {
        let orden = comandos::orden_precompilar(&rutas.dir_remoto, &rutas.dir_logs, &rutas.target, &ficha.id, argv, &env, &ctx.ajustes.lock);
        correr_largo(ctx, &orden, "precompilar")?;
    }
    let botones = publicar_botones(ctx, ficha, rutas, &raiz, modo)?;
    if modo == Modo::Build {
        construir_front(ctx, ficha, rutas, &raiz)?;
    }
    Ok(Preparado { env, nombre_bd, botones })
}

/// Contenido del `.env` remoto, o `None` si la ficha no pide copiar nada.
///
/// [por que se valida antes de escribir] Si falta una clave pedida, escribir el archivo parcial
/// arrancaría el proceso con el entorno incompleto y el fallo saldría lejos de su causa.
fn leer_env(ficha: &Ficha, raiz: &Path, url_bd: Option<&str>) -> anyhow::Result<Option<String>> {
    let Some(pedido) = &ficha.env_remoto else { return Ok(None); };
    let ruta = raiz.join(".env");
    let texto = std::fs::read_to_string(&ruta)
        .map_err(|e| anyhow::anyhow!("envRemoto pide copiar {} y no se pudo leer: {e}", ruta.display()))?;
    let EnvRemotoListo { contenido, faltan } = entorno::filtrar_env(&texto, pedido, url_bd);
    if !faltan.is_empty() {
        anyhow::bail!("envRemoto: faltan en {}: {}", ruta.display(), faltan.join(", "));
    }
    if matches!(pedido, EnvRemoto::Todo(t) if t != "todo") {
        anyhow::bail!("envRemoto desconocido en la ficha de {}: solo \"todo\" o una lista", ficha.id);
    }
    Ok(Some(contenido))
}

/// `frontend/.env.local` con las `VITE_*`.
///
/// [por que en build solo con `autologinDev`] Ese archivo lleva credenciales de dev y `vite build`
/// las hornearía en el bundle. La excepción es el dev público del taller, que las necesita para la
/// auto-entrada; la ficha la declara.
fn escribir_env_front(ctx: &Contexto, ficha: &Ficha, rutas: &Rutas, raiz: &Path, contenido: &str, modo: Modo) -> anyhow::Result<()> {
    let autologin = ficha.build.as_ref().is_some_and(|b| b.autologin_dev);
    if modo == Modo::Build && !autologin { return Ok(()); }
    if !raiz.join(FRONT).is_dir() { return Ok(()); }
    let Some(front) = entorno::filtrar_env_front(contenido, autologin) else { return Ok(()); };
    transporte::escribir_archivo(&ctx.ajustes, &format!("{}/{FRONT}/.env.local", rutas.dir_remoto), &front)
}

/// Crea la base de la rama y, si está vacía, le clona el esquema de la de trabajo.
fn crear_base(ctx: &Contexto, nombre: &str) -> anyhow::Result<()> {
    let crear = crate::base::orden_crear(&ctx.taller.bd, nombre);
    super::remoto(&ctx.ajustes, &format!("bash -lc {}", crate::cita::cita(&crear)))
        .map_err(|e| anyhow::anyhow!("base {nombre} no disponible en {}: {e}", ctx.ajustes.host))?;
    Ok(())
}

/// Resuelve el binario de cada `cargo run`, lo publica y reescribe el botón.
///
/// [por que se publica fuera del target] Un servidor que corre desde `/var/tmp/glory-target` impide
/// que `cm-sweep` pode ese target: el ejecutable se protege a sí mismo para siempre.
fn publicar_botones(ctx: &Contexto, ficha: &Ficha, rutas: &Rutas, raiz: &Path, modo: Modo) -> anyhow::Result<Vec<Argv>> {
    // [por que el modo llega de fuera] `up --dev` en una ficha con bloque `build` debe arrancar el botón
    // de dev; leer el modo de la ficha aquí ignoraba el `--dev` y levantaba el de build.
    let botones = ficha.botones(modo);
    let leer = |ruta: &Path| std::fs::read_to_string(ruta).ok();
    let mut resueltos: Vec<Option<(String, Argv)>> = Vec::with_capacity(botones.len());
    for boton in &botones {
        if !crate::binario::es_cargo_run(boton) {
            resueltos.push(None);
            continue;
        }
        let Some((bin, _)) = crate::binario::nombre_binario(boton, raiz, &leer)? else {
            resueltos.push(None);
            continue;
        };
        resueltos.push(Some((bin, boton.clone())));
    }
    let mut bins: Vec<String> = resueltos.iter().flatten().map(|(b, _)| b.clone()).collect();
    bins.sort();
    bins.dedup();
    if !bins.is_empty() {
        let debug = format!("{}/debug", rutas.target.trim_end_matches('/'));
        let orden = comandos::publicar_binarios(&debug, &ficha.id, &bins)?;
        super::remoto(&ctx.ajustes, &orden)
            .map_err(|e| anyhow::anyhow!("no se pudo copiar el binario a ~/taller/_bin ({e})"))?;
    }
    let mut salida = Vec::with_capacity(botones.len());
    for (i, boton) in botones.iter().enumerate() {
        match &resueltos[i] {
            Some((bin, original)) => {
                let ruta = comandos::ruta_bin_remota(&ficha.id, bin)?;
                salida.push(crate::binario::reescribir_lanzamiento(original, &ruta).unwrap_or_else(|| boton.clone()));
            }
            None => salida.push(boton.clone()),
        }
    }
    Ok(salida)
}

/// Rehace solo el front de un proyecto ya arriba (el backend lo sirve desde disco).
pub fn construir_front_publico(ctx: &Contexto, ficha: &Ficha, rutas: &Rutas) -> anyhow::Result<()> {
    construir_front(ctx, ficha, rutas, &ctx.raiz(ficha))
}

/// Construye el front del modo `build` y comprueba que dejó su `index.html`.
fn construir_front(ctx: &Contexto, ficha: &Ficha, rutas: &Rutas, raiz: &Path) -> anyhow::Result<()> {
    let Some(build) = &ficha.build else { return Ok(()); };
    if build.construir_front.is_empty() {
        anyhow::bail!("modo build sin build.construirFront en la ficha de {}: no hay nada que construya el front", ficha.id);
    }
    // [por que se borra el `.env.local` del `up` anterior] Mutagen ignora `.env*`: un archivo de dev
    // escrito antes sobrevive en el taller y `vite build` hornearía sus credenciales. Con `autologinDev`
    // es justo lo que se busca, así que se conserva.
    if !build.autologin_dev && raiz.join(FRONT).is_dir() {
        let _ = transporte::correr(&ctx.ajustes.host,
            &format!("rm -f {}", crate::cita::cita(&format!("{}/{FRONT}/.env.local", rutas.dir_remoto))), &[], &ctx.ajustes);
    }
    for (i, paso) in build.construir_front.iter().enumerate() {
        let orden = comandos::orden_construir_front(&rutas.dir_remoto, &rutas.dir_logs, &ficha.id, paso, &format!("front-{i}"));
        correr_largo(ctx, &orden, &format!("construirFront ({})", paso.join(" ")))?;
    }
    let dist = build.dist_front.as_deref().unwrap_or(DIST_FRONT);
    let existe = transporte::existe(&ctx.ajustes, &format!("{}/{dist}/index.html", rutas.dir_remoto))?;
    if !existe { anyhow::bail!("build.construirFront no dejó {dist}/index.html en {}", ctx.ajustes.host); }
    Ok(())
}

/// Corre una orden cuyo log vive en el taller; el error dice dónde está ese log.
///
/// [por que el 75 tiene frase propia] `cm-heavy` responde 75 tanto por candado como por falta de
/// RAM o disco. Decir «otro build pesado» cuando falta memoria manda a esperar algo que no cambia.
pub fn correr_largo(ctx: &Contexto, orden: &str, etiqueta: &str) -> anyhow::Result<()> {
    let salida = transporte::correr(&ctx.ajustes.host, orden, &[], &ctx.ajustes)?;
    if salida.codigo == 0 { return Ok(()); }
    if salida.codigo == 75 {
        anyhow::bail!("cm-heavy no arranca en {}: {} (ver §12 de AGENTS.md)", ctx.ajustes.host,
            if salida.stderr.trim().is_empty() { "sin motivo" } else { salida.stderr.trim() });
    }
    anyhow::bail!("{etiqueta} falló en {}: {}", ctx.ajustes.host, salida.stderr.trim());
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn un_env_remoto_desconocido_no_se_copia() -> anyhow::Result<()> {
        let caja = std::env::temp_dir().join("sentinela-preparar-env");
        std::fs::create_dir_all(&caja)?;
        std::fs::write(caja.join(".env"), "PORT=1\n")?;
        let ficha: Ficha = serde_json::from_str(r#"{"id":"x","envRemoto":"parcial"}"#)?;
        assert!(leer_env(&ficha, &caja, None).is_err());
        Ok(())
    }
}
