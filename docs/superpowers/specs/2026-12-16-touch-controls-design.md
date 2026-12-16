# Touch controls for phones and tablets: design

Status: design for owner review. Nothing is built.

## Goal and non-goals

**Goal.** A player who opens the game on a phone or tablet can ride, do every trick, pause, and switch beach with two thumbs, with no set-up and no instructions beyond what is on the screen.

**Non-goals.** No on-screen keyboard. No remapping UI. No gesture tricks (swipes, tilt). No haptics or sound. No change to what the keyboard and pad do. No new input values: touch produces only what a keyboard already can.

## What the research says

- **Stick.** A floating stick (the base appears where the thumb lands, anywhere in a large left-hand zone) is Apple's current advice and avoids the "thumb drifted off the stick" failure of a fixed one. Controls should dim at rest and brighten in use [1][2].
- **Buttons.** Minimum 44x44 pt for frequent controls and 28x28 pt for menus [1]; Android says 48 dp (about 9 mm) with 8 dp gaps [3]. Buttons need a press state visible around the thumb, and should carry action names, not pad letters [1].
- **Gestures vs buttons.** Swipe-trick games map one gesture to one physical motion. This game's tricks are a direction plus a held button, and hold length matters (jump is "hold, release at the lip"), so buttons keep the mechanic intact. Virtual controls do worse than physical ones for lack of feel [4], so fewer and larger is the route to "simple".
- **Browser.** `touch-action: none` on the canvas stops scroll, pinch and double-tap zoom, and is the reliable tool on iOS; `overscroll-behavior: none` stops pull-to-refresh on Android but an open WebKit bug says not on iOS [5][6][7]. Pointer Events carry one `pointerId` per finger and a `pointercancel` when the browser takes a touch [5]. iOS Safari has no `screen.orientation.lock()`, and iPhone has no element fullscreen (iPadOS and Android do) [8][9][10]. `(pointer: coarse)` is true for phones and tablets and false for touchscreen laptops; `maxTouchPoints` is true for both [11].
- **Bevy 0.20 on wasm.** Read from the sources in the registry: winit 0.30.13's web backend listens to `pointerdown/move/up/cancel` on the canvas and turns each `pointerType == "touch"` into a touch event keyed by `pointerId`; Bevy turns those into `TouchInput` and the `Touches` resource, and `bevy_picking` gives each finger its own pointer. So multi-touch arrives. winit does not set `touch-action` (the page must), and Bevy calls `preventDefault` by default. An old report of touch positions being page-relative, not canvas-relative, does not apply to a canvas that fills the viewport [12]. **Not verified on a real phone.**
- **Mobile WebGPU.** Chrome on Android: since version 121, on Android 12 or later with ARM or Qualcomm GPUs (Imagination from Android 16; Samsung Xclipse still in progress). Safari: on by default from iOS 26 and iPadOS 26; every iOS browser uses the same engine. Firefox on Android: not yet [13][14]. A device without it sees the page's existing line, "This needs WebGPU: current Chrome, Edge, Safari or Firefox", and no game.

## Approaches

| | A. Bevy UI nodes with picking | B. DOM overlay and a JS bridge | C. In-game touch layer (recommended) |
|---|---|---|---|
| How | Each button is a UI node with press observers | HTML buttons over the canvas; JS writes a state the wasm reads each frame | One system reads `Touches`, hit-tests fixed zones itself, and draws them with Bevy UI |
| Held buttons, slide between buttons, floating stick | Awkward: picking is built for clicks | Same work as C, in JS: a finger stays captured by the element it landed on, so the overlay still needs its own hit-testing | Direct: a finger is a point tested against rectangles each frame |
| Look | Matches the guide | A second copy of the style in CSS, a different font | Matches the guide (same colours, same font) |
| Latency | One frame | One frame (the game reads input once a frame either way) | One frame |
| Tests, native build | Needs a UI tree | Browser only | Plain data in, `PlayerInput` out: unit tests with no device, and it runs natively |
| Risk | Press and release edge cases | Two languages; pointer events also reach the canvas unless stopped | Rests on Bevy's wasm touch path, unproven on iOS |

**Recommendation: C**, with the pause menu's rows using picking (they are taps, which is what picking is for). The mapping takes a plain list of touch points, so if a real iPhone shows Bevy's touch path to be unreliable, B's bridge can supply the same list and nothing else changes.

## Layout (landscape, 800x360 CSS px phone; Bevy UI px are CSS px)

