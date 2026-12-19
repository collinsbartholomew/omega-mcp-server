//! chatgpt_desktop.rs — ChatGPT Desktop: the account-gated client whose only
//! documented file belongs to somebody else.
//!
//! ## Identity, and what that costs
//!
//! The app is a closed-source Electron-style client with **no CLI (hence no exit
//! codes) and no published numeric error-code table**: OpenAI publishes its error
//! surface as help-centre *messages and account states*, not codes
//! (`rust/docs/software/chatgpt-desktop/status-codes.md:9-21`). Its config path is
//! `UNVERIFIED` on all three platforms — "no config file documented;
//! account-based app" (`chatgpt-desktop/README.md` identity table, and
//! `rust/configs/software.40.md:46`, where it is one of the twelve UNVERIFIED rows).
//! **The account is the configuration**: identity is the ChatGPT sign-in, model
//! choice is a picker, and availability is entitlement- and workspace-policy-driven
//! (`behaviours.md:24`).
//!
//! The one file the app is documented to read is not its own: its **Codex view
//! reads the same `~/.codex/config.toml` the Codex CLI reads**, with `model`,
//! `model_provider` and a `[model_providers.<id>]` provider block, and "The
//! OpenAI-hosted API is not in the request path" (`behaviours.md:25,28,79`). That
//! is the whole on-disk address space this adapter may name, and it is why this
//! client's adapter is mostly *data about conditions the tool cannot repair*:
//! rule 51 requires the surface to name each route out, and for an account-gated
//! app almost every documented condition is a hard block whose repair lives
//! outside the tool.
//!
//! ## The two vocabularies, kept apart
//!
//! This client is where the operator's distinction bites hardest, because its
//! *software* doc is 80% *account* states: `status-codes.md` mixes "Error
//! (transient)", "Error (network)", "Error (security)" and "Error (TLS)" with "Info
//! (quota)", "Error (policy)", "Error (region)" and "Warning" entitlement rows. So
//! the split is made explicit here rather than left to the reader:
//!
//! | Half | Vocabulary | What it decides here |
//! | --- | --- | --- |
//! | **Account** (the provider half of the table — subscription, plan, spend limit, revoked or region-blocked access) | status codes and plan states | usage allowance, device and card limits, unsupported country, workspace RBAC, security flags, plan gating, CAPTCHA |
//! | **Software** (the client half) | runtime blocks, crashes, errors | unparseable shared config, truncated transcript, blocked transport, TLS inspection, upload host blocked, blank screen, endless spinner, a file that expired |
//!
//! A client failure is never reported as though the operator needed to buy a
//! subscription, and a provider status is never reported as a client crash. The
//! [`CONDITIONS`] table carries the half on every row, and
//! [`the_two_vocabularies_never_mix`] is the test that keeps a new row from
//! crossing the line.
//!
//! ## Why nothing self-heals
//!
//! The docs are unambiguous: "the app publishes no client-side retry parameters;
//! the documented remedies are user actions (Regenerate, new chat, wait for reset)"
//! (`behaviours.md:95-97`). There is no restore, no quarantine walk, no backup
//! rotation and no migration marker anywhere in the four files. So
//! `self_heals: vec![]` is a documentation fact, not an omission: every verb the
//! tool could invent here would be a repair that cannot exist. What the tool *can*
//! do is name each condition's exact action and destination, which is the whole
//! content of this file.
//!
//! ## The hard blocks, and the ones a wait clears
//!
//! [`CONDITIONS`] is the exhaustive inventory: every state the four doc files
//! record, each with the client's own words, the half of the table it belongs to,
//! the exact action, the exact destination and the citation. The undocumented ones
//! are marked `unverified` and never dressed up as documented — for this client the
//! undocumented ones are where the crashes live, because the published surface is
//! account states and the runtime failures are the part OpenAI does not publish.
//! Two of them clear themselves ("Selected model is at capacity…", the incident
//! banner) and are named in [`transient()`] so the tool never benches an account
//! for a condition a few minutes would clear.
//!
//! ## What is deliberately *not* named
//!
//! The app's own tree — its Electron profile, cookies, site data, cache and crash
//! dumps — is **not resolved anywhere in this file**. No path is published for it,
//! and "a guess plus a write is data loss" (the corpus's own rule, which
//! `software.40.md:93-94` states as "No path was guessed to close a gap, because a
//! wrong path writes into a file that is not read"). The docs' own remedy for a
//! blank screen — "clear site data for chatgpt.com" — proves such a store exists
//! while telling us nothing about where it is, so the classes that would need it
//! are named in [`NOT_COVERED`] with their reason instead of being pointed at an
//! invented directory. That is a complete behaviour: a client the tool cannot
//! locate reports a status.

use crate::recovery::adapters::{Adapter, Artifact, Shape, home_path};
use crate::recovery::registry::FailureClass;

/// ChatGPT Desktop — the adapter, and why it carries so little machinery.
///
/// **Artifacts.** Three, and none of them is the app's own:
///
/// 1. `codex-config` — `<home>/.codex/config.toml`, `Shape::Toml`. The only file
///    the app is documented to read (`behaviours.md:25,28,79`), and the channel the
///    docs give for "it has no config file": `[model_providers.<id>]` with
///    `base_url`/`env_key`/`wire_api` is what makes an OpenAI-compatible or
///    Responses-API provider reachable for the app's Codex view. The CLI's strict
///    config rejects unknown fields, so a malformed file fails the Codex view
///    through the CLI's own rules — while the app-side behaviour for a malformed
///    file is explicitly **not published** (`behaviours.md:30`), which is why
///    `CONFIG-CORRUPT` sits in `fatal` as a declaration about the client and is
///    reported with the operator's own re-entry path.
/// 2. `codex-history` — `<home>/.codex/history.jsonl`, `Shape::Json`. The
///    transcript store the CLI documents in the same tree the app reads
///    (`codex-cli/behaviours.md:76`: `~/.codex/` holds `config.toml`,
///    `.credentials.json`, `log/`, `history.jsonl`, sessions/rollouts). A
///    truncated tail is `PARTIAL-WRITE`'s case, and it is the only copy of the
///    tail, so the tool snapshots and never consumes it.
/// 3. `codex-bedrock-credentials` — `<home>/.aws/credentials`, `Shape::SecretStore`.
///    The documented credential channel for the app's only provider path is
///    `AWS_BEARER_TOKEN_BEDROCK` **first**, then the AWS SDK credential chain
///    (`AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`, `AWS_SESSION_TOKEN`,
///    `AWS_PROFILE`/named profile, `aws login`/SSO) — and "Do not use
///    `OPENAI_API_KEY` for this configuration" (`behaviours.md:27,80`). The store
///    is shared with every other AWS tool, so the class is a presence check only
///    and the tool never writes there.
///
/// `relocation` names `CODEX_HOME`, the CLI's own relocation variable for the tree
/// the app reads: discovery may re-scope its reads to the effective root, and no
/// repair ever writes under it, because pointing a client at a different directory
/// is a state migration, not a repair.
///
/// **Classes.** `degrades_silently` carries the four this client exhibits and
/// hides: a credential the security checks ejected, a quota whose shared meter is
/// invisible in a Codex-only run, a truncated transcript, and a relocated root.
/// `fatal` carries `CONFIG-CORRUPT` on the shared file. The remaining seven are
/// named in [`NOT_COVERED`], each with the reason, so a reader sees "named" rather
/// than "missing".
pub fn chatgpt_desktop(home: &str) -> Adapter {
    Adapter {
        slug: "chatgpt-desktop",
        display: "ChatGPT Desktop",
        artifacts: vec![
            Artifact {
                id: "codex-config",
                path: codex_config_path(home),
                shape: Shape::Toml,
                gate_installed: true,
                ..Artifact::bare()
            },
            Artifact {
                id: "codex-history",
                path: codex_history_path(home),
                shape: Shape::Json,
                gate_installed: true,
                ..Artifact::bare()
            },
            Artifact {
                id: "codex-bedrock-credentials",
                path: aws_credentials_path(home),
                shape: Shape::SecretStore,
                gate_installed: true,
                credential_keys: &["aws_access_key_id", "aws_secret_access_key"],
                ..Artifact::bare()
            },
            Artifact {
                id: "relocation",
                path: codex_config_path(home),
                shape: Shape::Toml,
                gate_installed: false,
                relocation_vars: &["CODEX_HOME"],
                default_roots: &[".codex"],
                ..Artifact::bare()
            },
        ],
        // No class may act without the operator's toggle: the app documents no
        // recovery of its own, so there is no licence to inherit
        // (`behaviours.md:95-97`). (The verb's snapshot-first / re-validate-last
        // invariant is the runner's, not the client's, and applies to whatever the
        // coordinator lands later.)
        self_heals: vec![],
        degrades_silently: vec![
            FailureClass::CredentialInvalid,
            FailureClass::ProviderQuotaExhausted,
            FailureClass::PartialWrite,
            FailureClass::PathRelocated,
        ],
        // A malformed shared config stops the Codex view through the CLI's own
        // strict rules (`behaviours.md:30`), and a desktop build below the version
        // floor cannot use the Bedrock channel at all (`behaviours.md:26`).
        fatal: vec![FailureClass::ConfigCorrupt],
        unresearched: false,
    }
}

