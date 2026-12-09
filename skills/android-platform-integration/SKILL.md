# Android Platform Integration

## Purpose
Make the app behave like a real Android music player: background audio, lock
screen, notifications, headphones and lifecycle changes.

## When to use
Anything touching Android manifests, background playback, notification controls,
audio focus, or the mobile layout.

## Required workflow
1. Confirm playback runs in the Rust core / a foreground service, not a paused
   WebView.
2. Wire Media Session metadata so the lock screen and notification show the track.
3. Handle audio focus: pause on loss, duck where appropriate, resume on gain.
4. Handle headphone disconnect by pausing, not blasting the speaker.
5. Test on the 400x860 layout with the mini player and bottom navigation.

## Engineering rules
- The UI must never assume it is visible while playing.
- Keep the mini player above the bottom navigation with safe-area insets.
- Use the platform directory picker for local music, not a text path input.
- Request the minimum permissions needed; scoped storage only.
- Never hide controls behind hover on touch devices.

## Quality checklist
- [ ] Playback continues with the screen off and the app backgrounded.
- [ ] Lock screen art, title and artist are correct.
- [ ] Notification play/pause/next work.
- [ ] Headphone disconnect pauses.
- [ ] No horizontal overflow at 360px width.
- [ ] Safe-area insets respected on notched devices.

## Common mistakes to avoid
- Porting the desktop hover interactions unchanged to touch.
- Assuming `100vh` equals the visible height.
- Forgetting that the WebView may be suspended when backgrounded.
