# Migration Guide: Simplify Versions Table

## Summary

This migration simplifies the `versions` table by:
1. **Renaming** `download_url_override` → `download_url` (clearer naming)
2. **Removing** `github_release_tag` column (unused)
3. **Removing** `google_drive_file_id` references (no longer using Google Drive)

## Changes Made

### Database Schema

**Before:**
```python
class Version(Base):
    id = Column(Integer, primary_key=True)
    name = Column(String(100), nullable=False)
    version_number = Column(String(50), nullable=False, unique=True)
    is_latest = Column(Boolean, default=False)
    release_date = Column(DateTime, nullable=True)
    changelog = Column(JSON, nullable=True)
    download_url_override = Column(String(500), nullable=True)  # ← Renamed
    github_release_tag = Column(String(100), nullable=True)      # ← Removed
    file_size = Column(String(20), nullable=True)
    checksum = Column(String(100), nullable=True)
```

**After:**
```python
class Version(Base):
    id = Column(Integer, primary_key=True)
    name = Column(String(100), nullable=False)
    version_number = Column(String(50), nullable=False, unique=True)
    is_latest = Column(Boolean, default=False)
    release_date = Column(DateTime, nullable=True)
    changelog = Column(JSON, nullable=True)
    download_url = Column(String(500), nullable=True)  # ← Clearer name
    file_size = Column(String(20), nullable=True)
    checksum = Column(String(100), nullable=True)
```

### Backend Schema (`app/schemas/version.py`)

**Removed fields:**
- `download_url_override` → replaced with `download_url`
- `github_release_tag` → no longer needed

**Updated classes:**
- `VersionBase`: Now has `download_url` instead of `download_url_override`
- `VersionCreate`: Inherits `download_url` from `VersionBase`
- `VersionUpdate`: Uses `download_url`
- `VersionResponse`: Removed `download_url` field (uses `from_attributes`)

### Service Layer (`app/services/version_service.py`)

Updated methods to use `version.download_url` instead of `version.download_url_override`:
- `get_latest_version()`
- `get_download_info()`

### Extension Script (`scripts/register-version.js`)

Updated payload to send `download_url` instead of `download_url_override`:
```javascript
const payload = {
  name: `Backlog2Redmine v${version}`,
  version_number: version,
  description: 'Automated release from CI/CD pipeline',
  is_latest: true,
  download_url: downloadUrl,  // ← Changed from download_url_override
  file_size: fileSizeMB ? `${fileSizeMB} MB` : undefined,
  checksum: fileHash ? `sha256:${fileHash}` : undefined,
  changelog: changelog,
  release_date: new Date().toISOString()
};
```

## Migration Steps

### Option 1: Auto-migrate with SQLAlchemy (Recommended for SQLite)

The database tables have been automatically updated by running:
```bash
python -c "from app.database.base import Base; from app.database.session import engine; Base.metadata.create_all(bind=engine)"
```

This creates the new schema. For SQLite, existing data is preserved.

### Option 2: Manual Migration (For PostgreSQL)

If using PostgreSQL in production, run the migration script:
```bash
alembic upgrade head
```

Or manually execute:
```sql
-- Rename column
ALTER TABLE versions RENAME COLUMN download_url_override TO download_url;

-- Drop unused column
ALTER TABLE versions DROP COLUMN github_release_tag;

-- Create index
CREATE INDEX ix_versions_download_url ON versions (download_url);
```

## Testing

### Test Backend Schema
```bash
cd backend
.\venv\Scripts\python.exe -c "from app.schemas.version import VersionCreate; print('Schema OK')"
```

### Test API Endpoint
```bash
# Start backend
.\venv\Scripts\uvicorn.exe main:app --reload

# Test in another terminal
curl -X POST http://localhost:8000/api/versions \
  -H "Content-Type: application/json" \
  -d '{
    "name": "Backlog2Redmine v1.8.3",
    "version_number": "1.8.3",
    "description": "Test release",
    "is_latest": true,
    "download_url": "https://github.com/user/repo/releases/download/v1.8.3/extension.zip",
    "file_size": "0.08 MB",
    "checksum": "sha256:abc123",
    "changelog": ["Bug fixes"],
    "release_date": "2026-04-28T00:00:00Z"
  }'
```

### Test Extension Script
```bash
cd C:\Projects\Extensions\Backlog2Redmine
$env:BACKEND_URL="http://localhost:8000/api"
$env:VERSION="1.8.3"
$env:DOWNLOAD_URL="https://github.com/user/repo/releases/download/v1.8.3/extension.zip"
node scripts/register-version.js
```

## Rollback Plan

If issues occur, rollback by:
1. Reverting code changes (git checkout)
2. Running downgrade migration:
```bash
alembic downgrade -1
```

Or manually:
```sql
-- Add back old column
ALTER TABLE versions ADD COLUMN github_release_tag VARCHAR(100);
ALTER TABLE versions ADD COLUMN download_url_override VARCHAR(500);

-- Copy data
UPDATE versions SET download_url_override = download_url;

-- Drop new column
ALTER TABLE versions DROP COLUMN download_url;
```

## Benefits

✅ **Simpler schema** - Fewer columns, easier to understand
✅ **Clearer naming** - `download_url` is more intuitive than `download_url_override`
✅ **No unused fields** - Removed `github_release_tag` that was never used
✅ **Consistent naming** - Matches what the extension sends
✅ **Better maintainability** - Less confusion for future development

## Notes

- The migration is **backward compatible** - existing records will have `NULL` for `download_url`
- The service layer handles `NULL` values gracefully
- Frontend and extension code already expect `download_url` in responses
