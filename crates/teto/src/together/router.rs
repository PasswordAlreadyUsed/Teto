//! Asking the home's router to send what comes from the internet to a session (UPnP IGD), for as
//! long as the session is open.
//!
//! What must stay true: only the router of the network the user chose is spoken to, by its own
//! address and never by a name; only the port of the session is asked for, to this computer; a
//! rule somebody else made is neither changed nor removed; what the router answers is bounded,
//! believed only for what it is, and never logged.

use std::net::{IpAddr, Ipv4Addr, SocketAddrV4};
use std::sync::mpsc;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use quick_xml::events::Event;
use tokio::net::UdpSocket;
use tokio::time::{sleep, timeout_at};

use super::address::{Beyond, PrivateAddr};
use crate::platform::gateway::gateway_of;

/// Where routers listen to those who look for one: everyone on the network, on this port.
const EVERYONE: Ipv4Addr = Ipv4Addr::new(239, 255, 255, 250);
const SSDP_PORT: u16 = 1900;
/// How long a router has to say that it is there, and to answer anything else.
const SEARCH: Duration = Duration::from_secs(3);
const ANSWER: Duration = Duration::from_secs(5);
/// How long all of it may take to say who it is.
const PATIENCE: Duration = Duration::from_secs(12);
/// How long the router keeps the rule without hearing of the session again, so that it goes away
/// by itself should the app stop at once. It is asked for again twice as often.
const LEASE: Duration = Duration::from_secs(3600);
/// How much of an answer is read, and how many connections of a router are looked at.
const MOST_BYTES: u64 = 512 * 1024;
const MOST_SERVICES: usize = 8;
/// What the rule is called in the router's page.
const NAME: &str = "Teto";

/// What is looked for, newest first.
const SOUGHT: [&str; 4] = [
    "urn:schemas-upnp-org:device:InternetGatewayDevice:2",
    "urn:schemas-upnp-org:device:InternetGatewayDevice:1",
    "urn:schemas-upnp-org:service:WANIPConnection:1",
    "urn:schemas-upnp-org:service:WANPPPConnection:1",
];
/// The services of a router that send a port on.
const SERVICES: [&str; 3] = [
    "urn:schemas-upnp-org:service:WANIPConnection:2",
    "urn:schemas-upnp-org:service:WANIPConnection:1",
    "urn:schemas-upnp-org:service:WANPPPConnection:1",
];

/// One conversation that changes the router at a time: a rule being removed is gone before the
/// next session asks for it.
static CHANGING: Mutex<()> = Mutex::new(());
/// How many rules are being added, are there or are being removed, and who waits for none.
static HELD: Mutex<usize> = Mutex::new(0);
static FREED: Condvar = Condvar::new();

/// Counts as a rule of the app for as long as it is there.
struct Held;

impl Held {
    fn new() -> Self {
        *locked(&HELD) += 1;
        Self
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        *locked(&HELD) -= 1;
        FREED.notify_all();
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Waits until the router was given back everything, once every route was dropped, and no longer
/// than `limit`. The program calls it before it ends.
pub fn settle(limit: Duration) {
    let held = locked(&HELD);
    drop(FREED.wait_timeout_while(held, limit, |held| *held > 0));
}

/// Why a router does not send the port on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouterError {
    /// The network has no router, as a VPN's.
    NoRouter,
    /// It does not answer, which is what one with UPnP turned off does.
    Silent,
    /// It said no.
    Refused,
    /// The port is already sent somewhere by a rule that is not the app's.
    Taken,
}

/// The router of one network, which answered.
pub struct Router {
    /// This computer, as the router has to know it.
    local: Ipv4Addr,
    service: Service,
    beyond: Beyond,
}

/// The part of a router that is asked, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Service {
    kind: &'static str,
    at: SocketAddrV4,
    path: String,
}

impl Router {
    /// Looks for the router of `network` and asks it which address the internet knows it by.
    /// Nothing is changed in it. It has to be called on tokio.
    pub async fn find(network: PrivateAddr) -> Result<Self, RouterError> {
        let IpAddr::V4(local) = network.ip() else {
            return Err(RouterError::NoRouter);
        };
        let gateway = tokio::task::spawn_blocking(move || gateway_of(local)).await;
        // Where the system does not say, the user can still set their router themselves.
        let unknown = match cfg!(any(windows, target_os = "linux")) || local.is_loopback() {
            true => RouterError::NoRouter,
            false => RouterError::Silent,
        };
        let gateway = gateway.ok().flatten().ok_or(unknown)?;
        let everyone = SocketAddrV4::new(EVERYONE, SSDP_PORT);
        let asked = [everyone, SocketAddrV4::new(gateway, SSDP_PORT)];
        Self::find_at(local, gateway, &asked).await
    }