/// The `~/.codex` tree the app's Codex view reads, on the host's separator.
///
/// The same flat root on all three platforms (`codex-cli/README.md:10-11`, and the
/// channel is documented once, without a per-OS variant, at
/// `chatgpt-desktop/behaviours.md:25,79`). The app's *own* tree is deliberately
/// absent: no path is published for it, so none is resolved.
///
/// Resolved through the shared [`home_path`] so there is exactly one join in the
/// crate: a second local join is how the 57 call sites that produced
/// `<home>.claude/settings.json` stayed invisible for as long as they did.
pub fn codex_root(home: &str) -> String {
    home_path(home, ".codex")
}

/// `<home>/.codex/config.toml` — the only file the app is documented to read.
pub fn codex_config_path(home: &str) -> String {
    home_path(&codex_root(home), "config.toml")
}

/// `<home>/.codex/history.jsonl` — the transcript store in the shared tree.
pub fn codex_history_path(home: &str) -> String {
    home_path(&codex_root(home), "history.jsonl")
}

/// `<home>/.aws/credentials` — the file channel of the AWS SDK credential chain,
/// the documented fallback behind `AWS_BEARER_TOKEN_BEDROCK`.
///
/// The same flat root on all three platforms (the AWS SDK's own convention, which
/// `chatgpt-desktop/behaviours.md:80` names as the chain the app's Codex view
/// falls back to). It is **shared** with every other AWS tool on the host, which is
/// why the class above declares it `Shape::SecretStore` — presence-checked and
/// never written.
pub fn aws_credentials_path(home: &str) -> String {
    home_path(home, ".aws/credentials")
}

/// Which half of the operator's two-vocabulary table a condition belongs to.
///
/// The distinction is the whole design of this file, because this client's
/// *software* documentation is mostly *account* states. **Account** is the
/// provider half — subscription, plan, spend limit, revoked or region-blocked
/// access: the account cannot serve the model until the operator changes
/// something outside the tool, and the right verb is to say exactly what to change
/// and where. **Runtime** is the software half — the client's own runtime blocks,
/// crashes and errors: a corrupted config, a destroyed evidence file, a blocked
/// transport, a file that expired. A row from one half is never phrased as the
/// other: no runtime block is reported as though the operator needed to buy a
/// subscription, and no account state is reported as a client crash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vocabulary {
    /// The account/plan half: status codes, quota, entitlement, region, security.
    Account,
    /// The client half: runtime blocks, crashes, errors, corrupt files.
    Runtime,
}

/// One condition the client's docs record, or that the docs' own remedies imply.
///
/// Every row names the route out: rule 51 requires the surface to name the exact
/// action and the exact destination rather than report a failure with none. A row
/// that the tool cannot act on is a **complete behaviour**, not a stub — for this
/// client that is most of them, and each is a status the operator can act on.
#[derive(Clone, Copy, Debug)]
pub struct Condition {
    /// The client's own words, verbatim where OpenAI publishes them, or a short
    /// name when no string is published. This is what a report and a reader match
    /// on — `chatgpt-desktop/messages.md` exists so "a reader can match the string
    /// itself".
    pub status: &'static str,
    pub vocabulary: Vocabulary,
    /// What it means, in one line, in the platform's own terms where possible.
    pub meaning: &'static str,
    /// True only where the documented remedy is a short wait and nothing else.
    /// Those are the ones a rotation loop or a bench would wrongly punish: "never
    /// bench an account for a condition a wait would clear".
    pub wait_clears: bool,
    /// The exact action the operator must take. Never empty.
    pub action: &'static str,
    /// The exact destination to take it at — a named control, a named file, a
    /// named article or a named administrator. Never empty.
    pub destination: &'static str,
    /// The registry class that carries this condition, when one does. `None`
    /// names a real condition the fourteen classes do not describe, which is
    /// itself a finding rather than a gap to paper over.
    pub class: Option<FailureClass>,
    /// Where the docs say so, so a reader can check the claim.
    pub evidence: &'static str,
    /// True when the condition is inferred rather than published: documented for a
    /// different surface (web/iOS), implied by a published remedy, or plainly
    /// possible and nowhere stated. An unverified row is never presented as a
    /// documented fact.
    pub unverified: bool,
}

impl Condition {
    /// Whether the tool cannot act on this condition at all, so the report is the
    /// whole deliverable.
    ///
    /// It is `true` for every row here, and that is a documentation fact rather
    /// than a shortcut: the app publishes no client-side retry parameters and only
    /// user actions as remedies (`behaviours.md:95-97`), so there is nothing this
    /// tool can clear on its own. The predicate exists so `blocks()` is a real
    /// filter rather than a copy of the table, and so the day a coordinator wires a
    /// per-class verb the rows it covers can stop claiming to be hard blocks.
    pub fn is_hard_block(&self) -> bool {
        true
    }
}

