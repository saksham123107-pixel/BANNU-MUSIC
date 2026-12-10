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
   Decide `in_search_fanout()` too: leave it `true` for a provider that answers a
   search with one HTTP call. Return `false` if producing *track* results costs a
   request per hit, and query that provider deliberately instead (its own
   Home/Explore shelf plus an explicit merge in the `search` command).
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
- **A licence filter is not optional on user-upload catalogues.** The Internet
  Archive is a general upload site: a plain text query returns rips of commercial
  albums with no rights attached. `providers/archive.rs` therefore requires a
  declared `licenseurl:*` **and** membership of a moderated music collection, and
  drops files flagged `private`. Removing either clause turns the provider into a
  piracy front — see `docs`-level tests that assert the query string.
- **Duration must disambiguate lyrics.** LRCLIB holds several cuts of the same
  song (262 s and 362 s are both real). Picking without comparing duration drifts
  the highlight off the beat; `pick_best` scores on duration first.

## Quality checklist
- [ ] Capability matches what the provider's licence actually allows.
- [ ] Timeouts and rate limiting are present.
- [ ] Partial failure returns partial results, not an error.
- [ ] Mapping tests cover missing fields (no `unwrap` on optional JSON).
- [ ] De-duplication merges a preview into a full track, not the reverse.
- [ ] User-upload sources restrict to openly licensed, moderated collections.
- [ ] Per-tick UI work is a class toggle, never a layout read.

## Common mistakes to avoid
- Claiming "millions of songs" because an API lists them, when playback is
  restricted.
- Fetching a global chart endpoint on every query (unrelated request that burns
  the rate limit).
- Treating a metadata hit as playable.
