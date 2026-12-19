//! Windsurf — the writer whose config path depends on the **release channel**,
//! and whose remote arm names its endpoint `serverUrl` rather than `url`.
//!
//! # The channel is data, and this module resolves it rather than hardcoding it
//!
//! `rust/docs/software/windsurf/behaviours.md:25` and `:42`, both citing
//! docs.devin.ai/cli/reference/configuration/read-config-from:
//!
//! > "Devin CLI reads from the Windsurf config directory matching its own
//! > channel: stable reads from `~/.codeium/windsurf/`, next reads from
//! > `~/.codeium/windsurf-next/`, insiders reads from `~/.codeium/windsurf-insiders/`."
//!
//! > "Channel mapping | stable → `~/.codeium/windsurf/`, next →
//! > `~/.codeium/windsurf-next/`, insiders → `~/.codeium/windsurf-insiders/`"
//!
//! and the conclusion drawn there: *"The Windsurf install's release channel
//! changes every home path — **a writer must not hardcode
//! `~/.codeium/windsurf/`**."*
//!
//! So the path is not assembled from a constant. It is the **inventory entry's
//! own path with its channel segment swapped**, where the segment to swap in
//! comes from, in this order:
//!
//! 1. [`CHANNEL_ENV_VAR`] — an explicit operator choice, which always wins;
//! 2. the one channel directory that actually exists under `~/.codeium/`, when
//!    exactly one does. This is the case that resolves on a real machine: the
//!    install on disk decides, not a table;
//! 3. when no channel directory exists yet — a first install, where the writer is
//!    creating the file — the channel **the inventory entry's own path names**,
//!    read out of the entry by [`channel_in_path`] rather than assumed. The
//!    entry says `~/.codeium/windsurf/mcp_config.json`, so the entry answers
//!    "stable"; this module never states that answer itself;
//! 4. when **more than one** channel directory exists, the write is **refused**,
//!    naming every candidate and the variable that disambiguates. Two installs
//!    side by side means two files, and only one of them is read by the running
//!    client: writing to the other is a write nobody reads, and writing to both
//!    is a write the operator did not ask for. `WRITABLE-SURFACE.md` §D's rule is
//!    the one this follows — *"a guess plus a write is data loss."*
//!
//! Every one of those four answers is carried in [`ChannelResolution::why`], so
//! a report says which channel was written and how that was decided.
//!
//! # The remote arm's key is `serverUrl`
//!
//! The inventory's own `notes` for this row: *"Documented uniqueness: the remote
//! arm's URL key is `serverUrl`, not `url`."* `PLUGIN-MCP-SURFACE.md` §131 and
//! §554 agree, and add the caveat that the vendor docs also accept `url` for the
//! same shape — "so a writer should prefer the documented `serverUrl` key for
//! Windsurf and `url` elsewhere". [`apply_windsurf_fields`] performs exactly that
//! rename and nothing else.
//!
//! # What is not invented
//!
//! * **No `type` on the entry.** The research establishes the URL key and no
//!   other field of the remote arm; `WRITABLE-SURFACE.md` §"The clients whose
//!   surface is established but shape-unverified" is the discipline for the rest.
//!   A `type` would be a guess.
//! * **No provider and no model.** Windsurf is account-gated with no local
//!   provider config file (`WRITABLE-SURFACE.md` §B1).
//! * **No repair of a malformed file.** §D item 10 records Windsurf's
//!   parse-failure behaviour as undocumented; a file that does not parse is
//!   refused by [`crate::writers::merge`] and left exactly as it was.

use omega_logging::{Attr, Logger};
use omega_settings::settings::SoftwareTarget;
use serde_json::Value;

use crate::writers::descriptor::{ConfigFormat, Descriptor, Platform, RefusalCode};
use crate::writers::{
    Desired, Transport, WriteOutcome, WriteStatus, refusal, slice_desired, write_with_backup,
};

/// The inventory slug this module writes.
pub const SLUG: &str = "windsurf";

/// The environment variable an operator sets to choose the channel.
///
/// Named `OMEGA_…` rather than something the vendor might later claim, because
/// it is the tool's own disambiguator and not a client setting.
pub const CHANNEL_ENV_VAR: &str = "OMEGA_WINDSURF_CHANNEL";

