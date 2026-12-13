/*! Unión de rutas sin salir de la base.

[por que no `.join()` a secas] Una ficha, un manifiesto o una lista de git pueden traer `..` o una
ruta absoluta; `Path::join` la respeta y el archivo acaba fuera del proyecto. Aquí cada componente
se revisa: solo `Normal` entra, `..`, prefijos y absolutas se descartan.

[por que importa aunque el dato sea «de confianza»] El registro lo edita la usuaria y el manifiesto
lo escribe otro proceso: un error de tecleo no debe escribir un volcado fuera de `C:\tmp`. */

use std::path::{Component, Path, PathBuf};

/// `base` seguida de los componentes normales de `hijo`.
///
/// Un `hijo` vacío devuelve `base`: nunca un `PathBuf` a medias.
pub fn dentro(base: &Path, hijo: impl AsRef<Path>) -> PathBuf {
    let mut salida = base.to_path_buf();
    for parte in hijo.as_ref().components() {
        match parte {
            Component::Normal(p) => salida.push(p),
            Component::CurDir => {}
            // Absoluta, `..` o prefijo de Windows: se descarta en vez de escapar.
            _ => {}
        }
    }
    salida
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn un_nombre_normal_se_une() {
        let base = Path::new("/area/app");
        assert_eq!(dentro(base, "Cargo.toml"), PathBuf::from("/area/app/Cargo.toml"));
        assert_eq!(dentro(base, "pulse/Cargo.toml"), PathBuf::from("/area/app/pulse/Cargo.toml"));
    }

    #[test]
    fn no_se_sale_de_la_base() {
        let base = Path::new("/area/app");
        // Los `..` se quitan; la ruta resultante sigue bajo la base.
        assert_eq!(dentro(base, "../../etc/passwd"), PathBuf::from("/area/app/etc/passwd"));
        // Una ruta absoluta no reemplaza la base.
        assert_eq!(dentro(base, "/etc/passwd"), PathBuf::from("/area/app/etc/passwd"));
    }

    #[test]
    fn vacio_no_cambia_la_base() {
        assert_eq!(dentro(Path::new("/x"), ""), PathBuf::from("/x"));
        assert_eq!(dentro(Path::new("/x"), "."), PathBuf::from("/x"));
    }
}