    async fn find_at(
        local: Ipv4Addr,
        gateway: Ipv4Addr,
        asked: &[SocketAddrV4],
    ) -> Result<Self, RouterError> {
        let until = Instant::now() + PATIENCE;
        let pages = search(local, gateway, asked).await?;
        let read = move || Self::read(local, pages, until);
        let read = tokio::task::spawn_blocking(read).await;
        read.ok().flatten().ok_or(RouterError::Silent)
    }

    /// Reads the pages a router describes itself on, until one of its connections leads to the
    /// internet: it can have several.
    fn read(local: Ipv4Addr, pages: Vec<(SocketAddrV4, String)>, until: Instant) -> Option<Self> {
        let mut best: Option<Self> = None;
        for (at, path) in pages {
            let Ok(page) = fetch(at, &path) else {
                continue;
            };
            for service in services(&page, at) {
                if Instant::now() > until {
                    return best;
                }
                let Ok(answer) = service.ask("GetExternalIPAddress", &[]) else {
                    continue;
                };
                let ip = field(&answer, "NewExternalIPAddress");
                let beyond = ip.and_then(|ip| ip.parse().ok()).map(Beyond::of);
                let found = Self {
                    local,
                    service,
                    beyond: beyond.unwrap_or(Beyond::Nothing),
                };
                if matches!(found.beyond, Beyond::Internet(_)) {
                    return Some(found);
                }
                let better = |known: &Self| known.beyond == Beyond::Nothing;
                if best.as_ref().is_none_or(better) {
                    best = Some(found);
                }
            }
        }
        best
    }

    /// What is on the other side of the router.
    pub fn beyond(&self) -> Beyond {
        self.beyond
    }

    /// Has the router send TCP `port` on to this computer until the route is dropped. A rule the
    /// user made for the same thing does as well, and is left alone.
    pub async fn open(self, port: u16) -> Result<Route, RouterError> {
        let opened = tokio::task::spawn_blocking(move || self.open_now(port)).await;
        opened.unwrap_or(Err(RouterError::Silent))
    }

    fn open_now(self, port: u16) -> Result<Route, RouterError> {
        let held = Held::new();
        let _changing = locked(&CHANGING);
        match self.rule(port) {
            Ok(Some(rule)) if !rule.leads_to(self.local, port) => return Err(RouterError::Taken),
            Ok(Some(rule)) if !rule.is_ours() => {
                log::info!("together: the router already sends the port here");
                return Ok(Route { _stop: None });
            }
            // Some do not know the question. They still say so when the port is taken.
            Ok(_) | Err(Fault::Said(_)) => {}
            Err(Fault::Unreachable) => return Err(RouterError::Silent),
            // There is a rule, and no telling whose.
            Err(Fault::Unreadable) => return Err(RouterError::Taken),
        }
        let lease = match self.add(port, LEASE) {
            Ok(lease) => lease,
            Err(error) => {
                // It can have done it all the same, and be slow to say so.
                if error == RouterError::Silent {
                    let _ = self.remove(port);
                }
                return Err(error);
            }
        };
        // Some say yes and keep the rule of another computer, or write the name their own way.
        let kept = self.rule(port).ok().flatten();
        if kept
            .as_ref()
            .is_some_and(|rule| !rule.leads_to(self.local, port))
        {
            return Err(RouterError::Taken);
        }
        log::info!("together: the router sends the port here");
        Ok(self.keep(port, lease, kept.map(|rule| rule.name), held))
    }

    /// Asks for the rule again for as long as the route is there, then removes it. It has a thread
    /// of its own, which goes on while the app ends: see [`settle`].
    fn keep(self, port: u16, lease: Duration, name: Option<String>, held: Held) -> Route {
        let (stop, stopped) = mpsc::channel::<()>();
        std::thread::spawn(move || {
            let _held = held;
            while stopped.recv_timeout(LEASE / 2) == Err(mpsc::RecvTimeoutError::Timeout) {
                // Without an end, the rule needs no reminder.
                if !lease.is_zero() && self.add(port, LEASE).is_err() {
                    log::warn!("together: the router did not renew its rule");
                }
            }
            let _changing = locked(&CHANGING);
            // Someone may have put their own rule there since.
            if let (Ok(Some(rule)), Some(name)) = (self.rule(port), &name)
                && !(rule.leads_to(self.local, port) && rule.name == *name)
            {
                log::info!("together: the rule of the router is another one, and stays");
                return;
            }
            if self.remove(port).is_err() {
                log::warn!("together: the router did not remove its rule");
            }
        });
        Route { _stop: Some(stop) }
    }

