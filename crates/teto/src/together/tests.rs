//! The security of a session, tried from outside: over loopback sockets for the host and the
//! guests, and with someone in the middle for the encrypted frames.

use std::net::{IpAddr, Ipv4Addr};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _, DuplexStream, duplex};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tokio::time::{sleep, timeout};

use super::address::Target;
use super::limits::Rate;
use super::protocol::{Bounded, FromGuest, FromHost, VERSION};
use super::secure::{Channel, FRAME, KeyPair, Secret, SecureError};
use super::*;
use crate::domain::watchlist::AnimeIds;

/// Longer than anything here should take.
const SOON: Duration = Duration::from_secs(5);
/// How often the sides speak in these tests.
const BEAT: Duration = Duration::from_millis(50);
const PATIENCE: Duration = Duration::from_secs(1);
/// A whole frame on the wire.
const WIRE: usize = 2 + FRAME;

fn limits() -> Limits {
    let plenty = Rate {
        burst: 1000,
        per_second: 1000.,
    };
    Limits {
        beat: BEAT,
        silence: Duration::from_millis(600),
        handshake: Duration::from_millis(600),
        write: PATIENCE,
        arrivals: plenty,
        arrivals_per_address: plenty,
        messages: plenty,
        ..Limits::default()
    }
}

fn name(text: &str) -> Name {
    Name::new(text).expect("a name")
}

fn loopback() -> PrivateAddr {
    PrivateAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST)).expect("loopback")
}

async fn open(limits: Limits) -> Host {
    Host::open_on(loopback(), 0, name("Host"), limits)
        .await
        .expect("a session")
}

fn link(host: &Host) -> Link {
    host.link().expect("a link")
}

fn moment(paused: bool) -> Moment {
    let ids = AnimeIds {
        mal: Some(1),
        ..AnimeIds::default()
    };
    Moment {
        episode: Episode::new(&ids, Some("Some Show"), 1, 2, 2, false).expect("an episode"),
        position: Duration::from_secs(300),
        paused,
        at: Instant::now(),
    }
}

/// Waits until what `watched` holds is as wanted, and gives it.
async fn until<T: Clone + std::fmt::Debug>(
    watched: &mut watch::Receiver<T>,
    wanted: impl Fn(&T) -> bool,
) -> T {
    if let Ok(found) = timeout(SOON, watched.wait_for(|value| wanted(value))).await {
        return found.expect("still open").clone();
    }
    panic!("never came; it stayed {:?}", watched.borrow())
}

/// Waits for someone of that name to be there and gives who they are.
async fn arrived(host: &Host, called: &str) -> Person {
    let mut people = host.people();
    let found = |people: &Vec<Person>| {
        people
            .iter()
            .find(|person| person.name.as_str() == called)
            .cloned()
    };
    let people = until(&mut people, |people| found(people).is_some()).await;
    found(&people).expect("found")
}

fn is_in(visit: &Visit) -> bool {
    matches!(visit, Visit::In { .. })
}

/// A guest that speaks the protocol by hand, to say what the real one never would.
async fn dial(link: &Link, key: &KeyPair) -> Result<Channel<TcpStream>, SecureError> {
    let stream = TcpStream::connect(link.target()).await.expect("connected");
    Channel::dial(stream, key, link.host, &link.secret, PATIENCE).await
}

async fn enter(link: &Link, key: &KeyPair, called: &str) -> Channel<TcpStream> {
    let mut channel = dial(link, key).await.expect("the handshake");
    let hello = FromGuest::hello(name(called));
    channel.send(&hello).await.expect("sent");
    channel
}

async fn hear(channel: &mut Channel<TcpStream>) -> Result<FromHost, SecureError> {
    timeout(SOON, channel.receive()).await.expect("an answer")
}

/// The first message that is not of the kind sent while waiting or following.
async fn hear_past_beats(channel: &mut Channel<TcpStream>) -> Result<FromHost, SecureError> {
    loop {
        match hear(channel).await {
            Ok(FromHost::Waiting {} | FromHost::Now { .. }) => {}
            other => return other,
        }
    }
}

fn keys() -> KeyPair {
    KeyPair::generate().expect("a key")
}

#[tokio::test]
async fn a_host_and_two_guests_watch_from_one_end_to_the_other() {
    let host = open(limits()).await;
    let text = link(&host).reveal();
    host.share(Some(moment(false)));

    let join = |called: &str| {
        let link = Link::parse(&text).expect("the link reads back");
        Guest::join(link, name(called), limits())
    };
    let (ann, bob) = (join("Ann"), join("Bob"));
    let (mut anns, mut bobs) = (ann.visit(), bob.visit());
    let first = arrived(&host, "Ann").await;
    let second = arrived(&host, "Bob").await;
    assert_eq!((first.place, second.place), (Place::Asking, Place::Asking));

    assert!(host.accept(first.id));
    let seen = until(&mut anns, |visit| {
        matches!(visit, Visit::In { now: Some(_), .. })
    })
    .await;
    let Visit::In {
        host: called,
        now: Some(now),
        control: Control::Ask,
    } = seen
    else {
        unreachable!("just waited for it");
    };
    assert_eq!(called.as_str(), "Host");
    assert!(now.episode.same(&moment(false).episode));
    assert_eq!(now.episode.title(), Some("Some Show"));
    let position = now.position_at(Instant::now());
    assert!(position >= Duration::from_secs(300) && position < Duration::from_secs(305));

    // Letting one in lets in no one else, however long it lasts.
    sleep(BEAT * 6).await;
    assert_eq!(*bobs.borrow(), Visit::Waiting);
    assert!(host.accept(second.id));
    until(&mut bobs, is_in).await;

    ann.report(Standing::InStep);
    bob.report(Standing::OtherEpisode);
    let mut people = host.people();
    until(&mut people, |people| {
        let places: Vec<Place> = people.iter().map(|person| person.place).collect();
        places
            == [
                Place::In(Standing::InStep),
                Place::In(Standing::OtherEpisode),
            ]
    })
    .await;

    host.share(Some(moment(true)));
    for visits in [&mut anns, &mut bobs] {
        until(
            visits,
            |visit| matches!(visit, Visit::In { now: Some(now), .. } if now.paused),
        )
        .await;
    }
    host.share(None);
    until(&mut anns, |visit| {
        matches!(visit, Visit::In { now: None, .. })
    })
    .await;

    // Someone who leaves is no longer there.
    drop(bob);
    until(&mut people, |people| people.len() == 1).await;

    let port = link(&host).target();
    host.end();
    until(&mut anns, |visit| {
        *visit == Visit::Over(End::Told(Farewell::Ended))
    })
    .await;
    assert!(!*host.running().borrow());
    // The port is closed with the session.
    let mut closed = false;
    for _ in 0..50 {
        closed = TcpStream::connect(port).await.is_err();
        if closed {
            break;
        }
        sleep(BEAT).await;
    }
    assert!(closed);
    assert!(host.link().is_none());
}

