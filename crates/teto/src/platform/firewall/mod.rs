//! The system's firewall: whether it lets people reach a session of this program, and the one
//! rule that makes it.
//!
//! Only Windows is read and changed. A rule asks for an administrator, so the program starts
//! itself once more with [`ALLOW`], Windows asks the user about it, and that copy adds the rule
//! and ends: nothing else ever runs with those rights.

#[cfg(not(windows))]
mod unsupported;
#[cfg(windows)]
mod windows;

#[cfg(not(windows))]
use unsupported as system;
#[cfg(windows)]
use windows as system;

/// The argument the program is started with to add the rule, before the port.
pub const ALLOW: &str = "--allow-in-firewall";
/// The name of the rule, as Windows lists it.
#[cfg(windows)]
const NAME: &str = "Teto";
/// What the rule says of itself, which tells it from one the user made under the same name.
#[cfg(windows)]
const ABOUT: &str = "Lets friends reach a session of Teto while one is open.";
/// The ports a session may use: below them, a system keeps them for itself.
pub const PORTS: std::ops::RangeInclusive<u16> = 1024..=65535;

/// Whether the firewall lets others reach this program on `port`, over TCP. `None` when it
/// cannot be told: another system, or a firewall that does not answer. With `far`, others are
/// also people who are not on the same network. It takes a while: not on the UI thread.
pub fn lets_in(port: u16, far: bool) -> Option<bool> {
    system::lets_in(port, far)
}

/// Asks the user, through Windows, for the rule that lets others reach this program on `port`.
/// `false` when they said no. It waits for their answer: not on the UI thread.
pub fn ask(port: u16) -> bool {
    PORTS.contains(&port) && system::ask(port)
}

/// Does what [`ask`] started this program for, when it did: `None` for every ordinary start.
/// The answer is whether the rule is there. Only a port is taken from the arguments, and the
/// rule is about this very program.
pub fn errand(arguments: impl IntoIterator<Item = String>) -> Option<bool> {
    let mut arguments = arguments.into_iter();
    if arguments.next()? != ALLOW {
        return None;
    }
    let port = arguments.next().and_then(|port| port.parse().ok());
    let port = port.filter(|port| PORTS.contains(port) && arguments.next().is_none());
    Some(port.is_some_and(system::allow))
}

/// What a rule for what comes in says, as far as it matters here.
#[cfg(any(windows, test))]
#[derive(Clone, Debug, Default)]
struct Rule {
    allows: bool,
    /// The program it is about, or nothing for every one.
    program: String,
    /// The number of the protocol: 6 is TCP, 256 every one.
    protocol: i32,
    /// The ports it is about, as Windows writes them: `80,1000-2000`, or `*`.
    ports: String,
    /// Who it is about: `*`, `LocalSubnet`, or addresses.
    from: String,
    /// The kinds of networks it is for, a bit each.
    networks: i32,
    /// Whether it is about something narrower that a session never is: a service, an app of the
    /// Store, one card or one of this computer's addresses.
    narrow: bool,
}

#[cfg(any(windows, test))]
const TCP: i32 = 6;
#[cfg(any(windows, test))]
const ANY_PROTOCOL: i32 = 256;

#[cfg(any(windows, test))]
impl Rule {
    fn is_about(&self, program: &str, port: u16, networks: i32) -> bool {
        let ports = self.ports.trim();
        let listed = ports.is_empty()
            || ports.split(',').any(|part| {
                let part = part.trim();
                let (first, last) = part.split_once('-').unwrap_or((part, part));
                part == "*"
                    || matches!((first.trim().parse(), last.trim().parse()),
                        (Ok(first), Ok(last)) if (first..=last).contains(&port))
            });
        (self.program.is_empty() || same_file(&self.program, program))
            && [TCP, ANY_PROTOCOL].contains(&self.protocol)
            && (self.protocol == ANY_PROTOCOL || listed)
            && self.networks & networks != 0
    }

    fn is_for(&self, far: bool) -> bool {
        let anyone = ["", "*", "Any"].contains(&self.from.trim());
        let near = self
            .from
            .split(',')
            .any(|from| from.trim() == "LocalSubnet");
        !self.narrow && (anyone || near && !far)
    }
}

/// Whether the rules let others reach `program` on `port` from every one of `networks`, when what
/// no rule is about is kept out. A rule that keeps out wins over all the others, as in Windows.
#[cfg(any(windows, test))]
fn reached(rules: &[Rule], program: &str, port: u16, networks: i32, far: bool) -> bool {
    let about = || {
        rules
            .iter()
            .filter(|rule| rule.is_about(program, port, networks))
    };
    let kept_out = about().any(|rule| !rule.allows && rule.is_for(far));
    let let_in = about()
        .filter(|rule| rule.allows && rule.is_for(far))
        .fold(0, |seen, rule| seen | rule.networks);
    !kept_out && let_in & networks == networks
}

