-- The Lua a user passes to require("codecompanion").setup{...}: one http
-- adapter named omega, pointed at the bridge with its credential named.
require("codecompanion").setup({
  adapters = {
    http = {
      omega = {
        url = "http://127.0.0.1:8091/v1/responses",
        env = { api_key = "OMEGA_BRIDGE_AUTH_TOKEN" },
      },
    },
  },
})