    /// The rule the router has for `port`, `None` when it says that it has none.
    fn rule(&self, port: u16) -> Result<Option<Rule>, Fault> {
        let port = port.to_string();
        let asked = [
            ("NewRemoteHost", ""),
            ("NewExternalPort", port.as_str()),
            ("NewProtocol", "TCP"),
        ];
        let answer = match self.service.ask("GetSpecificPortMappingEntry", &asked) {
            Ok(answer) => answer,
            Err(Fault::Said(NO_RULE)) => return Ok(None),
            Err(fault) => return Err(fault),
        };
        let read = |name| field(&answer, name);
        let rule = || {
            Some(Rule {
                to: read("NewInternalClient")?.parse().ok()?,
                port: read("NewInternalPort")?.parse().ok()?,
                on: read("NewEnabled").as_deref() != Some("0"),
                name: read("NewPortMappingDescription").unwrap_or_default(),
            })
        };
        rule().map(Some).ok_or(Fault::Unreadable)
    }

    /// Asks for the rule, and says for how long it was given: nothing when it has no end.
    fn add(&self, port: u16, lease: Duration) -> Result<Duration, RouterError> {
        let (port, local) = (port.to_string(), self.local.to_string());
        let mut refusal = Fault::Unreachable;
        // Older routers know only rules without an end.
        for lease in [lease, Duration::ZERO] {
            let seconds = lease.as_secs().to_string();
            let asked = [
                ("NewRemoteHost", ""),
                ("NewExternalPort", port.as_str()),
                ("NewProtocol", "TCP"),
                ("NewInternalPort", port.as_str()),
                ("NewInternalClient", local.as_str()),
                ("NewEnabled", "1"),
                ("NewPortMappingDescription", NAME),
                ("NewLeaseDuration", seconds.as_str()),
            ];
            match self.service.ask("AddPortMapping", &asked) {
                Ok(_) => return Ok(lease),
                Err(fault) => refusal = fault,
            }
            if ![Fault::Said(402), Fault::Said(725)].contains(&refusal) {
                break;
            }
        }
        Err(match refusal {
            Fault::Said(718 | 729) => RouterError::Taken,
            Fault::Said(_) => RouterError::Refused,
            Fault::Unreachable | Fault::Unreadable => RouterError::Silent,
        })
    }

    fn remove(&self, port: u16) -> Result<String, Fault> {
        let port = port.to_string();
        let asked = [
            ("NewRemoteHost", ""),
            ("NewExternalPort", port.as_str()),
            ("NewProtocol", "TCP"),
        ];
        self.service.ask("DeletePortMapping", &asked)
    }
}

/// A rule of a router.
struct Rule {
    to: Ipv4Addr,
    port: u16,
    /// Whether it is in use: it can be there and turned off.
    on: bool,
    name: String,
}

impl Rule {
    fn leads_to(&self, local: Ipv4Addr, port: u16) -> bool {
        self.on && self.to == local && self.port == port
    }

    /// Whether the app made it, before a crash. Some routers add words of theirs to the name.
    fn is_ours(&self) -> bool {
        self.name.contains(NAME)
    }
}

/// The way from the internet to a session. The router closes it once this is dropped, unless the
/// user made it.
pub struct Route {
    /// What the thread that keeps the rule waits on: it ends with the route.
    _stop: Option<mpsc::Sender<()>>,
}

/// Why a question to a router was not answered with a yes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fault {
    /// It gave the number of a reason, 0 when it gave none.
    Said(u32),
    /// It answered something that is not known.
    Unreadable,
    Unreachable,
}

/// The reason a router gives when it has no rule for a port.
const NO_RULE: u32 = 714;

