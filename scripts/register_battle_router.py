with open('c:/laragon/www/devnexus-backend/app/main.py', 'r', encoding='utf-8') as f:
    text = f.read()

target1 = 'from app.routes import ai_hub, capital_flow, gateway, love_lab, pet_world, versions'
repl1 = 'from app.routes import ai_hub, battle_pets, capital_flow, gateway, love_lab, pet_world, versions'

target2 = 'app.include_router(pet_world.router, prefix="/api")'
repl2 = 'app.include_router(pet_world.router, prefix="/api")\n    app.include_router(battle_pets.router, prefix="/api")'

assert target1 in text, 'target1 not found'
assert target2 in text, 'target2 not found'

new_text = text.replace(target1, repl1).replace(target2, repl2)
with open('c:/laragon/www/devnexus-backend/app/main.py', 'w', encoding='utf-8') as f:
    f.write(new_text)

print('BATTLE PETS ROUTER REGISTERED IN MAIN.PY')
