# Phase 2: Frontend Page-by-Page Audit Report

**Repository:** `C:\laragon\www\platform-web`
**Audit date:** 2026-11-13
**Phase:** 2 - Frontend Page-by-Page Audit
**Method:** Static code analysis + architecture review

---

## 1. AiHubLoginPage (`/admin/login`)

**File:** `src/features/ai-hub/pages/AiHubLoginPage.tsx` (137 lines)
**Route:** `/admin/login` (lazy-loaded, public access)
**Guard:** None (public page)

### A. Rendering & Navigation ✅
| Check | Status | Evidence |
|-------|--------|----------|
| Page loads successfully | ✅ | Simple component, no complex dependencies |
| Correct route `/admin/login` | ✅ | Registered in `app-router.tsx:165` |
| Browser refresh works | ✅ | No route params, stateless |
| Direct URL access works | ✅ | Public route, no guard |
| ProtectedAiHubRoute redirects here | ✅ | `app-router.tsx:169-181` redirects unauthenticated admins |

### B. UI/UX Functionality

| Element | Type | Status | Notes |
|---------|------|--------|-------|
| Username field | TextField | ✅ | Controlled, default "admin" |
| Password field | TextField | ✅ | Controlled, show/hide toggle |
| Show/hide password | IconButton | ✅ | `VisibilityIcon`/`VisibilityOffIcon` |
| Login button | Button (submit) | ✅ | Disabled during loading |
| Game session SSO button | Button | ✅ | Only shows if game admin available |
| Error Alert | Alert | ✅ | Shows login failure message |
| Loading state | Button text | ✅ | "Đang đăng nhập…" when loading |
| Divider | Divider | ✅ | Visual separation |
| i18n support | useLanguage | ✅ | `t()` for all strings |

### C. Functionality & Logic

| Function | Implementation | Status | Notes |
|----------|----------------|--------|-------|
| `submit()` | `loginAiHubAdmin(username, password)` → `establishSession()` → `navigate(returnTo)` | ✅ | Calls API, establishes AI Hub auth context |
| `handleGameSessionLogin()` | `establishSessionFromGame()` → `navigate(returnTo)` | ✅ | SSO from game account if admin |
| `getSafeReturnPath()` | Validates `returnTo` against `SAFE_RETURN_PREFIXES` | ✅ | Prevents open redirect |
| Redirect if already admin | `<Navigate to={returnTo} replace />` | ✅ | Early return at line 75 |

### D. API Integration

| Call | Endpoint | Method | Request | Response |
|------|----------|--------|---------|----------|
| `loginAiHubAdmin` | `/auth/login` | POST | `{username, password}` | `{access_token, expires_in, workspace_id}` |
| `establishSession` | (context) | - | token, expires_in | Sets AI Hub auth context |
| `setWorkspaceId` | (context) | - | workspace_id | Stores in workspace context |

### E. Security

| Check | Status | Notes |
|-------|--------|-------|
| No hardcoded secrets | ✅ | None |
| Password not logged | ✅ | Only in memory |
| Open redirect prevention | ✅ | `getSafeReturnPath()` validates prefix |
| Rate limiting | ⚠️ Backend only | Backend has `check_login_allowed` |
| CSRF protection | ⚠️ Cookie-based | Session cookie with `SameSite=Lax` |

### F. Accessibility

| Check | Status | Notes |
|-------|--------|-------|
| Form labels | ✅ | TextField `label` prop |
| Focus management | ⚠️ | No auto-focus on username |
| Error announcement | ✅ | Alert with severity="error" |
| Keyboard navigation | ✅ | Native form elements |

### G. Issues Found

| ID | Severity | Issue | Recommendation |
|----|----------|-------|----------------|
| AIHUB-001 | Low | No auto-focus on username field | Add `autoFocus` to username TextField |
| AIHUB-002 | Low | No "Remember me" option | Consider if needed for admin |
| AIHUB-003 | Info | Default username "admin" prefilled | Security: consider removing default |

### H. Responsive Behavior

