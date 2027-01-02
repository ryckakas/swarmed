# 6. The phone app over iroh, apart from the server for browsers

[← All decisions](README.md)

**Status:** accepted, 2026-12-24. **From:** [#818](https://github.com/ryckakas/swarmed/issues/818),
on the findings of [#812](https://github.com/ryckakas/swarmed/issues/812).

## Context

A paired browser reaches Swarmed on the local machine or over Tailscale. The phone app is to reach
it from anywhere, without Tailscale on either side, and no server between the two may be able to
read what passes.

## Decision

The app reaches its host over iroh: directly where the network allows it, else through a relay, and
encrypted from end to end. The relays are a list in the host's settings, n0's public ones by
default. It is a way in of its own, beside the server for browsers and independent of it.

## Rejected

- **WebRTC:** it needs a signalling server, and no public relay is meant for real use.
- **A tunnel over a relay of Swarmed's own:** the relay, the framing and the multiplexing would all
  be written here, with no direct path.
- **libp2p:** public relays stop after two minutes or 128 KiB, and there is no official way onto a
  phone.
- **Tunnel services:** each user needs an account, and the usual ones can read what passes.
- **n0's paid relays:** every host and phone would carry a token made from the project's key.
- **The relay for paired browsers too:** their page would have to come from a web server that is
  then trusted with the token and the conversations.

## Consequences

- iroh brings about 120 crates, and defaults that are turned off in one function for each crate that
  opens an endpoint.
- A relay learns keys, addresses, times and amounts, never content. `SECURITY.md` says so.
- **Who runs the relays has to be decided again before anyone else gets the app:** n0 offers its
  public ones for development and hobby use only.

The rules: [The phone app](../development/phone.md).
