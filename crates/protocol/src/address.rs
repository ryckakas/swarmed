//! The addresses the phone app shows a host's pages under. No request to them ever leaves the phone:
//! the app answers each itself, with what the host sent it over iroh.
//!
//! - **`.invalid` resolves on no network:** it is kept from ever being anyone's (RFC 6761). So a
//!   request that slips past the app reaches nobody.
//! - **They begin with `https`,** so that a network which answers to every name still cannot pose as
//!   the host: nobody has a certificate for these. Browsers also keep some of what a page may do for
//!   such pages.
//! - **There are two,** so that an agent's document has another origin than the host's own page: it
//!   reaches neither what that page keeps nor what the app offers it.
//! - **The host knows them too,** since it writes the policies its files and documents are shown
//!   under, which name who may frame a document and where the page's frames come from.

/// The origin of the host's own page, whose files come through [`Door::File`](crate::Door::File).
pub const PAGE_ADDRESS: &str = "https://app.swarmed.invalid";

/// The origin of agents' views and MCP apps, which come through [`Door::View`](crate::Door::View).
pub const VIEWS_ADDRESS: &str = "https://views.swarmed.invalid";
