import asyncio
import json
import logging
from dataclasses import dataclass, field
from typing import Dict, List, Optional, Set
from uuid import UUID

from fastapi import WebSocket, WebSocketDisconnect

_logger = logging.getLogger(__name__)

_main_loop: Optional[asyncio.AbstractEventLoop] = None


def bind_event_loop(loop: Optional[asyncio.AbstractEventLoop] = None) -> None:
    """Remember the server event loop so worker threads can publish run events."""
    global _main_loop
    try:
        _main_loop = loop or asyncio.get_running_loop()
    except RuntimeError:  # pragma: no cover - only outside a running loop
        _main_loop = None


def emit_run_event(run_id: UUID, event: dict) -> None:
    """Thread-safe, best-effort publish of a run event to WS/SSE subscribers."""
    loop = _main_loop
    if loop is None or loop.is_closed():
        return
    try:
        running_loop: Optional[asyncio.AbstractEventLoop] = asyncio.get_running_loop()
    except RuntimeError:
        running_loop = None

    def _schedule() -> None:
        asyncio.create_task(run_event_manager.broadcast_to_run(run_id, event))

    if running_loop is loop:
        _schedule()
    else:
        try:
            loop.call_soon_threadsafe(_schedule)
        except RuntimeError:  # pragma: no cover - loop shutting down
            pass


@dataclass(frozen=True)
class _CloseFrame:
    code: int
    reason: str


@dataclass(eq=False)
class _WSConnection:
    websocket: WebSocket
    run_ids: Set[UUID] = field(default_factory=set)
    outgoing: asyncio.Queue = field(default_factory=lambda: asyncio.Queue(maxsize=256))
    closing: bool = False

    def send(self, message: str) -> None:
        if self.closing:
            return
        try:
            self.outgoing.put_nowait(message)
        except asyncio.QueueFull:
            self.close(1013, "Client is not receiving messages")

    def close(self, code: int = 1000, reason: str = "") -> None:
        if self.closing:
            return
        self.closing = True
        if self.outgoing.full():
            try:
                self.outgoing.get_nowait()
            except asyncio.QueueEmpty:
                pass
        self.outgoing.put_nowait(_CloseFrame(code, reason))


@dataclass(eq=False)
class _SSEConnection:
    run_ids: Set[UUID]
    queue: asyncio.Queue = field(default_factory=lambda: asyncio.Queue(maxsize=256))

    def send(self, message: str) -> None:
        try:
            self.queue.put_nowait(message)
        except asyncio.QueueFull:
            # Slow consumer: drop the oldest event instead of buffering forever.
            try:
                self.queue.get_nowait()
            except asyncio.QueueEmpty:
                pass
            try:
                self.queue.put_nowait(message)
            except asyncio.QueueFull:
                pass


