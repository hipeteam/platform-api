import sys
from pathlib import Path

# Add parent directory to Python path so we can import app module
sys.path.insert(0, str(Path(__file__).parent))

from main import app

if __name__ == "__main__":
    import uvicorn
    uvicorn.run(app, host="0.0.0.0", port=8000)