#[tokio::test]
async fn someone_who_waits_hears_only_that_they_wait() {
    let host = open(limits()).await;
    host.share(Some(moment(false)));
    let mut channel = enter(&link(&host), &keys(), "Ann").await;
    for _ in 0..8 {
        host.share(Some(moment(true)));
        let report = FromGuest::Report {
            standing: Standing::InStep,
        };
        channel.send(&report).await.expect("sent");
        assert_eq!(hear(&mut channel).await, Ok(FromHost::Waiting {}));
    }
    // And their reports change nothing of what the host sees.
    assert_eq!(arrived(&host, "Ann").await.place, Place::Asking);
}

#[tokio::test]
async fn the_wrong_secret_gets_no_answer_and_the_wrong_host_gets_no_guest() {
    let host = open(limits()).await;
    let good = link(&host);
    let other = Link {
        secret: Secret::random().expect("random bytes"),
        ..good.clone()
    };
    let mut visits = Guest::join(other.clone(), name("Ann"), limits());
    until(&mut visits.visit(), |visit| {
        *visit == Visit::Over(End::LinkRefused)
    })
    .await;

    // Not one byte comes back.
    let mut stream = TcpStream::connect(good.target()).await.expect("connected");
    let (near, mut far) = duplex(4096);
    let key = keys();
    let shake = Channel::dial(near, &key, other.host, &other.secret, PATIENCE);
    let mut first = [0; 50];
    tokio::select! {
        _ = shake => panic!("nobody answered this handshake"),
        read = far.read_exact(&mut first) => { read.expect("the first step"); }
    }
    stream.write_all(&first).await.expect("sent");
    let mut back = Vec::new();
    let _ = timeout(SOON, stream.read_to_end(&mut back)).await;
    assert!(back.is_empty());

    // Someone with the secret but not the host's key cannot pose as the host.
    let listener = TcpListener::bind(good.target().ip().to_string() + ":0")
        .await
        .expect("a listener");
    let fake = Link {
        port: listener.local_addr().expect("its address").port(),
        ..good.clone()
    };
    let poser = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.expect("a guest");
        Channel::accept(stream, &keys(), &good.secret, PATIENCE)
            .await
            .map(|_| ())
    });
    visits = Guest::join(fake, name("Ann"), limits());
    until(&mut visits.visit(), |visit| {
        *visit == Visit::Over(End::LinkRefused)
    })
    .await;
    assert!(poser.await.expect("no panic").is_err());
    assert!(host.people().borrow().is_empty());
}

#[tokio::test]
async fn a_replaced_link_opens_nothing_and_an_expired_one_only_to_people_already_in() {
    let host = open(limits()).await;
    let old = link(&host);
    let ann = Guest::join(old.clone(), name("Ann"), limits());
    host.accept(arrived(&host, "Ann").await.id);
    until(&mut ann.visit(), is_in).await;
    host.renew_link();
    assert_ne!(link(&host), old);
    let late = Guest::join(old, name("Late"), limits());
    until(&mut late.visit(), |visit| {
        *visit == Visit::Over(End::Told(Farewell::Expired))
    })
    .await;
    // Replacing the link did not put out who was in.
    sleep(BEAT * 4).await;
    assert!(is_in(&ann.visit().borrow()));

    let host = open(Limits {
        link: Duration::from_millis(400),
        ..limits()
    })
    .await;
    let link = link(&host);
    assert!(host.link_open());
    let key = keys();
    let mut channel = enter(&link, &key, "Ann").await;
    host.accept(arrived(&host, "Ann").await.id);
    hear(&mut channel).await.expect("let in");
    sleep(Duration::from_millis(500)).await;
    assert!(!host.link_open());
    let expired = Ok(FromHost::Bye {
        reason: Farewell::Expired,
    });
    let mut late = enter(&link, &keys(), "Late").await;
    assert_eq!(hear(&mut late).await, expired);

    // The same key comes back without asking; its cut connection is gone.
    drop(channel);
    let mut channel = enter(&link, &key, "Ann").await;
    let welcome = hear(&mut channel).await;
    assert!(
        matches!(welcome, Ok(FromHost::Welcome { .. })),
        "{welcome:?}"
    );
    assert_eq!(host.people().borrow().len(), 1);

    // So it does once the link was replaced, more than once, and nobody else with it.
    host.renew_link();
    host.renew_link();
    drop(channel);
    let mut channel = enter(&link, &key, "Ann").await;
    let welcome = hear(&mut channel).await;
    assert!(
        matches!(welcome, Ok(FromHost::Welcome { .. })),
        "{welcome:?}"
    );
    let mut late = enter(&link, &keys(), "Late").await;
    assert_eq!(hear(&mut late).await, expired);
    // Someone put out takes the former links with them.
    let ann = host.people().borrow()[0].id;
    assert!(host.remove(ann));
    let stream = TcpStream::connect(link.target()).await.expect("the port");
    let refused = Channel::dial(stream, &keys(), link.host, &link.secret, PATIENCE).await;
    assert!(refused.is_err());
}

#[tokio::test]
async fn someone_removed_cannot_come_back() {
    let host = open(limits()).await;
    let old = link(&host);
    let ann = Guest::join(old.clone(), name("Ann"), limits());
    let bob_key = keys();
    let mut bob = enter(&old, &bob_key, "Bob").await;
    host.accept(arrived(&host, "Ann").await.id);
    let bob_id = arrived(&host, "Bob").await.id;
    host.accept(bob_id);
    until(&mut ann.visit(), is_in).await;
    until(&mut host.people(), |people| {
        people.iter().all(|person| person.place != Place::Asking)
    })
    .await;

    host.remove(bob_id);
    let mut last = hear(&mut bob).await;
    while matches!(
        last,
        Ok(FromHost::Waiting {} | FromHost::Welcome { .. } | FromHost::Now { .. })
    ) {
        last = hear(&mut bob).await;
    }
    let removed = Ok(FromHost::Bye {
        reason: Farewell::Removed,
    });
    assert_eq!(last, removed);
    assert_eq!(hear(&mut bob).await, Err(SecureError::Closed));

    // Not with what they have, under this key or another.
    assert!(dial(&old, &bob_key).await.is_err());
    assert!(dial(&old, &keys()).await.is_err());
    // Not even with the new link, under the key they were known by.
    let mut again = enter(&link(&host), &bob_key, "Someone else").await;
    let refused = Ok(FromHost::Bye {
        reason: Farewell::Refused,
    });
    assert_eq!(hear(&mut again).await, refused);
    assert_eq!(host.people().borrow().len(), 1);
    assert!(is_in(&ann.visit().borrow()));
}

