//! Windows Defender Firewall, read and changed by its own COM interface.

use std::os::windows::ffi::OsStrExt as _;
use std::path::Path;

use windows::Win32::NetworkManagement::WindowsFirewall::{
    INetFwPolicy2, INetFwRule, INetFwRule3, INetFwRules, NET_FW_ACTION_ALLOW, NET_FW_ACTION_BLOCK,
    NET_FW_PROFILE2_ALL, NET_FW_PROFILE2_DOMAIN, NET_FW_PROFILE2_PRIVATE, NET_FW_PROFILE2_PUBLIC,
    NET_FW_RULE_DIR_IN, NetFwPolicy2, NetFwRule,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
    IDispatch,
};
use windows::Win32::System::Ole::IEnumVARIANT;
use windows::Win32::System::Variant::VARIANT;
use windows::core::{BSTR, Interface as _};
use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
use windows_sys::Win32::UI::Shell::{
    SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
};

use super::{ABOUT, ALLOW, NAME, Rule, TCP, reached, same_file};

/// How long the copy that adds the rule may take once the user said yes, in milliseconds.
const PATIENCE: u32 = 30_000;
/// More rules than any computer has.
const MOST: usize = 20_000;

/// COM on this thread, for as long as it is held.
struct Com;

impl Com {
    fn start() -> Option<Self> {
        // SAFETY: undone when dropped, on the same thread.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
            .is_ok()
            .then_some(Self)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: only made once COM was started here.
        unsafe { CoUninitialize() };
    }
}

pub(super) fn lets_in(port: u16, far: bool) -> Option<bool> {
    let program = program()?;
    let _com = Com::start()?;
    match look(&program, port, far) {
        Ok(open) => Some(open),
        Err(error) => {
            log::warn!("firewall: cannot read its rules ({})", error.code());
            None
        }
    }
}

fn look(program: &str, port: u16, far: bool) -> windows::core::Result<bool> {
    // SAFETY: COM is on for this thread, here and below, and every value is owned.
    unsafe {
        let policy: INetFwPolicy2 = CoCreateInstance(&NetFwPolicy2, None, CLSCTX_INPROC_SERVER)?;
        let now = policy.CurrentProfileTypes()?;
        // The kinds of networks this computer is on whose firewall keeps out what no rule is about.
        let mut guarded = 0;
        for kind in [
            NET_FW_PROFILE2_DOMAIN,
            NET_FW_PROFILE2_PRIVATE,
            NET_FW_PROFILE2_PUBLIC,
        ] {
            if now & kind.0 == 0 || !policy.get_FirewallEnabled(kind)?.as_bool() {
                continue;
            }
            if policy.get_BlockAllInboundTraffic(kind)?.as_bool() {
                // No rule changes that.
                return Ok(false);
            }
            if policy.get_DefaultInboundAction(kind)? == NET_FW_ACTION_BLOCK {
                guarded |= kind.0;
            }
        }
        if guarded == 0 {
            return Ok(true);
        }
        let rules: Vec<Rule> = every(&policy.Rules()?)?
            .iter()
            .filter(|rule| rule.Enabled().is_ok_and(|on| on.as_bool()))
            .filter_map(|rule| read(rule).ok())
            .collect();
        Ok(reached(&rules, program, port, guarded, far))
    }
}

/// The rules for what comes in.
fn every(rules: &INetFwRules) -> windows::core::Result<Vec<INetFwRule>> {
    // SAFETY: as in `look`.
    unsafe {
        let list: IEnumVARIANT = rules._NewEnum()?.cast()?;
        let mut found = Vec::new();
        for _ in 0..MOST {
            let mut next = [VARIANT::default()];
            let mut count = 0;
            if list.Next(&mut next, &mut count).is_err() || count == 0 {
                break;
            }
            let rule = IDispatch::try_from(&next[0]).and_then(|rule| rule.cast::<INetFwRule>());
            if let Ok(rule) = rule
                && rule.Direction().is_ok_and(|way| way == NET_FW_RULE_DIR_IN)
            {
                found.push(rule);
            }
        }
        Ok(found)
    }
}

fn read(rule: &INetFwRule) -> windows::core::Result<Rule> {
    // Windows answers nothing at all for what a rule does not say.
    let text = |said: windows::core::Result<BSTR>| said.unwrap_or_default().to_string();
    // SAFETY: as in `look`.
    unsafe {
        let own = text(rule.LocalAddresses());
        let cards = text(rule.InterfaceTypes());
        // The rules of the apps of the Store name no program, but the app or whose it is.
        let other = rule.cast::<INetFwRule3>().is_ok_and(|rule| {
            let named = |said| !text(said).is_empty();
            named(rule.LocalUserOwner()) || named(rule.LocalAppPackageId())
        });
        Ok(Rule {
            allows: rule.Action()? == NET_FW_ACTION_ALLOW,
            program: unfold(&text(rule.ApplicationName())),
            protocol: rule.Protocol()?,
            ports: text(rule.LocalPorts()),
            from: text(rule.RemoteAddresses()),
            networks: rule.Profiles()?,
            narrow: other
                || !text(rule.ServiceName()).is_empty()
                || rule.Interfaces().is_ok_and(|cards| !cards.is_empty())
                || !["", "*"].contains(&own.as_str())
                || !["", "All"].contains(&cards.as_str()),
        })
    }
}

