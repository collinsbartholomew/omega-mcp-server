package autosvc

import (
	"encoding/json"
	"errors"
	"fmt"
	"log/slog"
	"os"
	"path/filepath"
	"sort"
	"strconv"
	"strings"
	"time"
)

type ModelStatus string

const (
	StatusOK   ModelStatus = "ok"
	StatusFail ModelStatus = "fail"
)

// media support values as determined by actual media probes.
const (
	MediaYes = "yes"
	MediaNo  = "no"
)

type ModelState struct {
	Status              ModelStatus `json:"status"`
	Type                ModelType   `json:"type"`
	ConsecutiveFailures int         `json:"consecutive_failures"`
	CheckedAt           time.Time   `json:"checked_at"`
	RetryCount          int         `json:"retry_count"`
	NextRetry           time.Time   `json:"next_retry"`
	MediaCheckedAt      time.Time   `json:"media_checked_at,omitempty"`
	ContextWindow       int         `json:"context_window,omitempty"`
	ImageSupport        string      `json:"image_support,omitempty"` // "yes"/"no" from probe; empty = unknown
	AudioSupport        string      `json:"audio_support,omitempty"` // "yes"/"no" from probe; empty = unknown
	VideoSupport        string      `json:"video_support,omitempty"` // "yes"/"no" from probe; empty = unknown
	// Label is the provider's human-readable name for the model (Token
	// Harbor's catalog "label"). It is persisted so write-rc can reproduce the
	// allowlist without contacting the endpoint.
	Label string `json:"label,omitempty"`
	// ThinkingToggle records that the model's reasoning can be disabled
	// (Token Harbor reasoning.can_disable), which drives --thinking toggleable.
	ThinkingToggle bool `json:"thinking_toggle,omitempty"`
	// MaxOutputTokens is the provider's advertised max output tokens.
	MaxOutputTokens int `json:"max_output_tokens,omitempty"`
	// Free marks a model served from the free tier (zero price / :free id).
	Free bool `json:"free,omitempty"`
	// LimitKind/LimitUntil/LimitReason record a live provider limit for this
	// model (rate limit, quota, overload). Models with an active limit are
	// removed from client configs and re-checked until the limit lifts.
	// LastError records why the last probe of this model failed, so the
	// allowlist can annotate a catalog entry this account cannot serve
	// ("404 Function not found", "500 CUDA error", ...) instead of silently
	// dropping it.
	LastError   string    `json:"last_error,omitempty"`
	LimitKind   string    `json:"limit_kind,omitempty"`
	LimitUntil  time.Time `json:"limit_until,omitempty"`
	LimitReason string    `json:"limit_reason,omitempty"`
	// Excluded marks a model the provider definitively does not serve with this
	// key (not routed / unauthorized without a prior success). write-rc must
	// keep it out of the allowlist so a state-only rewrite cannot resurrect it.
	Excluded bool `json:"excluded,omitempty"`
}

type ProviderState struct {
	UpdatedAt time.Time             `json:"updated_at"`
	Models    map[string]ModelState `json:"models"`
}

func (s ProviderState) OKCount() int {
	count := 0
	for _, model := range s.Models {
		if model.Status == StatusOK {
			count++
		}
	}
	return count
}

func (s ProviderState) OKIDs() []string {
	ids := make([]string, 0, len(s.Models))
	for id, model := range s.Models {
		if model.Status == StatusOK {
			ids = append(ids, id)
		}
	}
	sort.Strings(ids)
	return ids
}

func sanitizeState(state *ProviderState) {
	if state.Models == nil {
		state.Models = make(map[string]ModelState)
	}
	for id, model := range state.Models {
		if model.Status != StatusOK && model.Status != StatusFail {
			model.Status = StatusFail
		}
		if model.ConsecutiveFailures < 0 {
			model.ConsecutiveFailures = 0
		}
		if model.ConsecutiveFailures > 1_000_000 {
			model.ConsecutiveFailures = 1_000_000
		}
		if model.RetryCount < 0 {
			model.RetryCount = 0
		}
		if model.RetryCount > 1_000_000 {
			model.RetryCount = 1_000_000
		}
		if model.ContextWindow < 0 {
			model.ContextWindow = 0
		}
		if model.MaxOutputTokens < 0 {
			model.MaxOutputTokens = 0
		}
		if model.ImageSupport != MediaYes && model.ImageSupport != MediaNo {
			model.ImageSupport = ""
		}
		if model.AudioSupport != MediaYes && model.AudioSupport != MediaNo {
			model.AudioSupport = ""
		}
		if model.VideoSupport != MediaYes && model.VideoSupport != MediaNo {
			model.VideoSupport = ""
		}
		state.Models[id] = model
	}
}

