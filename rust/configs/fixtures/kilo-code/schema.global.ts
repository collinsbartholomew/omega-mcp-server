// EXCERPT of packages/core/src/global.ts and packages/opencode/src/config/paths.ts
// from github.com/Kilo-Org/kilocode (MIT, a fork of opencode).
//
// The config directory is xdgConfig + the app name ("kilo"); the config files
// discovered under it are kilo.json / kilo.jsonc, plus the project-level
// .kilocode / .kilo directories walked upward from the working tree.

const app = "kilo" // kilocode_change
const config = path.join(clean(xdgConfig)!, app)
const preferred = path.join(clean(xdgState)!, app)

// packages/opencode/src/config/paths.ts -- discovery order:
//   Global.Path.config, then .kilocode / .kilo walked up from the directory.
export const directories = Effect.fn("ConfigPaths.directories")(function* (
  directory: string,
  worktree?: string,
) {
  return unique([
    Global.Path.config,
    ...(!Flag.KILO_DISABLE_PROJECT_CONFIG
      ? yield* afs.up({ targets: [".kilocode", ".kilo"], start: directory, stop: worktree })
      : []),
  ])
})