#[tokio::test]
async fn someone_refused_is_told_and_their_key_is_not_heard_again() {
    let host = open(limits()).await;
    let link = link(&host);
    let key = keys();
    let mut channel = enter(&link, &key, "Ann").await;
    host.refuse(arrived(&host, "Ann").await.id);
    let refused = Ok(FromHost::Bye {
        reason: Farewell::Refused,
    });
    assert_eq!(hear_past_beats(&mut channel).await, refused);
    let mut again = enter(&link, &key, "Ann").await;
    assert_eq!(hear(&mut again).await, refused);
    assert!(host.people().borrow().is_empty());
}

#[tokio::test]
async fn someone_nobody_answers_does_not_wait_for_ever() {
    let host = open(Limits {
        answer: Duration::from_millis(300),
        ..limits()
    })
    .await;
    let ann = Guest::join(link(&host), name("Ann"), limits());
    until(&mut ann.visit(), |visit| {
        *visit == Visit::Over(End::Told(Farewell::Refused))
    })
    .await;
    until(&mut host.people(), Vec::is_empty).await;
}

/// Carries what goes through it to `to`, until it is told to cut.
async fn cable(listener: TcpListener, to: std::net::SocketAddr, mut cut: watch::Receiver<u32>) {
    loop {
        let Ok((mut near, _)) = listener.accept().await else {
            return;
        };
        let Ok(mut far) = TcpStream::connect(to).await else {
            continue;
        };
        cut.mark_unchanged();
        tokio::select! {
            _ = tokio::io::copy_bidirectional(&mut near, &mut far) => {}
            _ = cut.changed() => {}
        }
    }
}

#[tokio::test]
async fn a_guest_whose_connection_is_cut_comes_back_without_asking() {
    let host = open(limits()).await;
    let good = link(&host);
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a listener");
    let through = Link {
        port: listener.local_addr().expect("its address").port(),
        ..good.clone()
    };
    let (cutter, cut) = watch::channel(0);
    let cable = tokio::spawn(cable(listener, good.target(), cut));
    let ann = Guest::join(through, name("Ann"), limits());
    let first = arrived(&host, "Ann").await.id;
    host.accept(first);
    let mut visits = ann.visit();
    until(&mut visits, is_in).await;

    cutter.send_replace(1);
    until(&mut visits, |visit| *visit == Visit::ComingBack).await;
    until(&mut visits, is_in).await;
    let back = arrived(&host, "Ann").await;
    assert_ne!(back.id, first);
    assert!(matches!(back.place, Place::In(_)));
    cable.abort();
}

#[tokio::test]
async fn too_many_connections_people_and_guests_are_refused() {
    let host = open(Limits {
        connections: 2,
        ..limits()
    })
    .await;
    let target = link(&host).target();
    // Two that say nothing take both places, a third is closed at once.
    let silent = [
        TcpStream::connect(target).await.expect("connected"),
        TcpStream::connect(target).await.expect("connected"),
    ];
    sleep(BEAT).await;
    let start = Instant::now();
    let mut third = TcpStream::connect(target).await.expect("connected");
    let read = timeout(SOON, third.read(&mut [0; 8]))
        .await
        .expect("closed");
    assert!(matches!(read, Ok(0) | Err(_)));
    assert!(start.elapsed() < limits().handshake);
    // Saying nothing does not keep a place.
    sleep(limits().handshake).await;
    let ann = Guest::join(link(&host), name("Ann"), limits());
    until(&mut ann.visit(), |visit| *visit == Visit::Waiting).await;
    drop(silent);

    let host = open(Limits {
        waiting: 1,
        guests: 1,
        ..limits()
    })
    .await;
    let link = link(&host);
    let full = |visit: &Visit| *visit == Visit::Over(End::Told(Farewell::Full));
    let ann = Guest::join(link.clone(), name("Ann"), limits());
    let first = arrived(&host, "Ann").await.id;
    let bob = Guest::join(link.clone(), name("Bob"), limits());
    until(&mut bob.visit(), full).await;
    assert!(host.accept(first));
    until(&mut ann.visit(), is_in).await;
    let _cid = Guest::join(link, name("Cid"), limits());
    let second = arrived(&host, "Cid").await.id;
    assert!(!host.accept(second));
    assert_eq!(arrived(&host, "Cid").await.place, Place::Asking);
}

#[tokio::test]
async fn garbage_on_the_port_gets_no_answer_and_changes_nothing() {
    let host = open(limits()).await;
    let link = link(&host);
    let mut noise = vec![0; 4096];
    getrandom::fill(&mut noise).expect("random bytes");
    let mut right_length = noise.clone();
    right_length[..2].copy_from_slice(&48u16.to_be_bytes());
    for garbage in [
        &b"GET / HTTP/1.1\r\n\r\n"[..],
        &[0; 64],
        &[0xff; 4096],
        &noise,
        &right_length,
        &right_length[..20],
    ] {
        let mut stream = TcpStream::connect(link.target()).await.expect("connected");
        let _ = stream.write_all(garbage).await;
        let mut back = Vec::new();
        let _ = timeout(SOON, stream.read_to_end(&mut back)).await;
        assert!(back.is_empty());
    }
    assert!(host.people().borrow().is_empty());
    let ann = Guest::join(link, name("Ann"), limits());
    until(&mut ann.visit(), |visit| *visit == Visit::Waiting).await;
}

#[tokio::test]
async fn an_address_that_insists_is_closed_without_an_answer() {
    let host = open(Limits {
        arrivals_per_address: Rate {
            burst: 2,
            per_second: 0.,
        },
        ..limits()
    })
    .await;
    let link = link(&host);
    assert!(dial(&link, &keys()).await.is_ok());
    assert!(dial(&link, &keys()).await.is_ok());
    assert!(dial(&link, &keys()).await.is_err());
}

#[tokio::test]
async fn someone_who_floods_or_says_nothing_is_dropped() {
    let host = open(Limits {
        messages: Rate {
            burst: 5,
            per_second: 1.,
        },
        ..limits()
    })
    .await;
    let mut noisy = enter(&link(&host), &keys(), "Noisy").await;
    host.accept(arrived(&host, "Noisy").await.id);
    let report = FromGuest::Report {
        standing: Standing::InStep,
    };
    for _ in 0..50 {
        if noisy.send(&report).await.is_err() {
            break;
        }
    }
    until(&mut host.people(), Vec::is_empty).await;

    let _silent = enter(&link(&host), &keys(), "Silent").await;
    arrived(&host, "Silent").await;
    until(&mut host.people(), Vec::is_empty).await;
}