/// Every condition this client documents, plus every one the docs' own remedies
/// imply or that plainly exists and is nowhere published.
///
/// The order is the operator's own: the software half first (this client's runtime
/// blocks, crashes and errors — including the ones on the shared Codex file, which
/// is the only file it reads), then the account half (quota, entitlement, region
/// and security states), with the undocumented rows last inside each group so a
/// reader can see immediately which rows are published and which are not.
///
/// Two rows clear themselves and are named so the tool does not bench an account
/// for them: "Selected model is at capacity…" (a few minutes) and the incident
/// banner (until `status.openai.com` clears).
pub const CONDITIONS: &[Condition] = &[
    // ---------------------------------------------------- software: runtime
    Condition {
        status: "Something went wrong.",
        vocabulary: Vocabulary::Runtime,
        meaning: "a general error that may indicate a temporary server issue or a \
                  problem with your local setup",
        wait_clears: false,
        action: "Refresh the pane or start a new chat; if it persists, check \
                status.openai.com, clear the app's cache, open a private window, \
                disable extensions, turn off any VPN, or switch network",
        destination: "the chat pane's refresh / new-chat controls, and \
                     status.openai.com",
        class: None,
        evidence: "chatgpt-desktop/status-codes.md:30; messages.md:23",
        unverified: false,
    },
    Condition {
        status: "A network error occurred.",
        vocabulary: Vocabulary::Runtime,
        meaning: "the device cannot reach OpenAI's servers",
        wait_clears: false,
        action: "Disable VPNs and proxies, disable Web Protect, open a private \
                window, or switch network",
        destination: "the VPN/proxy client on the host, and the network itself",
        class: None,
        evidence: "chatgpt-desktop/status-codes.md:31; messages.md:24",
        unverified: false,
    },
    Condition {
        status: "An error occurred while connecting to the websocket.",
        vocabulary: Vocabulary::Runtime,
        meaning: "the same unreachability on the WebSocket transport the app uses \
                 for conversation updates and model sampling",
        wait_clears: false,
        action: "Allow TCP 443 with `Upgrade: websocket` to `wss://ws.chatgpt.com` \
                (ChatGPT: conversation updates and notifications) and \
                `wss://chatgpt.com/` (Codex: model sampling and streaming), then \
                check the idle-timeout and maximum frame/message-size policies — a \
                middlebox that silently drops the upgrade stalls the run rather \
                than failing it",
        destination: "the network administrator, per \
                     help.openai.com/en/articles/9247338",
        class: None,
        evidence: "chatgpt-desktop/behaviours.md:58-59; status-codes.md:77",
        unverified: false,
    },
    Condition {
        status: "There was a problem preparing your chat.",
        vocabulary: Vocabulary::Runtime,
        meaning: "a browser extension or URL blocker interfered with loading",
        wait_clears: false,
        action: "Disable script-blocking and content-modifying extensions, or open a \
                private window",
        destination: "the host's extension list, or the app's private window",
        class: None,
        evidence: "chatgpt-desktop/status-codes.md:34; messages.md:27",
        unverified: false,
    },
    Condition {
        status: "There was an error generating a response.",
        vocabulary: Vocabulary::Runtime,
        meaning: "ChatGPT was unable to produce an answer for the turn",
        wait_clears: false,
        action: "Click Regenerate; restart the app or the device; disable the \
                VPN/proxy; switch network",
        destination: "the Regenerate control in the chat pane",
        class: None,
        evidence: "chatgpt-desktop/status-codes.md:35; messages.md:28",
        unverified: false,
    },
    Condition {
        status: "ChatGPT is slow, lagging, freezing, or unresponsive",
        vocabulary: Vocabulary::Runtime,
        meaning: "the response stalls; not a distinct error state",
        wait_clears: false,
        action: "Check the status page, start a new chat, refresh, disable \
                extensions and VPNs, or use a private window",
        destination: "status.openai.com, then the chat pane's new-chat control",
        class: None,
        evidence: "chatgpt-desktop/status-codes.md:36",
        unverified: false,
    },
    Condition {
        status: "Stuck on \"Thinking…/Generating…/Working…\" or an endless spinner",
        vocabulary: Vocabulary::Runtime,
        meaning: "the response never completes",
        wait_clears: false,
        action: "Wait 30–60s, click \"Stop generating\" then \"Regenerate\", start a \
                new chat, hard-refresh or force-reload the desktop app, sign out \
                and in, disable the VPN, and check the status page",
        destination: "the \"Stop generating\" control, then the app's own \
                     force-reload",
        class: None,
        evidence: "chatgpt-desktop/status-codes.md:38; messages.md:30",
        unverified: false,
    },
    Condition {
        status: "You've reached the maximum length for this conversation",
        vocabulary: Vocabulary::Runtime,
        meaning: "the per-conversation length limit — \"This limit applies to one \
                 conversation, even on a paid plan\"",
        wait_clears: false,
        action: "Click \"Branch in new chat\" from an earlier reply, or start a new \
                chat and paste the key passages. A branch that starts near the end \
                of a long chat can hit the limit again, so branch early; the client \
                does not auto-compact",
        destination: "the \"Branch in new chat\" (also \"Open new branch\") control \
                     in the chat pane",
        class: None,
        evidence: "chatgpt-desktop/status-codes.md:37; messages.md:29; \
                  behaviours.md:36-37",
        unverified: false,
    },
    Condition {
        status: "Download failed / File Not Found",
        vocabulary: Vocabulary::Runtime,
        meaning: "a generated file is unavailable: \"files generated by ChatGPT \
                 expire quickly\", and the download must be under the 512 MB limit",
        wait_clears: false,
        action: "Re-download promptly, ensure Code Interpreter is enabled for Custom \
                GPTs, keep the file under the 512 MB limit, and disable any \
                VPN/proxy that could be dropping the upload host",
        destination: "the generated-files list in the conversation, and the Custom \
                     GPT's Code Interpreter setting",
        class: None,
        evidence: "chatgpt-desktop/status-codes.md:39; messages.md:31; \
                  behaviours.md:63",
        unverified: false,
    },
    Condition {
        status: "Blank screen, frozen page, or endless loading",
        vocabulary: Vocabulary::Runtime,
        meaning: "the app renders nothing",
        wait_clears: false,
        action: "Hard refresh (Cmd/Ctrl+Shift+R) or force-reload the desktop app, \
                sign out and in, clear site data for chatgpt.com, disable content \
                blockers, open a private window, disable the VPN or secure DNS, or \
                switch network",
        destination: "the app's own force-reload and the chatgpt.com site-data \
                     control",
        class: None,
        evidence: "chatgpt-desktop/status-codes.md:40; messages.md:32",
        unverified: false,
    },
    Condition {
        status: "Network configuration issue (macOS app) — \"Looks like \
                [certificate] is the wrong SSL certificate...\"",
        vocabulary: Vocabulary::Runtime,
        meaning: "SSL inspection / decryption on the network breaks the macOS \
                 desktop client",
        wait_clears: false,
        action: "Disable SSL inspection for the public OpenAI domains, update the \
                app, and involve IT — a filtered response body (not a block) is \
                itself a documented failure mode",
        destination: "the network administrator, per \
                     help.openai.com/en/articles/9247338",
        class: None,
        evidence: "chatgpt-desktop/status-codes.md:74; messages.md:40; \
                  behaviours.md:60-61",
        unverified: false,
    },
    Condition {
        status: "Cloudflare Zero Trust block (macOS/iOS apps)",
        vocabulary: Vocabulary::Runtime,
        meaning: "Zero Trust terminates the app's access until the policy is \
                 changed",
        wait_clears: false,
        action: "Follow the Zero Trust article to allow the ChatGPT app through the \
                policy",
        destination: "the Zero Trust dashboard, via \
                     help.openai.com/en/articles/10496569",
        class: None,
        evidence: "chatgpt-desktop/status-codes.md:76; behaviours.md:62",
        unverified: false,
    },
    Condition {
        status: "Upload failure — files.oaiusercontent.com is unreachable",
        vocabulary: Vocabulary::Runtime,
        meaning: "the network blocks the host the app uploads to, and the app asks \
                 the user to check network access or contact the network \
                 administrator",
        wait_clears: false,
        action: "Ask IT to allow `*.oaiusercontent.com`, and check that any web/URL \
                filtering is not answering with unexpected content",
        destination: "the network administrator, per \
                     help.openai.com/en/articles/9247338",
        class: None,
        evidence: "chatgpt-desktop/status-codes.md:73; messages.md:41; \
                  behaviours.md:60",
        unverified: false,
    },
    Condition {
        status: "App-wide elevated error rates (incident)",
        vocabulary: Vocabulary::Runtime,
        meaning: "the help centre itself opens with a live incident banner, so \
                 app-wide errors are an incident until it clears",
        wait_clears: true,
        action: "Treat app-wide errors as an incident and wait for \
                status.openai.com to clear; do not repair anything locally",
        destination: "status.openai.com/incidents",
        class: None,
        evidence: "chatgpt-desktop/status-codes.md:78",
        unverified: false,
    },
    Condition {
        status: "Desktop build below the Codex version floor",
        vocabulary: Vocabulary::Runtime,
        meaning: "\"Codex desktop app or VS Code extension version 26.429.30905 or \
                 later\" (CLI 0.128.0+) is required for the Bedrock config; older \
                 builds cannot use it",
        wait_clears: false,
        action: "Update the desktop app to 26.429.30905 or later before configuring \
                the Bedrock channel",
        destination: "the app's own update channel — which is **not documented**: \
                     behaviours.md:102-103 records that the release/version \
                     channel and auto-update behaviour are not published",
        class: None,
        evidence: "chatgpt-desktop/behaviours.md:26",
        unverified: false,
    },
    Condition {
        status: "~/.codex/config.toml will not satisfy the strict config",
        vocabulary: Vocabulary::Runtime,
        meaning: "the Codex CLI's strict config rejects unknown fields, and the \
                 app-side behaviour for a malformed shared file is not published — \
                 so the app either fails silently or fails through the CLI's own \
                 rules",
        wait_clears: false,
        action: "Remove the field the strict config rejects, or restore the file \
                from the tool's snapshot; do not let a rewrite invent fields",
        destination: "`~/.codex/config.toml` itself, against the CLI's schema at \
                     rust/configs/fixtures/codex/schema.json (the vendored \
                     `ModelProviderInfo` is `additionalProperties: false`, which is \
                     the precise reason an unknown field is refused rather than \
                     ignored) and rust/docs/software/codex-cli",
        class: Some(FailureClass::ConfigCorrupt),
        evidence: "chatgpt-desktop/behaviours.md:30,28; \
                  rust/configs/fixtures/codex/{valid,invalid}.config.toml",
        unverified: false,
    },
    Condition {
        status: "~/.codex/history.jsonl truncated, or a staging temp beside the config",
        vocabulary: Vocabulary::Runtime,
        meaning: "a partial write in the shared tree the app reads — a truncated \
                 transcript is the only copy of its tail",
        wait_clears: false,
        action: "Nothing by the tool: the bytes were snapshotted before anything \
                else and the tail is preserved, never consumed. Restore the tail \
                from the snapshot or repair it by hand",
        destination: "the artifact's own directory, `<home>/.codex/`",
        class: Some(FailureClass::PartialWrite),
        evidence: "chatgpt-desktop/behaviours.md:25,79; codex-cli/behaviours.md:76",
        unverified: false,
    },
    Condition {
        status: "CODEX_HOME relocates the tree the app reads",
        vocabulary: Vocabulary::Runtime,
        meaning: "every artifact above now lives under the effective root, so the \
                 app reads a `config.toml` that is not the one the operator edited",
        wait_clears: false,
        action: "Unset `CODEX_HOME` and restart, or migrate the tree by hand. \
                Pointing a client at a different directory is a state migration, \
                not a repair: discovery follows the root, a repair never writes \
                under it",
        destination: "the shell environment that sets `CODEX_HOME`, and the \
                     effective root it resolves to",
        class: Some(FailureClass::PathRelocated),
        evidence: "codex-cli/behaviours.md:76; chatgpt-desktop/behaviours.md:25",
        unverified: false,
    },
    Condition {
        status: "A [model_providers.<id>] block names an endpoint that is gone",
        vocabulary: Vocabulary::Runtime,
        meaning: "the app's only provider channel points at a dead base URL, and a \
                 dead remote provider is this class — never a repair that rewrites \
                 a correct config because the endpoint behind it died",
        wait_clears: false,
        action: "Remove or repoint that provider block; never let a repair edit the \
                rest of the file",
        destination: "`[model_providers.<id>]` in `<home>/.codex/config.toml`",
        class: Some(FailureClass::ProviderEndpointDead),
        evidence: "chatgpt-desktop/behaviours.md:79-80",
        unverified: false,
    },
    Condition {
        status: "A [mcp_servers.<name>] entry will not start",
        vocabulary: Vocabulary::Runtime,
        meaning: "the app has no MCP surface of its own, but the Codex view it \
                 hosts reads the CLI's MCP map out of the same file, so a \
                 registration whose stdio command is unresolvable or whose remote \
                 URL will not parse stops the Codex view's tools",
        wait_clears: false,
        action: "Disable-without-delete is the only verb and it is operator-toggled: \
                set the client's own enablement flag, never remove the entry",
        destination: "`[mcp_servers.<name>]` in `<home>/.codex/config.toml`, whose \
                     schema belongs to rust/docs/software/codex-cli",
        class: Some(FailureClass::PluginMcpBroken),
        evidence: "chatgpt-desktop/behaviours.md:84",
        unverified: false,
    },
    Condition {
        status: "Two app copies installed: \"ChatGPT\" and \"ChatGPT Classic\"",
        vocabulary: Vocabulary::Runtime,
        meaning: "the new desktop app and the previous one may both be installed; \
                 \"No migration required for Classic; new agent features are \
                 new-app only\"",
        wait_clears: false,
        action: "Launch \"ChatGPT\", not \"ChatGPT Classic\"; no migration is \
                required for Classic and none is offered",
        destination: "the OS application list (Launchpad / Start menu / .desktop)",
        class: None,
        evidence: "chatgpt-desktop/messages.md:53",
        unverified: false,
    },
    Condition {
        status: "The app's own local profile corrupts (site data, cookies, cache)",
        vocabulary: Vocabulary::Runtime,
        meaning: "the docs' own remedy for a blank screen — \"clear site data for \
                 chatgpt.com\" — proves a local store exists and can be cleared, \
                 which is the same store that can corrupt, be truncated, or be \
                 destroyed by a sign-out",
        wait_clears: false,
        action: "Sign out and in, then clear site data for chatgpt.com, then \
                hard-refresh — in that order, so the account survives",
        destination: "the app's own controls: **no path is published for this \
                     store**, which is why no artifact names it and no repair \
                     writes to it",
        class: None,
        evidence: "inferred from chatgpt-desktop/status-codes.md:40; \
                  messages.md:32",
        unverified: true,
    },
    Condition {
        status: "A turn is refused or moderated",
        vocabulary: Vocabulary::Runtime,
        meaning: "the app publishes no moderation or refusal wording of its own; the \
                 closest documented surface is a failed generation",
        wait_clears: false,
        action: "Click Regenerate, and if it repeats, rephrase the request and start \
                a new chat rather than retrying the same payload",
        destination: "the Regenerate control in the chat pane",
        class: None,
        evidence: "nearest documented analogue: \
                  chatgpt-desktop/status-codes.md:35. OpenAI publishes no \
                  refusal string for this app",
        unverified: true,
    },
    Condition {
        status: "An attachment or image exceeds a per-turn limit",
        vocabulary: Vocabulary::Runtime,
        meaning: "the app's analogue of a provider payload limit. The only sizes \
                 OpenAI publishes for it are the 512 MB *download* limit and the \
                 `*.oaiusercontent.com` upload host; no attachment-count or \
                 image-size limit is published for the desktop app",
        wait_clears: false,
        action: "Split the attachment across turns, keep each file under the \
                published 512 MB bound, and confirm the upload host is reachable",
        destination: "the attachment control in the composer",
        class: None,
        evidence: "partially documented: \
                  chatgpt-desktop/behaviours.md:63 and status-codes.md:39 (the \
                  512 MB sentence is about downloads)",
        unverified: true,
    },
    Condition {
        status: "The app crashes and leaves a dump",
        vocabulary: Vocabulary::Runtime,
        meaning: "an Electron-style app produces crash dumps and logs; none is \
                 documented for this client",
        wait_clears: false,
        action: "Collect the dump from the OS crash reporter and attach it to a \
                report; a rebuild of local state is never a substitute for it",
        destination: "the OS crash reporter — no path is published for the app's \
                     own logs",
        class: None,
        evidence: "not documented in the four files; inferred from the app's \
                  documented Electron-style shape \
                  (chatgpt-desktop/status-codes.md:9)",
        unverified: true,
    },
    Condition {
        status: "An auto-update lands mid-session",
        vocabulary: Vocabulary::Runtime,
        meaning: "the docs record the coexistence of \"ChatGPT\" and \"ChatGPT \
                 Classic\" but no release or auto-update channel, so an update can \
                 replace the running app underneath a run",
        wait_clears: true,
        action: "Let the update finish, restart the app, and resume the run from \
                the last completed turn — the transcript is account-synced, so \
                nothing is lost locally",
        destination: "the app's update prompt (channel not documented)",
        class: None,
        evidence: "inferred from chatgpt-desktop/messages.md:53 and \
                  behaviours.md:102-103",
        unverified: true,
    },
    // ------------------------------------------- account: quota and entitlement
    Condition {
        status: "Usage allowance exhausted",
        vocabulary: Vocabulary::Account,
        meaning: "\"Your usage for ChatGPT and Codex will be measured in tokens… If \
                 you reach your limit, you can wait for it to reset, upgrade your \
                 plan, or buy credits to continue using eligible features.\" One \
                 pool is shared across surfaces, so a ChatGPT-side burn starves a \
                 Codex-side run with nothing in the Codex view to say why. \
                 \"Instant chat will not draw from your usage\"",
        wait_clears: false,
        action: "Wait for the reset time, upgrade the plan, or buy credits. Credits \
                do not unlock models your plan cannot access, do not combine \
                subscriptions, and do not transfer usage between accounts — so the \
                exit is a plan change, not a top-up that widens model access",
        destination: "Settings → Usage in the app, where \"your combined remaining \
                     usage and reset times\" are visible",
        class: Some(FailureClass::ProviderQuotaExhausted),
        evidence: "chatgpt-desktop/status-codes.md:62-63; messages.md:42; \
                  behaviours.md:47-49",
        unverified: false,
    },
    Condition {
        status: "Usage limit reached (option shown but disabled)",
        vocabulary: Vocabulary::Account,
        meaning: "a model or intelligence option is displayed but disabled with a \
                 limit message or reset time",
        wait_clears: false,
        action: "Wait until the reset time shown, or choose another option — and \
                read the meter at Settings → Usage rather than retrying the \
                disabled one",
        destination: "the disabled option's own reset-time display, and \
                     Settings → Usage",
        class: Some(FailureClass::ProviderQuotaExhausted),
        evidence: "chatgpt-desktop/status-codes.md:51; messages.md:35",
        unverified: false,
    },
    Condition {
        status: "Device limit reached",
        vocabulary: Vocabulary::Account,
        meaning: "\"you can't use that paid account on this device. You may see the \
                 warning when you sign in or be signed out after a later check, \
                 even if the purchase went through and the account worked at \
                 first.\" Entitlement can expel a run mid-session; credits and \
                 usage resets do **not** clear it",
        wait_clears: false,
        action: "Log into another permitted account (\"Log into another account\" \
                is the button the app offers), or cancel and refund the account. \
                Signing out of one account does not guarantee another paid account \
                becomes eligible, and the limit is separate from the number of \
                accounts signed in at once",
        destination: "the sign-in / account-switch surface offered after the \
                     warning, and the cancellation flow for the refused account",
        class: None,
        evidence: "chatgpt-desktop/status-codes.md:59; messages.md:36; \
                  behaviours.md:50",
        unverified: false,
    },
    Condition {
        status: "Too many subscriptions associated with this card or device",
        vocabulary: Vocabulary::Account,
        meaning: "\"We can't complete this purchase\" — checkout blocked by a device \
                 or card restriction, which the docs distinguish from a bank \
                 decline",
        wait_clears: false,
        action: "Use the options on an existing permitted account; credits and usage \
                resets do not clear a restriction",
        destination: "the existing permitted account's plan options",
        class: None,
        evidence: "chatgpt-desktop/status-codes.md:60; messages.md:37; \
                  behaviours.md:50",
        unverified: false,
    },
    Condition {
        status: "OpenAI's services are not available in your country",
        vocabulary: Vocabulary::Account,
        meaning: "unsupported-country error at sign-up or API-key creation, and it \
                 \"can\" appear in a supported location \"after using your device \
                 in an unsupported region and returning home\"",
        wait_clears: false,
        action: "Confirm the country list, clear cache/cookies, try another browser \
                or a private window, and read the travel guidance before working \
                from an unsupported region",
        destination: "the supported-countries list, via \
                     help.openai.com/en/articles/7947663",
        class: None,
        evidence: "chatgpt-desktop/status-codes.md:61; messages.md:38",
        unverified: false,
    },
    Condition {
        status: "Workspace permission state (model availability is RBAC-decided)",
        vocabulary: Vocabulary::Account,
        meaning: "\"In a managed workspace, model availability can depend on \
                 workspace settings and role-based access controls. A model that \
                 is available to another member might not be available to you.\" \
                 Config cannot override workspace policy",
        wait_clears: false,
        action: "Confirm the intended workspace, then ask a workspace owner to \
                review model access; the navigation change \"does not change your \
                workspace's existing access permissions, security settings, \
                governance controls, or spend model\"",
        destination: "the workspace owner, and the workspace's model-access \
                     settings",
        class: None,
        evidence: "chatgpt-desktop/status-codes.md:52; behaviours.md:29,82",
        unverified: false,
    },
    Condition {
        status: "Temporary limitation after a ToS flag, security concern or \
                 account change",
        vocabulary: Vocabulary::Account,
        meaning: "\"Your account may be flagged…\" and \"Recent modifications to \
                 your subscription, plan, or payment information can lead to \
                 temporary limitations\"",
        wait_clears: false,
        action: "Wait and retry, review the policies, reset the password, and \
                enable 2FA",
        destination: "the account's security settings, and the policy review",
        class: None,
        evidence: "chatgpt-desktop/status-codes.md:53",
        unverified: false,
    },
    Condition {
        status: "We detect suspicious activity. / Unusual Activity Detected",
        vocabulary: Vocabulary::Account,
        meaning: "\"shown when our systems detect traffic that may resemble \
                 automated or unusual behavior\" — an agentic run is ejected \
                 mid-session by a security check, not by a key rotation",
        wait_clears: false,
        action: "Disable any flagged-IP VPN, restart, use a private window, stop \
                sharing the account, and change the password",
        destination: "the app's sign-in surface, and the account's security \
                     settings",
        class: Some(FailureClass::CredentialInvalid),
        evidence: "chatgpt-desktop/status-codes.md:33; messages.md:26; \
                  behaviours.md:71",
        unverified: false,
    },
    Condition {
        status: "Unusual activity has been detected from your device. Try again \
                 later",
        vocabulary: Vocabulary::Account,
        meaning: "a device-level block the network-recommendations article \
                 documents for iOS, where the Safari/App Attest check \
                 distinguishes a network problem from a device one",
        wait_clears: false,
        action: "Sign out and in, reinstall, disconnect the VPN, update, and check \
                the App Attest result in Safari",
        destination: "the device's App Attest check in Safari — **documented for \
                     iOS, not for desktop**, so this row is named for the desktop \
                     app by analogy only",
        class: Some(FailureClass::CredentialInvalid),
        evidence: "chatgpt-desktop/status-codes.md:75; messages.md:39 (both cite \
                  help.openai.com/en/articles/9247338, which scopes it to iOS)",
        unverified: true,
    },
    Condition {
        status: "CAPTCHA challenge",
        vocabulary: Vocabulary::Account,
        meaning: "\"OpenAI uses CAPTCHAs in ChatGPT to help minimize bot activity \
                 and spam\" — the docs name web, iOS and Android; \"While \
                 encountering CAPTCHAs occasionally is normal, you shouldn't \
                 constantly encounter them\"",
        wait_clears: false,
        action: "Disable the VPN, use a private window, and fix any non-standard \
                browser configuration; if it is constant, the traffic pattern — not \
                the challenge — is the thing to change",
        destination: "the challenge surface itself, and the browser configuration",
        class: None,
        evidence: "chatgpt-desktop/status-codes.md:64; behaviours.md:51",
        unverified: false,
    },
    Condition {
        status: "Selected model is at capacity. Please try a different model",
        vocabulary: Vocabulary::Account,
        meaning: "\"A model may still be temporarily unavailable even if no \
                 incident is listed\" — a per-model transient state whose \
                 documented remedy is a short wait",
        wait_clears: true,
        action: "Wait a few minutes and retry, or choose another model. This is the \
                row that must never be benched, rotated or reported as a plan \
                problem: a wait clears it",
        destination: "the model picker",
        class: None,
        evidence: "chatgpt-desktop/status-codes.md:50; messages.md:34; \
                  behaviours.md:74",
        unverified: false,
    },
    Condition {
        status: "Model gated by plan, or deprecated on this surface",
        vocabulary: Vocabulary::Account,
        meaning: "plans gate models — \"Additional new models become available \
                 after you upgrade\" — and \"GPT-4o and additional models were \
                 deprecated in ChatGPT on February 13, 2026. These models will \
                 continue to be available in the API\"",
        wait_clears: false,
        action: "Upgrade the plan for the gated model, or use the API for a model \
                deprecated on the app surface; model availability is a \
                subscription state and moves per surface",
        destination: "the plan upgrade surface, and platform.openai.com for the \
                     API path",
        class: None,
        evidence: "chatgpt-desktop/behaviours.md:52",
        unverified: false,
    },
    Condition {
        status: "Neither AWS_BEARER_TOKEN_BEDROCK nor the AWS chain yields \
                 credentials",
        vocabulary: Vocabulary::Account,
        meaning: "\"Codex checks authentication in this order: 1. \
                 AWS_BEARER_TOKEN_BEDROCK 2. AWS SDK credential chain\" and \"Do \
                 not use OPENAI_API_KEY for this configuration\" — the Codex view \
                 fails only when neither yields a credential, and a stale \
                 `OPENAI_API_KEY` is explicitly not consulted",
        wait_clears: false,
        action: "Set `AWS_BEARER_TOKEN_BEDROCK` first; otherwise supply the AWS SDK \
                chain — `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`, \
                `AWS_SESSION_TOKEN`, `AWS_PROFILE` or a named profile, `aws login` \
                or SSO. Never put a key in the file, and do not expect \
                `OPENAI_API_KEY` to be read",
        destination: "the shell environment, and `<home>/.aws/credentials` (the \
                     chain's file channel)",
        class: Some(FailureClass::CredentialInvalid),
        evidence: "chatgpt-desktop/behaviours.md:27,72,80",
        unverified: false,
    },
    Condition {
        status: "Account separation: two accounts at most, one active",
        vocabulary: Vocabulary::Account,
        meaning: "\"up to 2 separate ChatGPT accounts at a time… Only one account \
                 is active at a time. Each account keeps its own chats, files, \
                 memory, settings, and subscriptions.\" Enterprise owners \"can \
                 allow or block account switching\", and the docs scope the \
                 rollout to iOS/Android while web supports all plan types",
        wait_clears: false,
        action: "Confirm which account is active before blaming the run, and ask a \
                workspace owner whether switching is blocked for the org",
        destination: "the account-switch surface, and the workspace owner",
        class: None,
        evidence: "chatgpt-desktop/behaviours.md:41",
        unverified: false,
    },
    Condition {
        status: "Phone number required",
        vocabulary: Vocabulary::Account,
        meaning: "the Windows/macOS app asks for a mobile number from a supported \
                 country/region for verification — the same region rule that \
                 produces the unsupported-country state",
        wait_clears: false,
        action: "Add a mobile number from a supported country/region and complete \
                verification",
        destination: "the verification prompt in the Windows/macOS app",
        class: None,
        evidence: "chatgpt-desktop/status-codes.md:41; messages.md:33; \
                  behaviours.md:70",
        unverified: false,
    },
    Condition {
        status: "Automation patterns trip the security heuristics",
        vocabulary: Vocabulary::Account,
        meaning: "Suspicious Activity Alerts fire on \"Unusual Sign-In Behavior\", \
                 \"Inconsistent Usage Patterns: Sudden spikes in activity\" and \
                 \"Multiple Concurrent Sessions\"; \"These alerts are often \
                 cautionary\" but \"may also impact your access to certain \
                 features\"",
        wait_clears: false,
        action: "Serialize the runs, stop sharing the account, and expect a \
                challenge rather than a rate limit",
        destination: "the operator's own automation, and the account's security \
                     settings",
        class: None,
        evidence: "chatgpt-desktop/behaviours.md:51",
        unverified: false,
    },
];

