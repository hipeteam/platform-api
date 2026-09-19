import pytest
from pathlib import Path
from uuid import uuid4

from app.integrations.capital_flow.http import HttpClient
from app.integrations.capital_flow.storage import RawArtifactStorage


def test_raw_artifact_storage_rejects_path_traversal_suffix():
    with pytest.raises(ValueError, match="simple extension"):
        RawArtifactStorage(Path.cwd() / f".security-test-{uuid4().hex}").put(b"data", suffix="../escape")


def test_http_client_requires_https_allowlisted_host():
    with pytest.raises(ValueError, match="allowlisted"):
        HttpClient({"example.gov"}).get("http://example.gov/data")