#[tokio::test]
async fn a_guest_that_speaks_another_way_is_dropped() {
    let host = open(limits()).await;
    let link = link(&host);
    let other_version = FromGuest::Hello {
        version: Bounded::clamped(u64::from(VERSION) + 1),
        name: name("Ann"),
    };
    let not_a_greeting = FromGuest::Report {
        standing: Standing::InStep,
    };
    for first in [other_version, not_a_greeting] {
        let mut channel = dial(&link, &keys()).await.expect("the handshake");
        channel.send(&first).await.expect("sent");
        assert!(hear(&mut channel).await.is_err());
    }
    // A command, or a message only a host has. Each comes under a name of their own, since the
    // one of someone just cut off is kept for them.
    let now = serde_json::json!({ "now": { "playing": null } });
    let hello = serde_json::to_value(FromGuest::hello(name("Ann"))).expect("JSON");
    let server = serde_json::json!({ "report": { "standing": "in_step", "server": "x" } });
    for (called, message) in [
        ("Ann", serde_json::json!({ "seek": { "position_ms": 1 } })),
        ("Bob", now),
        ("Cid", server),
        ("Dan", hello),
    ] {
        let mut channel = enter(&link, &keys(), called).await;
        host.accept(arrived(&host, called).await.id);
        channel.send(&message).await.expect("sent");
        loop {
            match hear(&mut channel).await {
                Ok(_) => {}
                Err(error) => break assert_eq!(error, SecureError::Closed),
            }
        }
        until(&mut host.people(), Vec::is_empty).await;
    }
}

#[tokio::test]
async fn a_host_that_speaks_out_of_turn_is_left() {
    let now = || FromHost::Now {
        playing: None,
        control: Control::Ask,
    };
    let welcome = || FromHost::Welcome { name: name("Host") };
    for said in [
        vec![now()],
        vec![welcome(), welcome()],
        vec![welcome(), FromHost::Waiting {}],
    ] {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a listener");
        let key = keys();
        let secret = Secret::random().expect("random bytes");
        let link = Link {
            address: Target::Private(loopback()),
            port: listener.local_addr().expect("its address").port(),
            host: key.public,
            secret: secret.clone(),
        };
        let guest = Guest::join(link, name("Ann"), limits());
        let (stream, _) = listener.accept().await.expect("a guest");
        let mut channel = Channel::accept(stream, &key, &secret, PATIENCE)
            .await
            .expect("the handshake");
        for message in said {
            channel.send(&message).await.expect("sent");
        }
        until(&mut guest.visit(), |visit| {
            *visit == Visit::Over(End::Confused)
        })
        .await;
    }
}

/// A guest by hand who was let in, past the greeting.
async fn let_in(host: &Host, key: &KeyPair, called: &str) -> (Channel<TcpStream>, GuestId) {
    let mut channel = enter(&link(host), key, called).await;
    let id = arrived(host, called).await.id;
    assert!(host.accept(id));
    while !matches!(hear(&mut channel).await, Ok(FromHost::Now { .. })) {}
    (channel, id)
}

async fn ask(channel: &mut Channel<TcpStream>, wish: &Moment) {
    let playing = wish.sent(Instant::now()).expect("recent");
    channel
        .send(&FromGuest::Ask {
            number: Bounded::clamped(7),
            playing,
        })
        .await
        .expect("sent");
}

/// The answer to a wish, or `None` when nothing but the usual comes for a while.
async fn answer(channel: &mut Channel<TcpStream>) -> Option<bool> {
    let heard = async {
        loop {
            match hear(channel).await {
                Ok(FromHost::Now { .. }) => {}
                Ok(FromHost::Answer { number, accepted }) => {
                    assert_eq!(number.get(), 7);
                    return accepted;
                }
                other => panic!("not an answer: {other:?}"),
            }
        }
    };
    timeout(BEAT * 5, heard).await.ok()
}

fn wished(number: u32, moment: Moment) -> Wished {
    Wished { number, moment }
}

fn answered(number: u32, accepted: bool) -> Option<Answer> {
    Some(Answer { number, accepted })
}

/// The wish that waits for the host from the first person there.
async fn pending(host: &Host) -> (GuestId, Wish) {
    let people = until(&mut host.people(), |people| {
        people.first().is_some_and(|person| person.wish.is_some())
    })
    .await;
    (people[0].id, people[0].wish.clone().expect("a wish"))
}

fn elsewhere() -> Moment {
    let ids = AnimeIds {
        mal: Some(1),
        ..AnimeIds::default()
    };
    Moment {
        episode: Episode::new(&ids, None, 1, 3, 3, false).expect("an episode"),
        ..moment(true)
    }
}

#[tokio::test]
async fn a_wish_waits_for_the_host_and_only_who_wished_hears_of_it() {
    // Bob says nothing for longer than someone may elsewhere.
    let host = open(Limits {
        silence: SOON,
        ..limits()
    })
    .await;
    host.share(Some(moment(false)));
    let ann = Guest::join(link(&host), name("Ann"), limits());
    let first = arrived(&host, "Ann").await.id;
    assert!(host.accept(first));
    until(&mut ann.visit(), is_in).await;
    let (mut bob, _) = let_in(&host, &keys(), "Bob").await;
    let (mut granted, mut answers) = (host.granted(), ann.answers());

    let wish = Moment {
        position: Duration::from_secs(754),
        ..moment(true)
    };
    ann.report(Standing::OnTheirOwn);
    ann.wish(wished(1, wish.clone()));
    let (_, first_wish) = pending(&host).await;
    let seen = &first_wish.moment;
    assert_eq!((seen.position, seen.paused), (wish.position, true));
    // Nothing happens on its own, however long the host takes.
    assert_eq!(answer(&mut bob).await, None);
    assert!(granted.borrow().is_none() && answers.borrow().is_none());

    assert!(host.grant(first, first_wish.id));
    let given = until(&mut granted, Option::is_some).await.expect("granted");
    assert_eq!((given.name.as_str(), given.answered), ("Ann", true));
    assert_eq!(given.moment.position, wish.position);
    // The yes comes once the host is there, and where they are comes before it.
    sleep(BEAT * 2).await;
    assert!(answers.borrow().is_none());
    host.share(Some(given.moment.clone()));
    host.carried(given.turn, true);
    until(&mut answers, |answers| *answers == answered(1, true)).await;
    let there = |visit: &Visit| matches!(visit, Visit::In { now: Some(now), .. } if now.paused && now.position == wish.position);
    assert!(there(&ann.visit().borrow()));
    assert_eq!(answer(&mut bob).await, None);
    assert!(!host.grant(first, first_wish.id), "it is granted once");

    ann.wish(wished(2, wish.clone()));
    let (_, second_wish) = pending(&host).await;
    // One reading that failed does not take it back.
    ann.report(Standing::NothingPlaying);
    until(&mut host.people(), |people| {
        people[0].place == Place::In(Standing::NothingPlaying)
    })
    .await;
    assert!(host.people().borrow()[0].wish.is_some());
    host.decline(first, second_wish.id);
    until(&mut answers, |answers| *answers == answered(2, false)).await;
    assert!(!host.grant(first, second_wish.id));

    // Together again, they wish nothing any more.
    ann.wish(wished(3, wish));
    until(&mut host.people(), |people| people[0].wish.is_some()).await;
    ann.report(Standing::InStep);
    until(&mut host.people(), |people| people[0].wish.is_none()).await;
}

