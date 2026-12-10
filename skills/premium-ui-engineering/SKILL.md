# Premium UI Engineering

## Purpose
Keep spacing, typography, colour, radius and motion consistent so the app reads
as a designed product rather than assembled components.

## When to use
Any change to `src/styles/app.css` or to DOM structure in `src/components` or
`src/views`.

## Required workflow
1. Read the tokens at the top of `app.css`. Use them; do not invent raw values.
2. Build with the existing primitives (`.card`, `.track-row`, `.panel`, `.btn`,
   `.chip`, `.rail`) before writing new CSS.
3. Add the rule in the section that matches its purpose, not at the end of file.
   Order matters: generic rules first, sized variants after.
4. Verify with a screenshot at desktop and phone widths.

## Engineering rules
- **Animate only `transform` and `opacity`.** Anything else can trigger layout or
  paint of the list underneath and shows up as scroll jank.
- No `backdrop-filter` on anything persistently over a scrolling region. It forces
  a re-blur per frame. A glass header is acceptable only as a thin strip applied
  *after* scrolling starts.
- No infinite animations except a bounded skeleton shimmer and a small pulse.
- Never depend on CSS load order for correctness. If a generic rule such as
  `.artbox { width: 100% }` could override a sized variant, declare the generic
  rule first and say why in a comment.
- Beware `aspect-ratio` on a flex child with an indefinite main size: some
  Chromium builds size it from content. Prefer grid for cards.

## Motion: adding animation that does not cost frames

The motion layer is deliberately boring. It is a set of 120–320ms transform and
opacity transitions, plus a handful of small looping indicators. Rules earned by
measuring, not by taste:

- **Only `transform` and `opacity`.** A transition on `height`, `width`, `top`,
  `filter` or `background-position` on anything larger than a chip will show up
  in the frame budget. The one deliberate exception is the skeleton shimmer,
  which animates `background-position` on a small element and is measured.
- **Never loop a full-surface animation.** A pulsing card, a floating shelf or a
  breathing page background forces a paint every frame forever. Looping is
  allowed only on indicators (equaliser bars, live dot, playing pulse) sized in
  single-digit pixels.
- **A hover animation is one layer, not a rail.** Scale artwork *inside* a fixed
  `overflow: hidden` frame so the card's layout box never changes. Changing the
  box on hover reflows every sibling in the rail.
- **Pause the loop when it means nothing.** The equaliser sets
  `animation-play-state: paused` unless the row is also `.playing`, so a paused
  track shows a still frame instead of bars dancing to nothing.
- **Scroll-driven reveal must have a fallback that shows content.** The
  `animation-range: entry 0% entry 60%` reveal is wrapped in
  `@supports (animation-timeline: view())`. Without the guard, a browser that
  parses the property but does not implement it leaves `opacity: 0.001`
  content permanently invisible. Verify by scrolling and re-reading
  `getComputedStyle(card).opacity`.
- **`prefers-reduced-motion` stops loops, not just shortens them.** The global
  duration override is not enough: infinite decorative animations must be
  `animation: none !important` under the media query.
- **Stagger is capped.** Page-in stagger applies to `.shelf:nth-child(-n+5)`;
  beyond five the delay is a constant, because a chain of delays on a long Home
  reads as a slow page, not as choreography.
- **One animated copy per track.** A song can appear twice on a page (Liked
  songs and On this device). Marking both `.active` is right; animating both is
  a visible glitch. The list component grants the equaliser to the first match
  only.
- **A hidden indicator still occupies no space** — `.track-row .eq` is
  `display: none` until `.active`, because the element exists in every row and
  a default `inline-flex` grew three ticks beside every title.

### Verifying motion without trusting it
`node /tmp/perf.js` for the frame budget, then read the *values* over time:

```js
// two samples 120ms apart prove the animation is actually running
const bar = document.querySelector('.track-row.active .eq i');
getComputedStyle(bar).animationPlayState;  // 'running'
getComputedStyle(bar).transform;            // matrix(1,0,0,0.41,0,0) -> changes
```

`element.getAnimations()` also lists what is live. Sampling once tells you
nothing: at t=0 a `translateY` keyframe is `matrix(...0, 0)` and looks dead.

## Quality checklist
- [ ] Every colour, radius and duration comes from a token.
- [ ] Text is >= 11px for metadata, >= 13px for body.
- [ ] No element overflows its container at 400px width.
- [ ] Focus states are visible and keyboard-navigable.
- [ ] `prefers-reduced-motion` disables all motion, including loops.
- [ ] No looping animation on a surface larger than an indicator.
- [ ] Scroll-reveal content is visible in browsers without `animation-timeline`.
- [ ] Exactly one row per track carries an animated indicator.
- [ ] Scrolling measures 60fps with no frames over 32ms.

## Common mistakes to avoid
- Appending a broad rule at the end of the file and silently breaking a sized
  component declared earlier.
- Adding `will-change` permanently to many elements, creating layers that are
  never released.
- Using `100vh` on mobile where browser chrome makes it wrong.
