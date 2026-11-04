"""
Seed script to populate database with version data based on the extension CHANGELOG.
Run this after setting up your database.

Usage:
    python scripts/seed_versions.py
"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent.parent))

from app.database.session import Base, SessionLocal, engine
from app.models.version import Version, VersionChangelogItem



SEED_DATA = [
    {
        "name": "Backlog2Redmine v1.8.2",
        "version_number": "1.8.2",
        "description": "Performance improvements release",
        "is_latest": True,
        "download_url_override": None,
        "github_release_tag": "v1.8.2",
        "file_size": "1.2 MB",
        "checksum": "sha256:placeholder",
        "changelog": [
            "Tối ưu translateBatch với Promise.all batch 5",
            "Cleanup handlers tránh memory leak",
            "Giới hạn MutationObserver scope để giảm CPU",
            "Projects caching 5 phút và debounce 500ms",
            "Fix reportProjectId dropdown và status message sau khi lưu"
        ],
    },
    {
        "name": "Backlog2Redmine v1.8.1",
        "version_number": "1.8.1",
        "description": "AI model improvements",
        "is_latest": False,
        "download_url_override": None,
        "github_release_tag": "v1.8.1",
        "file_size": "1.2 MB",
        "checksum": "sha256:placeholder",
        "changelog": [
            "Triển khai danh sách Tứ trụ AI mạnh mẽ",
            "Load Balancing random Model & Key",
            "Tự động nhận diện Gemma để sửa lỗi 400",
            "Khôi phục logic tìm kiếm Redmine ổn định",
            "Sửa model ma và cải thiện UI chọn model"
        ],
    },
    {
        "name": "Backlog2Redmine v1.8.0",
        "version_number": "1.8.0",
        "description": "Options UI overhaul",
        "is_latest": False,
        "download_url_override": None,
        "github_release_tag": "v1.8.0",
        "file_size": "1.15 MB",
        "checksum": "sha256:placeholder",
        "changelog": [
            "Cải thiện giao diện Options với collapsible sections",
            "Multiple Gemini Models dạng button clickable",
            "Multiple Gemini Keys gộp chung với Models",
            "Fallback provider mặc định là none",
            "Improved AI translation performance với caching layer",
            "Enhanced Redmine formatting và Preview tab mặc định"
        ],
    },
    {
        "name": "Backlog2Redmine v1.6.0",
        "version_number": "1.6.0",
        "description": "UI polish and attachment deduplication",
        "is_latest": False,
        "download_url_override": None,
        "github_release_tag": "v1.6.0",
        "file_size": "1.06 MB",
        "checksum": "sha256:placeholder",
        "changelog": [
            "Spinner và blur khi đang migrate",
            "Nút đồng bộ Project từ Redmine",
            "Tự động đóng modal sau khi xem trên Redmine",
            "Việt hóa khu vực Logs",
            "Attachment cache để tránh upload trùng"
        ],
    },
    {
        "name": "Backlog2Redmine v1.5.0",
        "version_number": "1.5.0",
        "description": "Options quick access release",
        "is_latest": False,
        "download_url_override": None,
        "github_release_tag": "v1.5.0",
        "file_size": "1.0 MB",
        "checksum": "sha256:placeholder",
        "changelog": [
            "Thông báo lỗi cấu hình rõ ràng kèm link Options",
            "Click icon extension mở thẳng trang Options",
            "Đổi tên extension thành B2R"
        ],
    },
    {
        "name": "Backlog2Redmine v1.4.7",
        "version_number": "1.4.7",
        "description": "Redmine options consolidation",
        "is_latest": False,
        "download_url_override": None,
        "github_release_tag": "v1.4.7",
        "file_size": "0.98 MB",
        "checksum": "sha256:placeholder",
        "changelog": [
            "Tự động đồng bộ API Key giữa các provider cùng loại",
            "Hợp nhất khối cấu hình Redmine vào một giao diện",
            "Tối ưu logic hiển thị nút Migrate Issue"
        ],
    },
    {
        "name": "Backlog2Redmine v1.4.6",
        "version_number": "1.4.6",
        "description": "CI/CD Google Drive auth update",
        "is_latest": False,
        "download_url_override": None,
        "github_release_tag": "v1.4.6",
        "file_size": "0.97 MB",
        "checksum": "sha256:placeholder",
        "changelog": [
            "Chuyển sang OAuth2 Refresh Token để khắc phục quota Service Account"
        ],
    },
]


def seed_database():
    print("[INFO] Starting database seed...")
    print("[INFO] Creating database tables...")
    Base.metadata.create_all(bind=engine)

    db = SessionLocal()
    try:
        print("[INFO] Clearing existing versions...")
        db.query(Version).delete()

        print("[INFO] Inserting seed versions from changelog...")
        for data in SEED_DATA:
            raw_changelog = data.get("changelog", [])
            version_fields = {
                "name": data["name"],
                "version_number": data["version_number"],
                "description": data.get("description"),
                "is_latest": data.get("is_latest", False),
                "download_url": data.get("download_url_override"),
                "product_slug": data.get("product_slug", "backlog2redmine"),
            }
            version = Version(**version_fields)
            for idx, item in enumerate(raw_changelog):
                version.changelog_items.append(
                    VersionChangelogItem(
                        text=item,
                        order_index=idx,
                        level=0,
                        type="General",
                    )
                )
            db.add(version)
            print(f"   [OK] Added {data['name']}")

        db.commit()
        print("[OK] Database seeded successfully!")
        count = db.query(Version).count()
        print(f"[INFO] Total versions in database: {count}")
    except Exception as e:
        db.rollback()
        print(f"[ERROR] Error seeding database: {e}")
        raise
    finally:
        db.close()


if __name__ == "__main__":
    seed_database()