/// A path with what stands between percent signs replaced, as `%ProgramFiles%`.
fn unfold(path: &str) -> String {
    let mut parts = path.split('%');
    let mut whole = parts.next().unwrap_or_default().to_owned();
    while let Some(name) = parts.next() {
        match std::env::var(name) {
            Ok(value) => whole.push_str(&value),
            Err(_) => whole.push_str(name),
        }
        whole.push_str(parts.next().unwrap_or_default());
    }
    whole
}

/// This program, as a rule names it.
fn program() -> Option<String> {
    let path = std::env::current_exe().ok()?;
    let path = path.to_str()?;
    Some(path.strip_prefix(r"\\?\").unwrap_or(path).to_owned())
}

pub(super) fn ask(port: u16) -> bool {
    let Ok(program) = std::env::current_exe() else {
        return false;
    };
    // Windows' question may need COM on the thread that asks it.
    let _com = Com::start();
    let wide = |text: &std::ffi::OsStr| text.encode_wide().chain([0]).collect::<Vec<u16>>();
    let verb = wide("runas".as_ref());
    let file = wide(program.as_os_str());
    let arguments = wide(format!("{ALLOW} {port}").as_ref());
    let mut order = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: verb.as_ptr(),
        lpFile: file.as_ptr(),
        lpParameters: arguments.as_ptr(),
        ..Default::default()
    };
    // SAFETY: every text ends with a zero and outlives the call, which returns once the user
    // answered. The process it gives is closed once it ended, or was waited for long enough.
    unsafe {
        if ShellExecuteExW(&mut order) == 0 || order.hProcess.is_null() {
            return false;
        }
        let mut code = 1;
        let ended = WaitForSingleObject(order.hProcess, PATIENCE) == WAIT_OBJECT_0
            && GetExitCodeProcess(order.hProcess, &mut code) != 0;
        CloseHandle(order.hProcess);
        ended && code == 0
    }
}

pub(super) fn allow(port: u16) -> bool {
    let (Some(program), Some(_com)) = (program(), Com::start()) else {
        return false;
    };
    add(&program, port).is_ok()
}

/// Adds the rule for `program` alone on `port` alone, in place of the ones it had: those of
/// another port, and the ones Windows makes to keep a program out when its own question is
/// answered with no, which would win over any other.
fn add(program: &str, port: u16) -> windows::core::Result<()> {
    // SAFETY: as in `look`.
    unsafe {
        let policy: INetFwPolicy2 = CoCreateInstance(&NetFwPolicy2, None, CLSCTX_INPROC_SERVER)?;
        let rules = policy.Rules()?;
        for (place, rule) in every(&rules)?.iter().enumerate() {
            let about = unfold(&rule.ApplicationName().unwrap_or_default().to_string());
            let named = rule.Name().is_ok_and(|name| name == NAME)
                && rule.Description().is_ok_and(|said| said == ABOUT);
            let ours = same_file(&about, program);
            // What Windows makes when its question is answered with no, and nothing narrower that
            // someone wrote themselves.
            let refuses = rule.Enabled().is_ok_and(|on| on.as_bool())
                && read(rule).is_ok_and(|rule| {
                    let every = |said: &str| ["", "*"].contains(&said);
                    !rule.allows
                        && !rule.narrow
                        && rule.protocol == TCP
                        && every(&rule.ports)
                        && every(&rule.from)
                });
            // A former copy of the program, moved or deleted since.
            let gone = named && !about.is_empty() && !Path::new(&about).exists();
            if ours && (named || refuses) || gone {
                // Rules are removed by a name that others may have, so this one gets its own.
                let name = BSTR::from(format!("{NAME} {place} {}", std::process::id()));
                rule.SetName(&name)?;
                rules.Remove(&name)?;
            }
        }
        let rule: INetFwRule = CoCreateInstance(&NetFwRule, None, CLSCTX_INPROC_SERVER)?;
        rule.SetName(&BSTR::from(NAME))?;
        rule.SetDescription(&BSTR::from(ABOUT))?;
        rule.SetApplicationName(&BSTR::from(program))?;
        rule.SetProtocol(TCP)?;
        rule.SetLocalPorts(&BSTR::from(port.to_string()))?;
        rule.SetDirection(NET_FW_RULE_DIR_IN)?;
        rule.SetProfiles(NET_FW_PROFILE2_ALL.0)?;
        rule.SetAction(NET_FW_ACTION_ALLOW)?;
        rule.SetEnabled(true.into())?;
        rules.Add(&rule)
    }
}