/// Every condition the client exhibits, in the table's own order.
pub fn conditions() -> &'static [Condition] {
    CONDITIONS
}

/// Every condition the tool cannot clear on its own — which, for this client, is
/// all of them, because the app documents no recovery of its own.
///
/// The accessor exists so a report can enumerate the hard blocks without a reader
/// having to trust a prose summary, and so the `every_hard_block_names_its_route_out`
/// test can assert rule 51 over the whole table.
pub fn blocks() -> Vec<&'static Condition> {
    CONDITIONS
        .iter()
        .filter(|condition| condition.is_hard_block())
        .collect()
}

/// The conditions a short wait clears, named so the tool never benches an account
/// or bench-rotates for them: "Selected model is at capacity…" (a few minutes) and
/// an app-wide incident (until `status.openai.com` clears).
pub fn transient() -> Vec<&'static Condition> {
    CONDITIONS
        .iter()
        .filter(|condition| condition.wait_clears)
        .collect()
}

/// The condition a message string carries, matched on the client's own words.
///
/// This is what `chatgpt-desktop/messages.md` is *for* — "a reader can match the
/// string itself" — so a sweep that has captured an app message can name the
/// condition and its route out without guessing. A substring match, because the
/// app's strings arrive inside sentences and dialogs, and `None` for a string that
/// is not one of the published ones rather than a nearest-neighbour guess.
pub fn condition_for_message(text: &str) -> Option<&'static Condition> {
    let wanted = text.trim();
    if wanted.is_empty() {
        return None;
    }
    CONDITIONS
        .iter()
        .find(|condition| wanted.contains(condition.status))
}

