# Copilot Chat — messages (appendix rows)

Additional verbatim strings recovered from the shipped
`github.copilot-chat@0.48.1` VSIX `dist/extension.js` (dated observation,
2026-12-13). They are appended here because they belong to this extension's
bundle, not to any other client's folder.

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| Unsupported tool type (warn log) | `Filtering out unsupported tool type: {json}` | A tool definition of an unsupported type was dropped from the request | Non-fatal; the request proceeds without that tool | `github.copilot-chat@0.48.1` `dist/extension.js` (2026-12-13) |
| Large file (warn) | `[FileSystemService] {path} is a LARGE file ({n}MB > 5MB)` | A selected file exceeds the 5 MiB read threshold | Expect performance impact | same |
| Large file (error) | `[FileSystemService] {path} EXCEEDS max file size. FAILED to read {n}MB > 5MB` | The file was refused | Split the file or exclude it | same |
| Network-process fallback | Auto-mode refresh strings `Auto-mode refresh unsupported: …` / `Auto-mode refresh unavailable` (debug) | Auto model routing could not refresh; a Node-fetch fallback exists for network-process crashes | Auto routing degrades gracefully | same |