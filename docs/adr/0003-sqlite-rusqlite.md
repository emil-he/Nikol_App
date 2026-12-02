# ADR-0003: SQLite via rusqlite (bundled), single connection

**Status:** Accepted (2026-12-01)

## Context
Spec §2.1 requires SQLite with migrations and FTS5, choosing rusqlite or SQLx. The app is single-user and local: small, latency-sensitive reads and short transactional writes.

## Decision
- **rusqlite** with `bundled` (consistent SQLite with FTS5 on every OS, no system dependency) plus `backup` and `functions`.
- One `Connection` behind a `Mutex` (`persistence::db::Db`): `Db::with` for reads, `Db::tx` for IMMEDIATE transactions; WAL, `foreign_keys=ON`, `busy_timeout=5000`, `synchronous=NORMAL`.
- Embedded, append-only SQL migrations tracked by `PRAGMA user_version`; pre-migration backup via the SQLite backup API; a newer schema is refused.
- FTS5 table `chunk_fts` maintained explicitly by services in the same transaction as chunk writes.

## Why not SQLx
SQLx's async pool and compile-time query checking add build complexity (offline query metadata or a database at build time) with no benefit for a single-writer embedded database — SQLite serializes writers anyway. rusqlite's synchronous API is simple to test with in-memory databases.

## Consequences
- DB calls block the calling task briefly; long operations (bulk import, backup) run in `spawn_blocking`.
- Long transactions must be avoided because they hold the single connection.