func loadProviderState(cfg Config, provider Provider, logger *slog.Logger) (ProviderState, string) {
	jsonPath := filepath.Join(cfg.ProviderDir, provider.ID+".state.json")
	if data, err := readLimited(jsonPath, 8<<20); err == nil {
		var state ProviderState
		if err := json.Unmarshal(data, &state); err == nil {
			sanitizeState(&state)
			return state, "json"
		}
		logger.Warn("ignoring invalid state file", "path", jsonPath)
	} else if !errors.Is(err, os.ErrNotExist) {
		logger.Warn("could not read state file", "path", jsonPath, "error", err)
	}

	tsvPath := filepath.Join(cfg.ProviderDir, provider.ID+".status.tsv")
	if state, ok := loadLegacyTSV(tsvPath); ok {
		return state, "legacy"
	}

	rcPath := filepath.Join(cfg.ConfigDir, provider.ID+"-models.rc")
	if state, ok := loadRCModels(rcPath, provider.ID); ok {
		return state, "rc"
	}

	return ProviderState{Models: make(map[string]ModelState)}, "none"
}

func loadLegacyTSV(path string) (ProviderState, bool) {
	data, err := readLimited(path, 8<<20)
	if err != nil {
		return ProviderState{Models: make(map[string]ModelState)}, false
	}

	state := ProviderState{Models: make(map[string]ModelState)}
	valid := false
	for _, rawLine := range strings.Split(string(data), "\n") {
		line := strings.TrimSuffix(rawLine, "\r")
		if strings.TrimSpace(line) == "" {
			continue
		}
		fields := strings.Split(line, "\t")
		if len(fields) < 3 {
			continue
		}
		id := strings.TrimSpace(fields[0])
		if id == "" {
			continue
		}
		status := ModelStatus(strings.TrimSpace(fields[1]))
		if status != StatusOK && status != StatusFail {
			status = StatusFail
		}
		failures, err := strconv.Atoi(strings.TrimSpace(fields[2]))
		if err != nil || failures < 0 {
			failures = 0
		}
		if failures > 1_000_000 {
			failures = 1_000_000
		}
		var checkedAt time.Time
		if len(fields) >= 4 {
			if epoch, err := strconv.ParseInt(strings.TrimSpace(fields[3]), 10, 64); err == nil && epoch > 0 {
				checkedAt = time.Unix(epoch, 0)
			}
		}
		state.Models[id] = ModelState{
			Status:              status,
			ConsecutiveFailures: failures,
			CheckedAt:           checkedAt,
		}
		valid = true
	}
	return state, valid
}

func loadRCModels(path, providerID string) (ProviderState, bool) {
	data, err := readLimited(path, 8<<20)
	if err != nil {
		return ProviderState{Models: make(map[string]ModelState)}, false
	}

	prefix := providerID + "/"
	state := ProviderState{Models: make(map[string]ModelState)}
	for _, rawLine := range strings.Split(string(data), "\n") {
		line := strings.TrimSpace(rawLine)
		if line == "" || strings.HasPrefix(line, "#") {
			continue
		}
		if !strings.HasPrefix(line, "model add") {
			continue
		}
		rest := strings.TrimSpace(strings.TrimPrefix(line, "model add"))
		ref, err := firstShellToken(rest)
		if err != nil || !strings.HasPrefix(ref, prefix) {
			continue
		}
		id := strings.TrimPrefix(ref, prefix)
		if id == "" {
			continue
		}
		state.Models[id] = ModelState{Status: StatusOK}
	}
	return state, len(state.Models) > 0
}