/// The directory name the shared `mcpServers` file lives in, relative to the
/// channel directory: `mcp_config.json`.
pub const CONFIG_FILE_NAME: &str = "mcp_config.json";

/// The key a Windsurf remote registration names its endpoint by.
pub const REMOTE_URL_KEY: &str = "serverUrl";

/// One Windsurf release channel and the `~/.codeium/` subdirectory it owns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    /// `~/.codeium/windsurf/`
    Stable,
    /// `~/.codeium/windsurf-next/`
    Next,
    /// `~/.codeium/windsurf-insiders/`
    Insiders,
}

impl Channel {
    /// All three, in the order `behaviours.md:42` lists them.
    pub const ALL: [Channel; 3] = [Channel::Stable, Channel::Next, Channel::Insiders];

    /// The `~/.codeium/` subdirectory this channel owns.
    #[must_use]
    pub fn dir_name(self) -> &'static str {
        match self {
            Channel::Stable => "windsurf",
            Channel::Next => "windsurf-next",
            Channel::Insiders => "windsurf-insiders",
        }
    }

    /// The channel's own name, as an operator would spell it.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Channel::Stable => "stable",
            Channel::Next => "next",
            Channel::Insiders => "insiders",
        }
    }

    /// Parses either spelling: the channel's own name or its directory name.
    #[must_use]
    pub fn parse(value: &str) -> Option<Channel> {
        let folded = value.trim().to_ascii_lowercase();
        Channel::ALL
            .into_iter()
            .find(|channel| channel.as_str() == folded || channel.dir_name() == folded)
    }
}

/// How the channel was decided, and what was found while deciding it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChannelResolution {
    /// The channel the write targets.
    pub channel: Channel,
    /// How it was decided, in the words a report prints. This is the "which
    /// channel and why" the writer's contract asks for.
    pub why: String,
    /// Every channel directory found under the Codeium home, whether or not it
    /// won. Empty when none exists.
    pub found: Vec<Channel>,
    /// Whether more than one channel directory was found, which is the case the
    /// writer refuses on.
    pub ambiguous: bool,
}

impl ChannelResolution {
    /// One line for a report.
    #[must_use]
    pub fn summary(&self) -> String {
        let found = if self.found.is_empty() {
            "none".to_string()
        } else {
            self.found
                .iter()
                .map(|c| c.dir_name())
                .collect::<Vec<_>>()
                .join(", ")
        };
        format!(
            "channel {} ({}) — found [{}]",
            self.channel.dir_name(),
            self.why,
            found
        )
    }
}

/// The environment lookup [`descriptor_for`] uses: the running process's own.
#[must_use]
pub fn process_env(key: &str) -> String {
    std::env::var(key).unwrap_or_default()
}

/// Which channel directory exists under `~/.codeium/`, and what was decided.
///
/// `lookup` supplies the environment, so a test decides what is exported rather
/// than inheriting the machine's.
#[must_use]
pub fn resolve_channel(
    home: &str,
    entry_path: &str,
    lookup: &dyn Fn(&str) -> String,
) -> ChannelResolution {
    let codeium = crate::writers::descriptor::expand_path("~/.codeium", home)
        .unwrap_or_else(|| ".codeium".to_string());
    let found: Vec<Channel> = Channel::ALL
        .into_iter()
        .filter(|channel| {
            std::path::Path::new(&format!(
                "{}/{}",
                codeium.trim_end_matches(['/', '\\']),
                channel.dir_name()
            ))
            .is_dir()
        })
        .collect();

    // 1. An explicit operator choice wins over everything on disk.
    let chosen = lookup(CHANNEL_ENV_VAR);
    if let Some(channel) = Channel::parse(&chosen) {
        return ChannelResolution {
            channel,
            why: format!("{CHANNEL_ENV_VAR} names {}", channel.as_str()),
            found,
            ambiguous: false,
        };
    }

    // 2. Exactly one channel on disk resolves without a guess.
    if found.len() == 1
        && let Some(channel) = found.first().copied()
    {
        return ChannelResolution {
            channel,
            why: format!(
                "it is the only channel directory present under ~/.codeium ({})",
                channel.dir_name()
            ),
            found,
            ambiguous: false,
        };
    }

    // 3. None present: the entry's own path answers, read out of the entry.
    if found.is_empty() {
        let named = channel_in_path(entry_path);
        let channel = named.unwrap_or(Channel::Stable);
        return ChannelResolution {
            channel,
            why: match named {
                Some(_) => format!(
                    "no channel directory exists yet; the inventory entry's own path names \
                     {} ({})",
                    channel.as_str(),
                    channel.dir_name()
                ),
                None => format!(
                    "no channel directory exists yet and the inventory entry's path names \
                     no channel segment; {} ({}) is the documented default",
                    channel.as_str(),
                    channel.dir_name()
                ),
            },
            found,
            ambiguous: false,
        };
    }

    // 4. Several present: refuse rather than pick.
    ChannelResolution {
        channel: Channel::Stable,
        why: format!(
            "{} channel directories are present under ~/.codeium; none is chosen, because \
             only one of them is read by the running client and picking one would be a guess",
            found.len()
        ),
        found,
        ambiguous: true,
    }
}