impl Service {
    /// Runs one action of the service.
    fn ask(&self, action: &str, arguments: &[(&str, &str)]) -> Result<String, Fault> {
        let kind = self.kind;
        // Every value is a number, an address or a constant: nothing has to be escaped.
        let arguments: String = arguments
            .iter()
            .map(|(name, value)| format!("<{name}>{value}</{name}>"))
            .collect();
        let body = format!(
            "<?xml version=\"1.0\"?>\r\n<s:Envelope \
             xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" \
             s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body>\
             <u:{action} xmlns:u=\"{kind}\">{arguments}</u:{action}></s:Body></s:Envelope>\r\n"
        );
        let address = format!("http://{}{}", self.at, self.path);
        let order = format!("\"{kind}#{action}\"");
        let (status, answer) = talk(|agent| {
            agent
                .post(&address)
                .header("Content-Type", "text/xml; charset=\"utf-8\"")
                .header("SOAPAction", &order)
                .send(body)
        })
        .ok_or(Fault::Unreachable)?;
        match status {
            200 => Ok(answer),
            _ => Err(Fault::Said(
                field(&answer, "errorCode")
                    .and_then(|code| code.parse().ok())
                    .unwrap_or_default(),
            )),
        }
    }
}

/// Runs one request. It goes to the address it names and nowhere else, and it blocks.
fn talk(
    request: impl FnOnce(&ureq::Agent) -> Result<ureq::http::Response<ureq::Body>, ureq::Error>,
) -> Option<(u16, String)> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(ANSWER))
        .max_redirects(0)
        .http_status_as_error(false)
        .proxy(None)
        .user_agent("Teto UPnP/1.1")
        .build()
        .into();
    let mut answer = request(&agent).ok()?;
    let status = answer.status().as_u16();
    let body = answer.body_mut().with_config().limit(MOST_BYTES);
    let body = body.read_to_vec().ok()?;
    Some((status, String::from_utf8_lossy(&body).into_owned()))
}

fn fetch(at: SocketAddrV4, path: &str) -> Result<String, Fault> {
    match talk(|agent| agent.get(format!("http://{at}{path}")).call()) {
        Some((200, page)) => Ok(page),
        _ => Err(Fault::Unreachable),
    }
}

/// Asks who is a router, and gives the pages `gateway` describes itself on. Whoever else answers
/// is not listened to.
async fn search(
    local: Ipv4Addr,
    gateway: Ipv4Addr,
    asked: &[SocketAddrV4],
) -> Result<Vec<(SocketAddrV4, String)>, RouterError> {
    let socket = UdpSocket::bind((local, 0)).await;
    let socket = socket.map_err(|_| RouterError::Silent)?;
    // Without this, the question would leave by another card, a VPN's for one.
    let _ = socket2::SockRef::from(&socket).set_multicast_if_v4(&local);
    let _ = socket.set_multicast_ttl_v4(2);
    let until = tokio::time::Instant::now() + SEARCH;
    let mut pages: Vec<(SocketAddrV4, String)> = Vec::new();
    let mut room = [0; 2048];
    // Twice, since nothing says that a datagram was lost.
    for _ in 0..2 {
        for to in asked {
            for sought in SOUGHT {
                let question = format!(
                    "M-SEARCH * HTTP/1.1\r\nHOST: {EVERYONE}:{SSDP_PORT}\r\n\
                     MAN: \"ssdp:discover\"\r\nMX: 1\r\nST: {sought}\r\n\r\n"
                );
                let _ = socket.send_to(question.as_bytes(), to).await;
            }
        }
        let mut round = until.min(tokio::time::Instant::now() + SEARCH / 2);
        while let Ok(heard) = timeout_at(round, socket.recv_from(&mut room)).await {
            // Windows says here that an earlier datagram found nobody.
            let Ok((size, from)) = heard else {
                sleep(Duration::from_millis(20)).await;
                continue;
            };
            if from.ip() != IpAddr::V4(gateway) {
                continue;
            }
            let said = String::from_utf8_lossy(&room[..size]);
            if let Some(page) = location(&said).and_then(|page| place(page, gateway))
                && !pages.contains(&page)
                && pages.len() < MOST_SERVICES
            {
                pages.push(page);
                // It says the same thing once for each question.
                round = round.min(tokio::time::Instant::now() + SEARCH / 10);
            }
        }
        if !pages.is_empty() {
            return Ok(pages);
        }
    }
    Err(RouterError::Silent)
}

