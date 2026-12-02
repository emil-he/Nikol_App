# ADR-0010: Google OAuth client supplied by the owner, stored in the keychain

- **Status:** Accepted (2026-12-01, Phase 4)
- **Context:** Google Calendar access needs an OAuth client registered in a Google Cloud project. StudySpace is open source, has no server, and must not ship credentials or incur costs. Google's installed-app guidance treats Desktop clients as public (a "secret" in a distributed binary is not confidential). Spec §11 forbids embedding confidential server credentials; the owner chose "build it, I'll add creds later".
- **Decision:**
  - The owner creates their own **Desktop app** OAuth client (free) and pastes the client ID (optional secret) into Settings › Connections.
  - It is validated (must end with `.apps.googleusercontent.com`) and stored in the OS keychain (`com.studyspace.desktop` / `google-oauth-client`), never in the repo, database, logs or backups.
  - Debug builds may read `STUDYSPACE_GOOGLE_CLIENT_ID`/`_SECRET` for development; release builds ignore them.
  - Scopes are the two narrow read-only ones (`calendar.calendarlist.readonly`, `calendar.events.readonly`) plus `openid email`; broad `calendar.readonly` is not needed (both methods accept the narrow scopes per the API reference).
- **Consequences:** No shared credentials and no quota pooled across users; each user owns their consent screen. While the project is in Testing mode, refresh tokens expire after 7 days and the app asks to reconnect (detected and explained). A future signed public release could ship a project-owned client ID (public client, no secret) after Google verification — a separate owner decision.
