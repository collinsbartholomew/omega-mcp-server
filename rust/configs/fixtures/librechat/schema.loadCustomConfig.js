// EXCERPT of api/server/services/Config/loadCustomConfig.js and api/config/paths.js
// from github.com/LibreChat-AI/LibreChat (MIT).
//
// librechat.yaml is loaded from the project root, not from the user's home, and
// the custom endpoints are `endpoints.custom[]` entries with their own models.

const projectRoot = path.resolve(__dirname, '..', '..', '..', '..');
const defaultConfigPath = path.resolve(projectRoot, 'librechat.yaml');

module.exports = createCustomConfigLoader({
  loadLocal: loadYaml,
  defaultConfigPath,
  redactConfig: redactConfigSecretMaps,
  onLoad: recordLoadedConfig,
});
