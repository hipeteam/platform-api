import sqlite3
import os

db_path = 'dev-tool-platform.db'
if not os.path.exists(db_path):
    print("Database file does not exist")
    exit(0)

con = sqlite3.connect(db_path)
cur = con.cursor()
tables = [r[0] for r in cur.execute("SELECT name FROM sqlite_master WHERE type='table'").fetchall()]
print("Tables in DB:", len(tables))
for t in ['player_creatures', 'social_player_profiles', 'battle_records', 'user_pets', 'user_pet_inventories', 'user_pet_action_logs']:
    if t in tables:
        count = cur.execute(f"SELECT count(*) FROM {t}").fetchone()[0]
        print(f"  {t}: {count} rows")
        if count > 0 and t == 'player_creatures':
            sample = cur.execute(f"SELECT guest_id, species_id, nickname, level, xp FROM {t} LIMIT 5").fetchall()
            print("  sample player_creatures:", sample)
        if count > 0 and t == 'social_player_profiles':
            sample = cur.execute(f"SELECT guest_id, coins, arena_score FROM {t} LIMIT 5").fetchall()
            print("  sample profiles:", sample)
con.close()
