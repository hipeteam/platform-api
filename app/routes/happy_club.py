"""Happy Club REST + WebSocket routes.

C1: room create/join/get and ticket issuance (contract preserved).
C2-B: lifecycle integration (ready/start/match-status/leave/reconnect).
C3: ticketed WebSocket realtime transport over existing room/engine services.
Active runtime state is single-instance in-memory and not durable across restarts.
"""

from __future__ import annotations

import asyncio
import json
import logging

from fastapi import APIRouter, Depends, HTTPException, Request, WebSocket, WebSocketDisconnect
from sqlalchemy.orm import Session

from app.config.cors import is_origin_allowed
from app.database.session import get_db
from app.models.anima_account import AnimaPlayer
from app.routes.anima_accounts import require_player
from app.schemas.happy_club import (
    HC_MAX_PLAYERS,
    HC_PROTOCOL_VERSION,
    CreateRoomResponse,
    JoinRoomRequest,
    MatchStatusResponse,
    ReadyRequest,
    RoomInfoResponse,
    RoomPlayer,
    StartMatchResponse,
    TicketRequest,
    TicketResponse,
)
from app.services.happy_club import rooms as rooms_service
from app.services.happy_club.realtime import MAX_MESSAGE_BYTES, PROTOCOL, CloseFrame
from app.services.happy_club.tickets import HappyClubTicketError, issue_ticket

logger = logging.getLogger(__name__)

router = APIRouter(prefix="/happy-club", tags=["Happy Club"])


def _is_guest(player: AnimaPlayer) -> bool:
    role = str(getattr(player, "role", "") or "").lower()
    username = str(getattr(player, "username", "") or "").lower()
    return role == "guest" or username.startswith("guest_")


def _ws_url(request: Request) -> str:
    # WS endpoint planned for C3; return deterministic path for ticket contract.
    scheme = request.url.scheme
    forwarded_proto = request.headers.get("x-forwarded-proto", "").split(",", 1)[0].strip().lower()
    if forwarded_proto in {"http", "https"}:
        scheme = forwarded_proto
    ws_scheme = "wss" if scheme == "https" else "ws"
    return f"{ws_scheme}://{request.url.netloc}/api/happy-club/ws"


def _room_to_info(room, player_id: str | None = None) -> RoomInfoResponse:
    players = [
        RoomPlayer(
            player_id=m.player_id,
            display_name=m.display_name,
            is_host=m.is_host,
            ready=m.ready,
            connected=m.connected,
        )
        for m in room.members.values()
        if not getattr(m, "left", False)
    ]
    return RoomInfoResponse(
        room_code=room.room_code,
        room_id=room.room_id,
        host_player_id=room.host_player_id,
        status=room.status,
        player_count=len(players),
        max_players=HC_MAX_PLAYERS,
        players=players,
        you_are_member=bool(
            player_id
            and player_id in room.members
            and not getattr(room.members[player_id], "left", False)
        ),
    )


@router.post("/rooms", response_model=CreateRoomResponse)
def create_room(
    request: Request,
    current_player: AnimaPlayer = Depends(require_player),
) -> CreateRoomResponse:
    room = rooms_service.happy_club_room_store.create_room(
        host_player_id=str(current_player.id),
        host_display_name=current_player.display_name or current_player.username,
        is_guest=_is_guest(current_player),
    )
    return CreateRoomResponse(
        room_code=room.room_code,
        room_id=room.room_id,
        host_player_id=room.host_player_id,
        status=room.status,
        player_count=len([m for m in room.members.values() if not getattr(m, "left", False)]),
        max_players=HC_MAX_PLAYERS,
    )


@router.post("/rooms/join", response_model=RoomInfoResponse)
def join_room(
    body: JoinRoomRequest,
    current_player: AnimaPlayer = Depends(require_player),
) -> RoomInfoResponse:
    try:
        room = rooms_service.happy_club_room_store.join_room(
            room_code=body.room_code,
            player_id=str(current_player.id),
            display_name=current_player.display_name or current_player.username,
            is_guest=_is_guest(current_player),
        )
    except KeyError:
        raise HTTPException(status_code=404, detail="Room not found")
    except ValueError as exc:
        code = str(exc)
        if code == "ROOM_FULL":
            raise HTTPException(status_code=409, detail="Room is full")
        if code == "ROOM_CLOSED":
            raise HTTPException(status_code=410, detail="Room is closed")
        if code == "ROOM_NOT_JOINABLE":
            raise HTTPException(status_code=409, detail="Room is not joinable")
        if code == "PLAYER_LEFT":
            raise HTTPException(status_code=409, detail="Player already left room")
        raise HTTPException(status_code=400, detail="Unable to join room")
    return _room_to_info(room, str(current_player.id))