/// The address of the page an answer to a search names.
fn location(answer: &str) -> Option<&str> {
    let mut lines = answer.lines();
    let first = lines.next()?;
    if !first.starts_with("HTTP/1.") || first.split_whitespace().nth(1) != Some("200") {
        return None;
    }
    lines.find_map(|line| {
        let (name, value) = line.split_once(':')?;
        let named = name.trim().eq_ignore_ascii_case("location");
        named.then(|| value.trim())
    })
}

/// Where an `http` address leads, when it is `gateway` itself, by number.
fn place(address: &str, gateway: Ipv4Addr) -> Option<(SocketAddrV4, String)> {
    let rest = address
        .get(..7)
        .filter(|start| start.eq_ignore_ascii_case("http://"));
    let rest = rest.map(|start| &address[start.len()..])?;
    let (host, path) = match rest.find('/') {
        Some(end) => rest.split_at(end),
        None => (rest, "/"),
    };
    let (ip, port) = match host.split_once(':') {
        Some((ip, port)) => (ip, port.parse().ok().filter(|port| *port != 0)?),
        None => (host, 80),
    };
    let ip: Ipv4Addr = ip.parse().ok()?;
    (ip == gateway && is_path(path)).then(|| (SocketAddrV4::new(ip, port), path.to_owned()))
}

/// Whether `path` can go into a request as it is.
fn is_path(path: &str) -> bool {
    path.starts_with('/')
        && path.len() <= 1024
        && path
            .bytes()
            .all(|byte| byte.is_ascii_graphic() && byte != b'#')
}

/// The services that send ports on in a router's description, read at `at`, the newest first.
fn services(page: &str, at: SocketAddrV4) -> Vec<Service> {
    let mut found = Vec::new();
    let mut base = None;
    let (mut kind, mut path) = (String::new(), String::new());
    for (name, text) in texts(page) {
        match name.as_str() {
            "URLBase" => base = place(&text, *at.ip()).map(|(at, _)| at),
            "service" => (kind, path) = Default::default(),
            "serviceType" => kind = text,
            "controlURL" => path = text,
            _ => {}
        }
        let Some(kind) = SERVICES.into_iter().find(|known| *known == kind) else {
            continue;
        };
        if path.is_empty() {
            continue;
        }
        let said = std::mem::take(&mut path);
        let whole = said.contains("://").then(|| place(&said, *at.ip()));
        let (at, path) = match whole {
            Some(Some(whole)) => whole,
            // It leads elsewhere.
            Some(None) => continue,
            None if said.starts_with('/') => (base.unwrap_or(at), said),
            None => (base.unwrap_or(at), format!("/{said}")),
        };
        let service = Service { kind, at, path };
        if is_path(&service.path) && !found.contains(&service) && found.len() < MOST_SERVICES {
            found.push(service);
        }
    }
    let rank = |service: &Service| SERVICES.iter().position(|kind| *kind == service.kind);
    found.sort_by_key(rank);
    found
}

/// The first thing `answer` says under `name`.
fn field(answer: &str, name: &str) -> Option<String> {
    texts(answer).into_iter().find_map(|(found, text)| {
        let same = found == name && !text.is_empty();
        same.then_some(text)
    })
}