/// The channel a path names, read out of its own segments.
///
/// This is how the inventory entry answers "which channel" without this module
/// asserting one: the entry's `config_path_linux` says `windsurf`, and that is
/// data the module reads rather than a default it holds.
#[must_use]
pub fn channel_in_path(path: &str) -> Option<Channel> {
    split_segments(path)
        .into_iter()
        .find_map(|segment| channel_in_segment(segment))
}

/// Every path segment of `path`, on either separator.
fn split_segments(path: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    for (index, byte) in path.bytes().enumerate() {
        if byte == b'/' || byte == b'\\' {
            out.push(&path[start..index]);
            start = index + 1;
        }
    }
    out.push(&path[start..]);
    out
}

/// The channel one path segment names, matched exactly and case-insensitively.
///
/// Exact matching is what keeps `windsurf-next` from being read as `windsurf`
/// with a suffix, which a prefix match would do.
fn channel_in_segment(segment: &str) -> Option<Channel> {
    let folded = segment.trim().to_ascii_lowercase();
    Channel::ALL
        .into_iter()
        .find(|channel| channel.dir_name() == folded)
}

/// The entry's path with its channel segment swapped for `channel`'s.
///
/// The separator, the file name and every other segment are the entry's own, so
/// a Windows entry stays Windows-shaped and `mcp_config.json` stays
/// `mcp_config.json`.
#[must_use]
pub fn swap_channel(path: &str, channel: Channel) -> String {
    let bytes = path.as_bytes();
    let mut out = String::with_capacity(path.len() + 8);
    let mut index = 0;
    while index < bytes.len() {
        let start = index;
        while index < bytes.len() && bytes[index] != b'/' && bytes[index] != b'\\' {
            index += 1;
        }
        let segment = &path[start..index];
        if channel_in_segment(segment).is_some() {
            out.push_str(channel.dir_name());
        } else {
            out.push_str(segment);
        }
        if index < bytes.len() {
            out.push(bytes[index] as char);
            index += 1;
        }
    }
    out
}

/// This client's descriptor, reading the process environment for
/// [`CHANNEL_ENV_VAR`].
#[must_use]
pub fn descriptor_for(inventory: &[SoftwareTarget], home: &str, platform: Platform) -> Descriptor {
    descriptor_with(inventory, home, platform, &process_env)
}

/// This client's descriptor, with the environment supplied.
///
/// # Errors are not returned
///
/// An ambiguous channel is a refusal on the descriptor, not an `Err`: a report
/// has to be able to list it, and [`Descriptor::can_write`] is what turns it
/// into [`WriteStatus::Refused`] with the reason.
#[must_use]
pub fn descriptor_with(
    inventory: &[SoftwareTarget],
    home: &str,
    platform: Platform,
    lookup: &dyn Fn(&str) -> String,
) -> Descriptor {
    let mut descriptor = Descriptor::lookup(inventory, SLUG, home, platform);
    if !descriptor.writable() {
        // A refusal carries no path, and a channel must not supply one.
        return descriptor;
    }

    let resolution = resolve_channel(home, &descriptor.raw_path, lookup);
    let raw = swap_channel(&descriptor.raw_path, resolution.channel);
    match crate::writers::descriptor::expand_path(&raw, home) {
        Some(expanded) if !expanded.trim().is_empty() => descriptor.path = expanded,
        _ => {}
    }

    if resolution.ambiguous {
        let candidates = resolution
            .found
            .iter()
            .map(|c| format!("~/.codeium/{}/", c.dir_name()))
            .collect::<Vec<_>>()
            .join(", ");
        descriptor.refusal = Some(refusal(
            RefusalCode::UnresolvablePath,
            format!(
                "{}'s config path is channel-dependent and {} channel directories are \
                 present: {candidates}Set {CHANNEL_ENV_VAR} to one of {} to choose, rather \
                 than writing to a file the running client may not read.",
                descriptor.name,
                resolution.found.len(),
                Channel::ALL
                    .into_iter()
                    .map(|c| c.as_str())
                    .collect::<Vec<_>>()
                    .join(" | ")
            ),
        ));
    }

    // `WRITABLE-SURFACE.md` §C2 lists Windsurf among the strict-JSON clients.
    if descriptor.refusal.is_none() {
        descriptor.format = ConfigFormat::Json;
    }
    descriptor
}

