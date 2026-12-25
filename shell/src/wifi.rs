use std::process::Command;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use zbus::blocking::{connection::Builder, fdo::ObjectManagerProxy, Proxy};
use zbus::blocking::proxy::Builder as ProxyBuilder;
use zbus::proxy::CacheProperties;
use zbus::zvariant::{ObjectPath, OwnedObjectPath};

const IWD: &str = "net.connman.iwd";
const STATION: &str = "net.connman.iwd.Station";
const NETWORK: &str = "net.connman.iwd.Network";
const AGENT: &str = "/org/gtc/WifiAgent";

#[derive(Clone)]
pub struct Network {
    path: OwnedObjectPath,
    station: OwnedObjectPath,
    pub ssid: String,
    pub signal: i16,
    pub security: Security,
    pub connected: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Security {
    Open,
    Password,
    Other,
}

pub enum Action {
    Scan,
    Toggle(Network, Option<String>),
}

enum Update {
    Networks(Vec<Network>),
    Connected(OwnedObjectPath, OwnedObjectPath, bool),
}

pub struct Wifi {
    pub networks: Vec<Network>,
    pub status: &'static str,
    task: Option<JoinHandle<Result<Update, &'static str>>>,
}

impl Wifi {
    pub fn new() -> Self {
        Self { networks: Vec::new(), status: "Busca redes Wi-Fi cercanas.", task: None }
    }

    pub fn busy(&self) -> bool {
        self.task.is_some()
    }

    pub fn start(&mut self, action: Action) {
        if self.busy() {
            return;
        }
        self.status = match &action {
            Action::Scan => "Buscando redes Wi-Fi…",
            Action::Toggle(network, _) if network.connected => "Desconectando…",
            Action::Toggle(..) => "Conectando a la red Wi-Fi…",
        };
        match thread::Builder::new().spawn(move || run(action)) {
            Ok(task) => self.task = Some(task),
            Err(_) => self.status = "No se pudo iniciar la operación Wi-Fi.",
        }
    }

