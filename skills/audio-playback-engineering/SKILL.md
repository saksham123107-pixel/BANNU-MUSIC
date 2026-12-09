# Audio Playback Engineering

## Purpose
Keep playback reliable and smooth across navigation, and keep the queue honest.

## When to use
Changes to `src/core/player.ts`, the player bar, the queue, or media session
integration.

## Required workflow
1. Trace the state path: user action -> player state -> `emit()` -> subscribers.
2. Confirm the audio element is created once and reused, never per track.
3. Confirm `timeupdate` handlers mutate only widths and text.
4. Test play, pause, seek, next, previous, shuffle, repeat one, repeat all, and
   navigating between screens mid-playback.

## Engineering rules
- The player emits ~4x/second on `timeupdate`. **No DOM construction in that
  path.** Gate artwork and text rebuild behind a track signature; on ticks write
  only scrub width, volume width and the two time labels.
- Keep the `<audio>` element for the lifetime of the app. Swapping sources is not
  reinitialising the engine.
- Playback must survive route changes: the player owns its element and is never
  unmounted by a screen.
- Every failure path sets a message a listener understands. Translate
  `MEDIA_ERR_SRC_NOT_SUPPORTED` into plain language.
- Report position state to Media Session at most every 1.5s.

## Quality checklist
- [ ] Player bar DOM mutations stay near ~2 per tick, not dozens.
- [ ] Navigating screens does not stop audio.
- [ ] Queue add / remove / reorder / clear all work and stay in sync.
- [ ] Unplayable tracks never get a working play button.
- [ ] Media keys and lock-screen controls work.

## Common mistakes to avoid
- Rebuilding `innerHTML` inside `timeupdate`.
- Re-creating the `Audio` object per track change, causing a stutter and losing
  the volume setting.
- Autoplaying after the user gesture expired, then swallowing the rejection.
