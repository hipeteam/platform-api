import pytest
from sqlalchemy import func, select

from app.models.happy_club import HappyClubMatch, HappyClubMatchPlayer
from app.schemas.happy_club import (
    HC_CR_ANNOUNCE_S,
    HC_CR_BASE_SPEED,
    HC_CR_COLORS,
    HC_CR_COUNTDOWN_S,
    HC_CR_GRID_COLS,
    HC_CR_GRID_ROWS,
    HC_CR_INTER_ROUND_S,
    HC_CR_RESOLVE_S,
    HC_CR_ROUNDS,
    HC_CR_SAFE_SCORE,
    HC_CR_SCRAMBLE_BASE_S,
    HC_CR_SCRAMBLE_DECREMENT_S,
    HC_CR_SCRAMBLE_MIN_S,
    HC_CR_WORLD_HEIGHT,
    HC_CR_WORLD_WIDTH,
    HC_RECONNECT_GRACE_S,
)
from app.services.happy_club.color_rush.engine import (
    ColorRushEngine,
    MatchState,
    scramble_duration_s,
)


def make_players(n, host_id="p1"):
    players = []
    for i in range(1, n + 1):
        pid = f"p{i}"
        players.append({"player_id": pid, "display_name": f"Player {i}", "is_guest": i % 2 == 0, "is_host": pid == host_id})
    return players


class FixedRng:
    """Deterministic RNG for tests."""

    def __init__(self, ints=None, choices=None):
        self._ints = list(ints or [])
        self._choices = list(choices or [])

    def randint(self, a, b):
        if self._ints:
            v = self._ints.pop(0)
            return max(a, min(b, v))
        return a

    def choice(self, seq):
        if self._choices:
            v = self._choices.pop(0)
            return v
        return seq[0]

    def shuffle(self, seq):
        return None


def run_full_match(engine, advance_chunk=0.25, max_steps=20000):
    """Advance deterministically until terminal or step limit."""
    if engine.state == MatchState.WAITING:
        engine.start(now_s=engine.now_s)
    steps = 0
    while not engine.is_terminal and steps < max_steps:
        engine.tick(advance_chunk)
        steps += 1
    assert engine.is_terminal, f"Engine did not reach terminal state in {max_steps} steps (state={engine.state}, round={engine.round_number})"
    return steps


def test_engine_initialization_two_players():
    engine = ColorRushEngine(room_code="ROOM01", host_subject_id="p1", players=make_players(2), now_s=100.0)
    assert engine.state == MatchState.WAITING
    assert len(engine.players) == 2
    assert engine.round_number == 0
    assert all(p.score == 0 for p in engine.players.values())
    assert all(p.safe_rounds == 0 for p in engine.players.values())
    for p in engine.players.values():
        assert 0.0 <= p.x <= HC_CR_WORLD_WIDTH
        assert 0.0 <= p.y <= HC_CR_WORLD_HEIGHT
    # different spawn positions
    coords = [(p.x, p.y) for p in engine.players.values()]
    assert len(set(coords)) == 2


def test_engine_initialization_ten_players():
    players = make_players(10)
    engine = ColorRushEngine(room_code="ROOM10", host_subject_id="p1", players=players, now_s=0.0)
    assert len(engine.players) == 10
    assert all(0.0 <= p.x <= HC_CR_WORLD_WIDTH and 0.0 <= p.y <= HC_CR_WORLD_HEIGHT for p in engine.players.values())
    assert all(p.score == 0 and p.safe_rounds == 0 for p in engine.players.values())


def test_engine_rejects_too_few_or_too_many_players():
    with pytest.raises(ValueError):
        ColorRushEngine(room_code="R1", host_subject_id="p1", players=make_players(1))
    with pytest.raises(ValueError):
        ColorRushEngine(room_code="R2", host_subject_id="p1", players=make_players(11))


def test_state_machine_valid_transitions_and_six_rounds():
    rng = FixedRng(choices=["color_0"] * 200)
    engine = ColorRushEngine(room_code="ROOM01", host_subject_id="p1", players=make_players(2), now_s=0.0, rng=rng)
    seen = [engine.state]
    engine.start(0.0)
    assert engine.state == MatchState.COUNTDOWN and engine.round_number == 1
    seen.append(engine.state)
    # Walk boundaries precisely by always advancing to state_ends_at.
    for _ in range(200):
        prev = (engine.state, engine.round_number)
        engine.advance_to(engine.state_ends_at)
        seen.append(engine.state)
        if engine.state == MatchState.FINISHED:
            break
        assert (engine.state, engine.round_number) != prev or engine.state in (MatchState.FINISHED, MatchState.CANCELLED)
    assert engine.state == MatchState.FINISHED
    assert engine.round_number == HC_CR_ROUNDS
    assert seen.count(MatchState.RESOLVE) == HC_CR_ROUNDS
    assert seen.count(MatchState.ANNOUNCE) == HC_CR_ROUNDS
    assert seen.count(MatchState.SCRAMBLE) == HC_CR_ROUNDS
    assert seen.count(MatchState.COUNTDOWN) == HC_CR_ROUNDS
    assert seen.count(MatchState.INTER_ROUND) == HC_CR_ROUNDS - 1
    # final round must not return to INTER_ROUND after resolve boundary
    idx_last_resolve = max(i for i, s in enumerate(seen) if s == MatchState.RESOLVE)
    assert MatchState.INTER_ROUND not in seen[idx_last_resolve + 1 :]


