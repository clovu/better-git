-- NULL denotes pre-upgrade summaries. Rebuild those on the next walk rather
-- than treating them as single-author commits or dropping other caches.
ALTER TABLE commit_cache ADD COLUMN participants TEXT;