#[cfg(any(windows, test))]
fn same_file(one: &str, other: &str) -> bool {
    let plain = |path: &str| {
        let path = path.trim().trim_matches('"').replace('/', "\\");
        path.strip_prefix(r"\\?\").unwrap_or(&path).to_lowercase()
    };
    plain(one) == plain(other)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROGRAM: &str = r"C:\Apps\Teto.exe";
    const PORT: u16 = 26386;
    const PRIVATE: i32 = 2;
    const PUBLIC: i32 = 4;

    fn allowing() -> Rule {
        Rule {
            allows: true,
            program: PROGRAM.to_lowercase(),
            protocol: TCP,
            ports: PORT.to_string(),
            from: "*".to_owned(),
            networks: i32::MAX,
            narrow: false,
        }
    }

    fn passes(rules: &[Rule]) -> bool {
        reached(rules, PROGRAM, PORT, PRIVATE, true)
    }

    #[test]
    fn a_rule_counts_only_for_the_program_the_port_and_the_network_it_is_about() {
        assert!(passes(&[allowing()]));
        assert!(!passes(&[]));
        let with = |change: fn(&mut Rule)| {
            let mut rule = allowing();
            change(&mut rule);
            passes(&[rule])
        };
        assert!(
            with(|rule| rule.program.clear()),
            "a rule for the port alone"
        );
        assert!(with(|rule| rule.ports = "80, 26000-27000".to_owned()));
        assert!(with(|rule| rule.ports = "*".to_owned()));
        assert!(with(|rule| rule.protocol = ANY_PROTOCOL));
        assert!(!with(|rule| rule.program = r"C:\Other\Teto.exe".to_owned()));
        assert!(!with(|rule| rule.ports = "26387".to_owned()));
        assert!(!with(|rule| rule.ports = "RPC".to_owned()));
        assert!(!with(|rule| rule.protocol = 17), "UDP");
        assert!(!with(|rule| rule.networks = PUBLIC));
        assert!(!with(|rule| rule.narrow = true));
        assert!(!with(|rule| rule.from = "LocalSubnet".to_owned()));
    }

    #[test]
    fn a_rule_for_the_same_network_lets_in_nobody_from_farther() {
        let near = Rule {
            from: "LocalSubnet".to_owned(),
            ..allowing()
        };
        assert!(reached(
            std::slice::from_ref(&near),
            PROGRAM,
            PORT,
            PRIVATE,
            false
        ));
        assert!(!reached(&[near], PROGRAM, PORT, PRIVATE, true));
    }

    #[test]
    fn a_rule_that_keeps_out_wins_and_every_network_has_to_be_covered() {
        let refusing = Rule {
            allows: false,
            ports: String::new(),
            ..allowing()
        };
        assert!(!passes(&[allowing(), refusing.clone()]));
        let some = Rule {
            from: "203.0.113.0/255.255.255.0".to_owned(),
            ..refusing
        };
        assert!(passes(&[allowing(), some]), "it keeps out others");
        let private = Rule {
            networks: PRIVATE,
            ..allowing()
        };
        let both = PRIVATE | PUBLIC;
        assert!(!reached(
            std::slice::from_ref(&private),
            PROGRAM,
            PORT,
            both,
            true
        ));
        let public = Rule {
            networks: PUBLIC,
            ..allowing()
        };
        assert!(reached(&[private, public], PROGRAM, PORT, both, true));
    }

    #[test]
    #[ignore = "reads the firewall of this computer, and changes nothing in it"]
    fn the_real_firewall_is_read() {
        let start = std::time::Instant::now();
        println!("{:?} after {:?}", lets_in(PORT, true), start.elapsed());
    }

    #[test]
    fn an_errand_takes_a_port_and_nothing_else() {
        let run = |arguments: &[&str]| errand(arguments.iter().map(|text| (*text).to_owned()));
        assert_eq!(run(&[]), None);
        assert_eq!(run(&["--other", "26386"]), None);
        for wrong in [
            &[ALLOW][..],
            &[ALLOW, "80"],
            &[ALLOW, "26386", "more"],
            &[ALLOW, "26386,1-65535"],
            &[ALLOW, "*"],
        ] {
            assert_eq!(run(wrong), Some(false), "{wrong:?}");
        }
    }
}
