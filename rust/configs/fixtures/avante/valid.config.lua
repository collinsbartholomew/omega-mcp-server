-- The Lua a user passes to require("avante").setup{...}: one custom provider
-- whose endpoint is the bridge and whose key is an environment variable name.
require("avante").setup({
  provider = "omega",
  providers = {
    omega = {
      endpoint = "http://127.0.0.1:8091/v1",
      api_key_name = "OMEGA_BRIDGE_AUTH_TOKEN",
      model = "nvidia/z-ai/glm-5.3-flash",
      disable_tools = false,
    },
  },
})