@router.get("/rooms/{room_code}", response_model=RoomInfoResponse)
def get_room(
    room_code: str,
    current_player: AnimaPlayer = Depends(require_player),
) -> RoomInfoResponse:
    room = rooms_service.happy_club_room_store.get_by_code(room_code)
    if room is None:
        raise HTTPException(status_code=404, detail="Room not found")
    return _room_to_info(room, str(current_player.id))


@router.post("/rooms/{room_code}/ready", response_model=RoomInfoResponse)
def set_ready(
    room_code: str,
    body: ReadyRequest,
    current_player: AnimaPlayer = Depends(require_player),
) -> RoomInfoResponse:
    try:
        room = rooms_service.happy_club_room_store.set_ready(
            room_code, str(current_player.id), body.ready
        )
    except KeyError:
        raise HTTPException(status_code=404, detail="Room not found")
    except PermissionError:
        raise HTTPException(status_code=403, detail="Not a room member")
    except ValueError as exc:
        if str(exc) == "ROOM_NOT_IN_LOBBY":
            raise HTTPException(status_code=409, detail="Room is not in lobby")
        raise HTTPException(status_code=400, detail="Unable to update ready state")
    return _room_to_info(room, str(current_player.id))


@router.post("/rooms/{room_code}/start", response_model=StartMatchResponse)
async def start_match(
    room_code: str,
    request: Request,
    current_player: AnimaPlayer = Depends(require_player),
) -> StartMatchResponse:
    db_session_factory = getattr(request.app.state, "db_session_factory", None)
    try:
        room = rooms_service.happy_club_room_store.start_match(
            room_code,
            str(current_player.id),
            db_session_factory=db_session_factory,
        )
    except KeyError:
        raise HTTPException(status_code=404, detail="Room not found")
    except PermissionError:
        raise HTTPException(status_code=403, detail="Only host can start match")
    except ValueError as exc:
        code = str(exc)
        if code == "MATCH_ALREADY_ACTIVE":
            raise HTTPException(status_code=409, detail="Match already active")
        if code == "ROOM_NOT_IN_LOBBY":
            raise HTTPException(status_code=409, detail="Room is not in lobby")
        if code == "INVALID_PLAYER_COUNT":
            raise HTTPException(status_code=409, detail="Invalid player count")
        if code == "NOT_ALL_READY":
            raise HTTPException(status_code=409, detail="All players must be ready")
        raise HTTPException(status_code=400, detail="Unable to start match")
    manager = getattr(request.app.state, "happy_club_realtime_manager", None)
    if manager is not None and room.match_id:
        try:
            await manager.attach_room_connections(room.room_code)
            await manager.broadcast_room(room.room_code, msg_type="room_snapshot")
        except Exception:
            logger.exception("Failed to attach Happy Club realtime runtime room=%s", room.room_code)
    return StartMatchResponse(
        room_code=room.room_code,
        room_id=room.room_id,
        match_id=room.match_id or "",
        status=room.status,
        state=(room.engine.state.value if room.engine else "UNKNOWN"),
        round_number=(room.engine.round_number if room.engine else 0),
        player_count=len([m for m in room.members.values() if not getattr(m, "left", False)]),
    )


@router.get("/rooms/{room_code}/match", response_model=MatchStatusResponse)
def get_match_status(
    room_code: str,
    current_player: AnimaPlayer = Depends(require_player),
    db: Session = Depends(get_db),
) -> MatchStatusResponse:
    try:
        data = rooms_service.happy_club_room_store.get_match_status(
            room_code, player_id=str(current_player.id), db=db
        )
    except KeyError:
        raise HTTPException(status_code=404, detail="Room not found")
    return MatchStatusResponse(**data)


@router.post("/rooms/{room_code}/leave", response_model=RoomInfoResponse)
def leave_room(
    room_code: str,
    current_player: AnimaPlayer = Depends(require_player),
) -> RoomInfoResponse:
    try:
        room = rooms_service.happy_club_room_store.leave_room(room_code, str(current_player.id))
    except KeyError:
        raise HTTPException(status_code=404, detail="Room not found")
    except PermissionError:
        raise HTTPException(status_code=403, detail="Not a room member")
    return _room_to_info(room, str(current_player.id))


