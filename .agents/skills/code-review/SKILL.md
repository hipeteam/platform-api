# Code Review Skill

## Purpose
Validating changes against project conventions, architecture consistency, and security constraints.

## Rules
- Review changed files first to identify impact.
- Check for adherence to the Service Layer pattern (Route -> Service -> Model).
- Verify consistency with existing naming conventions (snake_case for Python).
- Ensure no accidental deletion of critical security middlewares.
- Detect anti-patterns: logic in routes, missing validation, unsafe SQL queries.
- Confirm that new dependencies are added to `requirements.txt`.
- Check for proper error handling and logging.
- Verify that performance-heavy operations are optimized (e.g., bulk DB writes).

## Validation Checklist
- [ ] Matches project-wide coding style?
- [ ] Architecture (Route/Service/Model) maintained?
- [ ] No new security vulnerabilities introduced?
- [ ] Efficient use of resources (DB/Memory)?
- [ ] Tests/Linting passed (if applicable)?
- [ ] No breaking changes to existing API contracts?