/// The conditions that carry a registry class, so a detector's finding can name
/// the client's own words beside it.
pub fn conditions_for_class(class: FailureClass) -> Vec<&'static Condition> {
    CONDITIONS
        .iter()
        .filter(|condition| condition.class == Some(class))
        .collect()
}

/// A class this client does not exhibit, with the reason it does not.
///
/// Rule 51 cuts both ways: a class that is *named* as not-applicable, with its
/// reason, is a complete answer, and a class the tool silently cannot detect is an
/// unfinished requirement. Every row below is a class the four doc files give this
/// client no channel for, and the reason says why — including where the reason is
/// "the app plainly has such a store and publishes no path for it", which is a gap
/// in the documentation and not a licence to guess one.
#[derive(Clone, Copy, Debug)]
pub struct ClassNote {
    pub class: FailureClass,
    /// Why this client does not exhibit the class, and what a reader should do
    /// instead where there is something to do.
    pub reason: &'static str,
}

/// The seven classes this client does not exhibit, each with its reason.
///
/// Read together with [`chatgpt_desktop`]'s artifact list and [`CONDITIONS`], this
/// is the complete coverage answer: every one of the fourteen registry classes is
/// either carried by an artifact or a condition row, or named here.
pub const NOT_COVERED: &[ClassNote] = &[
    ClassNote {
        class: FailureClass::SchemaDrift,
        reason: "No version marker, legacy key shape or one-time migration marker \
                 is documented for the app, and none is documented for the shared \
                 Codex file in this client's four files — the schema is Codex \
                 CLI's and is documented under codex-cli. A malformed shared \
                 config is a *parse* failure (CONFIG-CORRUPT), not drift.",
    },
    ClassNote {
        class: FailureClass::StateLoss,
        reason: "The app's history is account-synced across web, mobile and \
                 desktop (behaviours.md:39), so the store that could fall out of a \
                 retention window is server-side and the tool cannot prune or \
                 restore it. No local retention setting is documented; the only \
                 documented expiry is OpenAI's own — \"files generated by ChatGPT \
                 expire quickly\" (status-codes.md:39).",
    },
    ClassNote {
        class: FailureClass::SessionDbCorrupt,
        reason: "The app is documented with **no local session database**: its \
                 chats are account-synced, and the one store in the tree it reads \
                 (`history.jsonl`, sessions/rollouts under `~/.codex`) is the \
                 Codex CLI's JSONL transcript, not a SQLite store. A desktop-side \
                 store plainly exists — the docs' own remedy is to \"clear site \
                 data for chatgpt.com\" — but no path is published, so this class \
                 names the gap instead of pointing a header check at an invented \
                 directory.",
    },
    ClassNote {
        class: FailureClass::StaleBackup,
        reason: "No backup or quarantine set is documented for the app, and the \
                 shared `~/.codex/config.toml` has no documented rotation in this \
                 client's files. A set with no rule is never pruned, and there is \
                 nothing here to prune.",
    },
    ClassNote {
        class: FailureClass::LockHeld,
        reason: "No lock is documented for the app or for the shared file in this \
                 client's four files. The runner's own `LockCheck` step is what a \
                 repair over the shared config takes, so a live writer still \
                 refuses a repair; a stale *client* lock simply has no artifact to \
                 probe.",
    },
    ClassNote {
        class: FailureClass::TrustApprovalLoss,
        reason: "No trust or approval artifact is documented for the app: MCP is \
                 the trust surface and it is the named gap (see \
                 [`mcp_channel_gap`]). Codex-side approvals would follow the \
                 Codex CLI's config, which is codex-cli's artifact, not this \
                 client's.",
    },
    ClassNote {
        class: FailureClass::EnvConfigInvalid,
        reason: "The app's env surface is a credential *selector*, not a coerced \
                 value: `AWS_BEARER_TOKEN_BEDROCK` wins when set and the AWS SDK \
                 chain is the fallback, with no coercion and no documented default \
                 to fall back to (behaviours.md:27,80). There is no row to check, \
                 so the class has no detector here. The case that *is* worth an \
                 alarm — a stale `OPENAI_API_KEY` set and explicitly not consulted \
                 — needs a credential-selector env kind, which is a shared-code \
                 request rather than something this file can express.",
    },
];