/// Renames a remote registration's endpoint key to Windsurf's `serverUrl`.
///
/// `url` is dropped and `serverUrl` carries the same value, which is the
/// documented preference for this vendor and no other change. Stdio servers are
/// untouched: they have no endpoint key.
pub fn apply_windsurf_fields(desired: &mut Desired) {
    for server in &mut desired.servers {
        if server.transport == Transport::Stdio {
            continue;
        }
        if let Some(url) = server.url.take() {
            server
                .extra
                .push((REMOTE_URL_KEY.to_string(), Value::String(url)));
        }
    }
}

/// The `Desired` this client gets.
#[must_use]
pub fn desired(settings_path: Option<&str>) -> Desired {
    let mut desired = slice_desired(settings_path);
    apply_windsurf_fields(&mut desired);
    desired
}

/// Installs the `omega` entry for Windsurf, logging how the channel was decided.
///
/// # Errors
///
/// `Err` only for a failure of the writer itself. Every refusal — including an
/// ambiguous channel — comes back as an `Ok` [`WriteOutcome`] with
/// [`WriteStatus::Refused`] and the reason.
pub fn install(
    inventory: &[SoftwareTarget],
    home: &str,
    platform: Platform,
    settings_path: Option<&str>,
    logger: &Logger,
) -> Result<WriteOutcome, String> {
    let descriptor = descriptor_for(inventory, home, platform);
    let resolution = resolve_channel(home, &descriptor.raw_path, &process_env);
    // Logged whether or not the write goes ahead, because "which channel and
    // why" is the answer an operator needs even when the answer is "none of
    // them, this install is ambiguous".
    logger.info(
        if descriptor.writable() {
            "windsurf channel resolved"
        } else {
            "windsurf channel resolved but the write will not go ahead"
        },
        &[
            Attr::string("channel", resolution.channel.dir_name()),
            Attr::string("why", resolution.why.clone()),
            Attr::string("ambiguous", resolution.ambiguous.to_string()),
            Attr::string("path", descriptor.path.clone()),
        ],
    );
    install_descriptor(&descriptor, settings_path, logger)
}

/// Installs the `omega` entry for an already-resolved Windsurf descriptor.
///
/// # Errors
///
/// As [`install`].
pub fn install_descriptor(
    descriptor: &Descriptor,
    settings_path: Option<&str>,
    logger: &Logger,
) -> Result<WriteOutcome, String> {
    write_with_backup(descriptor, &desired(settings_path), logger)
}

#[cfg(test)]
mod tests {
    use super::*;
    use omega_logging::Level;

    fn quiet() -> Logger {
        Logger::new(Level::Info, |_line: &str| {})
    }

    fn no_env(_key: &str) -> String {
        String::new()
    }

    /// An environment that names one channel.
    fn env_naming(channel: &'static str) -> impl Fn(&str) -> String {
        move |key: &str| {
            if key == CHANNEL_ENV_VAR {
                channel.to_string()
            } else {
                String::new()
            }
        }
    }

    fn entry() -> SoftwareTarget {
        SoftwareTarget {
            slug: SLUG.to_string(),
            name: "Windsurf".to_string(),
            enabled: true,
            config_path_linux: "~/.codeium/windsurf/mcp_config.json".to_string(),
            config_path_darwin: "~/.codeium/windsurf/mcp_config.json".to_string(),
            config_path_windows: "%USERPROFILE%\\.codeium\\windsurf\\mcp_config.json".to_string(),
            format: "json".to_string(),
            mcp_key: "mcpServers".to_string(),
            mcp_verdict: "FILE".to_string(),
            file_installable: true,
            transports: vec![
                "stdio".to_string(),
                "sse".to_string(),
                "streamable_http".to_string(),
            ],
            project_path: String::new(),
            only_if_installed: false,
            rotation: "bridge".to_string(),
            notes: String::new(),
        }
    }

