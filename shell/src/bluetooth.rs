use std::process::Command;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use async_channel::{Receiver, Sender};
use zbus::blocking::{connection::Builder, fdo::ObjectManagerProxy, Connection, Proxy};
use zbus::fdo::ManagedObjects;
use zbus::zvariant::{ObjectPath, OwnedObjectPath};

const BLUEZ: &str = "org.bluez";
const ADAPTER: &str = "org.bluez.Adapter1";
const DEVICE: &str = "org.bluez.Device1";
const AGENT_PATH: &str = "/org/gtc/PairingAgent";

#[derive(Clone)]
pub struct Device {
    path: OwnedObjectPath,
    pub name: String,
    pub address: String,
    pub paired: bool,
    pub connected: bool,
}

pub enum Action {
    List,
    Scan,
    Toggle(Device),
}

enum Update {
    Devices(Vec<Device>, bool),
    Device(Device),
}

pub struct Bluetooth {
    pub devices: Vec<Device>,
    pub status: String,
    pub prompts: Receiver<Prompt>,
    requests: Sender<Prompt>,
    task: Option<JoinHandle<Result<Update, &'static str>>>,
}

pub enum Prompt {
    Pin(Sender<String>),
    Passkey(Sender<String>),
    Confirm(u32, Sender<String>),
    Display(String),
}

impl Bluetooth {
    pub fn new() -> Self {
        let (requests, prompts) = async_channel::unbounded();
        Self {
            devices: Vec::new(),
            status: "Activa el modo de emparejamiento y busca dispositivos.".into(),
            prompts,
            requests,
            task: None,
        }
    }

    pub fn busy(&self) -> bool {
        self.task.is_some()
    }

    pub fn start(&mut self, action: Action) {
        if self.task.is_some() {
            return;
        }
        self.status = match &action {
            Action::List => "Comprobando Bluetooth…",
            Action::Scan => "Buscando dispositivos Bluetooth…",
            Action::Toggle(device) if device.connected => "Desconectando…",
            Action::Toggle(device) if device.paired => "Conectando…",
            Action::Toggle(_) => "Emparejando…",
        }.into();
        let requests = self.requests.clone();
        match thread::Builder::new().spawn(move || run(action, requests)) {
            Ok(task) => self.task = Some(task),
            Err(_) => self.status = "No se pudo iniciar la operación Bluetooth.".into(),
        }
    }

    pub fn poll(&mut self) -> bool {
        if !self.task.as_ref().is_some_and(JoinHandle::is_finished) {
            return false;
        }
        let task = self.task.take().unwrap();
        self.status = match task.join() {
            Ok(Ok(Update::Devices(devices, searched))) => {
                self.devices = devices;
                match (self.devices.is_empty(), searched) {
                    (true, true) => "No se encontraron dispositivos. Activa el modo de emparejamiento del mando.",
                    (true, false) => "Pon el mando en modo de emparejamiento y busca dispositivos.",
                    (false, _) => "Selecciona un dispositivo para emparejarlo, conectarlo o desconectarlo.",
                }
            }
            Ok(Ok(Update::Device(device))) => {
                let connected = device.connected;
                if let Some(existing) = self.devices.iter_mut().find(|d| d.path == device.path) {
                    *existing = device;
                }
                if connected {
                    "Dispositivo conectado."
                } else {
                    "Dispositivo desconectado."
                }
            }
            Ok(Err(message)) => message,
            Err(_) => "No se pudo completar la operación Bluetooth.",
        }.into();
        true
    }
}

fn run(action: Action, requests: Sender<Prompt>) -> Result<Update, &'static str> {
    let builder = Builder::system()
        .map_err(|_| "El servicio Bluetooth no está disponible.")?
        .method_timeout(Duration::from_secs(90));
    let builder = match &action {
        Action::Toggle(device) => builder
            .serve_at(AGENT_PATH, PairingAgent(device.path.clone(), requests))
            .map_err(|_| "No se pudo preparar el emparejamiento.")?,
        _ => builder,
    };
    let connection = builder
        .build()
        .map_err(|_| "El servicio Bluetooth no está disponible.")?;
    match action {
        Action::Toggle(device) => toggle(&connection, device).map(Update::Device),
        Action::List | Action::Scan => {
            let scan = matches!(action, Action::Scan);
            list(&connection, scan).map(|devices| Update::Devices(devices, scan))
        }
    }
}