/// The named gap in this client's MCP surface, and the route out anyway.
///
/// `chatgpt-desktop/behaviours.md:84` is explicit: **MCP registration is not
/// documented for the ChatGPT desktop app** in the fetched help-centre pages — no
/// `mcp.json` path, no settings page for MCP servers — so "an MCP server cannot be
/// registered through a documented ChatGPT-Desktop channel". Naming that is the
/// honest answer; inventing a path or a dialog would be the guess-plus-write this
/// corpus forbids. The route out that does exist is the file the app *is*
/// documented to read: the Codex view's `[mcp_servers.<name>]` in
/// `<home>/.codex/config.toml`, whose schema belongs to Codex CLI.
pub fn mcp_channel_gap() -> &'static str {
    "MCP registration is not documented for the ChatGPT desktop app: no mcp.json \
     path and no settings page are published for it, so an MCP server cannot be \
     registered through a documented ChatGPT-Desktop channel. The one channel the \
     app is documented to read is its Codex view's `[mcp_servers.<name>]` in \
     `~/.codex/config.toml`, which belongs to Codex CLI's schema (see \
     rust/docs/software/codex-cli). The tool registered nothing and invented no \
     path."
}

/// The per-class destination phrase this client's own docs give, to replace the
/// generic tail of the design §4 template.
///
/// The three operator-action arms that already exist in
/// `recovery/mcp.rs:146-174` are generic; `RECOVERY-REMAINING-CLASSES.md` names the
/// per-client destination as the work each adapter owes. This is this client's
/// share of it. The per-client dispatch the coordinator is asked for once is
/// `adapters::operator_action_tail(slug, class) -> Option<String>`, which calls
/// this module's `chatgpt_desktop::operator_action_tail(class)` and appends the
/// result to the §4 template before the closing clause — and a test asserts every
/// arm names a destination rather than a bare failure.
pub fn operator_action_tail(class: FailureClass) -> Option<&'static str> {
    match class {
        FailureClass::ProviderQuotaExhausted => Some(
            "the account's allowance is exhausted. ChatGPT and Codex share one \
             token-metered pool (\"Your usage for ChatGPT and Codex will be \
             measured in tokens\"), so a ChatGPT-side burn starves a Codex-side run \
             with nothing in the Codex view to say why. Documented remedies: wait \
             for it to reset — the combined remaining usage and reset times are \
             visible in Settings → Usage — upgrade your plan, or buy credits. \
             Credits do not unlock models your plan cannot access, do not combine \
             subscriptions, and do not transfer usage between accounts; Instant \
             chat does not draw from your usage.",
        ),
        FailureClass::CredentialInvalid => Some(
            "the credential is the ChatGPT account sign-in, not a key file: a \
             session the security checks have ejected (\"We detect suspicious \
             activity.\" / \"Unusual Activity Detected\") is a sign-in problem. \
             Documented remedy: sign out and sign in again, stop sharing the \
             account, change the password, enable 2FA, and disable any flagged-IP \
             VPN. For the Codex view's Bedrock channel the documented order is \
             `AWS_BEARER_TOKEN_BEDROCK` first, then the AWS SDK credential chain; \
             \"Do not use `OPENAI_API_KEY` for this configuration\". The tool never \
             writes a credential and never copies one.",
        ),
        FailureClass::PathRelocated => Some(
            "`CODEX_HOME` relocates the `~/.codex` tree the app's Codex view \
             reads, so `config.toml`, `history.jsonl` and every session now live \
             under the effective root. Documented remedy: unset `CODEX_HOME` and \
             restart, or migrate the tree by hand.",
        ),
        FailureClass::ProviderEndpointDead => Some(
            "a provider block in `[model_providers.<id>]` in `~/.codex/config.toml` \
             — the app's only documented provider channel — names an endpoint that \
             is gone. Documented remedy: remove or repoint that provider block.",
        ),
        FailureClass::ConfigCorrupt => Some(
            "`~/.codex/config.toml`, the only file this app is documented to read, \
             does not satisfy the strict config the Codex CLI enforces (an unknown \
             field is rejected), and the app-side behaviour for a malformed shared \
             file is explicitly not published. Documented remedy: repair the file \
             by hand or remove the rejected field; the tool did not write it.",
        ),
        FailureClass::PartialWrite => Some(
            "`~/.codex/history.jsonl` is truncated, or a staging temp sits beside \
             the shared config. The bytes were snapshotted before anything else and \
             the tail is preserved, never consumed, because a truncated transcript \
             is the only copy of its tail. Documented remedy: restore the tail from \
             the tool's snapshot or repair it by hand.",
        ),
        FailureClass::PluginMcpBroken => Some(
            "the app has no documented MCP surface — no mcp.json path and no \
             settings page are published for ChatGPT — so an MCP registration \
             cannot be repaired through this client. The one map in the tree it \
             reads is the Codex view's `[mcp_servers.<name>]` in \
             `~/.codex/config.toml`, which belongs to Codex CLI's schema. The only \
             verb is disable-without-delete and it is operator-toggled.",
        ),
        _ => None,
    }
}

