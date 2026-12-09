# Testing and Quality

## Purpose
Prove the app works for a user, not just that it compiles.

## When to use
Before any release, and after any change to a loading path, the router, the
player, or a provider.

## Required workflow
1. `npx tsc --noEmit` and `npx vite build`.
2. Render every route at 1440x900 and 400x860; capture screenshots.
3. Assert on measurements, not impressions: row heights, element counts, overflow,
   and console errors.
4. Simulate a hung backend and confirm the UI still paints and reaches a terminal
   state.
5. Run the scroll benchmark; require zero frames over 32ms.
6. Check CI: TypeScript, Rust, Windows, Android all green.

## Engineering rules
- Never claim a UI is fixed without a screenshot or a measurement.
- Every loading path needs a watchdog; a spinner with no deadline is a bug.
- Regression-test the thing you just changed, then the screens that share its
  components.
- Prefer synthetic failure injection (hang a command, 404 an image) over hoping the
  network misbehaves.

## Quality checklist
- [ ] Typecheck and production build pass.
- [ ] All routes render with no console errors and no horizontal overflow.
- [ ] A hung backend still paints chrome within ~250ms and errors by 20s.
- [ ] Scroll benchmark shows 0 frames over 32ms.
- [ ] Windows and Android CI jobs are green.
- [ ] Screenshots in `docs/screens/` match the current build.

## Common mistakes to avoid
- Testing only the happy path.
- Trusting a "looks fine" judgement on a screenshot without measuring the layout.
- Assuming CI passing means the user experience is good.