func firstShellToken(input string) (string, error) {
	input = strings.TrimSpace(input)
	if input == "" {
		return "", errors.New("empty token")
	}
	switch input[0] {
	case '\'':
		for i := 1; i < len(input); i++ {
			if input[i] == '\'' {
				return input[1:i], nil
			}
		}
	case '"':
		for i := 1; i < len(input); i++ {
			if input[i] == '"' {
				return input[1:i], nil
			}
		}
	default:
		for i := 0; i < len(input); i++ {
			if input[i] == ' ' || input[i] == '\t' {
				return input[:i], nil
			}
		}
		return input, nil
	}
	return "", errors.New("unterminated token")
}

func saveProviderState(path string, state ProviderState) error {
	data, err := json.MarshalIndent(state, "", "  ")
	if err != nil {
		return err
	}
	data = append(data, '\n')
	return atomicWrite(path, data, 0o600)
}

func buildAllowlist(provider Provider, available []string) []byte {
	return buildAllowlistVision(provider, available, nil)
}

// imageSupportMap extracts probe-determined image support from state.
func imageSupportMap(state ProviderState) map[string]string {
	m := make(map[string]string, len(state.Models))
	for id, ms := range state.Models {
		if ms.ImageSupport == MediaYes || ms.ImageSupport == MediaNo {
			m[id] = ms.ImageSupport
		}
	}
	return m
}

func contextWindowMap(state ProviderState) map[string]int {
	windows := make(map[string]int, len(state.Models))
	for id, model := range state.Models {
		if model.ContextWindow > 0 {
			windows[id] = model.ContextWindow
		}
	}
	return windows
}

// thinkingMap extracts the models whose reasoning can be toggled off.
func thinkingMap(state ProviderState) map[string]bool {
	m := make(map[string]bool, len(state.Models))
	for id, model := range state.Models {
		if model.ThinkingToggle {
			m[id] = true
		}
	}
	return m
}

// labelMap extracts the provider-advertised display names.
func labelMap(state ProviderState) map[string]string {
	m := make(map[string]string, len(state.Models))
	for id, model := range state.Models {
		if model.Label != "" {
			m[id] = model.Label
		}
	}
	return m
}

// limitedMap returns the models whose provider limit is still active, with a
// human-readable reason for the allowlist comment.
func limitedMap(state ProviderState, now time.Time) map[string]string {
	m := make(map[string]string)
	for id, model := range state.Models {
		if model.LimitKind == "" {
			continue
		}
		if !model.LimitUntil.IsZero() && !model.LimitUntil.After(now) {
			continue
		}
		reason := model.LimitKind
		if !model.LimitUntil.IsZero() {
			reason += " until " + model.LimitUntil.UTC().Format(time.RFC3339)
		} else {
			reason += " (no reset reported)"
		}
		if model.LimitReason != "" {
			reason += ": " + model.LimitReason
		}
		m[id] = reason
	}
	return m
}

// freeMap extracts the models served from the free tier.
func freeMap(state ProviderState) map[string]bool {
	m := make(map[string]bool, len(state.Models))
	for id, model := range state.Models {
		if model.Free {
			m[id] = true
		}
	}
	return m
}

// maxOutputMap extracts the provider-advertised max output tokens.
func maxOutputMap(state ProviderState) map[string]int {
	m := make(map[string]int, len(state.Models))
	for id, model := range state.Models {
		if model.MaxOutputTokens > 0 {
			m[id] = model.MaxOutputTokens
		}
	}
	return m
}

// applyCatalogMeta copies the discovered per-model metadata (context window,
// display label, reasoning toggle, max output tokens) into the provider state
// and reports how many models changed. It is the single place that turns a
// live catalog into the persisted fields the allowlist writer reads.
// SetModelLimit records a provider limit for one model.
func SetModelLimit(state *ProviderState, id, kind string, until time.Time, reason string) {
	if state.Models == nil {
		state.Models = make(map[string]ModelState)
	}
	model, ok := state.Models[id]
	if !ok {
		model = ModelState{Status: StatusFail, Type: classifyModel(id), CheckedAt: time.Now()}
	}
	model.LimitKind = kind
	model.LimitUntil = until
	model.LimitReason = reason
	state.Models[id] = model
}

// ClearModelLimit removes a limit after a successful re-check.
func ClearModelLimit(state *ProviderState, id string) {
	model, ok := state.Models[id]
	if !ok {
		return
	}
	model.LimitKind = ""
	model.LimitUntil = time.Time{}
	model.LimitReason = ""
	state.Models[id] = model
}