| Breakpoint | Behavior | Status |
|------------|----------|--------|
| xs (<600px) | Card maxWidth 440, mt:8 | ✅ |
| sm+ | Centered card | ✅ |

---

## 2. AuthModal (Shared Login/Register Modal)

**File:** `src/components/auth/AuthModal.tsx` (1022 lines)
**Usage:** `UserAccountPage`, potentially other pages
**State:** Controlled via `open`/`onClose` props

### A. Rendering & Navigation ✅
| Check | Status | Evidence |
|-------|--------|----------|
| Dialog opens/closes | ✅ | `Dialog` with `open`/`onClose` |
| Tabs: Login / Register | ✅ | `Tabs` component |
| Forgot password flow | ✅ | Separate mode `isForgotMode` |
| Responsive | ✅ | `maxWidth="xs"`, `fullWidth` |

### B. UI/UX Functionality - Login Tab

| Element | Status | Notes |
|---------|--------|-------|
| Username/Email field | ✅ | `autoComplete="username"` |
| Password field | ✅ | Show/hide toggle |
| Forgot password link | ✅ | Switches to forgot mode |
| Submit button | ✅ | Loading state, disabled when loading |
| Error display | ✅ | Alert with shake animation |
| Interactive mascot | ✅ | Visual feedback on field focus |

### C. UI/UX Functionality - Register Tab

| Element | Status | Notes |
|---------|--------|-------|
| Display name | ✅ | Required |
| Username | ✅ | Required, validation |
| Email | ✅ | Required, email type |
| Password | ✅ | Show/hide, helper text |
| Confirm password | ✅ | Show/hide |
| Submit button | ✅ | Loading state |

### D. UI/UX Functionality - Forgot Password

| Step | Elements | Status |
|------|----------|--------|
| Request OTP | Email field, Send OTP button | ✅ |
| Verify OTP | OTP field (6 digits), New password, Confirm, Reset button | ✅ |
| Resend cooldown | 60s countdown button | ✅ |
| Back to login | Button | ✅ |

### E. Functionality & Logic

| Function | Implementation | Status |
|----------|----------------|--------|
| `handleLoginSubmit` | `login(username, password)` → `onClose()` | ✅ |
| `handleRegisterSubmit` | `validateRegistration()` → `register()` → `onClose()` | ✅ |
| `handleRequestOtp` | `api.post('/auth/forgot-password')` | ✅ |
| `handleResetPasswordSubmit` | `api.post('/auth/reset-password')` → back to login | ✅ |
| `syncCaret` | Tracks cursor position for mascot | ✅ |
| `loginShake` | Animation on error | ✅ |

### F. API Integration

| Call | Endpoint | Method | Notes |
|------|----------|--------|-------|
| `login()` (via useAuth) | `/auth/login` | POST | Via `connectCloudAccount` |
| `register()` (via useAuth) | `/auth/register` | POST | Via `connectCloudAccount` |
| `forgot-password` | `/auth/forgot-password` | POST | Direct api call |
| `reset-password` | `/auth/reset-password` | POST | Direct api call |

### G. Security

| Check | Status | Notes |
|-------|--------|-------|
| Password validation | ✅ | Client-side + server-side |
| OTP length enforcement | ✅ | `maxLength: 6`, numeric only |
| Resend cooldown | ✅ | 60s client-side |
| AbortController | ✅ | Cancels in-flight login |
| XSS prevention | ✅ | React auto-escapes |

### H. Accessibility

| Check | Status | Notes |
|-------|--------|-------|
| ARIA labels | ✅ | `aria-label` on icon buttons |
| Focus trap | ✅ | MUI Dialog handles |
| Error IDs | ✅ | `aria-describedby` on error |
| Keyboard nav | ✅ | Tab order logical |
| Screen reader | ✅ | Alert roles, labels |

### I. Issues Found