@router.post("/rooms/{room_code}/reconnect", response_model=MatchStatusResponse)
def reconnect_room(
    room_code: str,
    current_player: AnimaPlayer = Depends(require_player),
    db: Session = Depends(get_db),
) -> MatchStatusResponse:
    player_id = str(current_player.id)
    try:
        rooms_service.happy_club_room_store.reconnect_member(room_code, player_id)
        data = rooms_service.happy_club_room_store.get_match_status(
            room_code, player_id=player_id, db=db
        )
    except KeyError:
        raise HTTPException(status_code=404, detail="Room not found")
    except PermissionError:
        raise HTTPException(status_code=403, detail="Not a room member")
    return MatchStatusResponse(**data)


@router.post("/rooms/ticket", response_model=TicketResponse)
def create_ticket(
    body: TicketRequest,
    request: Request,
    current_player: AnimaPlayer = Depends(require_player),
    db: Session = Depends(get_db),
) -> TicketResponse:
    room = rooms_service.happy_club_room_store.get_by_code(body.room_code)
    if room is None:
        raise HTTPException(status_code=404, detail="Room not found")
    player_id = str(current_player.id)
    member = room.members.get(player_id)
    if member is None or getattr(member, "left", False):
        raise HTTPException(status_code=403, detail="Join room before requesting ticket")
    try:
        token, expires_at = issue_ticket(
            db=db,
            subject_id=player_id,
            room_id=room.room_id,
            room_code=room.room_code,
            app_settings=request.app.state.settings,
        )
    except HappyClubTicketError:
        raise HTTPException(status_code=503, detail="Unable to issue ticket")
    return TicketResponse(
        ticket=token,
        ws_url=_ws_url(request),
        player_id=player_id,
        room_id=room.room_id,
        room_code=room.room_code,
        expires_at=expires_at,
        protocol_version=HC_PROTOCOL_VERSION,
    )