// PendingModelLimits lists every model that still carries a limit record; the
// re-check walks these, including ones whose deadline already passed, until the
// provider answers successfully again.
func PendingModelLimits(state ProviderState) []string {
	var ids []string
	for id, model := range state.Models {
		if model.LimitKind != "" {
			ids = append(ids, id)
		}
	}
	return ids
}

func applyCatalogMeta(state *ProviderState, catalog modelCatalog) int {
	updates := 0
	for id, window := range catalog.ContextWindows {
		model, ok := state.Models[id]
		if !ok || window <= 0 || model.ContextWindow == window {
			continue
		}
		model.ContextWindow = window
		state.Models[id] = model
		updates++
	}
	for id, label := range catalog.Labels {
		model, ok := state.Models[id]
		if !ok || label == "" || model.Label == label {
			continue
		}
		model.Label = label
		state.Models[id] = model
		updates++
	}
	for id, thinking := range catalog.Thinking {
		model, ok := state.Models[id]
		if !ok || !thinking || model.ThinkingToggle {
			continue
		}
		model.ThinkingToggle = true
		state.Models[id] = model
		updates++
	}
	for id, model := range state.Models {
		free := catalog.Free[id]
		if model.Free == free {
			continue
		}
		// The catalog is the source of truth in BOTH directions: a flag that
		// once parsed as free (a mis-read pricing block) must clear, or the
		// model keeps advertising a free route that no longer exists.
		model.Free = free
		state.Models[id] = model
		updates++
	}
	for id, vision := range catalog.Vision {
		model, ok := state.Models[id]
		if !ok || !vision || model.ImageSupport == MediaYes {
			continue
		}
		// The provider declared this model accepts images. A probe verdict
		// always wins (resolveMedia prefers a conclusive probe), so a wrong
		// declaration cannot outlive one probe cycle.
		if model.ImageSupport != MediaNo {
			model.ImageSupport = MediaYes
			state.Models[id] = model
			updates++
		}
	}
	for id, maxOutput := range catalog.MaxOutput {
		model, ok := state.Models[id]
		if !ok || maxOutput <= 0 || model.MaxOutputTokens == maxOutput {
			continue
		}
		model.MaxOutputTokens = maxOutput
		state.Models[id] = model
		updates++
	}
	return updates
}

// audioSupportMap extracts probe-determined audio support from state.
func audioSupportMap(state ProviderState) map[string]string {
	m := make(map[string]string, len(state.Models))
	for id, ms := range state.Models {
		if ms.AudioSupport == MediaYes || ms.AudioSupport == MediaNo {
			m[id] = ms.AudioSupport
		}
	}
	return m
}

// videoSupportMap extracts probe-determined video support from state.
func videoSupportMap(state ProviderState) map[string]string {
	m := make(map[string]string, len(state.Models))
	for id, ms := range state.Models {
		if ms.VideoSupport == MediaYes || ms.VideoSupport == MediaNo {
			m[id] = ms.VideoSupport
		}
	}
	return m
}

// resolveMedia decides media support for a model: a conclusive probe
// result wins; otherwise fall back to the name heuristic.
func resolveMedia(id string, support map[string]string) bool {
	switch support[id] {
	case MediaYes:
		return true
	case MediaNo:
		return false
	}
	return modelSupportsVision(id)
}

// allowlistMeta is the per-model metadata the allowlist writer needs. Every
// map is keyed by bare model id (without the provider prefix).
type allowlistMeta struct {
	ImageSupport   map[string]string
	ContextWindows map[string]int
	Thinking       map[string]bool
	Labels         map[string]string
	MaxOutput      map[string]int
	Free           map[string]bool
	// Suppressed lists models with an active provider limit; they stay out of
	// the allowlist until the limit lifts (unless KeepLimited is set).
	Suppressed map[string]string
	// KeepLimited keeps limited models listed anyway (limits.drop_limited_models=false).
	KeepLimited bool
	// Unavailable lists chat models the catalog advertises but the last probe
	// could not serve, with the reason.
	Unavailable map[string]string
}