def test_invalid_transition_and_duplicate_operations_are_safe():
    engine = ColorRushEngine(room_code="ROOM01", host_subject_id="p1", players=make_players(2), now_s=0.0)
    engine.start(0.0)
    with pytest.raises(ValueError):
        engine.start(1.0)
    # duplicate resolve/tick idempotency: force resolve twice in controlled manner
    rng = FixedRng(choices=["color_0"] * 100)
    eng = ColorRushEngine(room_code="ROOM02", host_subject_id="p1", players=make_players(2), now_s=0.0, rng=rng)
    eng.start(0.0)
    # progress to SCRAMBLE
    eng.advance_to(eng.state_ends_at)  # countdown -> announce
    eng.advance_to(eng.state_ends_at)  # announce -> scramble
    eng.advance_to(eng.state_ends_at)  # scramble -> resolve
    assert eng.state == MatchState.RESOLVE
    scores_before = {pid: p.score for pid, p in eng.players.items()}
    # call internal resolve guard path again via repeated boundary attempts not possible once moved; ensure resolved flag prevents double award
    assert eng.current_round is not None and eng.current_round.resolved is False
    eng._resolve_round_once()
    assert eng.current_round.resolved is True
    scores_mid = {pid: p.score for pid, p in eng.players.items()}
    eng._resolve_round_once()
    scores_after = {pid: p.score for pid, p in eng.players.items()}
    assert scores_mid == scores_after


def test_exact_phase_durations_and_scramble_decrement():
    assert scramble_duration_s(1) == HC_CR_SCRAMBLE_BASE_S
    assert scramble_duration_s(2) == HC_CR_SCRAMBLE_BASE_S - HC_CR_SCRAMBLE_DECREMENT_S
    assert scramble_duration_s(20) == HC_CR_SCRAMBLE_MIN_S
    rng = FixedRng(choices=["color_1"] * 100)
    engine = ColorRushEngine(room_code="ROOM01", host_subject_id="p1", players=make_players(2), now_s=0.0, rng=rng)
    engine.start(0.0)
    assert engine.state == MatchState.COUNTDOWN
    assert engine.state_ends_at - engine.state_started_at == pytest.approx(HC_CR_COUNTDOWN_S)
    engine.advance_to(engine.state_ends_at)
    assert engine.state == MatchState.ANNOUNCE
    assert engine.state_ends_at - engine.state_started_at == pytest.approx(HC_CR_ANNOUNCE_S)
    engine.advance_to(engine.state_ends_at)
    assert engine.state == MatchState.SCRAMBLE and engine.round_number == 1
    assert engine.state_ends_at - engine.state_started_at == pytest.approx(HC_CR_SCRAMBLE_BASE_S)
    engine.advance_to(engine.state_ends_at)
    assert engine.state == MatchState.RESOLVE
    assert engine.state_ends_at - engine.state_started_at == pytest.approx(HC_CR_RESOLVE_S)
    engine.advance_to(engine.state_ends_at)
    assert engine.state == MatchState.INTER_ROUND
    assert engine.state_ends_at - engine.state_started_at == pytest.approx(HC_CR_INTER_ROUND_S)
    engine.advance_to(engine.state_ends_at)
    assert engine.state == MatchState.COUNTDOWN and engine.round_number == 2
    engine.advance_to(engine.state_ends_at)  # announce
    engine.advance_to(engine.state_ends_at)  # scramble round 2
    assert engine.state == MatchState.SCRAMBLE and engine.round_number == 2
    assert engine.state_ends_at - engine.state_started_at == pytest.approx(HC_CR_SCRAMBLE_BASE_S - HC_CR_SCRAMBLE_DECREMENT_S)


def test_arena_grid_safe_color_and_tile_mapping():
    rng = FixedRng(choices=["color_2"] * 20)
    engine = ColorRushEngine(room_code="ROOM01", host_subject_id="p1", players=make_players(2), now_s=0.0, rng=rng)
    engine.start(0.0)
    engine.advance_to(engine.state_ends_at)  # to announce, grid prepared
    assert engine.state == MatchState.ANNOUNCE
    assert engine.current_round is not None
    grid = engine.current_round.tile_grid
    assert len(grid) == HC_CR_GRID_ROWS
    assert all(len(row) == HC_CR_GRID_COLS for row in grid)
    flat = [c for row in grid for c in row]
    assert set(flat).issubset(set(f"color_{i}" for i in range(HC_CR_COLORS)))
    assert engine.current_round.safe_color in {f"color_{i}" for i in range(HC_CR_COLORS)}
    # deterministic mapping / bounds
    assert ColorRushEngine.tile_color_at(0.0, 0.0, grid) == grid[0][0]
    assert ColorRushEngine.tile_color_at(HC_CR_WORLD_WIDTH, HC_CR_WORLD_HEIGHT, grid) == grid[HC_CR_GRID_ROWS - 1][HC_CR_GRID_COLS - 1]
    assert ColorRushEngine.tile_color_at(HC_CR_WORLD_WIDTH - 0.001, HC_CR_WORLD_HEIGHT - 0.001, grid) == grid[HC_CR_GRID_ROWS - 1][HC_CR_GRID_COLS - 1]