    /// Creates `~/.codeium/<dir>/` and returns the home.
    fn home_with_channels(dirs: &[&str]) -> (tempfile::TempDir, String) {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().to_string();
        for name in dirs {
            std::fs::create_dir_all(format!("{home}/.codeium/{name}")).unwrap();
        }
        (dir, home)
    }

    #[test]
    fn each_of_the_three_channels_resolves_rather_than_one_being_hardcoded() {
        for (dir_name, channel) in [
            ("windsurf", Channel::Stable),
            ("windsurf-next", Channel::Next),
            ("windsurf-insiders", Channel::Insiders),
        ] {
            let (_keep, home) = home_with_channels(&[dir_name]);
            let resolution = resolve_channel(&home, &entry().config_path_linux, &no_env);
            assert_eq!(resolution.channel, channel, "{dir_name}");
            assert!(!resolution.ambiguous, "{dir_name}");
            assert!(resolution.found.contains(&channel));
            assert!(
                resolution.why.contains("only channel directory"),
                "{dir_name}: {}",
                resolution.why
            );

            let d = descriptor_with(&[entry()], &home, Platform::Linux, &no_env);
            assert_eq!(
                d.path,
                format!("{home}/.codeium/{dir_name}/{CONFIG_FILE_NAME}"),
                "{dir_name}"
            );

            // And the write really lands in the resolved channel's directory.
            let outcome = install_descriptor(&d, None, &quiet()).unwrap();
            assert_eq!(outcome.slice_status(), "created", "{dir_name}");
            assert!(
                std::path::Path::new(&format!("{home}/.codeium/{dir_name}/{CONFIG_FILE_NAME}"))
                    .exists()
            );
        }
    }

    #[test]
    fn the_channel_the_entry_names_is_read_out_of_the_entry_not_assumed() {
        // No channel directory exists, so the entry's own path answers.
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().to_string();
        let resolution = resolve_channel(&home, &entry().config_path_linux, &no_env);
        assert_eq!(resolution.channel, Channel::Stable);
        assert!(resolution.found.is_empty());
        assert!(
            resolution.why.contains("inventory entry's own path"),
            "{}",
            resolution.why
        );

        // And it is the *entry* deciding: point the entry at `next` and the same
        // module resolves `next` with no code change.
        let mut next_entry = entry();
        next_entry.config_path_linux = "~/.codeium/windsurf-next/mcp_config.json".to_string();
        next_entry.config_path_darwin = "~/.codeium/windsurf-next/mcp_config.json".to_string();
        next_entry.config_path_windows =
            "%USERPROFILE%\\.codeium\\windsurf-next\\mcp_config.json".to_string();
        let resolution = resolve_channel(&home, &next_entry.config_path_linux, &no_env);
        assert_eq!(resolution.channel, Channel::Next);
        let d = descriptor_with(&[next_entry], &home, Platform::Linux, &no_env);
        assert_eq!(
            d.path,
            format!("{home}/.codeium/windsurf-next/{CONFIG_FILE_NAME}")
        );
    }

    #[test]
    fn the_environment_override_wins_over_what_is_on_disk() {
        let (_keep, home) = home_with_channels(&["windsurf", "windsurf-insiders"]);
        // Ambiguous on disk …
        let plain = resolve_channel(&home, &entry().config_path_linux, &no_env);
        assert!(plain.ambiguous);
        assert_eq!(plain.found.len(), 2);

        // … and an explicit choice resolves it.
        let lookup = env_naming("next");
        let forced = resolve_channel(&home, &entry().config_path_linux, &lookup);
        assert_eq!(forced.channel, Channel::Next);
        assert!(!forced.ambiguous);
        assert!(forced.why.contains(CHANNEL_ENV_VAR));

        let d = descriptor_with(&[entry()], &home, Platform::Linux, &lookup);
        assert!(d.writable());
        assert_eq!(
            d.path,
            format!("{home}/.codeium/windsurf-next/{CONFIG_FILE_NAME}")
        );
    }

