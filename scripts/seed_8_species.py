import sys
from app.database.session import SessionLocal
from app.models.love_pet import PetSpeciesCatalog

def update_catalog():
    db = SessionLocal()
    full_catalog = [
        PetSpeciesCatalog(
            id="cat_tuxedo",
            display_name="Tuxedo Cat (Mèo Tuxedo)",
            description="Mèo tuxedo thanh lịch, tò mò, thích cá hồi và ngủ trong hộp các-tông.",
            base_stats={"hunger": 80, "energy": 85, "cleanliness": 90, "happiness": 85, "category": "mammal"},
            growth_requirements={"teen_xp": 100, "adult_xp": 300, "ascended_xp": 800},
            asset_bundle_id="cat_tuxedo_v1",
            is_active=True,
        ),
        PetSpeciesCatalog(
            id="dog_shiba",
            display_name="Shiba Inu (Chó Shiba)",
            description="Chú chó Shiba thông minh, tràn đầy năng lượng, luôn trung thành bên bạn.",
            base_stats={"hunger": 85, "energy": 95, "cleanliness": 80, "happiness": 90, "category": "mammal"},
            growth_requirements={"teen_xp": 100, "adult_xp": 300, "ascended_xp": 800},
            asset_bundle_id="dog_shiba_v1",
            is_active=True,
        ),
        PetSpeciesCatalog(
            id="rabbit_cloud",
            display_name="Cloud Rabbit (Thỏ Bông)",
            description="Bé thỏ lông xù dịu dàng như kẹo bông, thích cà rốt baby và đung đưa tai dài.",
            base_stats={"hunger": 75, "energy": 80, "cleanliness": 95, "happiness": 80, "category": "mammal"},
            growth_requirements={"teen_xp": 100, "adult_xp": 300, "ascended_xp": 800},
            asset_bundle_id="rabbit_cloud_v1",
            is_active=True,
        ),
        PetSpeciesCatalog(
            id="capybara_cozy",
            display_name="Cozy Capybara (Chuột Lang Nước)",
            description="Bậc thầy điềm tĩnh tối thượng, thích ngâm suối nước nóng với quả quýt trên đầu.",
            base_stats={"hunger": 90, "energy": 70, "cleanliness": 90, "happiness": 95, "category": "mammal"},
            growth_requirements={"teen_xp": 100, "adult_xp": 300, "ascended_xp": 800},
            asset_bundle_id="capybara_cozy_v1",
            is_active=True,
        ),
        PetSpeciesCatalog(
            id="owl_night",
            display_name="Night Owl (Cú Đêm Triết Lý)",
            description="Chú chim thông thái của bóng đêm, thích ăn hạt thông và chớp mắt lim dim ngắm sao.",
            base_stats={"hunger": 80, "energy": 90, "cleanliness": 85, "happiness": 85, "category": "bird"},
            growth_requirements={"teen_xp": 100, "adult_xp": 300, "ascended_xp": 800},
            asset_bundle_id="owl_night_v1",
            is_active=True,
        ),
        PetSpeciesCatalog(
            id="axolotl_pink",
            display_name="Pink Axolotl (Kỳ Giông Axolotl)",
            description="Bé rồng nước hồng đáng yêu, mang xòe như cánh hoa sen, thích bơi lội và té nước.",
            base_stats={"hunger": 85, "energy": 75, "cleanliness": 95, "happiness": 90, "category": "aquatic"},
            growth_requirements={"teen_xp": 100, "adult_xp": 300, "ascended_xp": 800},
            asset_bundle_id="axolotl_pink_v1",
            is_active=True,
        ),
        PetSpeciesCatalog(
            id="frog_tree",
            display_name="Tree Frog (Ếch Cây Rừng)",
            description="Chú ếch xanh ngọc thích ngồi dưới tán lá sen che mưa và phát ra tiếng ộp ộp vui tai.",
            base_stats={"hunger": 80, "energy": 85, "cleanliness": 90, "happiness": 85, "category": "amphibian"},
            growth_requirements={"teen_xp": 100, "adult_xp": 300, "ascended_xp": 800},
            asset_bundle_id="frog_tree_v1",
            is_active=True,
        ),
        PetSpeciesCatalog(
            id="dragon_ember",
            display_name="Ember Dragon (Rồng Con Lửa Ấm)",
            description="Thần thú tí hon phát ra ngọn lửa ấm áp, thích cuộn tròn ngủ trên phiến đá pha lê.",
            base_stats={"hunger": 90, "energy": 95, "cleanliness": 85, "happiness": 95, "category": "fantasy"},
            growth_requirements={"teen_xp": 150, "adult_xp": 450, "ascended_xp": 1000},
            asset_bundle_id="dragon_ember_v1",
            is_active=True,
        ),
    ]
    for sp in full_catalog:
        existing = db.query(PetSpeciesCatalog).filter(PetSpeciesCatalog.id == sp.id).first()
        if not existing:
            db.add(sp)
        else:
            existing.display_name = sp.display_name
            existing.description = sp.description
            existing.base_stats = sp.base_stats
    db.commit()
    print("Catalog updated with 8 species.")

if __name__ == "__main__":
    update_catalog()
