/*! Ciclo de vida de un proyecto en el taller: arranque, parada, estado, logs y túneles.

[por que un solo módulo y no un `impl` del contexto] Lo que hay que coordinar no es un dato sino un
orden: sincronizar, comprobar dueños, parar el otro modo, preparar, arrancar en `tmux`, esperar,
abrir el túnel y sondear. Ese orden está escrito una vez aquí; el portátil (`workspace-manager` en
JS) sigue siendo la referencia hasta que `sentinela` lo sustituya.

[por que cada verbo devuelve [`Informe`]] Un `up` que falla tiene que distinguirse de uno bueno por
el código de salida, y la frase que se lee tiene que decir en qué paso se paró. Devolver `Err` con
un `?` perdería el código 2 («no se pudo preguntar») frente al 1 («no está arriba»). */

pub mod arranque;
pub mod cloudflare;
pub mod estado_arranque;
pub mod huella;
pub mod mando;
pub mod precalentar;
pub mod preparar;
pub mod publicar;

use std::time::Duration;

use crate::config::Ajustes;
use crate::contexto::Contexto;
use crate::ficha::{Ficha, Modo};
use crate::transporte;

/// Resultado de un verbo: lo que se imprime y con qué código sale.
pub struct Informe {
    pub codigo: i32,
    pub resumen: String,
}

impl Informe {
    pub fn ok(resumen: impl Into<String>) -> Self { Self { codigo: 0, resumen: resumen.into() } }
    pub fn mal(resumen: impl Into<String>) -> Self { Self { codigo: 1, resumen: resumen.into() } }
}

/// Modo pedido por la línea de órdenes; `None` deja el declarado en la ficha.
pub fn modo_pedido(dev: bool, build: bool) -> Option<Modo> {
    match (dev, build) {
        (true, _) => Some(Modo::Dev),
        (false, true) => Some(Modo::Build),
        _ => None,
    }
}

/// Comprueba lo que no se negocia: destino taller y host declarado por la ficha.
///
/// [por que el host de la ficha manda] Una entrada con `host` propio apunta a una máquina concreta;
/// arrancarla en otra daría un servicio sano en el sitio equivocado.
pub fn validar(ctx: &Contexto, ficha: &Ficha) -> anyhow::Result<()> {
    ctx.exigir_taller()?;
    if let Some(host) = &ficha.host {
        if !host.trim().is_empty() && host.trim() != ctx.ajustes.host {
            anyhow::bail!("la ficha declara host '{host}' y la config apunta a '{}'", ctx.ajustes.host);
        }
    }
    Ok(())
}

/// Corre una orden remota y falla con su stderr si no salió bien.
pub fn remoto(ajustes: &Ajustes, orden: &str) -> anyhow::Result<String> {
    let salida = transporte::correr(&ajustes.host, orden, &[], ajustes)?;
    if salida.codigo != 0 {
        anyhow::bail!("orden remota falló en {}: {}", ajustes.host, salida.stderr.trim());
    }
    Ok(salida.stdout)
}

/// Para las sesiones de estos puertos, una por una (nunca `pkill`).
///
/// [por que una orden por puerto] Cada `stop` borra su registro de supervisión antes de matar la
/// sesión; unirlos en un solo `tmux kill-server` mataría también lo de otros agentes.
pub fn parar_sesiones(ctx: &Contexto, proyecto: &str, puertos: &[u16]) -> anyhow::Result<()> {
    for p in puertos {
        remoto(&ctx.ajustes, &crate::comandos::orden_parar_sesion(&ctx.ajustes.dir_remoto, proyecto, *p)?)?;
    }
    Ok(())
}

/// Espera máxima a que un puerto deje de escuchar tras parar su sesión.
pub const ESPERA_LIBRE: Duration = Duration::from_secs(15);