    #[test]
    fn two_channels_present_is_refused_naming_both_and_the_variable() {
        let (_keep, home) = home_with_channels(&["windsurf", "windsurf-next"]);
        let d = descriptor_with(&[entry()], &home, Platform::Linux, &no_env);
        assert!(!d.writable(), "an ambiguous channel must refuse");
        let refusal = d.refusal.as_ref().expect("the refusal names why");
        assert!(
            refusal.reason.contains("~/.codeium/windsurf/")
                && refusal.reason.contains("~/.codeium/windsurf-next/"),
            "both candidates must be named: {}",
            refusal.reason
        );
        assert!(
            refusal.reason.contains(CHANNEL_ENV_VAR),
            "the refusal names the disambiguator: {}",
            refusal.reason
        );

        let outcome = install_descriptor(&d, None, &quiet()).unwrap();
        assert_eq!(
            outcome.status,
            WriteStatus::Refused,
            "{}",
            outcome.summary()
        );
        assert_eq!(
            outcome.refused.as_ref().map(|r| r.code),
            Some(RefusalCode::UnresolvablePath)
        );
        // Nothing was written into either candidate.
        for name in ["windsurf", "windsurf-next"] {
            assert!(
                !std::path::Path::new(&format!("{home}/.codeium/{name}/{CONFIG_FILE_NAME}"))
                    .exists()
            );
        }
    }

    #[test]
    fn a_windows_entry_keeps_its_own_separator_when_the_channel_is_swapped() {
        let entry = entry();
        assert_eq!(
            swap_channel(&entry.config_path_windows, Channel::Insiders),
            "%USERPROFILE%\\.codeium\\windsurf-insiders\\mcp_config.json"
        );
        assert_eq!(
            swap_channel(&entry.config_path_linux, Channel::Next),
            "~/.codeium/windsurf-next/mcp_config.json"
        );
        // A prefix must not be read as the shorter channel's name.
        assert_eq!(channel_in_segment("windsurf-next"), Some(Channel::Next));
        assert_eq!(channel_in_segment("windsurf"), Some(Channel::Stable));
        assert_eq!(
            channel_in_segment("WINDSURF-INSIDERS"),
            Some(Channel::Insiders)
        );
        assert_eq!(channel_in_segment("codeium"), None);
    }

    #[test]
    fn the_remote_key_is_server_url_and_not_url() {
        let mut want = slice_desired(None);
        want.servers[0].transport = Transport::StreamableHttp;
        want.servers[0].url = Some("http://127.0.0.1:8091/mcp".to_string());
        let d = descriptor_with(&[entry()], "/home/op", Platform::Linux, &no_env);
        apply_windsurf_fields(&mut want);
        assert_eq!(
            want.servers[0].url, None,
            "url must be dropped, not duplicated"
        );
        assert_eq!(
            want.servers[0]
                .extra
                .iter()
                .find(|(key, _)| key.as_str() == REMOTE_URL_KEY)
                .map(|(_, value)| value.as_str().unwrap_or_default().to_string()),
            Some("http://127.0.0.1:8091/mcp".to_string())
        );

        let rendered = crate::writers::render::render(&d, &want);
        assert!(rendered.skipped.is_empty(), "{:?}", rendered.skipped);
        let text = rendered
            .patches
            .iter()
            .map(|patch| patch.fresh.clone())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(text.contains("\"serverUrl\""), "{text}");
        assert!(!text.contains("\"url\":"), "the shared key leaked: {text}");
    }

    #[test]
    fn a_fresh_config_is_created_and_strict_json() {
        let (_keep, home) = home_with_channels(&["windsurf"]);
        let path = format!("{home}/.codeium/windsurf/{CONFIG_FILE_NAME}");

        let outcome = install(&[entry()], &home, Platform::Linux, None, &quiet()).unwrap();
        assert_eq!(
            outcome.status,
            WriteStatus::Created,
            "{}",
            outcome.summary()
        );
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(!written.contains("//"), "strict JSON: {written}");
        let parsed: serde_json::Value = serde_json::from_str(&written).unwrap();
        assert_eq!(parsed["mcpServers"]["omega"]["args"][0], "bridge");
    }

