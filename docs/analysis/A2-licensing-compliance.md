# A2 — Licensing & Compliance for Commercial Release (Phase 2)

Agent: A2 · Date: 2026-11-02 · Status: complete. [UNVERIFIED] = not confirmed in docs read.

## 1. Per-model license matrix
| Model | Upstream | Commercial OK? | Notes |
|---|---|---|---|
| FLUX.1-dev | BFL non-commercial | NO unless NVIDIA hosted grant [UNVERIFIED]; keep commercial_use:false | dev outputs not shippable |
| FLUX.1-schnell | Apache-2.0 | YES | keep LICENSE copy + notice |
| FLUX.2/3 Klein | [UNVERIFIED] | treat NO until confirmed | |
| SD3 Medium | Stability Community License | conditional [UNVERIFIED thresholds] | |
| SDXL | RAIL++-M | restricted [UNVERIFIED] | |
| SVD | Stability checkpoint license | hosted [UNVERIFIED] | confirm before use |
| TRELLIS | MIT | YES | 77-char prompt cap |
| Cosmos family | NVIDIA [UNVERIFIED] | treat NO (preview) | |
| Magpie TTS incl. zeroshot | [UNVERIFIED] | trial = evaluation-only | voice cloning consent |
| Parakeet | [UNVERIFIED] | likely OK, verify | prefer for subtitles |
| Canary-1b | CC-BY-NC-4.0 | NO — hard block | never on shipped assets |
| Whisper large-v3 | MIT | YES (downloadable) | |
| Nemotron VoiceChat | [UNVERIFIED] | [UNVERIFIED] | realtime only, not narration |

## 2. NVIDIA API terms
Trial endpoints = evaluation/prototyping, NOT automatically commercial (spec §10) — shipped media must come from production credits/enterprise agreement [UNVERIFIED pricing]. Data retention/training-on-prompts [UNVERIFIED]. Output ownership [UNVERIFIED]. C2PA provenance in some outputs [UNVERIFIED] — verify/preserve manifests. Moderation rejections logged as QC failures.

## 3. Voice cloning consent
Written revocable consent from voice talent (commercial use, distribution, derivatives, perpetual worldwide) stored as asset metadata linked to the voice sample; no real-person reference images for characters; releases for any reference material.

## 4. Music/SFX (none on NVIDIA)
Stable Audio / ElevenLabs / Suno / Udio commercial tiers [UNVERIFIED]; Freesound only CC0/CC-BY for commercial. License certificate per asset stored in metadata before approved:true.

## 5. Compliance gate design
- Orchestrator hard-fails jobs with purpose=commercial on models lacking commercial_use:true AND approved:true.
- approved:true requires license evidence (snapshot/URL, approver, timestamp, hash) attached; approve_asset MCP tool (stub today) validates evidence presence.
- C2PA manifest check on ingest/export.
- Append-only audit log of approvals/flag changes/jobs/evidence.
- docs/compliance.md policy template + pre-release checklist.

## 6. 14-shot film implications
Safe: schnell, TRELLIS (if needed), Whisper, Parakeet (pending). Do NOT ship: FLUX.1-dev outputs, any Canary output, unverified SD3/SDXL/SVD/Cosmos/Klein/Magpie/Nemotron. Re-render dev keyframes with schnell; transcribe with Parakeet/Whisper; consented commercially-cleared TTS; certified music/SFX.

## 7. Edge cases
mid-production model swaps re-trigger licensing; LoRA on non-commercial base taints derivatives (CC-NC viral); trial-window outputs shipped later may breach; ToS changes (snapshot at approval, re-verify at release); moderation false positives on ruin/soldier imagery; voice consent revocation post-release (takedown procedure); third-party assets (SEAL-01 logo license [UNVERIFIED], subtitle fonts, stock textures); credit exhaustion mid-render; jurisdiction variance in publicity rights.

## 8. Open questions
NVIDIA production terms/pricing + trial-output commercialization; data retention; output ownership/indemnity; Klein/Cosmos/Magpie/Parakeet/VoiceChat licenses + SVD hosted rights; Stability/RAIL thresholds; C2PA per endpoint; zeroshot route; music/SFX tiers + certificate formats; SEAL-01 logo license; self-host NIM fallback.
