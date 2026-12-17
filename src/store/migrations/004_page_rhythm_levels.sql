-- page_rhythm moves from 3 named values to text-density levels 1-5.
-- anchor -> 1 (one message), breathing -> 2 (focus), dense -> 4 (analytical).
ALTER TABLE slides ADD COLUMN page_rhythm_level INTEGER
    CHECK(page_rhythm_level IS NULL OR page_rhythm_level BETWEEN 1 AND 5);
UPDATE slides SET page_rhythm_level = CASE page_rhythm
    WHEN 'anchor' THEN 1
    WHEN 'breathing' THEN 2
    WHEN 'dense' THEN 4
    ELSE NULL
END;
ALTER TABLE slides DROP COLUMN page_rhythm;
ALTER TABLE slides RENAME COLUMN page_rhythm_level TO page_rhythm;

ALTER TABLE layouts ADD COLUMN page_rhythm_level INTEGER
    CHECK(page_rhythm_level IS NULL OR page_rhythm_level BETWEEN 1 AND 5);
UPDATE layouts SET page_rhythm_level = CASE page_rhythm
    WHEN 'anchor' THEN 1
    WHEN 'breathing' THEN 2
    WHEN 'dense' THEN 4
    ELSE NULL
END;
ALTER TABLE layouts DROP COLUMN page_rhythm;
ALTER TABLE layouts RENAME COLUMN page_rhythm_level TO page_rhythm;