// metaFromState derives the writer metadata from a persisted provider state,
// so write-rc can reproduce an allowlist without contacting the endpoint.
func metaFromState(state ProviderState) allowlistMeta {
	return allowlistMeta{
		ImageSupport:   imageSupportMap(state),
		ContextWindows: contextWindowMap(state),
		Thinking:       thinkingMap(state),
		Labels:         labelMap(state),
		MaxOutput:      maxOutputMap(state),
		Free:           freeMap(state),
		Suppressed:     limitedMap(state, time.Now()),
		Unavailable:    unavailableMap(state),
	}
}

// unavailableMap lists the chat models the catalog lists but this account
// could not serve on the last probe, with the provider's reason.
func unavailableMap(state ProviderState) map[string]string {
	m := make(map[string]string)
	for id, model := range state.Models {
		if model.LastError == "" || classifyModel(id) != TypeChat {
			continue
		}
		if model.LimitKind != "" {
			continue // limited models are annotated by limitedMap
		}
		m[id] = model.LastError
	}
	return m
}

func buildAllowlistVision(provider Provider, available []string, imageSupport map[string]string) []byte {
	return buildAllowlistWithContext(provider, available, imageSupport, nil)
}

func buildAllowlistWithContext(provider Provider, available []string, imageSupport map[string]string, contextWindows map[string]int) []byte {
	return buildAllowlistMeta(provider, available, allowlistMeta{
		ImageSupport:   imageSupport,
		ContextWindows: contextWindows,
	})
}