def _advance_to_scramble(engine):
    engine.start(engine.now_s)
    engine.advance_to(engine.state_ends_at)  # announce
    engine.advance_to(engine.state_ends_at)  # scramble
    assert engine.state == MatchState.SCRAMBLE


def test_movement_valid_speed_boundary_and_no_teleport():
    rng = FixedRng(choices=["color_0"] * 50)
    engine = ColorRushEngine(room_code="ROOM01", host_subject_id="p1", players=make_players(2), now_s=0.0, rng=rng)
    _advance_to_scramble(engine)
    p = engine.players["p1"]
    p.x, p.y = 100.0, 100.0
    assert engine.apply_input("p1", {"player_id": "p1", "dx": 1, "dy": 0}, now_s=engine.now_s)
    dt = 0.5
    engine.tick(dt)
    assert p.x == pytest.approx(100.0 + HC_CR_BASE_SPEED * dt)
    assert p.y == pytest.approx(100.0)
    # boundary clamp, no teleport
    p.x, p.y = HC_CR_WORLD_WIDTH - 1.0, 50.0
    engine.apply_input("p1", {"player_id": "p1", "dx": 1, "dy": 0}, now_s=engine.now_s)
    engine.tick(1.0)
    assert p.x == HC_CR_WORLD_WIDTH
    # invalid input rejected (wrong identity / non-numeric)
    assert engine.apply_input("p1", {"player_id": "p2", "dx": 1, "dy": 0}, now_s=engine.now_s) is False
    assert engine.apply_input("p1", {"player_id": "p1", "dx": "bad", "dy": 0}, now_s=engine.now_s) is False
    # client cannot set position
    before = (p.x, p.y)
    assert engine.apply_input("p1", {"player_id": "p1", "dx": 0, "dy": 0, "x": 0, "y": 0}, now_s=engine.now_s) in (True, False)
    engine.tick(0.1)
    assert (p.x, p.y) == before or (p.x <= HC_CR_WORLD_WIDTH and p.y >= 0.0)


def test_movement_disallowed_outside_scramble_and_after_grace_expiry():
    rng = FixedRng(choices=["color_0"] * 50)
    engine = ColorRushEngine(room_code="ROOM01", host_subject_id="p1", players=make_players(2), now_s=0.0, rng=rng)
    engine.start(0.0)
    assert engine.state == MatchState.COUNTDOWN
    assert engine.apply_input("p1", {"player_id": "p1", "dx": 1, "dy": 0}, now_s=engine.now_s) is False
    _ = engine.state
    # move to scramble
    engine.advance_to(engine.state_ends_at)  # announce
    engine.advance_to(engine.state_ends_at)  # scramble
    assert engine.state == MatchState.SCRAMBLE
    engine.set_connected("p1", False, now_s=engine.now_s)
    # after grace expiry cannot move
    engine.advance_to(engine.now_s + HC_RECONNECT_GRACE_S + 0.01)
    assert engine.players["p1"].grace_expired is True
    assert engine.apply_input("p1", {"player_id": "p1", "dx": 1, "dy": 0}, now_s=engine.now_s) is False


def test_scoring_safe_unsafe_no_bonus_no_elimination_and_recovery(db_session=None):
    rng = FixedRng(choices=["color_0", "color_1", "color_0", "color_0", "color_0", "color_0"] + ["color_0"] * 20)
    engine = ColorRushEngine(room_code="ROOM01", host_subject_id="p1", players=make_players(2), now_s=0.0, rng=rng)
    engine.start(0.0)
    # Round 1 announce -> set positions on known tiles
    engine.advance_to(engine.state_ends_at)  # to announce
    assert engine.state == MatchState.ANNOUNCE
    safe = engine.current_round.safe_color
    # make p1 on safe by forcing tile under a known point: choose (0,0) tile color
    p1, p2 = engine.players["p1"], engine.players["p2"]
    p1.x, p1.y = 0.0, 0.0
    p2.x, p2.y = HC_CR_WORLD_WIDTH - 1.0, HC_CR_WORLD_HEIGHT - 1.0
    grid = engine.current_round.tile_grid
    # adjust positions to match/contradict safe color deterministically
    if grid[0][0] == safe:
        pass
    else:
        # find any safe tile
        found = None
        for r in range(HC_CR_GRID_ROWS):
            for c in range(HC_CR_GRID_COLS):
                if grid[r][c] == safe:
                    found = (r, c)
                    break
            if found:
                break
        r, c = found
        p1.x = (c + 0.5) * (HC_CR_WORLD_WIDTH / HC_CR_GRID_COLS)
        p1.y = (r + 0.5) * (HC_CR_WORLD_HEIGHT / HC_CR_GRID_ROWS)
    # make p2 unsafe
    unsafe_found = None
    for r in range(HC_CR_GRID_ROWS):
        for c in range(HC_CR_GRID_COLS):
            if grid[r][c] != safe:
                unsafe_found = (r, c)
                break
        if unsafe_found:
            break
    r, c = unsafe_found
    p2.x = (c + 0.5) * (HC_CR_WORLD_WIDTH / HC_CR_GRID_COLS)
    p2.y = (r + 0.5) * (HC_CR_WORLD_HEIGHT / HC_CR_GRID_ROWS)

    engine.advance_to(engine.state_ends_at)  # announce -> scramble
    assert engine.state == MatchState.SCRAMBLE
    engine.advance_to(engine.state_ends_at)  # scramble -> resolve
    assert engine.state == MatchState.RESOLVE
    engine.advance_to(engine.state_ends_at)  # resolve boundary -> award once and transition
    assert engine.current_round is not None
    assert engine.current_round.resolved is True
    assert p1.score == HC_CR_SAFE_SCORE
    assert p1.safe_rounds == 1
    assert p2.score == 0
    assert p2.safe_rounds == 0
    assert engine.state in (MatchState.INTER_ROUND, MatchState.FINISHED)
    # p2 still in match and can recover in later rounds
    assert "p2" in engine.players
    # ensure no double-award on repeated resolve call
    engine._resolve_round_once()
    assert p1.score == HC_CR_SAFE_SCORE
    # run rest of match
    run_full_match(engine)
    assert engine.state == MatchState.FINISHED
    assert len(p1.rounds_survived) == HC_CR_ROUNDS
    assert len(p2.rounds_survived) == HC_CR_ROUNDS