    #[test]
    fn the_operator_s_own_keys_survive_byte_for_byte() {
        let (_keep, home) = home_with_channels(&["windsurf"]);
        let path = format!("{home}/.codeium/windsurf/{CONFIG_FILE_NAME}");
        let original = "{\n  \"alwaysApproveList\": [],\n  \"autoBalanceStrategy\": \"off\",\n  \"mcpServers\": {\n    \"theirs\": { \"serverUrl\": \"https://example.test/mcp\" }\n  }\n}\n";
        std::fs::write(&path, original).unwrap();

        let outcome = install(&[entry()], &home, Platform::Linux, None, &quiet()).unwrap();
        assert_eq!(
            outcome.status,
            WriteStatus::Updated,
            "{}",
            outcome.summary()
        );

        let written = std::fs::read_to_string(&path).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&written).unwrap();
        assert_eq!(parsed["alwaysApproveList"], serde_json::json!([]));
        assert_eq!(parsed["autoBalanceStrategy"], "off");
        assert_eq!(
            parsed["mcpServers"]["theirs"]["serverUrl"],
            "https://example.test/mcp"
        );
        assert!(outcome.preserved.contains(&"alwaysApproveList".to_string()));
        assert!(
            outcome
                .preserved
                .contains(&"autoBalanceStrategy".to_string())
        );
    }

    #[test]
    fn a_file_that_does_not_parse_is_refused_naming_the_path_and_untouched() {
        let (_keep, home) = home_with_channels(&["windsurf"]);
        let path = format!("{home}/.codeium/windsurf/{CONFIG_FILE_NAME}");
        let broken = "{\n  \"mcpServers\": { \"theirs\": { }\n}\n";
        std::fs::write(&path, broken).unwrap();

        let outcome = install(&[entry()], &home, Platform::Linux, None, &quiet()).unwrap();
        assert_eq!(
            outcome.status,
            WriteStatus::Refused,
            "{}",
            outcome.summary()
        );
        let refusal = outcome.refused.expect("a refusal names why");
        assert!(refusal.reason.contains(&path), "{}", refusal.reason);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), broken);
        assert!(!std::path::Path::new(&format!("{path}.bak")).exists());
    }

    #[test]
    fn a_second_install_reports_already_present() {
        let (_keep, home) = home_with_channels(&["windsurf"]);
        let path = format!("{home}/.codeium/windsurf/{CONFIG_FILE_NAME}");

        let first = install(&[entry()], &home, Platform::Linux, None, &quiet()).unwrap();
        assert_eq!(first.slice_status(), "created");
        let after_first = std::fs::read_to_string(&path).unwrap();

        let second = install(&[entry()], &home, Platform::Linux, None, &quiet()).unwrap();
        assert_eq!(second.slice_status(), "already-present");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), after_first);
        assert_eq!(after_first.matches("\"omega\"").count(), 1);
    }

    #[test]
    fn a_client_the_inventory_does_not_carry_refuses_rather_than_guessing() {
        let (_keep, home) = home_with_channels(&["windsurf"]);
        let d = Descriptor::lookup(&[], "windsurf", &home, Platform::Linux);
        assert!(d.path.is_empty());
        let outcome = install_descriptor(&d, None, &quiet()).unwrap();
        assert_eq!(outcome.slice_status(), "refused");
        assert_eq!(
            outcome.refused.map(|r| r.code),
            Some(RefusalCode::NotInInventory)
        );
    }

    #[test]
    fn a_write_leaves_a_backup_beside_the_file() {
        let (_keep, home) = home_with_channels(&["windsurf"]);
        let path = format!("{home}/.codeium/windsurf/{CONFIG_FILE_NAME}");
        let original = "{\n  \"autoBalanceStrategy\": \"off\"\n}\n";
        std::fs::write(&path, original).unwrap();

        install(&[entry()], &home, Platform::Linux, None, &quiet()).unwrap();
        assert_eq!(
            std::fs::read_to_string(format!("{path}.bak")).unwrap(),
            original
        );
    }

    #[test]
    fn the_channel_summary_names_the_channel_the_reason_and_what_was_found() {
        let (_keep, home) = home_with_channels(&["windsurf-next"]);
        let resolution = resolve_channel(&home, &entry().config_path_linux, &no_env);
        let summary = resolution.summary();
        assert!(summary.contains("windsurf-next"), "{summary}");
        assert!(summary.contains("found [windsurf-next]"), "{summary}");
    }
}
