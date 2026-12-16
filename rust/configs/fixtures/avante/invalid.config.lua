-- The shape avante refuses to load: providers is a list, so there is no table
-- to read endpoint/api_key_name out of, and the selected provider has no
-- entry at all.
require("avante").setup({
  provider = "omega",
  providers = { "omega" },
})
