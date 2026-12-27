//! Cliente SSH local: el binario que usa el taller y la guardia para hablar con el host.

use std::path::PathBuf;

/// Ruta del cliente SSH: el de Windows si existe; si no, `ssh` del `PATH`.
pub fn cliente() -> PathBuf {
    if cfg!(windows) {
        let sistema = PathBuf::from(r"C:\Windows\System32\OpenSSH\ssh.exe");
        if sistema.is_file() { return sistema; }
    }
    PathBuf::from("ssh")
}
