// EXCERPT of mods/sec-default/hooks/early-run/names-settings-file.ts from
// github.com/anthropics/claude-code (source-available, Anthropic Commercial ToS).
//
// The two regexes are the path contract: a Claude Code settings file is named
// settings.json / settings.local.json / cowork_settings.json / keybindings.json
// under a `.claude` folder or under the session config folder named by
// CLAUDE_CONFIG_DIR.

const NAME = /(settings(\.local)?|keybindings)\.json/i
const EITHER = /(settings(\.local)?|keybindings)\.json|CLAUDE_CONFIG_DIR/i
const UNDER_CLAUDE =
  /\.claude\/(settings|settings\.local|cowork_settings|keybindings)\.json/i