fn list(connection: &Connection, scan: bool) -> Result<Vec<Device>, &'static str> {
    let manager = ObjectManagerProxy::builder(connection)
        .destination(BLUEZ)
        .unwrap()
        .path("/")
        .unwrap()
        .build()
        .map_err(|_| "El servicio Bluetooth no está disponible.")?;
    let objects = manager
        .get_managed_objects()
        .map_err(|_| "El servicio Bluetooth no está disponible.")?;
    let (adapter, _) = objects
        .iter()
        .filter_map(|(path, interfaces)| {
            interfaces.get(ADAPTER).map(|properties| (path, properties))
        })
        .min_by_key(|(path, properties)| {
            let powered = properties
                .get("Powered")
                .and_then(|value| bool::try_from(value).ok());
            (powered != Some(true), path.as_str())
        })
        .ok_or("No se detectó un adaptador Bluetooth.")?;
    if !scan {
        return Ok(devices(&objects, adapter, false));
    }

    let _ = Command::new("rfkill")
        .args(["unblock", "bluetooth"])
        .output();
    let proxy = Proxy::new(connection, BLUEZ, adapter.as_str(), ADAPTER)
        .map_err(|_| "No se pudo acceder al adaptador Bluetooth.")?;
    proxy
        .set_property("Powered", true)
        .map_err(|_| "No se pudo activar Bluetooth. Comprueba el modo avión.")?;
    proxy
        .call::<_, _, ()>("StartDiscovery", &())
        .map_err(|_| "No se pudo iniciar la búsqueda Bluetooth.")?;
    thread::sleep(Duration::from_secs(10));
    let found = manager.get_managed_objects();
    let _ = proxy.call::<_, _, ()>("StopDiscovery", &());
    let found = found.map_err(|_| "No se pudieron leer los dispositivos Bluetooth.")?;
    Ok(devices(&found, adapter, true))
}

fn devices(objects: &ManagedObjects, adapter: &OwnedObjectPath, discovered: bool) -> Vec<Device> {
    let mut devices: Vec<_> = objects
        .iter()
        .filter_map(|(path, interfaces)| {
            let properties = interfaces.get(DEVICE)?;
            let parent = <&ObjectPath>::try_from(properties.get("Adapter")?).ok()?;
            if parent.as_str() != adapter.as_str() {
                return None;
            }
            let flag = |key| {
                properties
                    .get(key)
                    .and_then(|value| bool::try_from(value).ok())
                    .unwrap_or(false)
            };
            let paired = flag("Paired");
            let connected = flag("Connected");
            if !paired && !connected && !(discovered && properties.contains_key("RSSI")) {
                return None;
            }
            let address = <&str>::try_from(properties.get("Address")?).ok()?.to_owned();
            let alias = <&str>::try_from(properties.get("Alias")?).ok()?;
            let mut chars = alias.chars().filter(|ch| !ch.is_control());
            let mut name: String = chars.by_ref().take(44).collect();
            if chars.next().is_some() {
                name.push('…');
            }
            Some(Device {
                path: path.clone(),
                name,
                address,
                paired,
                connected,
            })
        })
        .collect();
    devices.sort_by(|a, b| {
        (!a.connected, !a.paired, &a.name, a.path.as_str()).cmp(&(
            !b.connected,
            !b.paired,
            &b.name,
            b.path.as_str(),
        ))
    });
    devices
}