func buildAllowlistMeta(provider Provider, available []string, meta allowlistMeta) []byte {
	ids := append([]string(nil), available...)
	sort.Strings(ids)

	present := make(map[string]struct{}, len(ids))
	for _, id := range ids {
		present[id] = struct{}{}
	}

	// Split into chat models (added to Crush) vs non-chat (recorded as typed comments)
	chatIDs := make([]string, 0, len(ids))
	for _, id := range ids {
		if classifyModel(id) == TypeChat {
			chatIDs = append(chatIDs, id)
		}
	}

	var large, small string
	if provider.Primary != "" {
		if _, ok := present[provider.Primary]; ok && classifyModel(provider.Primary) == TypeChat {
			large = provider.Primary
		} else if len(chatIDs) > 0 {
			large = chatIDs[0]
		}
		if _, ok := present[provider.Small]; ok && classifyModel(provider.Small) == TypeChat {
			small = provider.Small
		} else if large != "" {
			for _, id := range chatIDs {
				if id != large {
					small = id
					break
				}
			}
			if small == "" {
				small = large
			}
		}
	}

	// Reasoning: a provider that exposes a toggleable reasoning surface
	// (Token Harbor's reasoning.can_disable) gets --thinking toggleable; every
	// other chat model keeps the NVIDIA-style effort flag. A FreeOnly provider
	// starts with no effort value so a model whose reasoning surface is unknown
	// is never sent a flag the gateway might reject.
	effort := provider.ReasoningEffort
	if effort == "" && !provider.FreeOnly {
		effort = "max"
	}

	// A mixed catalog (some entries free, some paid) gets an explicit :free
	// marker on the free ones, exactly like Token Harbor's own catalog ids:
	// without it a client cannot tell a free route from a billed one.
	mixed := len(meta.Free) > 0 && len(meta.Free) < len(ids)
	markedID := func(id string) string {
		if mixed && meta.Free[id] && !strings.HasSuffix(id, ":free") {
			return id + ":free"
		}
		return id
	}

	var builder strings.Builder
	listed := make(map[string]bool, len(ids))
	for _, id := range ids {
		listed[id] = true
	}
	// Catalog entries this account could not serve are annotated with the
	// provider's own reason, so a missing model is explained in the file
	// instead of being a silent absence (transient failures still register,
	// which is why only unlisted models are annotated).
	unavailable := make([]string, 0, len(meta.Unavailable))
	for id := range meta.Unavailable {
		if !listed[id] {
			unavailable = append(unavailable, id)
		}
	}
	sort.Strings(unavailable)
	for _, id := range unavailable {
		fmt.Fprintf(&builder, "# unavailable model %s (%s)\n", shellQuote(provider.ID+"/"+id), meta.Unavailable[id])
	}
	for _, id := range ids {
		ref := provider.ID + "/" + markedID(id)
		name := id
		if slash := strings.LastIndex(id, "/"); slash >= 0 {
			name = id[slash+1:]
		}
		if label := meta.Labels[id]; label != "" {
			name = label
		}
		if meta.Free[id] && !strings.HasSuffix(id, ":free") && !strings.Contains(strings.ToLower(name), "free") {
			name += " (Free)"
		}
		if reason, limited := meta.Suppressed[id]; limited && !meta.KeepLimited {
			fmt.Fprintf(&builder, "# limited model %s (%s)\n", shellQuote(ref), reason)
			continue
		}
		mtype := classifyModel(id)
		if mtype != TypeChat {
			// Non-chat models (embedding/rerank/media) are not Crush chat models.
			// Record them as typed comments so the config reflects what they are,
			// but don't add them as selectable chat models.
			fmt.Fprintf(&builder, "# type=%s model %s (non-chat, not added to Crush)\n", mtype, shellQuote(ref))
			continue
		}
		fmt.Fprintf(&builder, "model add %s --name %s", shellQuote(ref), shellQuote(name))
		// --supports-images sets capabilities.vision: only vision-capable models
		// may receive image attachments; advertising it on text-only models makes
		// the backend reject the request. --max-attachments sets how many files
		// can be attached per request; 0 means no client-side limit (Crush treats
		// zero as "provider does not enforce a hard limit"). NVIDIA's /v1/models
		// exposes no capability metadata, so vision is detected by name unless a
		// media probe answered conclusively.
		if resolveMedia(id, meta.ImageSupport) {
			builder.WriteString(" --supports-images true --max-attachments 0")
		} else {
			builder.WriteString(" --supports-images false --max-attachments 0")
		}
		if meta.Thinking[id] {
			// Reasoning is on by default: a "toggleable" flag let an in-session
			// toggle leave the model answering without its reasoning pass.
			builder.WriteString(" --thinking always")
		} else if effort != "" {
			fmt.Fprintf(&builder, " --reasoning-effort %s", effort)
		}
		// --context-window tells Crush the model's context size so it can
		// auto-compact sessions before they exceed the window. Without it,
		// Crush has no way to know when to summarize on custom providers.
		ctxWindow := contextWindowForModel(id)
		if advertised := meta.ContextWindows[id]; advertised > 0 {
			ctxWindow = advertised
		}
		if ctxWindow > 0 {
			fmt.Fprintf(&builder, " --context-window %d", ctxWindow)
		}
		// --default-max-tokens caps a single response. The provider-advertised
		// output limit wins, then the provider default; the primary/small slots
		// keep their historical values.
		maxTokens := provider.DefaultMaxTokens
		if advertised := meta.MaxOutput[id]; advertised > 0 {
			maxTokens = advertised
		}
		switch id {
		case provider.Primary:
			maxTokens = 32768
		case provider.Small:
			maxTokens = 16384
		}
		if maxTokens > 0 {
			fmt.Fprintf(&builder, " --default-max-tokens %d", maxTokens)
		}
		builder.WriteByte('\n')
	}
	if large != "" {
		fmt.Fprintf(&builder, "model large %s\n", shellQuote(provider.ID+"/"+large))
	}
	if small != "" {
		fmt.Fprintf(&builder, "model small %s\n", shellQuote(provider.ID+"/"+small))
	}
	return []byte(builder.String())
}

// visionKeywords are name substrings that unambiguously mark a multimodal
// (vision-capable) model. The list is deliberately conservative: a false
// positive advertises image support on a text-only model and the backend
// then rejects every image attachment. Text-only families that older
// heuristics misflagged (gemma-3/4, llama-3.3/4, mistral-small-3, minimax-m,
// step-3, image generators) are intentionally absent.
var visionKeywords = []string{
	"vision", "-vl", "vl-", "omni", "multimodal",
	"vila", "neva", "nvclip", "kosmos", "fuyu", "deplot", "nemotron-parse",
	"pixtral", "cogvlm", "internvl", "llava", "idefics", "paligemma", "molmo",
	"minicpm-v", "qwen-vl", "qwen2-vl", "qwen2.5-vl", "qwen3-vl",
	"glm-4v", "glm-4.5v", "glm-4.6v",
	"llama-3.2-90b", "llama-guard-4", "-4o",
}

