//! Backend Cordial para la copia de RustLauncher incluida en GTC.
//! La interfaz y el resto del launcher proceden del proyecto MIT de referencia.

use crate::config::AjustesCliente;
use crate::plataforma::{Progreso, ProgresoFn};
use anyhow::{Context, Result};
use std::path::PathBuf;
use std::process::{Command, Stdio};

pub const NOMBRE_CLIENTE: &str = "Cordial";
pub const APIS_GRAFICAS: bool = false;
pub const ACTUALIZA_CLIENTE: bool = false;
pub const ENLACES_POR_DEFECTO: bool = false;
pub const EFECTOS_SOBER: bool = false;

pub fn estado_cliente() -> Option<String> {
    (!std::path::Path::new("/usr/bin/cordial").is_file())
        .then(|| "Cordial no está instalado en GTC".to_owned())
}

pub fn protocolos_registrados() -> bool { false }
pub fn registrar(_activar: bool) -> Result<()> {
    anyhow::bail!("El registro de enlaces no está disponible en GTC")
}
pub async fn actualizar(_progreso: ProgresoFn) -> Result<PathBuf> { Ok(PathBuf::new()) }

pub fn rutas_precarga() -> crate::acelerar::Precarga {
    // No leer gigabytes de recursos por adelantado en el sistema en vivo.
    crate::acelerar::Precarga { completas: Vec::new(), recientes: Vec::new() }
}

pub fn registros() -> (PathBuf, &'static str) {
    // El formato de registro de Sober no describe el ciclo de Cordial.
    (PathBuf::from("/run/gtc/no-sober-logs"), "sober")
}

pub fn cerrar_cliente(pid: u32) {
    if let Ok(pid) = i32::try_from(pid) {
        if pid > 1 {
            // Solo el hijo creado para esta sesión, nunca todos los clientes.
            unsafe { libc::kill(pid, libc::SIGTERM); }
        }
    }
}

pub async fn lanzar(uri: &str, _ajustes: &AjustesCliente, progreso: ProgresoFn) -> Result<std::process::Child> {
    progreso(Progreso::Iniciando);
    let mut cmd = Command::new("/usr/bin/cordial");
    cmd.args(["--play", "--fullscreen"]);
    if !uri.is_empty() {
        cmd.arg(uri);
    }
    cmd.stdout(Stdio::inherit()).stderr(Stdio::inherit());
    cmd.spawn().context("No se pudo iniciar Cordial")
}

pub fn vkbasalt_instalado() -> bool { false }
pub fn mako_instalado() -> bool { false }
pub async fn instalar_mako(_http: &reqwest::Client, _progreso: impl Fn(f32)) -> Result<()> {
    anyhow::bail!("MAKO para Sober no está disponible con Cordial")
}
