import hashlib
import os
import tempfile
from pathlib import Path
from app.config.settings import settings

class RawArtifactStorage:
    def __init__(self, root: str | None = None): self.root = Path(root or settings.capital_flow_raw_storage_root)
    def put(self, content: bytes, suffix: str = ".bin") -> dict[str, object]:
        if not suffix.startswith(".") or Path(suffix).name != suffix or suffix in {".", ".."}:
            raise ValueError("artifact suffix must be a simple extension")
        digest = hashlib.sha256(content).hexdigest(); self.root.mkdir(parents=True, exist_ok=True)
        target = self.root / f"{digest}{suffix}"
        if not target.exists():
            fd, tmp = tempfile.mkstemp(dir=self.root, prefix=".artifact-")
            try:
                with os.fdopen(fd, "wb") as stream: stream.write(content)
                os.replace(tmp, target)
            finally:
                if os.path.exists(tmp): os.unlink(tmp)
        return {"sha256": digest, "storage_uri": target.name, "byte_size": len(content)}
