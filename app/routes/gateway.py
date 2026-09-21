from uuid import uuid4

from fastapi import APIRouter, Depends, HTTPException, Request
from sqlalchemy.orm import Session

from app.database.session import get_db
from app.models.ai_hub import ActivityEvent, Provider, RoutingPolicy
from app.schemas.gateway import ChatChoice, ChatCompletionRequest, ChatCompletionResponse, ChatMessage, ModelInfo, ModelsResponse
from app.services.ai_hub.gateway_keys import authenticate_gateway_key
from app.services.ai_hub.orchestration import AIRequest, execute_request
from app.services.ai_hub.providers import ProviderRegistry
from app.services.ai_hub.providers.service import RetryPolicy
from app.services.ai_hub.secrets import UnconfiguredSecretProvider
from app.services.ai_hub.usage import normalize_usage, record_usage, UsageSource
from app.services.ai_hub.providers import ProviderError
from app.observability import Timer, increment, record_event

router = APIRouter(prefix="/v1", tags=["ai-gateway"])


def get_provider_registry(request: Request) -> ProviderRegistry:
    return getattr(request.app.state, "ai_hub_provider_registry", ProviderRegistry())


@router.get("/models", response_model=ModelsResponse)
def models(request: Request, db: Session = Depends(get_db)) -> ModelsResponse:
    authenticate_gateway_key(request, db, "gateway:invoke")
    registry = get_provider_registry(request)
    result: list[ModelInfo] = []
    for provider in db.query(Provider).filter(Provider.enabled.is_(True)).order_by(Provider.id.asc()).all():
        if provider.key not in registry.keys():
            continue
        models = (provider.capabilities_json or {}).get("models", [])
        result.extend(ModelInfo(id=model, owned_by=provider.key) for model in models)
    return ModelsResponse(data=result)


@router.post("/chat/completions", response_model=ChatCompletionResponse)
def chat_completions(request: Request, payload: ChatCompletionRequest, db: Session = Depends(get_db)) -> ChatCompletionResponse:
    timer = Timer()
    timer.__enter__()
    key = authenticate_gateway_key(request, db, "gateway:invoke")
    if payload.stream:
        raise HTTPException(status_code=501, detail="Streaming is not configured for this gateway")
    provider = None
    for candidate in db.query(Provider).filter(Provider.enabled.is_(True)).order_by(Provider.id.asc()).all():
        if payload.model in ((candidate.capabilities_json or {}).get("models", [])):
            provider = candidate
            break
    if provider is None:
        raise HTTPException(status_code=400, detail="Model is not available")
    registry = get_provider_registry(request)
    try:
        adapter = registry.get(provider.key)
    except KeyError as exc:
        raise HTTPException(status_code=503, detail="Provider is unavailable") from exc
    policy = db.query(RoutingPolicy).filter(RoutingPolicy.workspace_id == key.workspace_id, RoutingPolicy.provider_id == provider.id).one_or_none()
    try:
        result = execute_request(
            db,
            AIRequest(
                workspace_id=key.workspace_id,
                provider_id=provider.id,
                model=payload.model,
                messages=tuple(message.model_dump() for message in payload.messages),
                request_id=request.headers.get("X-Request-ID", str(uuid4())),
                stream=payload.stream,
                max_tokens=payload.max_tokens,
                temperature=payload.temperature,
            ),
            policy=policy,
            adapter=adapter,
            secret_provider=getattr(request.app.state, "ai_hub_secret_provider", UnconfiguredSecretProvider()),
            retry_policy=RetryPolicy(max_attempts=1),
        )
    except ProviderError as exc:
        status_code = 429 if exc.classification.value == "RATE_LIMITED" else 503
        raise HTTPException(status_code=status_code, detail="Provider request failed") from exc
    except RuntimeError as exc:
        raise HTTPException(status_code=503, detail=str(exc)) from exc
    snapshot = normalize_usage(source=UsageSource.UNKNOWN, input_tokens=result.provider.input_tokens, output_tokens=result.provider.output_tokens)
    record_usage(db, workspace_id=key.workspace_id, provider_id=provider.id, account_id=result.account_id, model=payload.model, snapshot=snapshot, status="COMPLETED", request_id=result.request_id)
    db.add(ActivityEvent(workspace_id=key.workspace_id, action="GATEWAY_REQUEST", resource_type="model", resource_id=payload.model, request_id=result.request_id, metadata_json={"status": "COMPLETED"}))
    db.commit()
    increment("gateway.requests.completed")
    record_event("gateway_request", request_id=result.request_id, workspace_id=key.workspace_id, provider_id=provider.id, account_id=result.account_id, status="COMPLETED", latency_ms=timer.elapsed_ms())
    return ChatCompletionResponse(
        id=f"chatcmpl_{result.request_id}",
        model=payload.model,
        choices=[ChatChoice(index=0, message=ChatMessage(role="assistant", content=result.provider.content), finish_reason=result.provider.finish_reason)],
        usage={"prompt_tokens": result.provider.input_tokens, "completion_tokens": result.provider.output_tokens},
    )
