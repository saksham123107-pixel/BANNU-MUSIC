# Music Provider Integration

## Purpose
Add and maintain real music sources with an honest statement of what each one can
actually do.

## When to use
Adding a provider, changing a provider's endpoints, or adjusting merge and
ranking of results.

## Required workflow
1. Read the provider's public documentation and confirm the endpoint is permitted
   for this use.
2. Implement the `MusicProvider` trait in `src-tauri/src/providers/`.
3. Declare `Capability` accurately: `Full`, `Preview`, or `Metadata`.
4. Add mapping tests using recorded response fixtures — never assertions against
   live responses.
5. Verify de-duplication still merges the new source correctly.

## Engineering rules
- **Never invent** a streaming URL, a catalogue size, or an availability claim.
- Never bypass DRM, authentication, paywalls, or geo-restrictions.
- If a provider only allows previews, the track is `AudioKind::Preview` and the UI
  says "30s". No fallback pretends otherwise.
- Rate limits are real: one shared client, per-provider throttle, aggressive
  caching. Do not add a fourth request per provider per search.
- Artwork URLs are provider-hosted and may 404; the UI always needs a seeded
  gradient fallback.

## Quality checklist
- [ ] Capability matches what the provider's licence actually allows.
- [ ] Timeouts and rate limiting are present.
- [ ] Partial failure returns partial results, not an error.
- [ ] Mapping tests cover missing fields (no `unwrap` on optional JSON).
- [ ] De-duplication merges a preview into a full track, not the reverse.

## Common mistakes to avoid
- Claiming "millions of songs" because an API lists them, when playback is
  restricted.
- Fetching a global chart endpoint on every query (unrelated request that burns
  the rate limit).
- Treating a metadata hit as playable.
