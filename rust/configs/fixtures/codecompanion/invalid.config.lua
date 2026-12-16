-- The shape the schema validator refuses: adapters.http is a list, so there is
-- no adapter table to read url/env out of.
require("codecompanion").setup({
  adapters = {
    http = { "omega" },
  },
})
