from google.oauth2 import service_account
from googleapiclient.discovery import build
from googleapiclient.errors import HttpError
from typing import Optional, Dict, Any
from app.config.settings import settings


class GoogleDriveService:
    def __init__(self):
        self.service: Optional[Any] = None
        self._initialize()

    def _initialize(self):
        if not settings.google_drive_credentials:
            return

        try:
            credentials = service_account.Credentials.from_service_account_info(
                settings.google_drive_credentials,
                scopes=["https://www.googleapis.com/auth/drive.readonly"],
            )
            self.service = build("drive", "v3", credentials=credentials)
        except Exception as e:
            print(f"Failed to initialize Google Drive service: {e}")
            self.service = None

    def get_file_info(self, file_id: str) -> Optional[Dict[str, Any]]:
        if not self.service:
            return None

        try:
            file = (
                self.service.files()
                .get(
                    fileId=file_id,
                    fields="id, name, size, modifiedTime, webViewLink, webContentLink",
                )
                .execute()
            )

            return {
                "id": file.get("id"),
                "name": file.get("name"),
                "size": file.get("size"),
                "modified_time": file.get("modifiedTime"),
                "web_view_link": file.get("webViewLink"),
                "web_content_link": file.get("webContentLink"),
            }
        except HttpError as error:
            print(f"An error occurred: {error}")
            return None

    def get_download_url(self, file_id: str) -> Optional[str]:
        if not self.service:
            return None
        return f"https://www.googleapis.com/drive/v3/files/{file_id}?alt=media"

    def get_shareable_link(self, file_id: str) -> Optional[str]:
        return f"https://drive.google.com/uc?id={file_id}&export=download"

    def verify_file_accessibility(self, file_id: str) -> bool:
        file_info = self.get_file_info(file_id)
        return file_info is not None


drive_service = GoogleDriveService()