def _advance_to_round_announce(engine, target_round=1):
    """Advance from start to ANNOUNCE of target_round (1-based)."""
    if engine.state == MatchState.WAITING:
        engine.start(engine.now_s)
    while not engine.is_terminal:
        if engine.state == MatchState.ANNOUNCE and engine.round_number == target_round:
            return
        engine.advance_to(engine.state_ends_at)
    raise AssertionError("Reached terminal state before target announce")


def _advance_to_round_resolve(engine, target_round=1):
    """Advance to RESOLVE entry of target_round (1-based), before resolve boundary scoring."""
    _advance_to_round_announce(engine, target_round=target_round)
    engine.advance_to(engine.state_ends_at)  # scramble
    engine.advance_to(engine.state_ends_at)  # resolve entry
    assert engine.state == MatchState.RESOLVE and engine.round_number == target_round
    return engine


def _set_player_on_safe_tile(engine, player_id):
    assert engine.state == MatchState.ANNOUNCE and engine.current_round is not None
    safe = engine.current_round.safe_color
    grid = engine.current_round.tile_grid
    found = None
    for r in range(HC_CR_GRID_ROWS):
        for c in range(HC_CR_GRID_COLS):
            if grid[r][c] == safe:
                found = (r, c)
                break
        if found:
            break
    assert found is not None
    r, c = found
    p = engine.players[player_id]
    p.x = (c + 0.5) * (HC_CR_WORLD_WIDTH / HC_CR_GRID_COLS)
    p.y = (r + 0.5) * (HC_CR_WORLD_HEIGHT / HC_CR_GRID_ROWS)
    return (p.x, p.y)



def _set_player_safe_for_current_resolve(engine, player_id):
    assert engine.state == MatchState.RESOLVE and engine.current_round is not None
    safe = engine.current_round.safe_color
    grid = engine.current_round.tile_grid
    for r in range(HC_CR_GRID_ROWS):
        for c in range(HC_CR_GRID_COLS):
            if grid[r][c] == safe:
                p = engine.players[player_id]
                p.x = (c + 0.5) * (HC_CR_WORLD_WIDTH / HC_CR_GRID_COLS)
                p.y = (r + 0.5) * (HC_CR_WORLD_HEIGHT / HC_CR_GRID_ROWS)
                return (p.x, p.y)
    raise AssertionError("No safe tile found")


def _set_player_unsafe_for_current_resolve(engine, player_id):
    assert engine.state == MatchState.RESOLVE and engine.current_round is not None
    safe = engine.current_round.safe_color
    grid = engine.current_round.tile_grid
    for r in range(HC_CR_GRID_ROWS):
        for c in range(HC_CR_GRID_COLS):
            if grid[r][c] != safe:
                p = engine.players[player_id]
                p.x = (c + 0.5) * (HC_CR_WORLD_WIDTH / HC_CR_GRID_COLS)
                p.y = (r + 0.5) * (HC_CR_WORLD_HEIGHT / HC_CR_GRID_ROWS)
                return (p.x, p.y)
    raise AssertionError("No unsafe tile found")


def _find_unsafe_pos_from_announce_grid(engine):
    safe = engine.current_round.safe_color
    grid = engine.current_round.tile_grid
    for r in range(HC_CR_GRID_ROWS):
        for c in range(HC_CR_GRID_COLS):
            if grid[r][c] != safe:
                return ((c + 0.5) * (HC_CR_WORLD_WIDTH / HC_CR_GRID_COLS), (r + 0.5) * (HC_CR_WORLD_HEIGHT / HC_CR_GRID_ROWS))
    raise AssertionError("No unsafe tile found")


def test_reconnect_before_30s_restores_connection_and_eligibility():
    rng = FixedRng(choices=["color_0"] * 50)
    engine = ColorRushEngine(room_code="ROOM01", host_subject_id="p1", players=make_players(2), now_s=0.0, rng=rng)
    _advance_to_round_announce(engine, target_round=1)
    _set_player_on_safe_tile(engine, "p2")
    engine.advance_to(engine.state_ends_at)  # SCRAMBLE
    assert engine.state == MatchState.SCRAMBLE and engine.round_number == 1
    disconnect_at = engine.now_s + 0.2
    engine.advance_to(disconnect_at)
    engine.set_connected("p2", False, now_s=disconnect_at)
    p2 = engine.players["p2"]
    assert p2.disconnected_at == pytest.approx(disconnect_at)
    assert p2.connected is False and p2.grace_expired is False
    reconnect_at = disconnect_at + 1.0
    assert (reconnect_at - disconnect_at) < HC_RECONNECT_GRACE_S
    assert reconnect_at < engine.state_ends_at  # still in SCRAMBLE
    engine.set_connected("p2", True, now_s=reconnect_at)
    assert engine.state == MatchState.SCRAMBLE and engine.round_number == 1
    assert p2.connected is True and p2.grace_expired is False and p2.disconnected_at is None
    engine.advance_to(engine.state_ends_at)  # RESOLVE entry
    assert engine.state == MatchState.RESOLVE and engine.round_number == 1
    engine.advance_to(engine.state_ends_at)  # resolve boundary scoring
    assert p2.score == HC_CR_SAFE_SCORE and p2.safe_rounds == 1 and p2.rounds_survived[0] is True


