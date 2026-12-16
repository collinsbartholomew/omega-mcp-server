// EXCERPT of apps/vscode/src/core/storage/disk.ts from github.com/cline/cline.
//
// getClineHomePath() is the path contract: every platform resolves the same
// directory under the user's home, and the CLI settings files live under it.

function getClineHomePath(): string {
	return path.join(os.homedir(), ".cline")
}

export async function ensureTaskDirectoryExists(taskId: string): Promise<string> {
	return getGlobalStorageDir("tasks", taskId)
}

// The CLI settings layout (apps/cli): <cline home>/settings/providers.json and
// <cline home>/settings/cline_mcp_settings.json.