@router.websocket("/ws")
async def happy_club_websocket(websocket: WebSocket) -> None:
    origin = websocket.headers.get("origin")
    allowed_origins = getattr(websocket.app.state, "cors_origins", []) or []
    if origin and not is_origin_allowed(origin, allowed_origins):
        await websocket.close(code=1008, reason="Origin not allowed")
        return

    await websocket.accept()
    manager = getattr(websocket.app.state, "happy_club_realtime_manager", None)
    if manager is None:
        await websocket.send_json(
            {
                "type": "error",
                "protocol": PROTOCOL,
                "code": "SERVER_UNAVAILABLE",
                "message": "Realtime manager unavailable",
            }
        )
        await websocket.close(code=1011, reason="Server unavailable")
        return

    connection = await manager.new_connection(websocket)
    if connection is None:
        try:
            await websocket.send_json(
                {
                    "type": "error",
                    "protocol": PROTOCOL,
                    "code": "SERVER_DRAINING",
                    "message": "Server shutting down",
                }
            )
        except Exception:
            pass
        try:
            await websocket.close(code=1012, reason="Server shutting down")
        except Exception:
            pass
        return
    receive_task = asyncio.create_task(websocket.receive_text())
    send_task = asyncio.create_task(connection.outbound.get())
    try:
        while True:
            done, _ = await asyncio.wait(
                {receive_task, send_task}, return_when=asyncio.FIRST_COMPLETED
            )

            if send_task in done:
                outgoing = send_task.result()
                if isinstance(outgoing, CloseFrame):
                    try:
                        await websocket.close(code=outgoing.code, reason=outgoing.reason)
                    except Exception:
                        pass
                    break
                try:
                    await websocket.send_json(outgoing)
                except Exception:
                    break
                send_task = asyncio.create_task(connection.outbound.get())
                continue

            if receive_task in done:
                try:
                    raw = receive_task.result()
                except WebSocketDisconnect:
                    break
                except Exception:
                    break
                if len(raw.encode("utf-8")) > MAX_MESSAGE_BYTES:
                    connection.enqueue(
                        {
                            "type": "error",
                            "protocol": PROTOCOL,
                            "code": "MESSAGE_TOO_LARGE",
                            "message": "Message too large",
                        },
                        critical=True,
                    )
                    connection.close(1009, "Message too large")
                else:
                    try:
                        message = json.loads(raw)
                    except json.JSONDecodeError:
                        message = None
                    if not isinstance(message, dict):
                        connection.enqueue(
                            {
                                "type": "error",
                                "protocol": PROTOCOL,
                                "code": "INVALID_JSON",
                                "message": "Invalid JSON message",
                            },
                            critical=False,
                        )
                    elif not connection.authenticated:
                        # First authenticated message must be join with ticket.
                        if message.get("type") != "join":
                            connection.enqueue(
                                {
                                    "type": "error",
                                    "protocol": PROTOCOL,
                                    "code": "AUTH_REQUIRED",
                                    "message": "First message must be join",
                                },
                                critical=True,
                            )
                            connection.close(1008, "Authentication required")
                        else:
                            proto = message.get("protocol", message.get("v", PROTOCOL))
                            if proto not in (
                                PROTOCOL,
                                HC_PROTOCOL_VERSION,
                                str(HC_PROTOCOL_VERSION),
                                1,
                            ):
                                connection.enqueue(
                                    {
                                        "type": "error",
                                        "protocol": PROTOCOL,
                                        "code": "UNSUPPORTED_PROTOCOL",
                                        "message": "Unsupported protocol",
                                    },
                                    critical=True,
                                )
                                connection.close(1002, "Unsupported protocol")
                            else:
                                ticket = message.get("ticket")
                                room_code = message.get("roomCode") or message.get("room_code")
                                snap, err, close_code = await manager.authenticate_join(
                                    connection,
                                    token=ticket if isinstance(ticket, str) else "",
                                    room_code_req=str(room_code or ""),
                                    app_settings=websocket.app.state.settings,
                                )
                                if err or snap is None:
                                    if err == "TICKET_VALIDATION_UNAVAILABLE":
                                        close_code = 1011
                                    connection.enqueue(
                                        {
                                            "type": "error",
                                            "protocol": PROTOCOL,
                                            "code": err or "TICKET_INVALID",
                                            "message": "Join failed",
                                        },
                                        critical=True,
                                    )
                                    connection.close(close_code, "Join failed")
                                else:
                                    connection.enqueue(snap, critical=True)
                    else:
                        await manager.handle_message(connection, message)

                if connection.closing:
                    # Stop reading; let send_task drain queued messages and close frame.
                    if receive_task and not receive_task.done():
                        receive_task.cancel()
                    if receive_task:
                        try:
                            await receive_task
                        except asyncio.CancelledError, WebSocketDisconnect, Exception:
                            pass
                    while send_task is not None:
                        try:
                            outgoing = await asyncio.wait_for(send_task, timeout=1.0)
                        except Exception:
                            break
                        if isinstance(outgoing, CloseFrame):
                            try:
                                await websocket.close(code=outgoing.code, reason=outgoing.reason)
                            except Exception:
                                pass
                            send_task = None  # type: ignore[assignment]
                            break
                        try:
                            await websocket.send_json(outgoing)
                        except Exception:
                            send_task = None  # type: ignore[assignment]
                            break
                        send_task = asyncio.create_task(connection.outbound.get())
                    break
                receive_task = asyncio.create_task(websocket.receive_text())

    except WebSocketDisconnect:
        pass
    except OSError, RuntimeError:
        pass
    except asyncio.CancelledError:
        # Portal/test-client or server shutdown cancellation; preserve close semantics.
        raise
    except Exception:
        logger.exception("Unhandled Happy Club websocket error")
    finally:
        # Unregister first: membership/connection authority must not depend on best-effort
        # receive/send task drain, which can stall on transport teardown/cancellation.
        # unregister_and_wait schedules manager-owned cleanup (strong ref + done-callback
        # observation) and shields the caller from timeout so cleanup can complete and be
        # awaited during shutdown even if this handler is cancelled/timed out.
        hook = getattr(websocket.app.state, "happy_club_test_hook_before_unregister_wait", None)
        if hook is not None:
            try:
                result = hook(connection)
                if asyncio.iscoroutine(result):
                    await result
            except Exception:
                pass
        try:
            await manager.unregister_and_wait(connection, unexpected=True, timeout=2.0)
        except asyncio.CancelledError:
            # Do not abandon manager-owned cleanup; best-effort drain continues below.
            pass
        except Exception:
            pass
        try:
            for task in (receive_task, send_task):
                if task is not None and not task.done():
                    task.cancel()
            tasks = [t for t in (receive_task, send_task) if t is not None]
            if tasks:
                await asyncio.wait_for(
                    asyncio.shield(asyncio.gather(*tasks, return_exceptions=True)), timeout=2.0
                )
        except asyncio.CancelledError:
            pass
        except Exception:
            pass