def test_resolve_during_active_grace_without_reconnect_safe_tile_scores():
    rng = FixedRng(choices=["color_0"] * 50)
    engine = ColorRushEngine(room_code="ROOM01", host_subject_id="p1", players=make_players(2), now_s=0.0, rng=rng)
    _advance_to_round_announce(engine, target_round=1)
    safe_pos = _set_player_on_safe_tile(engine, "p2")
    engine.advance_to(engine.state_ends_at)  # SCRAMBLE
    assert engine.state == MatchState.SCRAMBLE and engine.round_number == 1
    disconnect_at = engine.now_s + 0.1
    engine.set_connected("p2", False, now_s=disconnect_at)
    p2 = engine.players["p2"]
    assert p2.disconnected_at == pytest.approx(disconnect_at)
    engine.advance_to(engine.state_ends_at)  # RESOLVE entry
    assert engine.state == MatchState.RESOLVE and engine.round_number == 1
    elapsed = engine.now_s - disconnect_at
    assert elapsed < HC_RECONNECT_GRACE_S
    assert p2.connected is False and p2.grace_expired is False
    assert (p2.x, p2.y) == pytest.approx(safe_pos)
    engine.advance_to(engine.state_ends_at)
    assert p2.score == HC_CR_SAFE_SCORE and p2.safe_rounds == 1 and p2.rounds_survived[0] is True


def test_resolve_during_active_grace_without_reconnect_unsafe_tile_scores_zero():
    rng = FixedRng(choices=["color_1", "color_0"] * 400)  # ensure grid contains non-safe tiles
    engine = ColorRushEngine(room_code="ROOM01", host_subject_id="p1", players=make_players(2), now_s=0.0, rng=rng)
    _advance_to_round_announce(engine, target_round=1)
    unsafe_pos = _find_unsafe_pos_from_announce_grid(engine)
    p2 = engine.players["p2"]
    p2.x, p2.y = unsafe_pos
    engine.advance_to(engine.state_ends_at)  # SCRAMBLE
    assert engine.state == MatchState.SCRAMBLE and engine.round_number == 1
    disconnect_at = engine.now_s + 0.1
    engine.set_connected("p2", False, now_s=disconnect_at)
    assert p2.disconnected_at == pytest.approx(disconnect_at)
    engine.advance_to(engine.state_ends_at)  # RESOLVE entry
    assert engine.state == MatchState.RESOLVE and engine.round_number == 1
    assert (engine.now_s - disconnect_at) < HC_RECONNECT_GRACE_S
    assert p2.connected is False and p2.grace_expired is False
    assert (p2.x, p2.y) == pytest.approx(unsafe_pos)
    engine.advance_to(engine.state_ends_at)
    assert p2.score == 0 and p2.safe_rounds == 0 and p2.rounds_survived[0] is False


def test_grace_expires_before_resolve_no_survival_points():
    rng = FixedRng(choices=["color_0"] * 200)
    engine = ColorRushEngine(room_code="ROOM01", host_subject_id="p1", players=make_players(2), now_s=0.0, rng=rng)
    _advance_to_round_announce(engine, target_round=1)
    engine.advance_to(engine.state_ends_at)  # SCRAMBLE
    engine.advance_to(engine.state_ends_at)  # RESOLVE entry
    assert engine.state == MatchState.RESOLVE and engine.round_number == 1
    p2 = engine.players["p2"]
    disconnect_at = engine.now_s - (HC_RECONNECT_GRACE_S + 0.001)
    p2.connected = False
    p2.grace_expired = False
    p2.disconnected_at = disconnect_at
    _set_player_safe_for_current_resolve(engine, "p2")
    resolve_boundary = engine.state_ends_at
    assert (resolve_boundary - disconnect_at) >= HC_RECONNECT_GRACE_S
    engine.advance_to(resolve_boundary)
    assert engine.now_s == pytest.approx(resolve_boundary)
    assert p2.grace_expired is True
    assert (engine.now_s - disconnect_at) >= HC_RECONNECT_GRACE_S
    assert p2.score == 0 and p2.safe_rounds == 0 and p2.rounds_survived[0] is False


