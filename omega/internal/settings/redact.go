package settings

// RedactedValue is the placeholder that replaces every secret in a redacted
// copy of the settings.
const RedactedValue = "***REDACTED***"

// Redacted returns a copy of the settings with every secret masked.
//
// The secrets are the feed and bridge bearer tokens, the database password,
// the storage access and secret keys, the NVIDIA API key and every value of
// the providers account map. A redacted copy is what `config show` and
// `config get` print, so a screenshot or a pasted terminal transcript cannot
// leak a credential.
//
// The receiver is never modified: the accounts map is copied before it is
// masked.
func (s Settings) Redacted() Settings {
	out := s
	if out.Feed.AuthToken != "" {
		out.Feed.AuthToken = RedactedValue
	}
	if out.Bridge.AuthToken != "" {
		out.Bridge.AuthToken = RedactedValue
	}
	if out.Database.Password != "" {
		out.Database.Password = RedactedValue
	}
	if out.Storage.AccessKey != "" {
		out.Storage.AccessKey = RedactedValue
	}
	if out.Storage.SecretKey != "" {
		out.Storage.SecretKey = RedactedValue
	}
	if out.NVIDIA.APIKey != "" {
		out.NVIDIA.APIKey = RedactedValue
	}
	if len(out.Providers.Accounts) > 0 {
		accounts := make(map[string]string, len(out.Providers.Accounts))
		for name, key := range out.Providers.Accounts {
			if key != "" {
				key = RedactedValue
			}
			accounts[name] = key
		}
		out.Providers.Accounts = accounts
	}
	return out
}

// HasSecret reports whether the settings carry at least one secret. It is a
// convenience for callers that want to warn before printing a raw document.
func (s Settings) HasSecret() bool {
	return s.Feed.AuthToken != "" ||
		s.Bridge.AuthToken != "" ||
		s.Database.Password != "" ||
		s.Storage.AccessKey != "" ||
		s.Storage.SecretKey != "" ||
		s.NVIDIA.APIKey != "" ||
		len(s.Providers.Accounts) > 0
}
