# Real-Mac smoke test (owner checklist)

StudySpace is developed on Windows. CI compiles, tests and packages the universal macOS app on GitHub's macOS runners, but **nothing below has been observed on a real Mac yet**. Run this once per release candidate and record the results. Use a scratch profile so your real data isn't touched (step 0).

Build under test: version `________`  ·  Mac model / chip `________`  ·  macOS version `________`  ·  Date `________`

Record each item as **Pass**, **Fail** (add what you saw) or **N/A**.

## 0. Setup

| # | Step | Expected | Result |
|---|---|---|---|
| 0.1 | Download `StudySpace-<version>-macos-universal.dmg` from the draft release (or the CI artifact). Compare its SHA-256 with `SHA256SUMS.txt` (`shasum -a 256 <file>`). | Hashes match. | |
| 0.2 | Optional scratch profile: quit StudySpace, then in Terminal `export STUDYSPACE_DATA_DIR=~/StudySpace-test && open -a StudySpace` (env vars only apply when launched this way). | App starts with an empty workspace in `~/StudySpace-test`. Your real data in `~/Library/Application Support/com.studyspace.desktop` is untouched. | |

## 1. Install and first open (Gatekeeper)

| # | Step | Expected | Result |
|---|---|---|---|
| 1.1 | Open the `.dmg`. | A window shows the StudySpace icon left and an Applications folder right. | |
| 1.2 | Drag StudySpace to Applications, eject the dmg. | Copy completes. | |
| 1.3 | Double-click StudySpace in Applications. | macOS refuses ("cannot be opened because Apple cannot check it…") — expected for an unsigned build. | |
| 1.4 | Right-click (Control-click) StudySpace → **Open** → **Open**. On macOS 15+, use System Settings › Privacy & Security › **Open Anyway** instead. | App opens. Later launches open normally. | |
| 1.5 | Alternative to 1.4 (Terminal): `xattr -dr com.apple.quarantine /Applications/StudySpace.app`. | App opens on double-click. | |
| 1.6 | Apple Silicon and Intel: check **Get Info** → Kind. | "Application (Universal)". | |

## 2. Window chrome and onboarding

| # | Step | Expected | Result |
|---|---|---|---|
| 2.1 | Look at the window's top-left. | Traffic lights sit inside the 52 px toolbar row, **vertically centred on the sidebar's collapse button** (config `trafficLightPosition` x=18, y=19 — this value is unconfirmed; note how many pixels off it is if not centred). | |
| 2.2 | Drag the window by the toolbar title area (e.g. "Courses"). | Window moves. | |
| 2.3 | No white flash on launch in Dark Mode (System Settings › Appearance › Dark). | Window background is dark from the first frame. | |
| 2.4 | Complete onboarding: name, time zone (detected correctly), a study window, a first course. | Each step saves; "Start using StudySpace" lands on Overview. | |
| 2.5 | Quit and reopen. | Course and settings are still there. | |

## 3. Menu bar and shortcuts

| # | Step | Expected | Result |
|---|---|---|---|
| 3.1 | StudySpace menu. | About, **Settings… ⌘,**, Services, Hide, Hide Others, Show All, Quit. | |
| 3.2 | ⌘, | Settings opens. | |
| 3.3 | Go menu, then ⌘1 … ⌘8. | Overview, Courses, Planner, Assignments, Timer, Analytics, Revision, Cheat Sheets. | |
| 3.4 | View › Toggle Sidebar (⌃⌘S). | Sidebar hides/shows; traffic lights stay clear of the toolbar content. | |
| 3.5 | Edit menu in a text field: ⌘C, ⌘V, ⌘Z, ⌘A. | Work as in any Mac app. | |
| 3.6 | Shortcut labels in the app (help popover, Submit button). | Show ⌘/⇧/⌥ symbols, never "Ctrl". | |
| 3.7 | Right-click on sidebar, toolbar, cards. | No web-page context menu (no "Reload"/"Inspect"). Right-click inside a text field still shows the native menu (spelling, Look Up). | |

## 4. Timer, menu bar extra, close and quit