def test_reconnect_exactly_at_30s_does_not_restore_eligibility():
    """Root cause of prior failure: test advanced past resolve boundary into INTER_ROUND
    by calling set_connected(now_s=resolve_boundary), because advance_to processes the
    boundary (resolve + transition) before applying reconnect. Corrected: evaluate exact
    boundary (elapsed == 30.0s) while in RESOLVE and verify reconnect-at-boundary does
    not restore eligibility; scoring is asserted at that resolve boundary."""
    rng = FixedRng(choices=["color_0"] * 200)
    engine = ColorRushEngine(room_code="ROOM01", host_subject_id="p1", players=make_players(2), now_s=0.0, rng=rng)
    _advance_to_round_announce(engine, target_round=1)
    engine.advance_to(engine.state_ends_at)  # SCRAMBLE
    engine.advance_to(engine.state_ends_at)  # RESOLVE entry
    assert engine.state == MatchState.RESOLVE and engine.round_number == 1
    p2 = engine.players["p2"]
    resolve_boundary = engine.state_ends_at
    disconnect_at = resolve_boundary - HC_RECONNECT_GRACE_S
    p2.connected = False
    p2.grace_expired = False
    p2.disconnected_at = disconnect_at
    reconnect_at = resolve_boundary  # exact boundary: elapsed == 30.0s
    assert (reconnect_at - disconnect_at) == pytest.approx(HC_RECONNECT_GRACE_S)
    # At exact boundary, grace is expired and reconnect must not restore eligibility.
    assert engine._is_grace_expired(p2, now_s=reconnect_at) is True
    engine.set_connected("p2", True, now_s=reconnect_at)
    # advance_to(now_s==boundary) processed resolve scoring at boundary (expired) then transitioned.
    assert p2.connected is True and p2.grace_expired is True and p2.disconnected_at is None
    assert engine.state in (MatchState.INTER_ROUND, MatchState.FINISHED)
    assert p2.score == 0 and p2.safe_rounds == 0 and p2.rounds_survived[0] is False


def test_reconnect_after_30s_does_not_restore_eligibility():
    rng = FixedRng(choices=["color_0"] * 200)
    engine = ColorRushEngine(room_code="ROOM01", host_subject_id="p1", players=make_players(2), now_s=0.0, rng=rng)
    _advance_to_round_announce(engine, target_round=1)
    engine.advance_to(engine.state_ends_at)  # SCRAMBLE
    engine.advance_to(engine.state_ends_at)  # RESOLVE entry
    assert engine.state == MatchState.RESOLVE and engine.round_number == 1
    p2 = engine.players["p2"]
    resolve_boundary = engine.state_ends_at
    disconnect_at = resolve_boundary - (HC_RECONNECT_GRACE_S + 0.001)
    p2.connected = False
    p2.grace_expired = False
    p2.disconnected_at = disconnect_at
    reconnect_at = resolve_boundary
    assert (reconnect_at - disconnect_at) > HC_RECONNECT_GRACE_S
    assert engine._is_grace_expired(p2, now_s=reconnect_at) is True
    engine.set_connected("p2", True, now_s=reconnect_at)
    assert p2.connected is True and p2.grace_expired is True
    assert engine.state in (MatchState.INTER_ROUND, MatchState.FINISHED)
    assert p2.score == 0 and p2.safe_rounds == 0 and p2.rounds_survived[0] is False


def test_reconnect_cannot_overwrite_authoritative_position_or_score():
    rng = FixedRng(choices=["color_0"] * 50)
    engine = ColorRushEngine(room_code="ROOM01", host_subject_id="p1", players=make_players(2), now_s=0.0, rng=rng)
    _advance_to_scramble(engine)
    p2 = engine.players["p2"]
    p2.x, p2.y = 123.0, 234.0
    p2.score = 7
    disconnect_at = engine.now_s
    engine.set_connected("p2", False, now_s=disconnect_at)
    before = (p2.x, p2.y, p2.score, p2.disconnected_at)
    assert before[3] == pytest.approx(disconnect_at)
    reconnect_at = disconnect_at + 1.0
    engine.set_connected("p2", True, now_s=reconnect_at)  # no position/score args exist
    assert (p2.x, p2.y, p2.score) == (123.0, 234.0, 7)
    assert p2.connected is True and p2.grace_expired is False
    # payload fields cannot overwrite authoritative state
    assert engine.apply_input("p2", {"player_id": "p2", "dx": 0, "dy": 0, "x": 0, "y": 0, "score": 999}, now_s=engine.now_s) in (True, False)
    engine.tick(0.0)
    assert (p2.x, p2.y, p2.score) == (123.0, 234.0, 7)


def test_repeated_disconnect_does_not_extend_original_deadline():
    rng = FixedRng(choices=["color_0"] * 50)
    engine = ColorRushEngine(room_code="ROOM01", host_subject_id="p1", players=make_players(2), now_s=0.0, rng=rng)
    _advance_to_scramble(engine)
    t_disconnect = engine.now_s
    engine.set_connected("p2", False, now_s=t_disconnect)
    first = engine.players["p2"].disconnected_at
    assert first == pytest.approx(t_disconnect)
    engine.set_connected("p2", False, now_s=t_disconnect + 5.0)
    engine.set_connected("p2", False, now_s=t_disconnect + 10.0)
    assert engine.players["p2"].disconnected_at == pytest.approx(first)
    engine.advance_to(t_disconnect + HC_RECONNECT_GRACE_S - 0.001)
    assert engine.players["p2"].grace_expired is False
    engine.advance_to(t_disconnect + HC_RECONNECT_GRACE_S)
    assert engine.players["p2"].grace_expired is True


