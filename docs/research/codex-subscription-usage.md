# Codex subscription usage

Protocol details verified against official OpenAI documentation on 2026-11-29.

Yes. Codex exposes ChatGPT quota data through its native App Server JSON-RPC interface:
`account/rateLimits/read` returns a snapshot; `account/rateLimits/updated` sends change
notifications. Default transport is newline-delimited JSON over stdio. Send `initialize`, then
`initialized`; the quota request has no thread or turn identifier.
[App Server documentation](https://learn.chatgpt.com/docs/app-server#auth-endpoints).

| Field | Meaning |
| --- | --- |
| `usedPercent` | Percentage consumed within the quota window. |
| `windowDurationMins` | Window length in minutes. |
| `resetsAt` | Next reset as a Unix timestamp in seconds. |

[Field definitions](https://learn.chatgpt.com/docs/app-server#6-rate-limits-chatgpt).

Inspect both `primary` and `secondary`; a window can be absent. The docs do not guarantee
`secondary` means weekly. **Inference for Swarmed:** identify a weekly window by
`windowDurationMins == 10080` and calculate remaining percent as `100 - usedPercent`.
Missing windows mean unknown. Prefer `rateLimitsByLimitId` when available to preserve separate
metered buckets; `rateLimits` is the legacy view. `account/usage/read` instead reports token
activity. [Quota and usage documentation](https://learn.chatgpt.com/docs/app-server#6-rate-limits-chatgpt).

Use Codex's ChatGPT sign-in for subscription access. API-key authentication uses separate
usage-based billing, so it should not be treated as access to a user's subscription quota.
Codex caches its own login and refreshes ChatGPT tokens. Swarmed leaves credential handling
with the Codex CLI.
[Authentication](https://learn.chatgpt.com/docs/auth#openai-authentication).

Current documentation permits existing local/open-source App Server authentication integrations
and directs commercial or hosted services to Sign in with ChatGPT.
[Integration scope](https://learn.chatgpt.com/docs/app-server#auth-endpoints),
[Sign in with ChatGPT](https://developers.openai.com/siwc).

Weekly limits are plan dependent. OpenAI documents shared local/cloud allowances and says weekly
limits may apply; do not promise every account a weekly counter.
[Included usage](https://learn.chatgpt.com/docs/pricing#included-usage).

The OpenAI App Server docs do not establish whether an ACP adapter forwards these account
methods. ACP availability remains unverified and needs adapter-specific confirmation. These
findings establish a native Codex account interface, not support across arbitrary ACP agents.

Swarmed uses a dedicated reader to call the native App Server when the user requests a refresh.
Codex sessions continue to use ACP for conversations. The protocol tests use fixture responses.
See the [Codex reader](../../crates/core/src/account_usage/codex.rs) and
[usage guide](../coding-agents.md#usage-limits-and-extra-usage).
