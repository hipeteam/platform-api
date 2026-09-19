from fastapi.testclient import TestClient


def test_capital_flow_contract_and_request_id(client: TestClient) -> None:
    response = client.get('/api/capital-flow/overview', headers={'X-Request-ID': 'req-fixture-1'})
    assert response.status_code == 200
    payload = response.json()
    assert payload['request_id'] == 'req-fixture-1'
    assert response.headers['X-Request-ID'] == 'req-fixture-1'
    assert payload['warnings'][0].startswith('NON_PRODUCTION_FIXTURE')
    assert payload['insights'][0]['evidence_state'] in {'OBSERVED', 'DERIVED', 'INFERRED', 'HYPOTHESIS'}
    assert payload['sources'] == payload['evidence']
    assert payload['series'][0]['status'] == 'CURRENT'


def test_capital_flow_generates_request_id_when_missing(client: TestClient) -> None:
    response = client.get('/api/health')
    assert response.status_code == 200
    assert response.headers['X-Request-ID']


def test_request_body_limit_returns_safe_error(client: TestClient) -> None:
    client.app.state.settings.max_request_body_bytes = 10
    response = client.post('/api/capital-flow/research', content='{"question":"too large"}', headers={'Content-Type': 'application/json'})
    assert response.status_code == 413
    assert response.json() == {'detail': 'Request body too large'}
    assert 'traceback' not in response.text.lower()


def test_capital_flow_filters_and_not_found(client: TestClient) -> None:
    filtered = client.get('/api/capital-flow/flows?geography=Vietnam&flowType=FDI')
    assert filtered.status_code == 200
    assert all(row['geography'] == 'Vietnam' and row['flow_type'] == 'FDI' for row in filtered.json()['flows'])
    assert client.get('/api/capital-flow/themes/unknown').status_code == 404
    assert client.get('/api/capital-flow/evidence/missing').status_code == 404


def test_research_returns_only_cited_claims(client: TestClient) -> None:
    response = client.post('/api/capital-flow/research', json={'question': 'What changed?'})
    assert response.status_code == 200
    payload = response.json()
    citation_ids = {item['claim_id'] for item in payload['citations']}
    assert all(set(claim['citation_ids']) <= citation_ids for claim in payload['claims'])


def test_research_rejects_empty_questions_and_bounds_graph(client: TestClient) -> None:
    assert client.post('/api/capital-flow/research', json={'question': ''}).status_code == 422
    assert client.get('/api/capital-flow/graph?limit=0').status_code == 422
    assert client.get('/api/capital-flow/graph?limit=101').status_code == 422

def test_source_catalog_reports_activation_without_secrets(client: TestClient) -> None:
    response = client.get('/api/capital-flow/sources')
    assert response.status_code == 200
    payload = response.json()['sources']
    assert any(item['key'] == 'world_bank' and item['status'] == 'LIVE_VERIFIED' for item in payload)
    assert any(item['key'] == 'imf' and item['status'] == 'AUTH_REQUIRED' for item in payload)
    assert all('api_key' not in item and 'password' not in item for item in payload)
