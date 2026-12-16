// EXCERPT of src/main/core/paths/constants.ts from
// github.com/kangfenmao/cherry-studio (AGPL-3.0).
//
// CHERRY_HOME is the boot directory; the packaged app keeps its provider data
// in a SQLite database under the Electron userData directory, and boot-config.json
// under CHERRY_HOME is the file a deployment can write before first run.

export const CHERRY_HOME_DIRNAME = '.cherrystudio'
export const CHERRY_HOME = path.join(os.homedir(), CHERRY_HOME_DIRNAME)
export const BOOT_CONFIG_PATH = path.join(CHERRY_HOME, 'boot-config.json')