/// Every element of an XML text by its name without a prefix, with the text right in it. A
/// `service` comes with nothing, where it starts. What cannot be read ends the list.
fn texts(xml: &str) -> Vec<(String, String)> {
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut found = Vec::new();
    let mut open: Option<(String, String)> = None;
    loop {
        match reader.read_event() {
            Ok(Event::Start(tag)) => {
                let name = String::from_utf8_lossy(tag.local_name().as_ref()).into_owned();
                if name == "service" {
                    found.push((name.clone(), String::new()));
                }
                open = Some((name, String::new()));
            }
            Ok(Event::Text(text)) => {
                if let (Some((_, said)), Ok(text)) = (&mut open, text.decode()) {
                    said.push_str(&text);
                }
            }
            Ok(Event::GeneralRef(entity)) => {
                if let Some((_, said)) = &mut open {
                    said.push_str(&crate::data::import::reference(&entity));
                }
            }
            Ok(Event::End(_)) => {
                if let Some((name, said)) = open.take().filter(|(name, _)| name != "service") {
                    found.push((name, said.trim().to_owned()));
                }
            }
            Ok(Event::Eof) | Err(_) => return found,
            Ok(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read as _, Write as _};
    use std::net::{SocketAddr, TcpListener};
    use std::sync::{Arc, Mutex as Lock};

    use super::super::address::PublicAddr;
    use super::*;

    const HOME: Ipv4Addr = Ipv4Addr::LOCALHOST;
    const PORT: u16 = 26386;

    /// A router on this computer: what it was asked for, and how it takes it.
    #[derive(Default)]
    struct Box_ {
        outside: String,
        /// The rule it has: who it leads to, on which port, and its name.
        rule: Option<(String, u16, String)>,
        /// Whether that rule is turned off, and what it writes before each name.
        off: bool,
        prefix: &'static str,
        /// The reason it gives for saying no to a new rule, by whether the rule ends.
        refuses: Option<(u32, u32)>,
        asked: Vec<String>,
    }

    type Shared = Arc<Lock<Box_>>;

    fn lock(shared: &Shared) -> std::sync::MutexGuard<'_, Box_> {
        shared.lock().expect("the fake router")
    }

    fn answer(shared: &Shared, request: &str) -> (u16, String) {
        let mut own = lock(shared);
        let action = SERVICES[1..]
            .iter()
            .find_map(|kind| request.split_once(&format!("{kind}#")))
            .and_then(|(_, rest)| rest.split('"').next())
            .unwrap_or_default()
            .to_owned();
        own.asked.push(action.clone());
        let said = |name: &str| field(request, name).unwrap_or_default();
        let fault = |code: u32| (500, format!("<errorCode>{code}</errorCode>"));
        match action.as_str() {
            "" => (
                200,
                "<root><device><serviceList>\
                 <service><serviceType>urn:other:1</serviceType><controlURL>/no</controlURL></service>\
                 <service><serviceType>urn:schemas-upnp-org:service:WANIPConnection:1</serviceType>\
                 <controlURL>ctl/IPConn</controlURL></service>\
                 </serviceList></device></root>"
                    .to_owned(),
            ),
            "GetExternalIPAddress" => {
                let ip = &own.outside;
                (200, format!("<u:R xmlns:u=\"x\"><NewExternalIPAddress>{ip}</NewExternalIPAddress></u:R>"))
            }
            "GetSpecificPortMappingEntry" => match &own.rule {
                Some((to, port, name)) => (
                    200,
                    format!(
                        "<R><NewInternalPort>{port}</NewInternalPort>\
                         <NewInternalClient>{to}</NewInternalClient>\
                         <NewEnabled>{}</NewEnabled>\
                         <NewPortMappingDescription>{name}</NewPortMappingDescription></R>",
                        u8::from(!own.off)
                    ),
                ),
                None => fault(714),
            },
            "AddPortMapping" => {
                let ends = said("NewLeaseDuration") != "0";
                match own.refuses {
                    Some((ending, endless)) if (if ends { ending } else { endless }) != 0 => {
                        fault(if ends { ending } else { endless })
                    }
                    _ => {
                        let port = said("NewInternalPort").parse().expect("a port");
                        own.rule = Some((
                            said("NewInternalClient"),
                            port,
                            format!("{}{}", own.prefix, said("NewPortMappingDescription")),
                        ));
                        (200, "<R/>".to_owned())
                    }
                }
            }
            "DeletePortMapping" => {
                own.rule = None;
                (200, "<R/>".to_owned())
            }
            other => panic!("asked for {other}"),
        }
    }

    /// Starts the router, and gives where it is looked for.
    async fn start(own: Box_) -> (Shared, SocketAddrV4) {
        let shared: Shared = Arc::new(Lock::new(own));
        let web = TcpListener::bind((HOME, 0)).expect("a port");
        let page = web.local_addr().expect("an address");
        let served = shared.clone();
        std::thread::spawn(move || {
            for stream in web.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut request = Vec::new();
                let mut room = [0; 4096];
                loop {
                    let size = stream.read(&mut room).unwrap_or(0);
                    request.extend_from_slice(&room[..size]);
                    let text = String::from_utf8_lossy(&request).to_lowercase();
                    let whole = text.split_once("\r\n\r\n").is_some_and(|(head, body)| {
                        let size = head.split("content-length: ").nth(1);
                        let size = size.and_then(|rest| rest.lines().next()?.parse().ok());
                        body.len() >= size.unwrap_or(0)
                    });
                    if whole || size == 0 {
                        break;
                    }
                }
                let request = String::from_utf8_lossy(&request).into_owned();
                let request = match request.split_once("<?xml") {
                    Some((head, body)) => format!("{head}\n<?xml{body}"),
                    None => request,
                };
                let xml = request.find("<?xml").map_or("", |at| &request[at..]);
                let head = request.split("<?xml").next().unwrap_or_default();
                let (status, body) = answer(&served, &format!("{xml}<!--{head}-->"));
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        let ear = UdpSocket::bind((HOME, 0)).await.expect("a port");
        let SocketAddr::V4(at) = ear.local_addr().expect("an address") else {
            unreachable!("an IPv4 address was asked for");
        };
        tokio::spawn(async move {
            let mut room = [0; 1024];
            while let Ok((_, from)) = ear.recv_from(&mut room).await {
                let said = format!("HTTP/1.1 200 OK\r\nLocation: http://{page}/desc.xml\r\n\r\n");
                let _ = ear.send_to(said.as_bytes(), from).await;
            }
        });
        (shared, at)
    }

    fn known(outside: &str) -> Box_ {
        Box_ {
            outside: outside.to_owned(),
            ..Box_::default()
        }
    }

    /// Drops a route and leaves its thread the time to say so to the router.
    async fn gone(route: Route) {
        drop(route);
        sleep(Duration::from_millis(400)).await;
    }

    async fn found(own: Box_) -> (Shared, Router) {
        let (shared, at) = start(own).await;
        let router = Router::find_at(HOME, HOME, &[at]).await;
        (shared, router.unwrap_or_else(|error| panic!("{error:?}")))
    }

    #[tokio::test]
    async fn the_port_is_sent_here_while_the_route_is_there_and_no_longer() {
        let (shared, router) = found(known("8.8.8.8")).await;
        let public = PublicAddr::parse("8.8.8.8").expect("a public address");
        assert_eq!(router.beyond(), Beyond::Internet(public));
        assert_eq!(lock(&shared).rule, None, "looking changes nothing");
        let route = router.open(PORT).await.unwrap_or_else(|e| panic!("{e:?}"));
        let ours = Some((HOME.to_string(), PORT, NAME.to_owned()));
        assert_eq!(lock(&shared).rule, ours);
        gone(route).await;
        assert_eq!(lock(&shared).rule, None);
    }

    #[tokio::test]
    async fn what_is_beyond_the_router_says_whether_anyone_can_come() {
        for (outside, beyond) in [
            ("100.70.1.2", Beyond::Provider),
            ("192.168.1.10", Beyond::Router),
            ("10.20.30.40", Beyond::Router),
            ("0.0.0.0", Beyond::Nothing),
            ("", Beyond::Nothing),
            ("nonsense", Beyond::Nothing),
        ] {
            let (_, router) = found(known(outside)).await;
            assert_eq!(router.beyond(), beyond, "{outside}");
        }
    }

    #[tokio::test]
    async fn a_rule_of_somebody_else_is_left_alone() {
        let theirs = Some(("192.168.1.9".to_owned(), PORT, "Game".to_owned()));
        let (shared, router) = found(Box_ {
            rule: theirs.clone(),
            ..known("8.8.8.8")
        })
        .await;
        assert_eq!(router.open(PORT).await.err(), Some(RouterError::Taken));
        assert_eq!(lock(&shared).rule, theirs);

        // The user's own rule for this very computer does, and stays after the session.
        let own = Some((HOME.to_string(), PORT, "By hand".to_owned()));
        let (shared, router) = found(Box_ {
            rule: own.clone(),
            ..known("8.8.8.8")
        })
        .await;
        let route = router.open(PORT).await.unwrap_or_else(|e| panic!("{e:?}"));
        gone(route).await;
        assert_eq!(lock(&shared).rule, own);
        let asked = lock(&shared).asked.clone();
        let changes = ["AddPortMapping", "DeletePortMapping"];
        assert!(
            !asked
                .iter()
                .any(|action| changes.contains(&action.as_str()))
        );
    }

    #[tokio::test]
    async fn an_old_router_gets_a_rule_without_an_end_and_a_no_is_a_no() {
        let (shared, router) = found(Box_ {
            refuses: Some((725, 0)),
            ..known("8.8.8.8")
        })
        .await;
        let route = router.open(PORT).await.unwrap_or_else(|e| panic!("{e:?}"));
        assert!(lock(&shared).rule.is_some());
        gone(route).await;
        assert_eq!(lock(&shared).rule, None);
        for (code, error) in [(606, RouterError::Refused), (718, RouterError::Taken)] {
            let (_, router) = found(Box_ {
                refuses: Some((code, code)),
                ..known("8.8.8.8")
            })
            .await;
            assert_eq!(router.open(PORT).await.err(), Some(error));
        }
    }

    #[tokio::test]
    async fn a_rule_with_another_name_goes_too_and_one_put_in_its_place_stays() {
        let (shared, router) = found(Box_ {
            prefix: "x ",
            ..known("8.8.8.8")
        })
        .await;
        let route = router.open(PORT).await.unwrap_or_else(|e| panic!("{e:?}"));
        gone(route).await;
        assert_eq!(lock(&shared).rule, None);

        let (shared, router) = found(known("8.8.8.8")).await;
        let route = router.open(PORT).await.unwrap_or_else(|e| panic!("{e:?}"));
        let theirs = Some(("192.168.1.9".to_owned(), PORT, "Game".to_owned()));
        lock(&shared).rule = theirs.clone();
        gone(route).await;
        assert_eq!(lock(&shared).rule, theirs);
    }

    #[tokio::test]
    async fn a_rule_that_is_off_or_cannot_be_read_is_not_written_over() {
        let own = |to: &str| Some((to.to_owned(), PORT, "By hand".to_owned()));
        for (rule, off) in [(own("127.0.0.1"), true), (own("my-computer"), false)] {
            let (shared, router) = found(Box_ {
                rule: rule.clone(),
                off,
                ..known("8.8.8.8")
            })
            .await;
            assert_eq!(router.open(PORT).await.err(), Some(RouterError::Taken));
            assert_eq!(lock(&shared).rule, rule);
        }
    }

    #[tokio::test]
    async fn only_the_router_itself_is_listened_to() {
        let (_, at) = start(known("8.8.8.8")).await;
        let other = Ipv4Addr::new(192, 168, 1, 1);
        let found = Router::find_at(HOME, other, &[at]).await;
        assert_eq!(found.err(), Some(RouterError::Silent));
    }

    #[tokio::test]
    #[ignore = "asks the router of this network who it is, and changes nothing in it"]
    async fn a_real_router_says_what_is_beyond_it() {
        for network in super::super::networks().expect("the network cards") {
            let start = std::time::Instant::now();
            let said = Router::find(network.address).await;
            let said = said.map(|router| match router.beyond() {
                Beyond::Internet(_) => "the internet",
                Beyond::Provider => "the provider's network",
                Beyond::Router => "another private network",
                Beyond::Nothing => "nothing",
            });
            println!("{:?}: {said:?} after {:?}", network.kind, start.elapsed());
        }
    }

    #[test]
    fn a_page_leads_to_the_router_by_its_number_or_nowhere() {
        let home = Ipv4Addr::new(192, 168, 1, 1);
        let at = |port| SocketAddrV4::new(home, port);
        let read = |address| place(address, home);
        assert_eq!(
            read("http://192.168.1.1:5000/a.xml"),
            Some((at(5000), "/a.xml".into()))
        );
        assert_eq!(read("HTTP://192.168.1.1"), Some((at(80), "/".into())));
        for wrong in [
            "https://192.168.1.1/a",
            "http://192.168.1.2/a",
            "http://router.example/a",
            "http://user@192.168.1.1/a",
            "http://192.168.1.1@8.8.8.8/a",
            "http://192.168.1.1:0/a",
            "http://192.168.1.1/a b",
            "http://192.168.1.1/a\r\nX: y",
            "ftp",
            "é",
        ] {
            assert_eq!(read(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_description_names_its_services_and_none_of_another_computer() {
        let at = SocketAddrV4::new(Ipv4Addr::new(192, 168, 1, 1), 5000);
        let service = |kind: &str, url: &str| {
            format!(
                "<service><serviceType>{kind}</serviceType><controlURL>{url}</controlURL></service>"
            )
        };
        let page = [
            service(SERVICES[2], "/ppp"),
            service(SERVICES[1], "http://192.168.1.1:81/ip"),
            service(SERVICES[1], "http://8.8.8.8/ip"),
            service("urn:schemas-upnp-org:service:Layer3Forwarding:1", "/l3"),
        ]
        .concat();
        let found = services(&format!("<root>{page}</root>"), at);
        let paths: Vec<_> = found
            .iter()
            .map(|one| (one.at.port(), one.path.as_str()))
            .collect();
        assert_eq!(paths, [(81, "/ip"), (5000, "/ppp")]);
        assert!(services("<root><service><controlURL>/x", at).is_empty());
    }
}
