# Music Product Design

## Purpose
Build a coherent *music product* rather than a generic admin dashboard. Every
screen answers "what do I listen to next, and how do I start it in one click?"

## When to use
Any change to Home, Explore, Search, Charts, Genres, Library, or any screen that
presents a catalogue. Also when adding a new content type.

## Required workflow
1. Decide which of the four jobs the screen does: **discover**, **find**,
   **collect**, or **play**.
2. Ensure the screen states its purpose in the header subtitle in plain words.
3. Give every card a play affordance; never a card that only navigates when the
   user obviously wants to hear the thing.
4. Every screen must define its **empty** state (why it is empty, what to do) and
   its **error** state (what failed, a retry button).
5. Check the screen at 1440x900 and 400x860 before calling it done.

## Engineering rules
- Content comes from the backend. No hard-coded track, album, or artist lists to
  make a page look full. If a provider returns nothing, show the empty state.
- A screen's chrome (heading, chips, filters) renders synchronously; only the
  data region may show skeletons.
- Never present "metadata-only" results with a play button. Availability is a
  data property, not a design choice.

## Quality checklist
- [ ] Header states purpose; eyebrow, title and subtitle are present.
- [ ] Cards show artwork (or a seeded gradient fallback), title and metadata.
- [ ] Hover reveals a play action; the whole card is clickable.
- [ ] Empty and error states both exist and are reachable.
- [ ] Nothing on screen implies a catalogue the providers do not return.
- [ ] Works at desktop and phone widths with no horizontal overflow.

## Common mistakes
- Filling a page with placeholder rows to look "full".
- A hero banner that is a static image unrelated to anything playable.
- Skeleton loaders that never resolve because the fetch has no timeout.
- Assuming a provider response implies playability.
