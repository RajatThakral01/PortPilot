-- Critical services that "Stop all" skips unless explicitly included.
ALTER TABLE services ADD COLUMN protected INTEGER NOT NULL DEFAULT 0 CHECK (protected IN (0, 1));
