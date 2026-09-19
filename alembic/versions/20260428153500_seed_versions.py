"""seed versions table with initial data from changelog

Revision ID: 20260428153500_seed_versions
Revises: 20260428153000_create_versions_table
Create Date: 2026-04-28 15:35:00.000000

"""
from alembic import op
import sqlalchemy as sa
from datetime import datetime
import json

# revision identifiers, used by Alembic.
revision = '20260428153500_seed_versions'
down_revision = '20260428153000_create_versions_table'
branch_labels = None
depends_on = None


def upgrade() -> None:
    # Seed initial versions data
    conn = op.get_bind()
    
    # Define versions data from CHANGELOG.md (ordered from oldest to newest)
    versions_data = [
        {
            'name': 'Backlog2Redmine v1.8.0',
            'version_number': '1.8.0',
            'description': 'Cải thiện giao diện Options với collapsible sections độc lập',
            'is_latest': False,
            'release_date': datetime(2026, 4, 23, 0, 0, 0),
            'changelog': [
                '- ✨ Tính năng mới',
                '- Cải thiện giao diện Options với collapsible sections độc lập (Redmine, Backlog, Primary AI, Fallback AI)',
                '- Multiple Gemini Models hiển thị dạng button clickable, chọn/bỏ bằng click',
                '- Multiple Gemini Keys gộp chung với Multiple Models trong section Primary AI',
                '- Default chọn 5 models đầu tiên khi chưa có cấu hình',
                '- 🔄 Thay đổi',
                '- Xóa dropdown Model cũ (trùng lặp với Multiple Models)',
                '- Fallback provider mặc định là none (không dùng dự phòng)',
                '- Loại bỏ Gemma 12B khỏi danh sách model'
            ],
            'download_url': 'https://github.com/conghiep1997/Backlog2Redmine/releases/download/v1.8.0/Backlog2Redmine-v1.8.0.zip'
        },
        {
            'name': 'Backlog2Redmine v1.8.1',
            'version_number': '1.8.1',
            'description': 'Triển khai danh sách Tứ trụ AI mạnh mẽ (Gemma 3/4, Gemini 3.1)',
            'is_latest': False,
            'release_date': datetime(2026, 4, 23, 0, 0, 0),
            'changelog': [
                '- ✨ Tính năng mới',
                '- Triển khai danh sách Tứ trụ AI mạnh mẽ (Gemma 3/4, Gemini 3.1) với RPD cao',
                '- Cơ chế Load Balancing: Xáo trộn ngẫu nhiên Model & Key để tối ưu hóa hạn mức',
                '- Tự động nhận diện Gemma để sửa lỗi Error 400 (Developer instruction support)',
                '- 🔧 Sửa lỗi',
                '- Khôi phục logic tìm kiếm Redmine ổn định',
                '- Sửa lỗi hiển thị Model ma và cải thiện UI nút chọn model'
            ],
            'download_url': 'https://github.com/conghiep1997/Backlog2Redmine/releases/download/v1.8.1/Backlog2Redmine-v1.8.1.zip'
        },
        {
            'name': 'Backlog2Redmine v1.8.2',
            'version_number': '1.8.2',
            'description': 'Tối ưu translateBatch với Promise.all() batch 5 thay vì gọi tuần tự',
            'is_latest': False,
            'release_date': datetime(2026, 4, 23, 0, 0, 0),
            'changelog': [
                '- 🚀 Cải thiện hiệu năng',
                '- Tối ưu translateBatch với Promise.all() batch 5 thay vì gọi tuần tự, giảm thời gian dịch batch comments',
                '- Thêm cleanup handlers (beforeunload) để giải phóng interval và observer khi rời trang',
                '- Giới hạn MutationObserver scope vào container cụ thể để giảm CPU usage',
                '- Thêm projects caching (5 phút) và debounce (500ms) cho fetchProjects',
                '- 🔧 Sửa lỗi',
                '- Sửa reportProjectId dropdown không được populate data',
                '- Sửa lỗi status message bị mất sau khi lưu cấu hình'
            ],
            'download_url': 'https://github.com/conghiep1997/Backlog2Redmine/releases/download/v1.8.2/Backlog2Redmine-v1.8.2.zip'
        },
        {
            'name': 'Backlog2Redmine v1.8.3',
            'version_number': '1.8.3',
            'description': 'Flow Redmine → Backlog: Hoàn thiện tính năng đồng bộ ngược từ Redmine sang Backlog',
            'is_latest': True,
            'release_date': datetime(2026, 4, 26, 0, 0, 0),
            'changelog': [
                '- ✨ Tính năng mới',
                '- Flow Redmine → Backlog: Hoàn thiện tính năng đồng bộ ngược từ Redmine sang Backlog',
                '- Attachment handling: Tự động extract và upload file đính kèm từ Redmine sang Backlog',
                '- Batch sync: Nút 🔄 Đồng bộ tất cả comments để sync hàng loạt với progress tracking',
                '- Smart @mentions: Hiển thị dropdown gợi ý users khi gõ @ trong preview',
                '- Hỗ trợ cả userId (login ID) và fallback sang name khi không có userId',
                '- Tự động detect mentions từ preview text để gửi notification',
                '- 🔧 Sửa lỗi',
                '- Sửa lỗi userId: null khiến không tag được một số users trong Backlog',
                '- Sửa lỗi modal không hiển thị user suggestions khi gõ @',
                '- Sửa lỗi auto-load users với project key sai',
                '- 🔄 Thay đổi',
                '- Không auto-load users khi mở modal'
            ],
            'download_url': 'https://github.com/conghiep1997/Backlog2Redmine/releases/download/v1.8.3/Backlog2Redmine-v1.8.3.zip'
        }
    ]
    
    # Insert each version
    for version in versions_data:
        conn.execute(
            sa.text("""
                INSERT INTO versions (
                    name, version_number, description, is_latest, 
                    release_date, changelog, download_url, created_at
                ) VALUES (
                    :name, :version_number, :description, :is_latest,
                    :release_date, :changelog, :download_url, CURRENT_TIMESTAMP
                )
            """),
            {
                'name': version['name'],
                'version_number': version['version_number'],
                'description': version['description'],
                'is_latest': version['is_latest'],
                'release_date': version['release_date'],
                'changelog': json.dumps(version['changelog']),
                'download_url': version['download_url']
            }
        )
    
    print(f"Seeded {len(versions_data)} versions")


def downgrade() -> None:
    # Delete all seeded data
    conn = op.get_bind()
    conn.execute(sa.text("DELETE FROM versions"))
    print("Deleted all seeded versions")