/// The whole operator-action sentence for a finding this client cannot repair.
///
/// This is the design §4 template (`recovery/mcp.rs:134-145`), quoted so the
/// wording lives beside the data, with this client's own destination substituted
/// for the generic tail. A bare failure is a defect: the operator cannot act on it
/// and neither can the agent.
pub fn operator_action(class: FailureClass) -> String {
    // A plan or endpoint condition is not one any local edit would clear, so the
    // sentence says so rather than implying a repair was declined.
    let closing = match class {
        FailureClass::ProviderQuotaExhausted
        | FailureClass::ProviderEndpointDead
        | FailureClass::PathRelocated => "No configuration change was made and none would help.",
        _ => "No configuration change was made.",
    };
    match operator_action_tail(class) {
        Some(tail) => format!("Operator action required — ChatGPT Desktop: {tail} {closing}"),
        None => format!(
            "Operator action required — ChatGPT Desktop: {class} ({summary}). \
             Documented remedies are named in the client's own documentation. \
             {closing}",
            summary = class.summary()
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A synthetic home, never the operator's own (rule 26: no path from any one
    /// machine, and a test that hardcodes a real username passes on one host and
    /// proves nothing on another).
    const HOME: &str = "/tmp/adapter-home";

    /// The path this host's separator produces for a relative form, so a test
    /// asserts the resolved path rather than the string it was built from.
    fn expected(relative: &str) -> String {
        let separator = std::path::MAIN_SEPARATOR.to_string();
        format!("{HOME}{separator}{}", relative.replace('/', &separator))
    }

    /// The shared Codex tree resolves under the home the tool resolved, and an
    /// empty home resolves to nothing rather than to a relative path in the
    /// working directory.
    ///
    /// Revert: hardcode an absolute path, or let an empty home fall through to a
    /// bare `.codex/config.toml` — both make the adapter write where it means to
    /// on one host and nowhere useful on another.
    #[test]
    fn the_shared_codex_tree_resolves_under_the_resolved_home() {
        let adapter = chatgpt_desktop(HOME);
        let config = adapter
            .artifacts
            .iter()
            .find(|artifact| artifact.id == "codex-config")
            .expect("the codex config");
        assert_eq!(config.path, expected(".codex/config.toml"));
        assert_eq!(
            config.shape,
            Shape::Toml,
            "the shape the client's own file is"
        );
        let history = adapter
            .artifacts
            .iter()
            .find(|artifact| artifact.id == "codex-history")
            .expect("the codex transcript");
        assert_eq!(history.path, expected(".codex/history.jsonl"));
        let credentials = adapter
            .artifacts
            .iter()
            .find(|artifact| artifact.id == "codex-bedrock-credentials")
            .expect("the bedrock credential channel");
        assert_eq!(credentials.path, expected(".aws/credentials"));
        assert_eq!(
            credentials.shape,
            Shape::SecretStore,
            "presence-checked and never written"
        );
        assert!(codex_config_path("").is_empty(), "no home is no target");
        assert!(aws_credentials_path("").is_empty());
        assert!(codex_root("").is_empty());
    }

    /// No artifact points at a tree the docs do not name.
    ///
    /// The app's own profile, site data, cache and crash dumps are *not* resolved
    /// anywhere: `chatgpt-desktop/README.md` records the config path as UNVERIFIED
    /// and `rust/configs/software.40.md:93-94` states that no path was guessed to
    /// close a gap, because a wrong path writes into a file that is not read.
    /// Revert: add `<home>/.config/ChatGPT` to look complete.
    #[test]
    fn no_app_tree_is_invented() {
        let adapter = chatgpt_desktop(HOME);
        for artifact in &adapter.artifacts {
            assert!(
                artifact.path.starts_with(HOME),
                "{} resolves outside the home the tool resolved",
                artifact.path
            );
            assert!(
                artifact.path.contains(".codex") || artifact.path.contains(".aws"),
                "{} is not a root this client's docs cite",
                artifact.path
            );
        }
        assert!(
            !adapter
                .artifacts
                .iter()
                .any(|artifact| artifact.path.to_ascii_lowercase().contains("chatgpt")),
            "no invented ChatGPT app directory"
        );
    }

    /// An account-gated client self-heals nothing: the docs name no retry
    /// parameters and only user actions (`chatgpt-desktop/behaviours.md:95-97`), so
    /// `self_heals` is empty as a documentation fact.
    ///
    /// Revert: declare `self_heals: vec![ConfigCorrupt]` because a chatbox-style
    /// restore looks standard — there is no backup set and no documented recovery
    /// to inherit here.
    #[test]
    fn an_account_gated_client_self_heals_nothing() {
        let adapter = chatgpt_desktop(HOME);
        assert_eq!(adapter.slug, "chatgpt-desktop");
        assert_eq!(adapter.display, "ChatGPT Desktop");
        assert!(
            adapter.self_heals.is_empty(),
            "the app documents no recovery of its own"
        );
        assert!(!adapter.unresearched, "its behaviour is documented");
        assert!(
            adapter.fatal.contains(&FailureClass::ConfigCorrupt),
            "a malformed shared config stops the Codex view (behaviours.md:30)"
        );
        assert!(!adapter.artifacts.is_empty(), "it names the tree it reads");
    }

    /// Rule 51 over the whole table: every hard block names its exact action and
    /// its exact destination, and cites where the docs say so.
    ///
    /// Revert: add a condition row with an empty `action` — a failure reported with
    /// no route out — and this is the test that catches it.
    #[test]
    fn every_hard_block_names_its_action_and_destination() {
        assert!(!CONDITIONS.is_empty(), "the inventory is exhaustive");
        for condition in CONDITIONS {
            assert!(
                !condition.action.trim().is_empty(),
                "{} has no action",
                condition.status
            );
            assert!(
                !condition.destination.trim().is_empty(),
                "{} has no destination",
                condition.status
            );
            assert!(
                !condition.evidence.trim().is_empty(),
                "{} is not cited",
                condition.status
            );
            assert!(
                !condition.status.trim().is_empty(),
                "a condition with no name cannot be recognised"
            );
        }
        assert_eq!(
            blocks().len(),
            CONDITIONS.len(),
            "every condition here is one the tool cannot clear on its own"
        );
        assert!(
            CONDITIONS
                .iter()
                .all(|condition| condition.vocabulary == Vocabulary::Runtime
                    || condition.vocabulary == Vocabulary::Account),
            "every row is on one side of the table"
        );
    }

    /// The two vocabularies never mix: no runtime block is prescribed a plan
    /// change, and no account state is prescribed a config edit.
    ///
    /// Revert: answer a websocket block with "upgrade your plan", or answer a
    /// quota with "repair the file" — both are the conflation the operator's table
    /// exists to prevent.
    #[test]
    fn the_two_vocabularies_never_mix() {
        // Remedies that belong to the account half only.
        const ACCOUNT_REMEDIES: &[&str] = &[
            "upgrade your plan",
            "buy credits",
            "plan upgrade",
            "cancel and refund",
            "log into another account",
        ];
        // Remedies that belong to the client half only.
        const RUNTIME_REMEDIES: &[&str] = &[
            "repair the file",
            "restore the file",
            "unset the variable",
            "enablement flag",
        ];
        for condition in CONDITIONS {
            let text = format!("{} {}", condition.action, condition.destination);
            let lowered = text.to_ascii_lowercase();
            if condition.vocabulary == Vocabulary::Runtime {
                for remedy in ACCOUNT_REMEDIES {
                    assert!(
                        !lowered.contains(remedy),
                        "{} is a runtime block but is prescribed: {remedy}",
                        condition.status
                    );
                }
                assert!(
                    condition.class != Some(FailureClass::ProviderQuotaExhausted),
                    "{} is a runtime block and must never carry a quota class",
                    condition.status
                );
            } else {
                for remedy in RUNTIME_REMEDIES {
                    assert!(
                        !lowered.contains(remedy),
                        "{} is an account state but is prescribed: {remedy}",
                        condition.status
                    );
                }
            }
        }
    }

    /// A wait clears exactly two conditions, and the account's hard states are
    /// never among them: "never bench an account for a condition a wait would
    /// clear", and never treat a plan wall as a throttle either.
    #[test]
    fn a_wait_clears_capacity_and_never_the_account_state() {
        let waiting = transient();
        assert!(
            waiting
                .iter()
                .any(|condition| condition.status.contains("at capacity")),
            "capacity is the documented few-minutes wait"
        );
        assert!(
            waiting
                .iter()
                .any(|condition| condition.status.contains("incident")),
            "an app-wide incident clears on the platform's side"
        );
        for condition in CONDITIONS {
            if condition.class == Some(FailureClass::ProviderQuotaExhausted) {
                assert!(
                    !condition.wait_clears,
                    "{} is a quota, and a quota is the operator's named manual case",
                    condition.status
                );
            }
            if condition.status.contains("Device limit reached")
                || condition.status.contains("not available in your country")
            {
                assert!(
                    !condition.wait_clears,
                    "{} is an entitlement wall, not a throttle",
                    condition.status
                );
            }
        }
    }

    /// A device limit is an entitlement block, not a quota: the docs are explicit
    /// that credits and usage resets do not clear it, so it must never be folded
    /// into `PROVIDER-QUOTA-EXHAUSTED` and answered with a top-up.
    ///
    /// Revert: give the device-limit row the quota class so one arm covers both —
    /// the operator is then told to buy credits for something credits do not clear.
    #[test]
    fn a_device_limit_is_not_a_quota() {
        let device = CONDITIONS
            .iter()
            .find(|condition| condition.status == "Device limit reached")
            .expect("the device limit row");
        assert_ne!(
            device.class,
            Some(FailureClass::ProviderQuotaExhausted),
            "credits and usage resets do not clear it"
        );
        assert_eq!(device.vocabulary, Vocabulary::Account);
        let lowered = format!("{} {}", device.action, device.meaning).to_ascii_lowercase();
        assert!(
            lowered.contains("do **not** clear it") || lowered.contains("credits"),
            "the row states the exits that do not work: {lowered}"
        );
        assert!(
            device.action.contains("Log into another account"),
            "the app's own button is the documented route out: {action}",
            action = device.action
        );
    }

    /// The client's own words recognise a condition, which is what
    /// `chatgpt-desktop/messages.md` exists for — "a reader can match the string
    /// itself". A string that is not one of the published ones answers `None`
    /// rather than a nearest-neighbour guess.
    #[test]
    fn the_clients_own_words_recognise_a_condition() {
        let websocket =
            condition_for_message("An error occurred while connecting to the websocket.")
                .expect("the published string");
        assert_eq!(websocket.vocabulary, Vocabulary::Runtime);
        assert!(
            websocket.action.contains("Upgrade: websocket"),
            "the action names the transport, not a generic retry: {action}",
            action = websocket.action
        );
        let device = condition_for_message("Device limit reached").expect("the published string");
        assert_eq!(device.vocabulary, Vocabulary::Account);
        let capacity =
            condition_for_message("Selected model is at capacity. Please try a different model")
                .expect("the published string");
        assert!(capacity.wait_clears, "a few minutes clears it");
        assert!(
            condition_for_message("").is_none(),
            "an empty string names nothing"
        );
        assert!(
            condition_for_message("some sentence from another client").is_none(),
            "no nearest-neighbour guess"
        );
    }

    /// Every one of the fourteen registry classes is either carried by this
    /// client or named with its reason — the tracker's "covered or named".
    ///
    /// Revert: drop a class from both the artifact record and `NOT_COVERED` and the
    /// registry silently loses a client's coverage of it.
    #[test]
    fn every_class_is_covered_or_named() {
        const ALL_CLASSES: &[FailureClass] = &[
            FailureClass::ConfigCorrupt,
            FailureClass::PartialWrite,
            FailureClass::SchemaDrift,
            FailureClass::StateLoss,
            FailureClass::SessionDbCorrupt,
            FailureClass::CredentialInvalid,
            FailureClass::StaleBackup,
            FailureClass::PluginMcpBroken,
            FailureClass::LockHeld,
            FailureClass::TrustApprovalLoss,
            FailureClass::ProviderEndpointDead,
            FailureClass::EnvConfigInvalid,
            FailureClass::ProviderQuotaExhausted,
            FailureClass::PathRelocated,
        ];
        let adapter = chatgpt_desktop(HOME);
        for class in ALL_CLASSES {
            let carried = adapter.self_heals.contains(class)
                || adapter.degrades_silently.contains(class)
                || adapter.fatal.contains(class)
                || CONDITIONS
                    .iter()
                    .any(|condition| condition.class == Some(*class));
            let named = NOT_COVERED
                .iter()
                .any(|note| note.class == *class && !note.reason.trim().is_empty());
            assert!(carried || named, "{class} is either covered or named");
        }
        // No class is both, and none is claimed twice over.
        for note in NOT_COVERED {
            assert!(
                !adapter.self_heals.contains(&note.class)
                    && !adapter.degrades_silently.contains(&note.class)
                    && !adapter.fatal.contains(&note.class)
                    && !CONDITIONS
                        .iter()
                        .any(|condition| condition.class == Some(note.class)),
                "{} is declared not-covered while something claims it",
                note.class
            );
        }
    }

    /// The operator-action sentence names this client's own destination, and ends
    /// with the no-change clause — not a bare failure the operator cannot act on.
    ///
    /// Revert: emit the generic template without the per-client tail (the operator
    /// is told "documented remedies are named in the client's own documentation"
    /// and sent to read four files), or drop the closing clause (a repair looks
    /// declined rather than impossible).
    #[test]
    fn the_operator_action_names_the_route_out() {
        let quota = operator_action(FailureClass::ProviderQuotaExhausted);
        assert!(
            quota.starts_with("Operator action required — ChatGPT Desktop:"),
            "{quota}"
        );
        assert!(quota.contains("Settings → Usage"), "{quota}");
        assert!(
            quota.contains("No configuration change was made and none would help"),
            "{quota}"
        );
        let credential = operator_action(FailureClass::CredentialInvalid);
        assert!(
            credential.contains("AWS_BEARER_TOKEN_BEDROCK"),
            "{credential}"
        );
        assert!(
            credential.contains("No configuration change was made."),
            "{credential}"
        );
        let relocated = operator_action(FailureClass::PathRelocated);
        assert!(relocated.contains("CODEX_HOME"), "{relocated}");
        let dead = operator_action(FailureClass::ProviderEndpointDead);
        assert!(dead.contains("[model_providers.<id>]"), "{dead}");
        let corrupt = operator_action(FailureClass::ConfigCorrupt);
        assert!(corrupt.contains("~/.codex/config.toml"), "{corrupt}");
        let partial = operator_action(FailureClass::PartialWrite);
        assert!(partial.contains("history.jsonl"), "{partial}");
        let mcp = operator_action(FailureClass::PluginMcpBroken);
        assert!(mcp.contains("mcp.json"), "{mcp}");
        // A class this client does not carry still answers, with the shared
        // template's tail, rather than an empty string.
        let other = operator_action(FailureClass::SessionDbCorrupt);
        assert!(
            other.contains("Documented remedies are named in the client's own documentation"),
            "{other}"
        );
        assert!(operator_action_tail(FailureClass::SessionDbCorrupt).is_none());
    }

    /// The MCP gap is named, with the route out that does exist, and no artifact
    /// claims a channel the docs do not give.
    ///
    /// Revert: add an `mcp_entry_key` for an invented app-level `mcp.json` — the
    /// guess-plus-write this corpus forbids.
    #[test]
    fn the_mcp_gap_is_named_not_guessed() {
        let gap = mcp_channel_gap();
        assert!(gap.contains("not documented"), "{gap}");
        assert!(gap.contains("mcp.json"), "{gap}");
        assert!(
            gap.contains("[mcp_servers.<name>]"),
            "the route out that exists: {gap}"
        );
        assert!(!gap.contains("/home"), "no invented absolute path: {gap}");
        let adapter = chatgpt_desktop(HOME);
        for artifact in &adapter.artifacts {
            assert!(
                artifact.mcp_entry_key.is_none(),
                "{} must not claim an MCP map the app's docs do not give",
                artifact.id
            );
        }
    }

    /// The credential channel is the documented one: the env var first, the AWS
    /// chain behind it, and `OPENAI_API_KEY` explicitly *not* consulted — so it is
    /// never one of the keys an empty value condemns.
    #[test]
    fn the_credential_channel_is_documented_not_invented() {
        let row = CONDITIONS
            .iter()
            .find(|condition| condition.status.contains("AWS_BEARER_TOKEN_BEDROCK"))
            .expect("the credential resolution order row");
        assert!(
            row.action.contains("AWS_BEARER_TOKEN_BEDROCK"),
            "{action}",
            action = row.action
        );
        assert!(
            row.meaning.contains("OPENAI_API_KEY"),
            "the docs' own exclusion is quoted: {meaning}",
            meaning = row.meaning
        );
        assert_eq!(row.class, Some(FailureClass::CredentialInvalid));
        let adapter = chatgpt_desktop(HOME);
        let credentials = adapter
            .artifacts
            .iter()
            .find(|artifact| artifact.id == "codex-bedrock-credentials")
            .expect("the bedrock credential channel");
        assert_eq!(
            credentials.credential_keys,
            ["aws_access_key_id", "aws_secret_access_key"],
            "the chain's own keys, and nothing else"
        );
        assert!(
            !credentials.credential_keys.contains(&"OPENAI_API_KEY"),
            "a stale OPENAI_API_KEY is explicitly not consulted for this configuration"
        );
    }

    /// The relocation variable is declared once and never followed to write: the
    /// class's verb is a report, and the detector reads the variable from the
    /// adapter.
    #[test]
    fn a_relocation_variable_is_declared_and_never_followed_to_write() {
        let adapter = chatgpt_desktop(HOME);
        let relocation = adapter
            .artifacts
            .iter()
            .find(|artifact| artifact.relocation_vars.contains(&"CODEX_HOME"))
            .expect("the relocation variable");
        assert_eq!(relocation.default_roots, [".codex"], "what it shadows");
        assert!(
            !relocation.gate_installed,
            "discovery follows the relocated root; a repair never writes under it"
        );
        let row = conditions_for_class(FailureClass::PathRelocated)
            .into_iter()
            .next()
            .expect("the relocation row");
        assert!(
            row.action.contains("state migration"),
            "{action}",
            action = row.action
        );
    }
}
