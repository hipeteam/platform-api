# Vietnam supplemental-source survey

The MVP already has World Bank Vietnam observations and an official-file boundary for Vietnam FIA. A separate Vietnamese public source is kept as an explicit activation item rather than being represented by invented data.

## Survey outcome

- State Bank of Vietnam, General Statistics Office, Vietnam Customs, and Ministry of Finance are the relevant official owners for additional monetary, macroeconomic, trade, and fiscal series.
- No additional source has been promoted to `LIVE_VERIFIED` in this repository because a stable, bounded, machine-readable endpoint and an approved series mapping have not been verified in the current environment.
- Commercial aggregators and news-derived values are excluded because they cannot satisfy the provenance requirement.

## Activation path

Use the existing official-file connector contract for a verified government CSV/XLSX export: configure an HTTPS allowlisted URL, record the release URL and retrieval time, preserve the raw artifact checksum, define the series catalog and unit/frequency semantics, then add recorded and live-marker tests before changing the catalog status.

This is an external source-availability/mapping blocker, not a fixture fallback. The application continues to expose empty or partial database states when the supplemental source is not configured.