| ID | Severity | Issue | Recommendation |
|----|----------|-------|----------------|
| AUTH-001 | Medium | `autoComplete="username"` on login field but accepts email too | Change to `autoComplete="username email"` |
| AUTH-002 | Low | No password strength meter | Consider adding visual indicator |
| AUTH-003 | Low | Register tab doesn't auto-focus first field | Add `autoFocus` to displayName |
| AUTH-004 | Info | Mascot animation may distract | Respects `prefers-reduced-motion` ✅ |

---

## 3. UserAccountPage (`/account`)

**File:** `src/pages/UserAccountPage.tsx` (672 lines)
**Route:** `/account` (lazy-loaded)
**Guard:** Route-level check for `isAuthenticated` (shows login prompt if not)

### A. Rendering & Navigation ✅

| Check | Status | Notes |
|-------|--------|-------|
| Page loads | ✅ | Complex but well-structured |
| Route guard | ✅ | Shows login card + AuthModal if not authenticated |
| Breadcrumbs | ✅ | "Trang chủ / Hồ sơ & bảo mật" |
| Back navigation | ✅ | Button to "/" |

### B. UI/UX - Left Column (Profile)

| Section | Elements | Status |
|---------|----------|--------|
| Avatar | Avatar with role gradient | ✅ |
| Display name | Typography + Chip (role) | ✅ |
| Edit profile form | Display name, Email, Save button | ✅ |
| Profile save feedback | Alert success/error | ✅ |
| Account metadata | Username, Status, Last login | ✅ |

### C. UI/UX - Right Column (Security)

| Section | Elements | Status |
|---------|----------|--------|
| Change password | Current, New, Confirm, Show toggles | ✅ |
| Password validation | Client-side (8 chars, letter+number) | ✅ |
| Session info | Device fingerprint, Active chip | ✅ |
| Logout button | Outlined error variant | ✅ |

### D. Functionality & Logic

| Function | Implementation | Status |
|----------|----------------|--------|
| `handleSaveProfile` | `validateProfile()` → `saveProfile()` (useAuth) | ✅ |
| `handleChangePassword` | Validation → `api.post('/auth/profile/change-password')` | ✅ |
| `handleLogout` | `logout()` (useAuth) → `navigate('/')` | ✅ |
| Profile sync | `useEffect` syncs `user` prop to local state | ✅ |

### E. API Integration

| Call | Endpoint | Method | Context |
|------|----------|--------|---------|
| `saveProfile` | `/anima/accounts/profile` | PATCH | Via `updateCloudProfile` |
| `change-password` | `/auth/profile/change-password` | POST | Direct api call |
| `logout` | `/auth/logout` | POST | Via `api.post` |

### F. Security

| Check | Status | Notes |
|-------|--------|-------|
| Current password required | ✅ | For change-password |
| New password validation | ✅ | 8 chars, letter+number, not username/email |
| Confirm password match | ✅ | Client-side |
| Admin warning | ✅ | Alert if role=admin |
| Session cookie cleared | ✅ | `logout()` calls `clearSession()` |

### G. Accessibility

| Check | Status | Notes |
|-------|--------|-------|
| Form labels | ✅ | All TextFields have labels |
| Error announcements | ✅ | Alert components |
| Focus management | ⚠️ | No focus trap on password change |
| Color contrast | ✅ | MUI theme colors |

### H. Issues Found

| ID | Severity | Issue | Recommendation |
|----|----------|-------|----------------|
| ACC-001 | Medium | Route guard shows login UI IN PAGE instead of redirect | Consider redirect to `/admin/login` or login modal |
| ACC-002 | Low | `navigator.userAgent` parsing for device info | Fragile, consider library |
| ACC-003 | Low | No "sessions management" (view/revoke other devices) | Backend supports but no UI |
| ACC-004 | Info | Role badge color hardcoded | Consider theme-based |

---

## 4. LoveLabLockScreen (`/love-lab` guard)

**File:** `src/features/love-lab/LoveLabLockScreen.tsx` (7,975 lines - need to read)
**Route:** `/love-lab` (protected by `ProtectedLoveLabRoute` in router)
**Guard:** Blocks `role === 'member'`, shows lock screen for others

Let me read this file first.