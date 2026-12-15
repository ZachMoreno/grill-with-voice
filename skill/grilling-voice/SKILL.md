---
name: grilling-voice
description: Conversational voice mode bridge for /grilling, /wayfinder, /grill-me, and /grill-with-docs via the grill-with-voice MCP server.
---

# Grilling Voice Bridge

When conducting any `/grilling` interview—directly or when invoked by `wayfinder`, `grill-me`, or `grill-with-docs`—and the `grill_round` MCP tool is available:

1. **Preserve frontier rounds.** Build the full set of independent frontier questions for the current round just as `/grilling` specifies. Do not collapse a multi-question round into one-question-per-turn tool calls.
2. **Call `grill_round` with dual visual + spoken fields:**
   - `body_display`: Full Markdown with file paths, symbol names, and crisp tradeoffs for on-screen review.
   - `body_spoken`: 1–2 natural conversational sentences written for speech synthesis. Avoid raw file paths, backticks, snake_case identifiers, URLs, and nested parentheticals.
   - `options`: Discrete choices when applicable. Keep each `options[].spoken` under ~15 words.
   - `recommendation`: Mirror `/grilling`'s `➡️` recommendation line whenever you have a clear engineering opinion.
   - `round_intro_spoken`: One short spoken transition sentence (e.g., *"Round two has three questions about persistence and auth."*).
3. **Honor `fallback_to_text` silently.** If `grill_round` returns `status: "fallback_to_text"` (no voice client connected or user paused voice mode), immediately print the round in normal `/grilling` terminal Markdown format and wait for keyboard input. Do not apologize or mention tool errors.
4. **Consume hybrid answers faithfully.** When `grill_round` returns `status: "completed"`, treat `answers` as authoritative decisions. Always read `response_text` even when `selected_option_id` or `accepted_recommendation` is set—users frequently say things like *"Take option B, but skip the migration for now."*
5. **Announce milestones briefly.** When transitioning to a new Wayfinder ticket or finishing the grill before drafting the spec, call `grill_status` with a single short spoken sentence so hands-free users know what is happening while you read code or write files.
