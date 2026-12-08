CREATE TABLE sample_spectra (
    sample_id INTEGER PRIMARY KEY REFERENCES samples(id) ON DELETE CASCADE,
    energy BLOB NOT NULL
);

CREATE TRIGGER invalidate_sample_spectrum
AFTER UPDATE OF mtime_ms, size_bytes ON samples
WHEN NEW.mtime_ms IS NOT OLD.mtime_ms OR NEW.size_bytes IS NOT OLD.size_bytes
BEGIN
    DELETE FROM sample_spectra WHERE sample_id = OLD.id;
END;
