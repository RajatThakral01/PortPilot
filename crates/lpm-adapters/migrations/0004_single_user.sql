-- PortPilot is a single-user tool for the local machine: drop accounts,
-- login sessions, the audit log and project ownership.
--
-- `owner_id` carries only a column-level REFERENCES clause, which SQLite
-- removes together with the column, so a plain DROP COLUMN works and the
-- projects table (and every row referencing it) is left untouched. The
-- column goes first so dropping `users` triggers no ON DELETE SET NULL work.
ALTER TABLE projects DROP COLUMN owner_id;

DROP INDEX IF EXISTS idx_sessions_user;
DROP TABLE IF EXISTS sessions;

DROP INDEX IF EXISTS idx_audit_ts;
DROP TABLE IF EXISTS audit_log;

DROP TABLE IF EXISTS users;
DELETE FROM sqlite_sequence WHERE name = 'audit_log';