fn toggle(connection: &Connection, mut device: Device) -> Result<Device, &'static str> {
    let proxy = Proxy::new(connection, BLUEZ, device.path.clone(), DEVICE)
        .map_err(|_| "El dispositivo Bluetooth ya no está disponible.")?;
    if device.connected {
        if proxy.get_property::<bool>("Connected").unwrap_or(false) {
            proxy
                .call::<_, _, ()>("Disconnect", &())
                .map_err(|_| "No se pudo desconectar el dispositivo.")?;
        }
        device.connected = false;
        return Ok(device);
    }
    if !proxy.get_property::<bool>("Paired").unwrap_or(false) {
        let agent = Proxy::new(connection, BLUEZ, "/org/bluez", "org.bluez.AgentManager1")
            .map_err(|_| "No se pudo preparar el emparejamiento.")?;
        let path = ObjectPath::try_from(AGENT_PATH).unwrap();
        agent
            .call::<_, _, ()>("RegisterAgent", &(&path, "KeyboardDisplay"))
            .map_err(|_| "No se pudo preparar el emparejamiento.")?;
        proxy.call::<_, _, ()>("Pair", &()).map_err(|_| {
            "No se pudo emparejar. Pon el mando en modo de emparejamiento y reintenta."
        })?;
    }
    proxy
        .set_property("Trusted", true)
        .map_err(|_| "No se pudo guardar el emparejamiento.")?;
    if proxy.call::<_, _, ()>("Connect", &()).is_err()
        && !proxy.get_property::<bool>("Connected").unwrap_or(false)
    {
        return Err("No se pudo conectar. Enciende el mando y vuelve a intentarlo.");
    }
    device.paired = true;
    device.connected = true;
    Ok(device)
}

struct PairingAgent(OwnedObjectPath, Sender<Prompt>);

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.bluez.Error")]
enum PairingError {
    Rejected(String),
    Canceled(String),
}

impl PairingAgent {
    fn check_device(&self, device: &ObjectPath<'_>) -> Result<(), PairingError> {
        if device.as_str() == self.0.as_str() {
            Ok(())
        } else {
            Err(PairingError::Rejected("Dispositivo no seleccionado".into()))
        }
    }

    async fn ask(
        &self, device: &ObjectPath<'_>, prompt: impl FnOnce(Sender<String>) -> Prompt,
    ) -> Result<String, PairingError> {
        self.check_device(device)?;
        let (reply, answer) = async_channel::bounded(1);
        self.1.send(prompt(reply)).await
            .map_err(|_| PairingError::Canceled("Emparejamiento cancelado".into()))?;
        answer.recv().await
            .map_err(|_| PairingError::Canceled("Emparejamiento cancelado".into()))
    }
}

#[zbus::interface(name = "org.bluez.Agent1")]
impl PairingAgent {
    fn request_authorization(&self, device: ObjectPath<'_>) -> Result<(), PairingError> {
        self.check_device(&device)
    }

    async fn request_pin_code(&self, device: ObjectPath<'_>) -> Result<String, PairingError> {
        self.ask(&device, Prompt::Pin).await
    }

    async fn request_passkey(&self, device: ObjectPath<'_>) -> Result<u32, PairingError> {
        self.ask(&device, Prompt::Passkey).await?.parse()
            .map_err(|_| PairingError::Rejected("Código no válido".into()))
    }

    async fn request_confirmation(
        &self, device: ObjectPath<'_>, passkey: u32,
    ) -> Result<(), PairingError> {
        self.ask(&device, |reply| Prompt::Confirm(passkey, reply)).await?;
        Ok(())
    }

    fn display_pin_code(&self, device: ObjectPath<'_>, pin: &str) -> Result<(), PairingError> {
        self.check_device(&device)?;
        let _ = self.1.try_send(Prompt::Display(format!("Escribe {pin} en el dispositivo Bluetooth.")));
        Ok(())
    }

    fn display_passkey(&self, device: ObjectPath<'_>, passkey: u32, entered: u16) -> Result<(), PairingError> {
        self.check_device(&device)?;
        let _ = self.1.try_send(Prompt::Display(format!(
            "Escribe {passkey:06} en el dispositivo Bluetooth ({entered}/6)."
        )));
        Ok(())
    }

    fn cancel(&self) {}

    fn release(&self) {}
}