// modelSupportsVision returns true if the model ID looks vision-capable.
// NVIDIA's /v1/models does not expose capability metadata, so this is a
// name-based heuristic. There is intentionally no force-override env var:
// flipping every model to vision broke image attachments on text-only models.
func modelSupportsVision(id string) bool {
	l := strings.ToLower(id)
	for _, kw := range visionKeywords {
		if strings.Contains(l, kw) {
			return true
		}
	}
	return false
}

var verifiedContextWindows = map[string]int{
	"bigcode/starcoder2-15b":                        16384,
	"google/gemma-3-12b-it":                         131072,
	"google/gemma-3-4b-it":                          131072,
	"minimaxai/minimax-m3.1-flash":                  262144,
	"mistralai/mistral-large-4-1t-a52b":             262144,
	"moonshotai/kimi-k3.1-pro":                      1048576,
	"nvidia/ising-calibration-1.5-31b":              262144,
	"nvidia/llama-3.1-nemoguard-8b-topic-control":   131072,
	"nvidia/llama-3.1-nemotron-safety-guard-8b-v3":  8192,
	"nvidia/nemotron-3-nano-omni-30b-a3b-reasoning": 262144,
	"nvidia/nemotron-3-ultra-550b-a55b":             1048576,
	"nvidia/nemotron-3.5-bolt-e4b":                  65536,
	"nvidia/nemotron-3.5-content-safety":            131072,
	"nvidia/nemotron-3.5-lightning-30b-a3b":         1048576,
	"nvidia/nemotron-3.5-super-vl-120b-a12b":        262144,
	"nvidia/riva-translate-4b-instruct-v2":          8192,
	"poolside/laguna-xs-2.1":                        262144,
	"stepfun-ai/step-5-preview":                     1048576,
	"thinkingmachines/inkling-2-small":              1048576,
	"z-ai/glm-5.3-flash":                            1048576,
}

// contextWindowForModel returns 0 when NVIDIA has not published a verified value.
func contextWindowForModel(id string) int {
	return verifiedContextWindows[id]
}

func shellQuote(value string) string {
	return "'" + strings.ReplaceAll(value, "'", `'\''`) + "'"
}

// validateRC parses generated allowlist content and verifies that every
// expected model ID appears exactly once in a parseable "model add" line.
func validateRC(content []byte, providerID string, expectedIDs map[string]struct{}) error {
	lines := strings.Split(string(content), "\n")
	found := make(map[string]struct{})

	for _, rawLine := range lines {
		line := strings.TrimSpace(rawLine)
		if line == "" || strings.HasPrefix(line, "#") {
			continue
		}
		if !strings.HasPrefix(line, "model add") {
			continue
		}
		rest := strings.TrimSpace(strings.TrimPrefix(line, "model add"))
		ref, err := firstShellToken(rest)
		if err != nil {
			return fmt.Errorf("invalid model add line %q: %w", line, err)
		}
		prefix := providerID + "/"
		if !strings.HasPrefix(ref, prefix) {
			return fmt.Errorf("model add line %q has unexpected prefix %q", line, prefix)
		}
		id := strings.TrimPrefix(ref, prefix)
		if id == "" {
			return fmt.Errorf("model add line %q has empty model ID", line)
		}
		if _, ok := found[id]; ok {
			return fmt.Errorf("duplicate model add line for %q", id)
		}
		found[id] = struct{}{}
	}

	for id := range expectedIDs {
		if _, ok := found[id]; !ok {
			return fmt.Errorf("expected model %q not found in generated RC", id)
		}
	}

	return nil
}

// allowlistExpectation computes the chat-model ids validateRC must find in an
// allowlist, from the same inputs the builder used. A limited model is written
// as a comment when drop_limited_models is on, so it is not expected; when the
// policy keeps them it IS an "model add" line and must be expected. Every
// writer goes through this helper so the offline paths (write-rc, model-list
// refresh, limit re-check) can never disagree with the probe cycle.
func allowlistExpectation(available []string, meta allowlistMeta, keepLimited bool) map[string]struct{} {
	expected := make(map[string]struct{}, len(available))
	for _, id := range available {
		if classifyModel(id) != TypeChat {
			continue
		}
		if _, limited := meta.Suppressed[id]; limited && !keepLimited {
			continue
		}
		expected[id] = struct{}{}
	}
	return expected
}
