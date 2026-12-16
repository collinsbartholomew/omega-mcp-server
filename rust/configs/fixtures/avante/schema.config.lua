-- EXCERPT of lua/avante/config.lua and lua/avante/providers/openai.lua from
-- github.com/avante-corp/avante.nvim (Apache-2.0).
--
-- There is no config file: the user calls require("avante").setup{...} from
-- their Neovim config, and the providers table is the schema.

local M = {}
M.config = {
  -- ... the UI/mappings defaults are omitted from this excerpt.
  providers = {
    openai = {
      endpoint = "https://api.openai.com/v1",
      api_key_name = "OPENAI_API_KEY",
      -- per-provider model list with metadata
      model = "gpt-4o",
    },
  },
}

-- lua/avante/providers/openai.lua -- the endpoint is read with a trailing
-- slash stripped, and the credential is an environment variable *name*:
M.api_key_name = "OPENAI_API_KEY"
local endpoint = provider_conf.endpoint:gsub("/+$", "")
