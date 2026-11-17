# DevNexus Backend — Production Directory Structure (Pure Rust Target Architecture)

Tài liệu này quy định cấu trúc thư mục chuẩn Production cho `devnexus-backend` theo định hướng **100% Pure Rust (`axum` + `tokio` + `sqlx` + `rapier3d`) — loại bỏ hoàn toàn Python và không sử dụng kiến trúc lai (`PyO3`/Hybrid)**.

---

## 1. Sơ Đồ Cấu Trúc Chuẩn Production (Root Cargo Workspace)

Toàn bộ repository được tổ chức thành một **Cargo Workspace duy nhất đặt tại root**, chia làm 3 phân khu rõ ràng:
1. **`bin/devnexus-server/`**: Binary entrypoint duy nhất gom toàn bộ HTTP/WebSocket routers chạy trên 1 process (~30–50 MB RAM, tối ưu cho Render Free).
2. **`crates/`**: Các Core Platform & Business Services (`core-common`, `core-db`, `core-auth`, `svc-ai-hub`, `svc-agentflow`, `svc-love-lab`, `svc-versions`).
3. **`games/`**: Các Native Rust Game Engines & Realtime WebSocket Servers (`bonkimals`, `anima-arena`, `slither-arena`, `pet-world`).

```text
devnexus-backend/
├── Cargo.toml                       # [workspace] quản lý toàn bộ bin/*, crates/*, games/*
├── Cargo.lock
├── Dockerfile                       # Multi-stage Rust build -> debian:bookworm-slim (~30 MB image)
├── render.yaml                      # Deploy 1 binary duy nhất `/app/devnexus-server`
│
├── .github/
│   └── workflows/
│       └── ci.yml                   # CI/CD tập trung (cargo fmt, clippy, test, wasm-pack, docker)
│
├── .agents/
│   └── skills/                      # Hệ thống Agent Skills (superpowers, verification-loop, ...)
│
├── migrations/                      # SQLx database migrations (`sqlx migrate run`, thay thế `alembic/`)
│
├── bin/
│   └── devnexus-server/             # ENTRYPOINT DUY NHẤT (Axum + Tokio)
│       ├── Cargo.toml
│       └── src/
│           ├── main.rs              # Khởi tạo Tokio, SQLx Pool, CORS, ghép Router từ crates/ & games/
│           └── state.rs             # Shared AppState
│
├── crates/                          # TẦNG CORE PLATFORM & BUSINESS SERVICES (100% Pure Rust)
│   ├── core-common/                 # Env settings, Error envelope chuẩn, DateTime, Tracing/Telemetry
│   ├── core-db/                     # SQLx PostgreSQL/SQLite pool, models & transaction helpers
│   ├── core-auth/                   # Unified Auth (/api/auth/*, /api/anima/*), JWT, Session Cookie, Ticket HMAC/Nonce
│   ├── svc-ai-hub/                  # AI Hub & Universal OpenAI Gateway (/api/ai-hub/*, /v1/*, SSE, Circuit Breaker)
│   ├── svc-agentflow/               # AgentFlow Orchestrator (/api/admin/agentflow/*, DAG Runner, MCP, Skills)
│   ├── svc-love-lab/                # Love Lab Studio (/api/love-lab/*)
│   └── svc-versions/                # Quản lý phiên bản & phát hành (/api/versions/*)
│
├── games/                           # TẦNG NATIVE RUST GAME ENGINES & REALTIME SERVERS
│   ├── bonkimals/                   # Game 1: Bonkimals (Bonkimals nâng cấp)
│   │   ├── bm-protocol/             # Shared structs/enums + `ts-rs` tự sinh TypeScript types cho FE
│   │   ├── bm-sim/                  # Lõi vật lý Rapier3D (`enhanced-determinism`)
│   │   │                            #   ├─ `native` (rlib): gọi trực tiếp từ `bm-realtime` (0 FFI overhead)
│   │   │                            #   └─ `wasm` (cdylib): build `bm-sim-wasm` cho `devnexus-frontend`
│   │   ├── bm-realtime/             # Axum Router + WS RoomManager + 60Hz/20Hz MatchLoop (`/api/bonkimals/*`, `/api/bonkimals/*`)
│   │   └── maps/                    # JSON map configs dùng chung cho Rust & Three.js
│   │
│   ├── anima-arena/                 # Game 2: Anima Arena / Battle Pets (`/api/battle-pets/*`, `/api/anima-arena/*`)
│   │   ├── aa-protocol/
│   │   ├── aa-sim/
│   │   └── aa-realtime/
│   │
│   ├── slither-arena/               # Game 3: Slither Arena (`/api/slither/*`)
│   │   ├── sa-sim/
│   │   └── sa-realtime/
│   │
│   └── pet-world/                   # Game 4: Pet World (`/api/pet-world/*`)
│
├── docs/                            # Tài liệu kiến trúc, audit & kế hoạch chuyển đổi (Migration Plans)
│   └── BONKIMALS_RUST_MIGRATION_PLAN.md
│
└── app/ (Legacy Python - Đang thay thế dần)
    └── ...                          # Giữ tạm để đối chiếu API parity trong quá trình port -> XÓA HẲN ở Phase 10
```

---

## 2. Nguyên Tắc Phân Tầng Chuẩn Production (Pure Rust)

1. **Không đặt thư mục từng game rời rạc ở ngoài root & không tạo workspace con cô lập:**
   - Root của `devnexus-backend` chứa `Cargo.toml` quản lý toàn bộ workspace.
   - Mọi game đặt trong `games/<game-name>/` (`games/bonkimals/`, `games/anima-arena/`, `games/slither-arena/`, `games/pet-world/`).
   - Mọi dịch vụ nền tảng đặt trong `crates/` (`core-*` cho hạ tầng dùng chung, `svc-*` cho từng miền nghiệp vụ).
2. **Không dùng cầu nối lai Python-Rust (`PyO3` / `maturin`):**
   - Các crate mô phỏng vật lý như `games/bonkimals/bm-sim` được liên kết tĩnh (`rlib`) trực tiếp vào `games/bonkimals/bm-realtime` và `bin/devnexus-server`.
   - Phía trình duyệt (`devnexus-frontend`) dùng `bm-sim-wasm` được biên dịch từ chính `games/bonkimals/bm-sim` (feature `wasm`).
3. **Một cổng CI/CD và 1 Binary Production duy nhất:**
   - GitHub Actions chỉ đọc duy nhất `.github/workflows/` ở root repo.
   - Khi hoàn tất chuyển đổi (Phase 10), toàn bộ thư mục Python (`app/`, `alembic/`, `requirements*.txt`) được gỡ bỏ hoàn toàn.

---

## 3. Lệnh Vận Hành & Kiểm Thử Chuẩn

### 3.1 Build & Test Pure Rust Workspace
```bash
# Kiểm tra format, lint và chạy toàn bộ unit/integration tests Rust
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Chạy server Rust ở môi trường Development
cargo run --bin devnexus-server

# Build binary Production tối ưu dung lượng
cargo build --release --bin devnexus-server
```

### 3.2 Build WASM & Xuất TypeScript Contract Sang `devnexus-frontend`
```bash
# Sinh tự động file protocol.generated.ts qua ts-rs
cargo test -p bm-protocol

# Build gói WASM cho devnexus-frontend
wasm-pack build games/bonkimals/bm-sim --target web --out-dir ../../../devnexus-frontend/src/features/bonkimals/wasm -- --no-default-features --features wasm
```

### 3.3 Legacy Python Verification (Chỉ dùng cho các route trong `app/` chưa cắt sang Rust)
```bash
python -m pytest -q -p no:cacheprovider tests
```