| # | Step | Expected | Result |
|---|---|---|---|
| 4.1 | Start the timer (toolbar pill or ⌘⇧T). | Pill shows `0:00:SS` counting; a menu-bar item shows the elapsed time as `H:MM`. | |
| 4.2 | Watch the menu-bar title for a minute. | Digits don't jitter or jump width; no colour emoji. | |
| 4.3 | Click the menu-bar item. | Menu with a disabled status line, Pause/Stop (only applicable actions), Open StudySpace, Quit. | |
| 4.4 | Pause from the menu bar. | App pill shows Paused. | |
| 4.5 | Close the window (red button) while the timer runs. | Window hides; StudySpace stays in the Dock and menu bar; timer keeps counting. | |
| 4.6 | Click the Dock icon. | Window reappears. | |
| 4.7 | ⌘Q while a timer runs. | A dialog asks: Cancel / Pause & Quit / Quit. Cancel keeps running. | |
| 4.8 | Quit with the timer running, wait 3 minutes, reopen. | A "StudySpace wasn't running between … and …" banner asks whether to include the time; default excludes it. | |
| 4.9 | Sleep/wake: run the timer, close the lid ≥ 5 minutes, wake. | An uncertain-gap banner covers the sleep period; the time is **not** added automatically. | |
| 4.10 | Stop and save the session. | Appears in Timer › History with the right duration. | |

## 5. ChatGPT and Keychain

| # | Step | Expected | Result |
|---|---|---|---|
| 5.1 | Settings › Connections › **Continue with ChatGPT**. | Card shows "Finish signing in in your browser… Cancel"; the default browser opens auth.openai.com. | |
| 5.2 | Sign in and approve. | Browser shows "You're signed in"; StudySpace comes to the front and shows Connected with a model picker. | |
| 5.3 | Keychain prompt (if any). | macOS may ask to allow StudySpace to use the keychain item "com.studyspace.desktop" — **Always Allow**. Keychain Access shows an item named `com.studyspace.desktop` / `chatgpt-plan`. | |
| 5.4 | Quit and reopen. | Still Connected without signing in again. | |
| 5.5 | Ask the course tutor a question about an imported document. | Streams an answer with clickable citations; "Using ChatGPT plan · Manage usage" visible. | |
| 5.6 | Disconnect. | Status returns to Not connected / Demo; the Keychain item is gone. | |

## 6. Documents, viewer, math

| # | Step | Expected | Result |
|---|---|---|---|
| 6.1 | Course › Chapters & Materials › Import a text-based PDF. | Status goes Extracting → Ready; page count correct. | |
| 6.2 | Drag a PDF from Finder onto the window. | Drop overlay appears; file imports. | |
| 6.3 | Import a scanned (image-only) PDF. | "Scan — needs text" with the paste-text workaround; nothing is invented. | |
| 6.4 | Open a source chip / the viewer. | Pages render sharply (Retina); zoom works; moving the window between a Retina and non-Retina display re-renders crisply. | |
| 6.5 | Cheat sheet entry with inline math `$e^{i\pi}+1=0$`. | KaTeX renders properly (fonts load, no overlapping glyphs). | |
| 6.6 | Type `--` and quotes inside a formula / calculation answer. | No automatic smart quotes or em-dashes are inserted. | |

## 7. Backup and restore (native dialogs)

| # | Step | Expected | Result |
|---|---|---|---|
| 7.1 | Settings › Data & backup › **Back up now**. | Native save panel; after saving, the file name shows with **Show in Finder**, which reveals it. | |
| 7.2 | Restore from that backup. | Native open panel → summary (courses, sessions, files, date) → confirm → app reloads with the data. | |
| 7.3 | After restore, Connections. | ChatGPT/Google show Not connected (backups never contain sign-ins). | |

## 8. Google Calendar (only if you created a Desktop OAuth client — see CALENDAR_SYNC.md)

| # | Step | Expected | Result |
|---|---|---|---|
| 8.1 | Paste the client ID, Connect. | Browser consent → StudySpace shows the account and calendars. | |
| 8.2 | Create a meeting in Google Calendar over a planned study block; Refresh now. | Busy block appears; the planner offers a replan preview that moves the study block. | |

## 9. Appearance and accessibility

| # | Step | Expected | Result |
|---|---|---|---|
| 9.1 | Switch Light / Dark / System in Settings and in macOS. | Whole window follows, including native menus and the title-bar area. | |
| 9.2 | System Settings › Accessibility › Display › Reduce motion. | No sliding/scaling transitions; spinners static. | |
| 9.3 | VoiceOver (⌘F5): navigate sidebar, a course card, the practice screen. | Items are announced with names (e.g. "Coverage 38 percent, 19 of 50"); status chips read their label. | |
| 9.4 | Keyboard only (Tab / Shift-Tab / Esc). | Every control reachable, focus ring visible, Esc closes popovers and returns focus. | |

## Summary

Passed `____` / Failed `____` / N/A `____`. Paste failures (with screenshots if possible) into a GitHub issue titled "Mac smoke test <version>".