#[tokio::test]
async fn anyone_may_only_when_the_host_said_so_and_until_they_say_otherwise() {
    let host = open(limits()).await;
    host.share(Some(moment(false)));
    let ann = Guest::join(link(&host), name("Ann"), limits());
    host.accept(arrived(&host, "Ann").await.id);
    let told = |wanted: Control| move |visit: &Visit| matches!(visit, Visit::In { control, .. } if *control == wanted);
    until(&mut ann.visit(), told(Control::Ask)).await;
    host.set_control(Control::Anyone);
    until(&mut ann.visit(), told(Control::Anyone)).await;
    let mut granted = host.granted();
    ann.wish(wished(1, moment(true)));
    let given = until(&mut granted, Option::is_some).await.expect("granted");
    assert!(!given.answered && given.moment.paused);
    host.carried(given.turn, true);
    until(&mut ann.answers(), |answers| *answers == answered(1, true)).await;
    assert!(host.people().borrow()[0].wish.is_none());

    host.set_control(Control::Ask);
    until(&mut ann.visit(), told(Control::Ask)).await;
    granted.mark_unchanged();
    ann.wish(wished(2, moment(false)));
    until(&mut host.people(), |people| people[0].wish.is_some()).await;
    assert!(!granted.has_changed().expect("open"));
}

#[tokio::test]
async fn a_wish_nobody_may_make_is_refused() {
    let host = open(Limits {
        wish: BEAT * 6,
        ..limits()
    })
    .await;
    host.set_control(Control::Anyone);
    // Someone who waits is not even answered, whatever anyone may do.
    let mut waiting = enter(&link(&host), &keys(), "Early").await;
    arrived(&host, "Early").await;
    ask(&mut waiting, &moment(true)).await;
    assert!(hear_past_beats(&mut waiting).await.is_err());

    // The host plays nothing, then something else.
    let (mut ann, id) = let_in(&host, &keys(), "Ann").await;
    ask(&mut ann, &moment(true)).await;
    assert_eq!(answer(&mut ann).await, Some(false));
    host.share(Some(moment(false)));
    ask(&mut ann, &elsewhere()).await;
    assert_eq!(answer(&mut ann).await, Some(false));
    assert!(host.granted().borrow().is_none());

    // One nobody answers is told no, and one about an episode the host left is not granted.
    host.set_control(Control::Ask);
    ask(&mut ann, &moment(true)).await;
    until(&mut host.people(), |people| people[0].wish.is_some()).await;
    until(&mut host.people(), |people| people[0].wish.is_none()).await;
    assert_eq!(answer(&mut ann).await, Some(false));
    let host_left = open(limits()).await;
    host_left.share(Some(moment(false)));
    let (mut bob, bob_id) = let_in(&host_left, &keys(), "Bob").await;
    ask(&mut bob, &moment(true)).await;
    let (_, bobs) = pending(&host_left).await;
    host_left.share(Some(elsewhere()));
    assert!(!host_left.grant(bob_id, bobs.id));
    assert_eq!(answer(&mut bob).await, Some(false));
    assert!(host_left.granted().borrow().is_none());

    ask(&mut ann, &moment(true)).await;
    let (_, last) = pending(&host).await;
    assert!(host.remove(id));
    assert!(!host.grant(id, last.id));
}

#[tokio::test]
async fn wishes_are_counted_by_person_and_over_all_and_coming_back_resets_nothing() {
    let slow = |burst| Rate {
        burst,
        per_second: 0.,
    };
    let host = open(Limits {
        wishes: slow(2),
        granted: slow(3),
        ..limits()
    })
    .await;
    host.share(Some(moment(false)));
    host.set_control(Control::Anyone);
    let key = keys();
    let (mut ann, _) = let_in(&host, &key, "Ann").await;
    let turn = || {
        host.granted()
            .borrow()
            .as_ref()
            .map_or(0, |given| given.turn)
    };
    // One too many is late, and nobody is told no: it would be done as soon as it may.
    for expected in [1, 2, 2] {
        ask(&mut ann, &moment(true)).await;
        assert_eq!(answer(&mut ann).await, None);
        assert_eq!(turn(), expected);
    }
    drop(ann);
    let mut ann = enter(&link(&host), &key, "Ann").await;
    while !matches!(hear(&mut ann).await, Ok(FromHost::Now { .. })) {}
    ask(&mut ann, &moment(true)).await;
    assert_eq!(answer(&mut ann).await, None);
    assert_eq!(turn(), 2);

    // One is left for everyone else together.
    let (mut bob, _) = let_in(&host, &keys(), "Bob").await;
    for expected in [3, 3] {
        ask(&mut bob, &moment(true)).await;
        assert_eq!(answer(&mut bob).await, None);
        assert_eq!(turn(), expected);
    }
}

#[tokio::test]
async fn a_change_of_who_decides_takes_along_what_waits() {
    let host = open(limits()).await;
    host.share(Some(moment(false)));
    let (mut ann, _) = let_in(&host, &keys(), "Ann").await;
    let (mut bob, _) = let_in(&host, &keys(), "Bob").await;
    let mut people = host.people();
    let waits = |people: &[Person]| people.iter().filter(|person| person.wish.is_some()).count();
    ask(&mut ann, &moment(true)).await;
    until(&mut people, |people| waits(people) == 1).await;
    let bobs = Moment {
        position: Duration::from_secs(700),
        ..moment(false)
    };
    ask(&mut bob, &bobs).await;
    until(&mut people, |people| waits(people) == 2).await;

    // Both are done, the last one last, and nothing is left to answer.
    host.set_control(Control::Anyone);
    assert_eq!(waits(&people.borrow()), 0);
    let given = host.granted().borrow().clone().expect("granted");
    assert_eq!((given.name.as_str(), given.answered), ("Bob", false));
    assert_eq!(given.moment.position, bobs.position);
    host.carried(given.turn, true);
    assert_eq!(answer(&mut ann).await, Some(true));
    assert_eq!(answer(&mut bob).await, Some(true));

    // And asked again from then on, as many times as it changes.
    for _ in 0..3 {
        host.set_control(Control::Ask);
        ask(&mut ann, &moment(true)).await;
        until(&mut people, |people| waits(people) == 1).await;
        host.set_control(Control::Anyone);
        assert_eq!(waits(&people.borrow()), 0);
    }
}