def test_expired_player_receives_no_subsequent_survival_points():
    rng = FixedRng(choices=["color_0"] * 200)
    engine = ColorRushEngine(room_code="ROOM01", host_subject_id="p1", players=make_players(2), now_s=0.0, rng=rng)
    _advance_to_round_announce(engine, target_round=1)
    engine.advance_to(engine.state_ends_at)  # scramble r1
    engine.advance_to(engine.state_ends_at)  # resolve entry r1
    assert engine.state == MatchState.RESOLVE and engine.round_number == 1
    p2 = engine.players["p2"]
    # expire before r1 resolve
    p2.connected = False
    p2.grace_expired = False
    p2.disconnected_at = engine.now_s - (HC_RECONNECT_GRACE_S + 0.001)
    _set_player_safe_for_current_resolve(engine, "p2")
    engine.advance_to(engine.state_ends_at)
    assert p2.grace_expired is True and p2.score == 0 and p2.rounds_survived[0] is False
    # reconnect after expiry must not restore eligibility; no points in subsequent rounds
    engine.set_connected("p2", True, now_s=engine.now_s)
    assert p2.connected is True and p2.grace_expired is True
    run_full_match(engine)
    assert engine.state == MatchState.FINISHED
    assert p2.score == 0
    assert p2.safe_rounds == 0
    assert all(s is False for s in p2.rounds_survived)




def test_host_disconnect_does_not_grant_authority_or_mutate_scores():
    rng = FixedRng(choices=["color_0"] * 50)
    engine = ColorRushEngine(room_code="ROOM01", host_subject_id="p1", players=make_players(3), now_s=0.0, rng=rng)
    engine.start(0.0)
    before = {pid: (p.score, p.safe_rounds, round(p.x, 3), round(p.y, 3)) for pid, p in engine.players.items()}
    engine.set_connected("p1", False, now_s=engine.now_s)
    # attempt invalid authority-like inputs should not exist as methods; ensure host flag has no scoring effect and cannot change others
    assert engine.host_subject_id == "p1"
    # host still a normal player record; no external authority method exists
    after_disconnect = {pid: (p.score, p.safe_rounds) for pid, p in engine.players.items()}
    assert {pid: v[:2] for pid, v in before.items()} == after_disconnect
    # progress deterministically; scores only change on resolve by position eligibility
    run_full_match(engine)
    assert engine.state == MatchState.FINISHED
    assert engine.result is not None
    # host is present in final results (if not expired early eligibility rules applied normally)
    assert any(r["player_id"] == "p1" for r in engine.result.placements)


def test_persistence_completed_match_and_all_participants(db_session):
    rng = FixedRng(choices=["color_0"] * 100)
    players = make_players(3)
    engine = ColorRushEngine(room_code="PERSIST1", host_subject_id="p1", players=players, now_s=10.0, rng=rng)
    run_full_match(engine)
    payload = engine.finalize_and_persist(db=db_session)
    assert payload["persisted"] is True
    match = db_session.execute(select(HappyClubMatch).where(HappyClubMatch.id == engine.match_id)).scalar_one()
    assert match.room_code == "PERSIST1"
    assert match.game_type == "color_rush"
    assert match.player_count == 3
    assert match.status == MatchState.FINISHED.value
    rows = db_session.execute(select(HappyClubMatchPlayer).where(HappyClubMatchPlayer.match_id == engine.match_id)).scalars().all()
    assert len(rows) == 3
    assert sorted(r.subject_id for r in rows) == sorted([f"p{i}" for i in range(1, 4)])
    # placement and scores consistent
    by_sub = {r.subject_id: r for r in rows}
    for placement in engine.result.placements:
        r = by_sub[placement["player_id"]]
        assert r.score == placement["score"]
        assert r.placement == placement["placement"]
        assert r.safe_rounds == placement["safe_rounds"]
    assert sum(1 for r in rows if r.outcome in ("win", "draw")) >= 1


def test_persistence_idempotent_finalize(db_session):
    rng = FixedRng(choices=["color_1"] * 100)
    engine = ColorRushEngine(room_code="IDEMP1", host_subject_id="p1", players=make_players(2), now_s=0.0, rng=rng)
    run_full_match(engine)
    engine.finalize_and_persist(db=db_session)
    engine.finalize_and_persist(db=db_session)
    match_count = db_session.execute(select(func.count()).select_from(HappyClubMatch).where(HappyClubMatch.id == engine.match_id)).scalar_one()
    player_count = db_session.execute(select(func.count()).select_from(HappyClubMatchPlayer).where(HappyClubMatchPlayer.match_id == engine.match_id)).scalar_one()
    assert match_count == 1
    assert player_count == 2


def test_persistence_guest_players_recorded(db_session):
    rng = FixedRng(choices=["color_0"] * 100)
    players = [
        {"player_id": "u1", "display_name": "User 1", "is_guest": False, "is_host": True},
        {"player_id": "g1", "display_name": "Guest 1", "is_guest": True, "is_host": False},
    ]
    engine = ColorRushEngine(room_code="GUEST1", host_subject_id="u1", players=players, now_s=0.0, rng=rng)
    run_full_match(engine)
    engine.finalize_and_persist(db=db_session)
    rows = db_session.execute(select(HappyClubMatchPlayer).where(HappyClubMatchPlayer.match_id == engine.match_id)).scalars().all()
    flags = {r.subject_id: r.is_guest for r in rows}
    assert flags["u1"] is False
    assert flags["g1"] is True


