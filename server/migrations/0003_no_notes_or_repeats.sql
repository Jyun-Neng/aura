-- Unexplained money is only shown now, and nothing checks for items that were entered twice.
ALTER TABLE historical_assets DROP COLUMN note;
ALTER TABLE historical_assets DROP COLUMN note_usd;
ALTER TABLE historical_assets DROP COLUMN note_twd;
ALTER TABLE cash_flow DROP COLUMN duplicate_ok;
ALTER TABLE trades DROP COLUMN duplicate_ok;