#[tokio::test]
async fn someone_who_presses_again_and_again_ends_where_they_stopped() {
    let host = open(Limits {
        wishes: Rate {
            burst: 2,
            per_second: 4.,
        },
        ..limits()
    })
    .await;
    host.share(Some(moment(false)));
    for control in [Control::Anyone, Control::Ask] {
        host.set_control(control);
        let ann = Guest::join(link(&host), name("Ann"), limits());
        let id = arrived(&host, "Ann").await.id;
        host.accept(id);
        until(&mut ann.visit(), is_in).await;
        for number in 1..=9 {
            ann.wish(wished(number, moment(number % 2 == 1)));
            sleep(Duration::from_millis(10)).await;
        }
        let last = match control {
            Control::Anyone => {
                let mut granted = host.granted();
                let last = |given: &Option<Granted>| given.as_ref().is_some_and(|g| g.turn >= 3);
                until(&mut granted, last).await.expect("granted")
            }
            Control::Ask => {
                sleep(Duration::from_millis(600)).await;
                let (id, wish) = pending(&host).await;
                assert!(host.grant(id, wish.id));
                host.granted().borrow().clone().expect("granted")
            }
        };
        assert!(last.moment.paused, "the ninth press was a pause");
        assert!(ann.answers().borrow().is_none(), "nobody was told no");
        host.carried(last.turn, true);
        until(&mut ann.answers(), |answers| *answers == answered(9, true)).await;
        host.remove(id);
    }
}

#[tokio::test]
async fn every_session_is_on_the_same_port_and_a_second_one_is_told_so() {
    // Another copy of the app may be hosting on this computer.
    let first = Host::open_on(loopback(), PORT, name("Host"), limits()).await;
    let Ok(first) = first else {
        assert_eq!(first.err(), Some(OpenError::PortTaken));
        return;
    };
    assert_eq!(link(&first).target().port(), PORT);
    let ann = Guest::join(link(&first), name("Ann"), limits());
    first.accept(arrived(&first, "Ann").await.id);
    until(&mut ann.visit(), is_in).await;
    let second = Host::open_on(loopback(), PORT, name("Other"), limits()).await;
    assert_eq!(second.err(), Some(OpenError::PortTaken));
    // It is free again as soon as the session ends, whoever was in it.
    first.end();
    let again = Host::open_on(loopback(), PORT, name("Host"), limits()).await;
    assert_eq!(link(&again.expect("the port")).target().port(), PORT);
}

#[tokio::test]
async fn an_answer_nobody_waits_for_or_before_being_let_in_changes_nothing() {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a listener");
    let key = keys();
    let secret = Secret::random().expect("random bytes");
    let link = Link {
        address: Target::Private(loopback()),
        port: listener.local_addr().expect("its address").port(),
        host: key.public,
        secret: secret.clone(),
    };
    let guest = Guest::join(link, name("Ann"), limits());
    let (stream, _) = listener.accept().await.expect("a guest");
    let mut channel = Channel::accept(stream, &key, &secret, PATIENCE)
        .await
        .expect("the handshake");
    let yes = FromHost::Answer {
        number: Bounded::clamped(1),
        accepted: true,
    };
    channel.send(&yes).await.expect("sent");
    until(&mut guest.visit(), |visit| {
        *visit == Visit::Over(End::Confused)
    })
    .await;
}

#[tokio::test]
async fn a_yes_is_only_to_the_wish_that_was_read() {
    let host = open(limits()).await;
    host.share(Some(moment(false)));
    let (mut ann, id) = let_in(&host, &keys(), "Ann").await;
    ask(&mut ann, &moment(true)).await;
    let (_, read) = pending(&host).await;
    // Swapped under the host's finger for the end of the episode.
    let end = Moment {
        position: Duration::from_secs(86_000),
        ..moment(false)
    };
    ask(&mut ann, &end).await;
    let swapped = |people: &Vec<Person>| {
        let wish = people[0].wish.as_ref();
        wish.is_some_and(|wish| wish.id != read.id)
    };
    until(&mut host.people(), swapped).await;
    assert!(!host.grant(id, read.id));
    host.decline(id, read.id);
    assert!(host.granted().borrow().is_none());
    assert!(host.people().borrow()[0].wish.is_some());
}

#[tokio::test]
async fn someone_let_in_keeps_the_name_they_were_let_in_under() {
    let host = open(limits()).await;
    let (link, mallory, ann) = (link(&host), keys(), keys());
    let (one, _) = let_in(&host, &mallory, "Mallory").await;
    let (two, _) = let_in(&host, &ann, "Ann").await;
    drop((one, two));
    until(&mut host.people(), Vec::is_empty).await;
    let _one = enter(&link, &mallory, "Ann").await;
    arrived(&host, "Mallory").await;
    // The name of someone cut off stays theirs, however it is written, and so does the host's.
    let _three = enter(&link, &keys(), "ANN").await;
    arrived(&host, "(2) ANN").await;
    let _four = enter(&link, &keys(), "host").await;
    arrived(&host, "(2) host").await;
    let _five = enter(&link, &keys(), "(2) Bob (you)").await;
    arrived(&host, "2 Bob you").await;
    let _two = enter(&link, &ann, "Ann").await;
    arrived(&host, "Ann").await;
}

#[tokio::test]
async fn someone_cut_off_can_still_be_put_out_by_what_was_on_screen() {
    for back in [false, true] {
        let host = open(limits()).await;
        let (old, key) = (link(&host), keys());
        let (channel, seen) = let_in(&host, &key, "Ann").await;
        drop(channel);
        until(&mut host.people(), Vec::is_empty).await;
        if back {
            let _here = enter(&old, &key, "Ann").await;
            assert_ne!(arrived(&host, "Ann").await.id, seen);
        }
        assert!(host.remove(seen));
        until(&mut host.people(), Vec::is_empty).await;
        assert_ne!(link(&host), old);
        let mut again = enter(&link(&host), &key, "Ann").await;
        let refused = Ok(FromHost::Bye {
            reason: Farewell::Refused,
        });
        assert_eq!(hear(&mut again).await, refused);
        assert!(!host.remove(seen), "nobody of that id is left");
    }
}

#[tokio::test]
async fn coming_back_without_asking_is_only_for_a_while() {
    let host = open(Limits {
        back: BEAT * 4,
        ..limits()
    })
    .await;
    let key = keys();
    let (channel, _) = let_in(&host, &key, "Ann").await;
    drop(channel);
    until(&mut host.people(), Vec::is_empty).await;
    sleep(BEAT * 5).await;
    let _late = enter(&link(&host), &key, "Ann").await;
    until(&mut host.people(), |people| {
        people
            .first()
            .is_some_and(|person| person.place == Place::Asking)
    })
    .await;
}

