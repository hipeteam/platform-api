# Architecture Diagram — FastAPI Backend

**Repository:** `C:\Projects\dev-tool-platform\platform-api`
**Audit date:** 2026-11-12
**Status:** Diagrams derived from source code structure. All Mermaid diagrams.

---

## 1. High-Level System Architecture

```mermaid
graph TB
    subgraph Client_Layer [Client Layer]
        FE[Frontend React/Vite<br/>localhost:3000, vercel.app]
        GH[GitHub Actions<br/>Scheduler Wake]
    end

    subgraph API_Gateway [FastAPI Application]
        direction TB
        subgraph Middleware [Middleware Stack]
            RL[Rate Limiting<br/>in-memory per-process]
            SH[Security Headers<br/>X-Request-ID, CSP, nosniff, DENY]
            CR[CORS<br/>strict allowlist]
        end

        subgraph Routers [API Routers]
            VER[versions<br/>/api/versions]
            CF[capital-flow<br/>/api/capital-flow/*]
            AH[ai-hub<br/>/api/ai-hub/*]
            GW[gateway<br/>/v1/chat/completions]
            LL[love-lab<br/>/api/love-lab/*]
            PW[pet-world<br/>/api/pet-world/*]
            BP[battle-pets<br/>/api/battle-pets/*]
            FS[faction-survival<br/>/api/faction-survival/*]
            SA[slither-arena<br/>/api/slither/*]
            RO[realtime-ops<br/>/api/scheduler/event-wake]
            AA[anima-accounts<br/>/api/anima/accounts/*]
        end

        subgraph Health [Health & Readiness]
            HC[GET /api/health]
            RC[GET /api/ready]
        end
    end

    subgraph Service_Layer [Service Layer]
        direction TB
        VS[version_service]
        CFS[capital_flow_* services]
        AHS[ai_hub services<br/>security, routing, orchestration, usage]
        LLS[love_lab security]
        PWS[pet_world engine, battle_engine]
        FSS[faction_survival engine, room, inventory, combat, tickets]
        SUS[system_users, system_user_passwords]
        AAS[anima_save_guard, password_reset_otp, otp_email]
        GDS[google_drive_service]
    end

    subgraph Data_Layer [Data Layer]
        direction TB
        DB[(SQLite dev<br/>PostgreSQL prod)]
        ALEMBIC[Alembic Migrations<br/>5 revisions]
    end

    subgraph External [External Integrations]
        GD[Google Drive<br/>partial]
        LLM[LLM Providers<br/>via AI Hub adapters]
        DS[Data Sources<br/>capital-flow connectors]
        EM[Email/SMTP<br/>not configured]
    end

    Client_Layer --> API_Gateway
    Middleware --> Routers
    Routers --> Service_Layer
    Service_Layer --> Data_Layer
    Service_Layer -.-> External
    Health -.-> Data_Layer
    GH -.-> RO
```

---

## 2. Request Flow Diagram

```mermaid
sequenceDiagram
    participant C as Client
    participant M as Middleware<br/>(Rate Limit, CORS,<br/>Security Headers)
    participant R as Router<br/>(app/routes/*)
    participant S as Service<br/>(app/services/*)
    participant D as Database<br/>(SQLAlchemy + Alembic)
    participant E as External<br/>(LLM, Data Sources)

    C->>M: HTTP Request<br/>+ X-Request-ID
    M->>M: Rate limit check<br/>(in-memory)
    M->>M: CORS origin validation
    M->>R: Forward request
    R->>S: Delegate business logic
    alt Database Operation
        S->>D: Query / Write
        D-->>S: Result
    end
    alt External Call
        S->>E: HTTPS allowlisted call
        E-->>S: Response
    end
    S-->>R: Business result
    R-->>M: HTTP Response
    M->>M: Add security headers<br/>(nosniff, DENY, CSP,<br/>X-Request-ID)
    M-->>C: HTTP Response
```

---

## 3. Middleware Stack Detail

```mermaid
flowchart TD
    Request[HTTP Request] --> RL[Rate Limiting Middleware<br/>app/security.py]
    RL -->|Pass| SH[Security Header Middleware<br/>app/main.py:140-154]
    SH -->|Set X-Request-ID| CR[CORSMiddleware<br/>app/main.py:156-164]
    CR -->|Validate Origin| Router[FastAPI Router Dispatch]
    Router --> RouteHandler[Route Handler<br/>app/routes/*]
    RouteHandler --> Service[Service Layer<br/>app/services/*]
    Service --> Response[HTTP Response]
    Response --> SH
    SH -->|Add security headers| Client[Client]
    style RL fill:#e1f5e1
    style SH fill:#e1f5e1
    style CR fill:#e1f5e1
```

---

## 4. Domain Service Dependency Graph

