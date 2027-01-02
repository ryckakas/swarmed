# 12. Sign-ins stay with the programs that hold them

[← All decisions](README.md)

**Status:** accepted, 2026-11-19, with the exception for trackers since 2026-12-15. **From:** the
first plan, and [#708](https://github.com/ryckakas/swarmed/issues/708) for the exception.

## Context

Swarmed works with the user's Claude subscription, their GitHub account and the accounts of other
agents. Each has a program that the user signed in to already.

## Decision

Swarmed never handles the sign-in of an agent or of GitHub: it starts `claude`, `gh` and the others
as the user, with the login each holds. An API key that the user gives Swarmed is in the keychain
and nowhere else.

**One exception:** for Linear and Jira the user would have to install a program first. So Swarmed
signs in to their official MCP servers itself, with read access alone, and keeps those tokens in the
keychain. No agent can reach them.

## Rejected

- **Signing in to Claude inside the app:** Anthropic's terms spoke against it, and it would be one
  more secret to hold.
- **A GitHub token of Swarmed's own:** see [3](0003-git-and-gh-programs.md).
- **Reading Linear and Jira through the connectors of claude.ai:** that sign-in is claude.ai's.

## Consequences

- There is little to steal from Swarmed, and a sign-in ends where the user ends it.
- A program that is signed out is a normal state, and Swarmed says how to sign in again.
- A new service is read through a program that the user has signed in to. Another exception needs a
  record of its own.

The rules: [Secrets](../development/secrets-and-untrusted-content.md#secrets).