    pub fn poll(&mut self) -> bool {
        if !self.task.as_ref().is_some_and(JoinHandle::is_finished) {
            return false;
        }
        self.status = match self.task.take().unwrap().join() {
            Ok(Ok(Update::Networks(networks))) => {
                self.networks = networks;
                if self.networks.is_empty() {
                    "No se encontraron redes visibles."
                } else {
                    "Selecciona una red para conectarte."
                }
            }
            Ok(Ok(Update::Connected(path, station, connected))) => {
                for network in self.networks.iter_mut().filter(|net| net.station == station) {
                    network.connected = connected && network.path == path;
                }
                if connected { "Red Wi-Fi conectada." } else { "Red Wi-Fi desconectada." }
            }
            Ok(Err(message)) => message,
            Err(_) => "No se pudo completar la operación Wi-Fi.",
        };
        true
    }
}

fn run(action: Action) -> Result<Update, &'static str> {
    const UNAVAILABLE: &str = "El servicio Wi-Fi no está disponible.";
    let builder = Builder::system().map_err(|_| UNAVAILABLE)?
        .method_timeout(Duration::from_secs(35));
    let builder = match &action {
        Action::Toggle(network, Some(password)) => builder
            .serve_at(AGENT, PasswordAgent(network.path.clone(), password.clone()))
            .map_err(|_| UNAVAILABLE)?,
        _ => builder,
    };
    let connection = builder.build().map_err(|_| UNAVAILABLE)?;
    match action {
        Action::Scan => {
            let _ = Command::new("rfkill").args(["unblock", "wifi"]).output();
            let manager = ObjectManagerProxy::builder(&connection)
                .destination(IWD).unwrap().path("/").unwrap().build().map_err(|_| UNAVAILABLE)?;
            // Let iwd enumerate hotplugged radios and react to rfkill.
            let deadline = Instant::now() + Duration::from_secs(3);
            let stations = loop {
                let objects = manager.get_managed_objects().map_err(|_| UNAVAILABLE)?;
                let stations: Vec<_> = objects.into_iter()
                    .filter_map(|(path, interfaces)| interfaces.contains_key(STATION).then_some(path))
                    .collect();
                if !stations.is_empty() {
                    break stations;
                }
                if Instant::now() >= deadline {
                    return Err("No se detectó Wi-Fi. Comprueba el adaptador y el modo avión.");
                }
                thread::sleep(Duration::from_millis(200));
            };
            let proxies: Vec<Proxy<'_>> = stations.iter().filter_map(|path| {
                ProxyBuilder::new(&connection)
                    .destination(IWD).unwrap().path(path.as_str()).unwrap()
                    .interface(STATION).unwrap().cache_properties(CacheProperties::No)
                    .build().ok()
            }).collect();
            for station in &proxies {
                let _ = station.call::<_, _, ()>("Scan", &());
            }
            let deadline = Instant::now() + Duration::from_secs(18);
            while Instant::now() < deadline && proxies.iter().any(|station| {
                station.get_property::<bool>("Scanning").unwrap_or(false)
            }) {
                thread::sleep(Duration::from_millis(200));
            }
            let mut networks = Vec::new();
            let mut read_list = false;
            for station in &proxies {
                let Ok(found) = station.call::<_, _, Vec<(OwnedObjectPath, i16)>>("GetOrderedNetworks", &()) else {
                    continue;
                };
                read_list = true;
                for (path, signal) in found {
                    let Ok(proxy) = Proxy::new(&connection, IWD, path.clone(), NETWORK) else {
                        continue;
                    };
                    let Ok(ssid) = proxy.get_property::<String>("Name") else {
                        continue;
                    };
                    let security = match proxy.get_property::<String>("Type").as_deref() {
                        Ok("open") => Security::Open,
                        Ok("psk") => Security::Password,
                        _ => Security::Other,
                    };
                    let connected = proxy.get_property("Connected").unwrap_or(false);
                    networks.push(Network {
                        path, station: station.path().to_owned().into(), ssid, signal, security, connected,
                    });
                }
            }
            if !read_list {
                return Err("No se pudieron leer las redes Wi-Fi. Vuelve a buscarlas.");
            }
            networks.sort_by(|a, b| (!a.connected, -i32::from(a.signal), &a.ssid)
                .cmp(&(!b.connected, -i32::from(b.signal), &b.ssid)));
            Ok(Update::Networks(networks))
        }
        Action::Toggle(network, password) => {
            let connected = !network.connected;
            if connected {
                if password.is_some() {
                    let manager = Proxy::new(&connection, IWD, "/net/connman/iwd", "net.connman.iwd.AgentManager")
                        .map_err(|_| UNAVAILABLE)?;
                    let path = ObjectPath::try_from(AGENT).unwrap();
                    manager.call::<_, _, ()>("RegisterAgent", &path)
                        .map_err(|_| "No se pudo preparar la contraseña Wi-Fi.")?;
                }
                let proxy = Proxy::new(&connection, IWD, network.path.as_str(), NETWORK)
                    .map_err(|_| UNAVAILABLE)?;
                proxy.call::<_, _, ()>("Connect", &()).map_err(|_| match network.security {
                    Security::Password => "No se pudo conectar. Revisa la contraseña y la señal.",
                    _ => "No se pudo conectar. Comprueba la señal y vuelve a intentarlo.",
                })?;
            } else {
                let station = Proxy::new(&connection, IWD, network.station.as_str(), STATION)
                    .map_err(|_| UNAVAILABLE)?;
                station.call::<_, _, ()>("Disconnect", &())
                    .map_err(|_| "No se pudo desconectar la red.")?;
            }
            Ok(Update::Connected(network.path, network.station, connected))
        }
    }
}

struct PasswordAgent(OwnedObjectPath, String);

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "net.connman.iwd.Agent.Error")]
enum AgentError {
    Canceled(String),
}

#[zbus::interface(name = "net.connman.iwd.Agent")]
impl PasswordAgent {
    fn request_passphrase(&self, network: ObjectPath<'_>) -> Result<&str, AgentError> {
        if network.as_str() == self.0.as_str() {
            Ok(&self.1)
        } else {
            Err(AgentError::Canceled("Red no seleccionada".into()))
        }
    }

    fn cancel(&self, _reason: &str) {}
    fn release(&self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{App, Event, Screen, TextTarget};
    use crate::settings::Settings;

    #[test]
    fn secured_network_row_opens_a_password_field() {
        let mut app = App::new(Settings::default());
        app.screen = Screen::Settings;
        app.settings_tab = 4;
        app.wifi.networks.push(Network {
            path: OwnedObjectPath::try_from("/test/station/network").unwrap(),
            station: OwnedObjectPath::try_from("/test/station").unwrap(),
            ssid: "Café".into(),
            security: Security::Password,
            signal: -4200,
            connected: false,
        });

        assert!(crate::screens::hit(&mut app, 1160.0, 416.0));
        app.handle(Event::Confirm);
        for c in " á_!\"#%🙂 ".chars() {
            app.handle(Event::Char(c));
        }
        let Screen::Keyboard(field) = &app.screen else {
            panic!("expected the Wi-Fi password field");
        };
        assert!(matches!(&field.target, TextTarget::Wifi(network) if network.ssid == "Café"));
        assert_eq!(field.text, " á_!\"#%🙂 ");
    }
}