#[tokio::test]
async fn whoever_asks_with_a_link_goes_with_it() {
    let host = open(limits()).await;
    let (_mallory, id) = let_in(&host, &keys(), "Mallory").await;
    let mut other = enter(&link(&host), &keys(), "Bob").await;
    let bob = arrived(&host, "Bob").await.id;
    host.remove(id);
    let expired = Ok(FromHost::Bye {
        reason: Farewell::Expired,
    });
    assert_eq!(hear_past_beats(&mut other).await, expired);
    assert!(!host.accept(bob));
}

/// Carries one connection after another, and spoils the first with a few bytes of its own once
/// it is told to.
async fn spoiler(
    listener: TcpListener,
    to: std::net::SocketAddr,
    mut spoil: watch::Receiver<bool>,
) {
    loop {
        let Ok((mut near, _)) = listener.accept().await else {
            return;
        };
        let Ok(mut far) = TcpStream::connect(to).await else {
            continue;
        };
        let spoiled = *spoil.borrow();
        tokio::select! {
            _ = tokio::io::copy_bidirectional(&mut near, &mut far) => {}
            _ = spoil.changed(), if !spoiled => {}
        }
        if !spoiled {
            let _ = near.write_all(&[0; WIRE]).await;
            sleep(BEAT).await;
        }
    }
}

#[tokio::test]
async fn a_frame_spoiled_on_the_way_is_a_cut_and_not_the_end() {
    let host = open(limits()).await;
    let good = link(&host);
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a listener");
    let through = Link {
        port: listener.local_addr().expect("its address").port(),
        ..good.clone()
    };
    let (spoil, spoiled) = watch::channel(false);
    let work = tokio::spawn(spoiler(listener, good.target(), spoiled));
    let ann = Guest::join(through, name("Ann"), limits());
    host.accept(arrived(&host, "Ann").await.id);
    let mut visits = ann.visit();
    until(&mut visits, is_in).await;
    spoil.send_replace(true);
    until(&mut visits, |visit| *visit == Visit::ComingBack).await;
    until(&mut visits, is_in).await;
    work.abort();
}

#[tokio::test]
async fn a_stranger_is_hung_up_on_at_the_same_time_whatever_they_send() {
    let host = open(limits()).await;
    let target = link(&host).target();
    let mut lengths = Vec::new();
    for first in [
        &[][..],
        &[0, 47],
        &[0, 48],
        b"GET / HTTP/1.1\r\n\r\n",
        &[0; 50],
        &[0xff; 200],
    ] {
        let mut stream = TcpStream::connect(target).await.expect("connected");
        let start = Instant::now();
        stream.write_all(first).await.expect("sent");
        let mut back = Vec::new();
        let _ = timeout(SOON, stream.read_to_end(&mut back)).await;
        assert!(back.is_empty());
        lengths.push(start.elapsed());
    }
    let handshake = limits().handshake;
    assert!(
        lengths.iter().all(|length| *length + BEAT >= handshake),
        "{lengths:?}"
    );
}

#[tokio::test]
async fn a_host_that_welcomes_and_hangs_up_is_given_up_on() {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a listener");
    let key = keys();
    let secret = Secret::random().expect("random bytes");
    let link = Link {
        address: Target::Private(loopback()),
        port: listener.local_addr().expect("its address").port(),
        host: key.public,
        secret: secret.clone(),
    };
    let short = Limits {
        retry: Duration::from_millis(2500),
        ..limits()
    };
    let guest = Guest::join(link, name("Ann"), short);
    let work = tokio::spawn(async move {
        loop {
            let (stream, _) = listener.accept().await.expect("a guest");
            if let Ok(mut channel) = Channel::accept(stream, &key, &secret, PATIENCE).await {
                let _: Result<FromGuest, _> = channel.receive().await;
                let welcome = FromHost::Welcome { name: name("Host") };
                let _ = channel.close_with(&welcome).await;
            }
        }
    });
    until(&mut guest.visit(), |visit| *visit == Visit::Over(End::Lost)).await;
    work.abort();
}

#[tokio::test]
async fn two_people_with_one_name_are_told_apart() {
    let host = open(limits()).await;
    let link = link(&host);
    let _first = enter(&link, &keys(), "Ann").await;
    arrived(&host, "Ann").await;
    let _second = enter(&link, &keys(), "An\u{200b}n").await;
    arrived(&host, "(2) Ann").await;
}

/// Both ends of an encrypted connection, and the two loose ends of whoever is in the middle.
struct Middle {
    guest: Channel<DuplexStream>,
    host: Channel<DuplexStream>,
    from_guest: DuplexStream,
    to_host: DuplexStream,
}

async fn middle() -> Middle {
    let (near_guest, mut from_guest) = duplex(16 * WIRE);
    let (near_host, mut to_host) = duplex(16 * WIRE);
    let (guest_key, host_key) = (keys(), keys());
    let secret = Secret::random().expect("random bytes");
    let carry = async {
        let mut step = [0; 66];
        from_guest.read_exact(&mut step[..50]).await.expect("step");
        to_host.write_all(&step[..50]).await.expect("step");
        to_host.read_exact(&mut step[..50]).await.expect("step");
        from_guest.write_all(&step[..50]).await.expect("step");
        from_guest.read_exact(&mut step).await.expect("step");
        to_host.write_all(&step).await.expect("step");
    };
    let (guest, host, ()) = tokio::join!(
        Channel::dial(near_guest, &guest_key, host_key.public, &secret, PATIENCE),
        Channel::accept(near_host, &host_key, &secret, PATIENCE),
        carry,
    );
    Middle {
        guest: guest.expect("the guest's side"),
        host: host.expect("the host's side"),
        from_guest,
        to_host,
    }
}

impl Middle {
    /// What the guest says, as it goes through the middle.
    async fn said(&mut self, text: &str) -> Vec<u8> {
        self.guest.send(&text).await.expect("sent");
        let mut wire = vec![0; WIRE];
        self.from_guest
            .read_exact(&mut wire)
            .await
            .expect("a frame");
        wire
    }

    async fn deliver(&mut self, wire: &[u8]) -> Result<String, SecureError> {
        self.to_host.write_all(wire).await.expect("delivered");
        timeout(SOON, self.host.receive()).await.expect("an answer")
    }
}

#[tokio::test]
async fn a_changed_frame_is_refused_wherever_it_was_changed() {
    for at in [2, 3, WIRE / 2, WIRE - 1] {
        let mut middle = middle().await;
        let mut wire = middle.said("hello").await;
        wire[at] ^= 1;
        assert_eq!(middle.deliver(&wire).await, Err(SecureError::BadFrame));
    }
}