class RunEventManager:
    """Fan-out hub for run execution events (WebSocket + Server-Sent Events)."""

    def __init__(self):
        self._connections: Dict[int, _WSConnection] = {}
        self._sse_connections: Dict[int, _SSEConnection] = {}
        self._run_subscriptions: Dict[UUID, Set[int]] = {}
        self._sse_run_subscriptions: Dict[UUID, Set[int]] = {}
        self._connection_id_counter = 0

    def _next_connection_id(self) -> int:
        self._connection_id_counter += 1
        return self._connection_id_counter

    # ------------------------------ WebSocket ------------------------------
    async def connect(self, websocket: WebSocket, run_ids: List[UUID]) -> int:
        await websocket.accept()
        conn_id = self._next_connection_id()
        conn = _WSConnection(websocket=websocket, run_ids=set(run_ids))
        self._connections[conn_id] = conn
        for run_id in run_ids:
            self._run_subscriptions.setdefault(run_id, set()).add(conn_id)
        _logger.info(
            "AgentFlow WS connected",
            extra={"conn_id": conn_id, "run_ids": [str(r) for r in run_ids]},
        )
        return conn_id

    def disconnect(self, conn_id: int) -> None:
        conn = self._connections.pop(conn_id, None)
        if not conn:
            return
        for run_id in conn.run_ids:
            subs = self._run_subscriptions.get(run_id)
            if subs:
                subs.discard(conn_id)
                if not subs:
                    self._run_subscriptions.pop(run_id, None)
        _logger.info("AgentFlow WS disconnected", extra={"conn_id": conn_id})

    # --------------------------------- SSE ---------------------------------
    def subscribe_sse(self, run_ids: List[UUID]) -> int:
        conn_id = self._next_connection_id()
        conn = _SSEConnection(run_ids=set(run_ids))
        self._sse_connections[conn_id] = conn
        for run_id in run_ids:
            self._sse_run_subscriptions.setdefault(run_id, set()).add(conn_id)
        return conn_id

    def unsubscribe_sse(self, conn_id: int) -> None:
        conn = self._sse_connections.pop(conn_id, None)
        if not conn:
            return
        for run_id in conn.run_ids:
            subs = self._sse_run_subscriptions.get(run_id)
            if subs:
                subs.discard(conn_id)
                if not subs:
                    self._sse_run_subscriptions.pop(run_id, None)

    async def next_sse_event(self, conn_id: int, timeout: float = 30.0) -> Optional[str]:
        conn = self._sse_connections.get(conn_id)
        if conn is None:
            return None
        try:
            return await asyncio.wait_for(conn.queue.get(), timeout=timeout)
        except asyncio.TimeoutError:
            return ""  # keepalive tick

    # ------------------------------ broadcast ------------------------------
    async def broadcast_to_run(self, run_id: UUID, event: dict) -> None:
        message = json.dumps(event)

        for conn_id in self._run_subscriptions.get(run_id, set()).copy():
            conn = self._connections.get(conn_id)
            if conn and not conn.closing:
                conn.send(message)

        for conn_id in self._sse_run_subscriptions.get(run_id, set()).copy():
            conn = self._sse_connections.get(conn_id)
            if conn:
                conn.send(message)

    async def broadcast_to_all(self, event: dict) -> None:
        message = json.dumps(event)
        for conn in list(self._connections.values()):
            if not conn.closing:
                conn.send(message)
        for conn in list(self._sse_connections.values()):
            conn.send(message)

    # ---------------------------- websocket loop ---------------------------
    async def run_connection_loop(self, conn_id: int) -> None:
        conn = self._connections.get(conn_id)
        if not conn:
            return
        websocket = conn.websocket

        async def sender() -> None:
            while True:
                item = await conn.outgoing.get()
                if isinstance(item, _CloseFrame):
                    await websocket.close(code=item.code, reason=item.reason)
                    return
                await websocket.send_text(item)

        async def receiver() -> None:
            while True:
                data = await websocket.receive_text()
                try:
                    msg = json.loads(data)
                except (TypeError, ValueError):
                    continue
                if msg.get("type") == "ping":
                    conn.send(json.dumps({"type": "pong"}))
                elif msg.get("type") == "subscribe":
                    try:
                        run_ids = [UUID(str(r)) for r in msg.get("run_ids", [])]
                    except (TypeError, ValueError):
                        continue
                    conn.run_ids.update(run_ids)
                    for rid in run_ids:
                        self._run_subscriptions.setdefault(rid, set()).add(conn_id)

        tasks = [
            asyncio.create_task(sender()),
            asyncio.create_task(receiver()),
        ]
        try:
            await asyncio.wait(tasks, return_when=asyncio.FIRST_COMPLETED)
        except (asyncio.CancelledError, WebSocketDisconnect):
            pass
        finally:
            for task in tasks:
                task.cancel()
            self.disconnect(conn_id)


run_event_manager = RunEventManager()


def sse_frame(event: dict) -> str:
    return f"data: {json.dumps(event)}\n\n"


def sse_keepalive() -> str:
    return ": keepalive\n\n"


def connected_event(run_ids: List[UUID]) -> dict:
    return {
        "type": "connected",
        "run_id": "",
        "timestamp": "",
        "data": {"run_ids": [str(run_id) for run_id in run_ids]},
    }
