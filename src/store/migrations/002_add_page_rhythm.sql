ALTER TABLE slides ADD COLUMN page_rhythm TEXT
    CHECK(page_rhythm IS NULL OR page_rhythm IN ('anchor', 'dense', 'breathing'));
