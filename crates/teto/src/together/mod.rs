//! Watching together: a host and its guests, over an encrypted connection on a private network.
//!
//! The design, the protocol and the threat model are in `docs/watch-together.md`; a change here
//! changes that page too. This module knows nothing of gpui, Jellyfin or the settings: it is
//! given what to share, and hands back what the host plays.
//!
//! What must stay true: only private addresses are listened on, and a public one is dialled only
//! when the link says it is one (`address`, `link`); nothing is shared before the host let someone
//! in (`host`); a router is only asked for the session's port, when the user opened it to the internet
//! (`router`); every received byte goes through `secure` then `protocol`; and no log or `Debug`
//! output holds a link, a key, a name or an address.

mod address;
mod clock;
mod follow;
mod guest;
mod host;
mod limits;
mod link;
mod protocol;
mod router;
mod secure;

pub use address::{Beyond, Network, NetworkKind, PrivateAddr, PublicAddr, networks};
pub use clock::SharedTime;
pub use follow::{Able, Command, Follower, Own, Wished, bring};
pub use guest::{Answer, End, Guest, Visit};
pub use host::{Granted, GuestId, Host, OpenError, PORT, Person, Place, Wish, WishId};
pub use limits::{Limits, PEOPLE, Rate, USUAL_PEOPLE};
pub use link::{Link, LinkError};
pub use protocol::{
    Bounded, Control, Episode, Farewell, Moment, Name, Number, Standing, Text, Title, Way,
};
pub use router::{Route, Router, RouterError, settle};

#[cfg(test)]
mod simulation;
#[cfg(test)]
mod tests;