```
+------------------------------------------------------------------------------+
| [CAM] [REAR]                                                          [ || ] |  44x44, 12 px in
|                                                                              |
| . . . . . . . . . . . . . . . . .                 [SPIN<] [FLOAT] [SPIN>]    |
| .  stick zone: left 45 %,       .                                            |
| .  below the top bar            .                 [CARVE]         [GRAB ]    |
| .        ( (o) )                .                                            |
| .  base 112, knob 48            .                         [JUMP ]            |
| . . . . . . . . . . . . . . . . .   ( hint pill )                            |
+------------------------------------------------------------------------------+
```

- **Buttons:** 64x64 round, 8 px gaps, on a 3x3 grid (208x208) whose right and bottom edges sit 16 px inside the safe area. The diamond is the pad's (Y top, X left, B right, A bottom) and the arrow keys' (Up, Left, Right, Down).
- **Stick:** floating; the base follows a thumb that drags past its 56 px radius. A faint ring marks its rest place (centre 96 px in from left and bottom) until the first touch.
- **Style:** the guide's panel fill and edge, labels in its label colour. At rest 35 % opacity; pressed, the keycap fill at 90 % with dark text, so the change shows around the thumb. The stick is invisible when not held.
- **Everything is inset by the safe area** (notch, home indicator), and the stick zone starts 24 px in from the left edge, clear of iOS's back swipe.
- **Tablets:** same sizes, same corners; the grid does not scale up.

## How each action maps

| Action | Touch |
|---|---|
| Steer and paddle | Left thumb on the stick. Quantised to 8 ways at half deflection (28 px), the rule the pad already follows (`STICK_THRESHOLD`). Hold up to paddle. |
| Floater (stand up), Jump, Grab turns, Carve / snaps | FLOAT, JUMP, GRAB, CARVE: held while a finger is on them. |
| Spin left, spin right | SPIN< and SPIN>, held. |
| Tricks | Direction on the left thumb plus a button under the right: the same pair the pad sends. A finger presses whatever button is under it, so a thumb can slide from one button to its neighbour without lifting. Two buttons at once takes a second finger. |
| Camera mode | CAM: tap. |
| Rear view | REAR: held. |
| Pause / menu | The pause button, top right. |
| Beach switcher | In touch mode the list becomes a scrolling column: rows 44 px tall, drag to scroll, tap a row to go there. A "Resume" row is first. Tapping also works for a mouse. |
| Controls guide | The buttons carry their names, so in touch mode the pill and the keycap card are hidden (the card is about 450 px tall; a phone is 360). |
| Hint | Same pill, same six seconds: "Left thumb steers", a rule, "Pause to switch beach". |

**When touch mode is on.** At start if the primary pointer is coarse (phones, tablets); otherwise at the first touch (touchscreen laptops). A key press or a pad turns it off and the keyboard guide comes back; a touch turns it on again. Nothing asks the player.

## Portrait

No lock is possible on iOS, and the start has no click to hang a fullscreen request on. So: on a phone held upright (portrait and under 600 CSS px wide) the game pauses under a "Turn your phone sideways" panel and resumes when turned. A tablet in portrait plays as normal with the same corner layout.

## Code changes

- **`crates/ksps-game/src/touch.rs` (new).** `TouchLayout` (rectangles from the window size and safe area); `touch_form(points, layout, state) -> PlayerInput` on plain data, as `PadState` and `merge_pad` are; the `touch_input` system; `TouchMode`; the visuals.
- **`input.rs`.** `touch_input` is added last in the existing chain (`key_replay, keyboard_input, gamepad_input, touch_input`). `PlayerInput` does not change. Touch or-s buttons and edges and overrides a pushed axis, exactly as the pad does.
- **`bindings.rs`.** A touch label per row, so the table stays the one list of controls.
- **`guide.rs`, `pause.rs`, `beach_switch/ui.rs`.** Touch-mode wording; the pill and card hidden; the list's rows tappable and scrollable.
- **`dev_env.rs`.** A `hide_touch` flag beside `hide_guide`; the replay sets both.
- **`crates/ksps-web`.** `index.html`: `viewport-fit=cover`; `touch-action: none`, `overscroll-behavior: none`, no text selection or long-press menu on the canvas; safe-area insets exposed. `boot.rs`: passes the coarse-pointer answer and the insets in.
- **`tools/drift/web_check.py`.** A touch mode that sends emulated touches and screenshots the layout.

