from app.database.session import Base, engine
from app.models.version import Version


def run() -> None:
    Base.metadata.create_all(bind=engine)


if __name__ == "__main__":
    run()