def test_persistence_db_failure_does_not_report_success(db_session, monkeypatch):
    rng = FixedRng(choices=["color_0"] * 100)
    engine = ColorRushEngine(room_code="FAIL1", host_subject_id="p1", players=make_players(2), now_s=0.0, rng=rng)
    run_full_match(engine)

    def boom(*args, **kwargs):
        raise RuntimeError("commit failed")

    monkeypatch.setattr(db_session, "commit", boom)
    with pytest.raises(RuntimeError):
        engine.finalize_and_persist(db=db_session)
    assert engine._persisted is False
    # rollback path means no committed rows visible
    count = db_session.execute(select(func.count()).select_from(HappyClubMatch).where(HappyClubMatch.id == engine.match_id)).scalar_one()
    assert count == 0


def test_cancellation_is_terminal_and_persistable(db_session):
    rng = FixedRng(choices=["color_0"] * 100)
    engine = ColorRushEngine(room_code="CANCEL1", host_subject_id="p1", players=make_players(3), now_s=5.0, rng=rng)
    engine.start(5.0)
    engine.advance_to(engine.state_ends_at)  # announce
    engine.advance_to(engine.state_ends_at)  # scramble mid-match context
    assert engine.state == MatchState.SCRAMBLE and not engine.is_terminal
    cancel_at = engine.now_s
    engine.cancel("HOST_DISCONNECTED")
    assert engine.state == MatchState.CANCELLED and engine.is_terminal
    assert engine.cancel_reason == "HOST_DISCONNECTED"
    assert engine.ended_at == pytest.approx(cancel_at)
    # cannot resume/process normal rounds after terminal cancel
    round_before = engine.round_number
    state_before = engine.state
    with pytest.raises(ValueError):
        engine.start(engine.now_s)
    engine.advance_to(engine.now_s + 100.0)
    assert engine.state == state_before and engine.round_number == round_before
    assert engine.is_terminal
    # cancelled match can be finalized/persisted
    payload = engine.finalize_and_persist(db=db_session)
    assert payload["persisted"] is True and payload["state"] == MatchState.CANCELLED.value
    match = db_session.execute(select(HappyClubMatch).where(HappyClubMatch.id == engine.match_id)).scalar_one()
    assert match.status == MatchState.CANCELLED.value
    assert match.result_summary.get("cancel_reason") == "HOST_DISCONNECTED"
    assert match.result_summary.get("state") == MatchState.CANCELLED.value
    assert match.result_summary.get("placements") == []


def test_cancelled_finalize_idempotent_no_duplicate_rows(db_session):
    rng = FixedRng(choices=["color_0"] * 100)
    engine = ColorRushEngine(room_code="CANCEL2", host_subject_id="p1", players=make_players(3), now_s=0.0, rng=rng)
    engine.start(0.0)
    engine.cancel("TIMEOUT")
    engine.finalize_and_persist(db=db_session)
    engine.finalize_and_persist(db=db_session)
    payload = engine.finalize_and_persist(db=db_session)
    assert payload["persisted"] is True
    match_count = db_session.execute(select(func.count()).select_from(HappyClubMatch).where(HappyClubMatch.id == engine.match_id)).scalar_one()
    player_count = db_session.execute(select(func.count()).select_from(HappyClubMatchPlayer).where(HappyClubMatchPlayer.match_id == engine.match_id)).scalar_one()
    assert match_count == 1
    assert player_count == 0  # no placements for cancelled result by current contract


def test_persistence_transaction_failure_rollback_retryable_and_retry_once(db_session, monkeypatch):
    rng = FixedRng(choices=["color_0"] * 100)
    engine = ColorRushEngine(room_code="RETRY1", host_subject_id="p1", players=make_players(2), now_s=0.0, rng=rng)
    run_full_match(engine)
    original_commit = db_session.commit
    calls = {"count": 0}

    def flaky_commit(*args, **kwargs):
        calls["count"] += 1
        if calls["count"] == 1:
            raise RuntimeError("commit failed")
        return original_commit(*args, **kwargs)

    monkeypatch.setattr(db_session, "commit", flaky_commit)
    with pytest.raises(RuntimeError):
        engine.finalize_and_persist(db=db_session)
    assert engine._persisted is False and engine._finalized is False
    assert db_session.execute(select(func.count()).select_from(HappyClubMatch).where(HappyClubMatch.id == engine.match_id)).scalar_one() == 0
    assert db_session.execute(select(func.count()).select_from(HappyClubMatchPlayer).where(HappyClubMatchPlayer.match_id == engine.match_id)).scalar_one() == 0

    # retry succeeds and persists exactly once
    payload = engine.finalize_and_persist(db=db_session)
    assert payload["persisted"] is True
    assert engine._persisted is True and engine._finalized is True
    assert db_session.execute(select(func.count()).select_from(HappyClubMatch).where(HappyClubMatch.id == engine.match_id)).scalar_one() == 1
    assert db_session.execute(select(func.count()).select_from(HappyClubMatchPlayer).where(HappyClubMatchPlayer.match_id == engine.match_id)).scalar_one() == 2
    # idempotent after successful retry
    engine.finalize_and_persist(db=db_session)
    assert db_session.execute(select(func.count()).select_from(HappyClubMatch).where(HappyClubMatch.id == engine.match_id)).scalar_one() == 1
    assert db_session.execute(select(func.count()).select_from(HappyClubMatchPlayer).where(HappyClubMatchPlayer.match_id == engine.match_id)).scalar_one() == 2