**Why keyboard, pad and the drift tooling are undisturbed.** With no touch on the screen the new system writes nothing, so every existing run is bit-identical. When it does write, it produces sticks of -1, 0 or 1 and the same eight button bits, the values the engine was checked against. The replay writes `PlayerInput` itself and hides the layer.

## Risks

1. Bevy's touch path on iOS Safari is read from source, not tested. First task: a throwaway page on a real iPhone and an Android phone (two thumbs held, a third finger, a notification pulled down mid-ride).
2. Pull-to-refresh and edge swipes on iOS may survive the CSS. Fallback: a `touchmove` `preventDefault` listener on the document.
3. Frame rate on phone GPUs is unknown and matters more than the controls.
4. A thumb covers the right-hand buttons' labels; the press state has to read without them.

## Open questions for the owner

1. Is an 8-way stick right for touch, or should touch steer in analogue? Analogue would be a value the drift recordings never held.
2. Keep REAR and CAM on the ride screen, or move them into the pause menu to leave four corners clean?
3. Do any tricks need two face buttons held at once? If so, the seam between two buttons could press both.
4. Phones in portrait: a "turn sideways" panel (proposed), or play letterboxed?
5. Should the pause menu offer "Fullscreen" where the browser allows it (Android, iPad)? It also locks landscape on Android.
6. Should the no-WebGPU line name the fix per device ("needs iOS 26 or later", "needs Android 12 or later with current Chrome")?

## Sources

1. Apple, Human Interface Guidelines, Game controls: https://developer.apple.com/design/human-interface-guidelines/game-controls
2. Touch controls for mobile games, input patterns: https://cursa.app/en/page/touch-controls-for-mobile-games-input-patterns-and-feedback
3. Google, Touch target size: https://support.google.com/accessibility/android/answer/7101858
4. Teather and MacKenzie, virtual vs physical game controls: https://www.csit.carleton.ca/~rteather/pdfs/ec2017.pdf
5. MDN, `touch-action`: https://developer.mozilla.org/Web/CSS/touch-action
6. Chrome, `overscroll-behavior`: https://developer.chrome.com/blog/overscroll-behavior
7. WebKit bug 275947, pull-to-refresh: https://bugs.webkit.org/show_bug.cgi?id=275947
8. caniuse, orientation lock: https://caniuse.com/mdn-api_screenorientation_lock
9. WebKit bug 257695, orientation lock: https://bugs.webkit.org/show_bug.cgi?id=257695
10. WebKit bug 206854 and caniuse, fullscreen on iPhone: https://www2.webkit.org/show_bug.cgi?id=206854 , https://caniuse.com/fullscreen
11. MDN, `pointer` media feature and `maxTouchPoints`: https://developer.mozilla.org/docs/Web/CSS/@media/pointer , https://developer.mozilla.org/docs/Web/API/Navigator/maxTouchPoints
12. `bevy_wasm_touch_fix`: https://lib.rs/crates/bevy_wasm_touch_fix ; Bevy touch input: https://bevy-cheatbook.github.io/input/touch.html
13. web.dev, WebGPU in major browsers: https://web.dev/blog/webgpu-supported-major-browsers
14. gpuweb implementation status: https://github.com/gpuweb/gpuweb/wiki/Implementation-Status

## Owner decisions (2026-12-16)

These override anything above where they differ.

1. **No camera or rear-view buttons** on the touch layout. The touch screen has no CAM or REAR. Keyboard C and V are unchanged.
2. **No spin buttons** on the touch layout, to cut clutter. The right cluster is Floater, Carve, Grab and Jump only, in the pad's diamond. Keyboard Q/E and pad bumpers are unchanged.
3. **Fullscreen for everyone:** a "Fullscreen" button on screen, in the bottom-right corner, on every platform including computers, in the guide's style. It is a 44x44 button on touch screens and a small pill on desktops. It shows while not fullscreen and hides once fullscreen. "Exit fullscreen" is an item in the pause menu, shown only while fullscreen. Where the browser has no Fullscreen API (iPhone Safari), neither appears. On touch screens the right-hand button cluster sits clear of the corner button.
4. **Phones in portrait:** the game pauses under a "turn your phone sideways" panel and resumes in landscape. Tablets play either way.
5. **Unsupported devices:** the no-WebGPU message adds a short device-specific line (for example, update iOS/iPadOS to 26 or later; on Android use Chrome; on Firefox for Android use Chrome).
6. **Steering:** 8 directions, as the design says (no objection from the owner).
7. Before building, check whether any trick needs two face buttons at once; if one does, the button gaps must allow it.