#[tokio::test]
async fn a_replayed_reordered_or_missing_frame_is_refused() {
    let mut replayed = middle().await;
    let first = replayed.said("one").await;
    assert_eq!(replayed.deliver(&first).await.as_deref(), Ok("one"));
    assert_eq!(replayed.deliver(&first).await, Err(SecureError::BadFrame));

    let mut reordered = middle().await;
    let _first = reordered.said("one").await;
    let second = reordered.said("two").await;
    assert_eq!(reordered.deliver(&second).await, Err(SecureError::BadFrame));

    // A frame of another connection, or sent back to who wrote it, is no better.
    let mut other = middle().await;
    let foreign = other.said("one").await;
    let mut here = middle().await;
    assert_eq!(here.deliver(&foreign).await, Err(SecureError::BadFrame));
    let mut mirrored = middle().await;
    let own = mirrored.said("one").await;
    mirrored.from_guest.write_all(&own).await.expect("sent");
    let heard: Result<String, _> = mirrored.guest.receive().await;
    assert_eq!(heard, Err(SecureError::BadFrame));
}

#[tokio::test]
async fn a_cut_short_or_long_frame_is_refused_before_it_is_read() {
    let mut cut = middle().await;
    let wire = cut.said("one").await;
    cut.to_host
        .write_all(&wire[..WIRE / 2])
        .await
        .expect("sent");
    drop(cut.to_host);
    let heard: Result<String, _> = cut.host.receive().await;
    assert_eq!(heard, Err(SecureError::Closed));

    for length in [0u16, 1, 48, FRAME as u16 - 1, FRAME as u16 + 1, u16::MAX] {
        let mut middle = middle().await;
        // Only the length is sent: an answer means nothing more was waited for.
        let heard = middle.deliver(&length.to_be_bytes()).await;
        assert_eq!(heard, Err(SecureError::BadFrame), "{length}");
    }
}

#[tokio::test]
async fn every_frame_has_the_same_length_and_shows_nothing() {
    let mut middle = middle().await;
    for text in ["", "a longer text, still within the bounds"] {
        let wire = middle.said(text).await;
        assert_eq!(wire.len(), WIRE);
        assert_eq!(wire[..2], (FRAME as u16).to_be_bytes());
        let shown = String::from_utf8_lossy(&wire).into_owned();
        assert!(!shown.contains("longer"));
    }
    let too_long = "x".repeat(FRAME);
    let sent = middle.guest.send(&too_long).await;
    assert_eq!(sent, Err(SecureError::BadMessage));
}

#[tokio::test]
async fn waiting_for_a_frame_can_be_given_up_and_taken_up_again() {
    let mut middle = middle().await;
    let wire = middle.said("one").await;
    for part in wire.chunks(300) {
        middle.to_host.write_all(part).await.expect("sent");
        if part.len() == 300 {
            let given_up = timeout(BEAT, middle.host.receive::<String>()).await;
            assert!(given_up.is_err());
        }
    }
    assert_eq!(middle.host.receive().await, Ok("one".to_owned()));
}

/// Keeps every line logged while the tests run, but for the HTTP client's: the tests of the
/// other modules run at the same time and use it, and nothing here does.
struct Lines(Mutex<String>);

static LINES: Lines = Lines(Mutex::new(String::new()));

impl log::Log for Lines {
    fn enabled(&self, line: &log::Metadata) -> bool {
        !line.target().starts_with("ureq")
    }

    fn log(&self, record: &log::Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let mut lines = self.0.lock().expect("the lines");
        *lines += &format!("{}: {}\n", record.target(), record.args());
    }

    fn flush(&self) {}
}

#[tokio::test]
async fn the_logs_and_printed_values_hold_no_link_key_name_or_address() {
    log::set_logger(&LINES).expect("no other test has a logger");
    log::set_max_level(log::LevelFilter::Trace);
    let host = open(limits()).await;
    let link = link(&host);
    let text = link.reveal();
    let ann = Guest::join(link.clone(), name("Unmistakable"), limits());
    let person = arrived(&host, "Unmistakable").await;
    host.accept(person.id);
    let seen = until(&mut ann.visit(), is_in).await;
    // One of each thing that is worth a line.
    assert!(
        dial(
            &Link {
                secret: Secret::random().expect("random bytes"),
                ..link.clone()
            },
            &keys()
        )
        .await
        .is_err()
    );
    let mut channel = enter(&link, &keys(), "Unmistakable").await;
    channel.send(&"nonsense").await.expect("sent");
    let _ = hear_past_beats(&mut channel).await;
    host.remove(person.id);
    host.end();
    sleep(BEAT * 4).await;

    let mut said = LINES.0.lock().expect("the lines").clone();
    assert!(said.contains("a session is open"), "{said}");
    said += &format!(
        "{host:?} {ann:?} {person:?} {seen:?} {link:?} {:?}",
        moment(true)
    );
    let secret = text.strip_prefix("teto-watch:").expect("the prefix");
    let port = link.target().port().to_string();
    for hidden in [secret, &secret[10..30], "Unmistakable", "127.0.0.1", &port] {
        assert!(!said.contains(hidden), "{hidden} is in:\n{said}");
    }
}

#[tokio::test]
async fn a_session_opened_to_the_internet_is_heard_by_strangers_only_while_its_link_is_new() {
    let short = Limits {
        link: Duration::from_millis(400),
        ..limits()
    };
    let public = PublicAddr::parse("8.8.8.8").expect("a public address");
    let host = Host::listen_on(loopback(), 0, Some(public), name("Host"), short)
        .await
        .expect("a session");
    let link = link(&host);
    assert!(link.is_public());
    assert_eq!(link.target().ip().to_string(), "8.8.8.8");
    let stranger = IpAddr::from([1, 1, 1, 1]);
    let neighbour = IpAddr::from([192, 168, 1, 7]);
    assert!(host.inner().may_knock(stranger));

    // Someone let in may come back from where they were, once the link is too old.
    let (friend, _) = host.seated_from("Ann", IpAddr::from([9, 9, 9, 9]));
    sleep(Duration::from_millis(500)).await;
    assert!(!host.link_open());
    assert!(!host.inner().may_knock(stranger));
    assert!(host.inner().may_knock(neighbour));
    assert!(host.inner().may_knock([9, 9, 9, 9].into()));
    host.remove(friend);
    assert!(host.inner().may_knock(stranger), "the link is a new one");

    // Another session never listens to anyone from outside.
    let closed = open(limits()).await;
    assert!(!closed.inner().may_knock(stranger));
    assert!(closed.inner().may_knock(neighbour));
}