```mermaid
graph LR
    subgraph Version [Version Management]
        VS[version_service] --> VM[version model]
    end

    subgraph CapitalFlow [Capital Flow Radar]
        CFS[capital_flow_calculation] --> CFP[capital_flow_persistence]
        CFS --> CFM[capital_flow_mappings]
        CFS --> CFMth[capital_flow_methods]
        CFR[capital_flow_research] --> CFP
        CFSched[capital_flow_scheduler] --> CFR
        CFConn[connectors/*] --> CFHTTP[http client<br/>HTTPS allowlisted]
        CFConn --> CFStorage[raw artifact storage<br/>path traversal protection]
        CFP --> CFModels[DataSource, Dataset,<br/>Series, Observation]
    end

    subgraph AIHub [AI Hub Gateway]
        AHSec[security<br/>AdminSessionVerifier,<br/>UnconfiguredIdentityVerifier] --> AHModels[UserIdentity, Workspace,<br/>WorkspaceMembership, ProviderAccount,<br/>CredentialReference, RoutingPolicy]
        AHRoute[routing<br/>select_account] --> AHModels
        AHPol[policy<br/>evaluate_account] --> AHModels
        AHOrch[orchestration<br/>execute_request] --> AHRoute
        AHOrch --> AHProv[providers/*<br/>contract, service, registry]
        AHUsage[usage<br/>record_usage, list_usage] --> AHUsageModels[UsageEvent]
        AHReset[platform_quota_resets] --> AHResetModels[PlatformQuotaReset]
        AHGW[gateway keys<br/>aikh_* prefix, SHA-256] --> AHModels
    end

    subgraph GameServices [Game Services]
        FSE[faction_survival<br/>engine, room_manager,<br/>inventory, combat_rules, tickets, lobby] --> FSModels[battle_pet,<br/>faction_survival tables]
        BP[battle_pets routes] --> FSE
        PW[pet_world engine,<br/>battle_engine] --> PWModels[love_pet, slither_arena]
        SA[slither_arena routes] --> PWModels
    end

    subgraph AuthServices [Auth & Accounts]
        SU[system_users] --> SUModels[system_user]
        SUP[system_user_passwords] --> SUModels
        AA[anima_save_guard] --> AAModels[anima_account]
        PRO[password_reset_otp, otp_email] --> SUModels
    end

    subgraph Realtime [Realtime]
        RS[RealtimeScheduler] --> SUSched[system_user]
        FSRoom[FactionSurvivalRoomManager<br/>30 Hz tick loop] --> FSModels
    end

    Version -.-> DB[(Database)]
    CapitalFlow -.-> DB
    AIHub -.-> DB
    GameServices -.-> DB
    AuthServices -.-> DB
    Realtime -.-> DB
```

---

## 5. Data Model Relationships (Key Models)

```mermaid
erDiagram
    UserIdentity ||--o{ WorkspaceMembership : "has"
    Workspace ||--o{ WorkspaceMembership : "contains"
    ProviderAccount }o--|| Workspace : "belongs to"
    ProviderAccount }o--|| CredentialReference : "has"
    CredentialReference }o--|| SecretReference : "references"
    ProviderAccount ||--o{ UsageEvent : "generates"
    Workspace ||--o{ UsageEvent : "tracks"
    DataSource ||--o{ Dataset : "contains"
    Dataset ||--o{ Series : "defines"
    Series ||--o{ Observation : "produces"
    Observation }o--|| DataSource : "from"
    Observation }o--|| Dataset : "in"
    Observation }o--|| Series : "of"
    SystemUser ||--o{ SystemUserPassword : "authenticates"
    AnimaAccount ||--o{ AnimaSaveGuard : "protected by"
    PlatformQuotaReset : "manual platform reset"
```

---

## 6. Deployment Architecture

```mermaid
graph TB
    subgraph Dev_Local [Development - Local]
        UV[uvicorn main:app --reload]
        SQLITE[(SQLite<br/>./dev-tool-platform.db)]
    end

    subgraph Render_Prod [Production - Render]
        UV2[uvicorn main:app<br/>--host 0.0.0.0 --port $PORT]
        PG[(PostgreSQL<br/>DATABASE_URL)]
    end

    subgraph Docker_Compose [Docker Compose]
        DB[database service]
        BE[backend service]
        SC[scheduler service]
    end

    subgraph Gunicorn_Prod [Production - Gunicorn<br/>(per STRUCTURE.md)]
        GUN[gunicorn app.main:app<br/>-w 4 -k uvicorn.workers.UvicornWorker]
    end

    UV --> SQLITE
    UV2 --> PG
    DB --> BE
    BE --> PG
    SC --> BE
    GUN --> PG
```

---

## 7. Infrastructure Boundaries

| Boundary | Technology | Notes |
|---|---|---|
| Client → API | HTTPS / WSS | CORS allowlist enforced |
| API → Database | SQLAlchemy 2.0+ | SQLite dev, PostgreSQL prod |
| API → External | HTTPS only, allowlisted hosts | Capital Flow connectors |
| API → LLM | Provider adapters | No credentials configured |
| Internal | In-process asyncio | Faction Survival tick (30 Hz) |
| Cache | In-memory only | Not distributed |
| Secrets | Environment variables | `.env` contains credentials — security concern |

---

## 8. Evidence State

All diagrams are derived from direct source code reads. File references follow `file_path:line_number` format. No external infrastructure was inspected. No secrets are exposed in this document.
