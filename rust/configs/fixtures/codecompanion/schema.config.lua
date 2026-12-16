-- EXCERPT of lua/codecompanion/config.lua, lua/codecompanion/schema.lua and
-- lua/codecompanion/adapters/http/openai.lua from
-- github.com/olimorris/codecompanion.nvim (Apache-2.0).
--
-- There is no config file: the user calls require("codecompanion").setup{...}.
-- adapters.http is a map keyed by adapter name, and each adapter declares its
-- url plus the environment variable that holds its credential.

local defaults = {
  adapters = {
    http = {
      anthropic = "anthropic",
      openai = "openai",
      openai_legacy = "openai_legacy",
      -- ... the rest of the adapter catalogue is omitted from this excerpt.
    },
  },
}

-- lua/codecompanion/adapters/http/openai.lua
return {
  name = "openai",
  url = "https://api.openai.com/v1/responses",
  env = {
    api_key = "OPENAI_API_KEY",
  },
}

-- lua/codecompanion/schema.lua -- every adapter exposes a schema table whose
-- entries carry a type and a default, which is what the config validator reads.
