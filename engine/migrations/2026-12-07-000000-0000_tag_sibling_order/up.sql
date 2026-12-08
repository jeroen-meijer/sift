ALTER TABLE tags ADD COLUMN position INTEGER NOT NULL DEFAULT 2147483647;
WITH ranked AS (
  SELECT id, ROW_NUMBER() OVER (PARTITION BY parent_id ORDER BY LOWER(path), id) - 1 AS ordinal
  FROM tags
)
UPDATE tags SET position = (SELECT ordinal FROM ranked WHERE ranked.id = tags.id);
