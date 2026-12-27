-- The credit cards that Month close asks about, in the order they were added. Their names
-- were in config.yaml before, so this starts with every card that has items.
CREATE TABLE cards (
    name TEXT NOT NULL PRIMARY KEY COLLATE NOCASE CHECK (name != '')
);

INSERT OR IGNORE INTO cards (name)
SELECT payment_source FROM cash_flow
WHERE payment_source != ''
GROUP BY payment_source
ORDER BY MIN(rowid);
