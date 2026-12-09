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

## Quality checklist
- [ ] Every colour, radius and duration comes from a token.
- [ ] Text is >= 11px for metadata, >= 13px for body.
- [ ] No element overflows its container at 400px width.
- [ ] Focus states are visible and keyboard-navigable.
- [ ] `prefers-reduced-motion` disables all motion.
- [ ] Scrolling measures 60fps with no frames over 32ms.

## Common mistakes to avoid
- Appending a broad rule at the end of the file and silently breaking a sized
  component declared earlier.
- Adding `will-change` permanently to many elements, creating layers that are
  never released.
- Using `100vh` on mobile where browser chrome makes it wrong.
